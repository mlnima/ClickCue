use crate::{
    desktop_capture::DesktopCapture,
    jobs::Cancel,
    scope::Scope,
    state::Shared,
    workflow, workflow_store,
    workflow_types::{self, Workflow},
};
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::io::Cursor;
use tauri::{AppHandle, Manager};

pub fn handle(app: &AppHandle, state: &Shared, method: &str, a: Value) -> Result<Value> {
    if method == "workflowStatus" {
        return Ok(json!(*state.workflow.lock()));
    }
    if method == "workflowExportFolder" {
        return Ok(json!(crate::workflow_export::directory(
            &state.settings.lock()
        )?));
    }
    if method == "workflowRun" {
        let plan =
            workflow_store::find(&state.root, a["id"].as_str().context("Select a workflow")?)?;
        workflow::start(state, plan)?;
        return Ok(Value::Null);
    }
    let _guard = state.control.lock();
    if method == "workflowList" {
        return Ok(json!(workflow_store::list(&state.root)?));
    }
    if method == "workflowDefaults" {
        return Ok(json!({
            "workflow": Workflow::default(),
            "condition": workflow_types::condition_default(),
            "step": workflow_types::step_default()
        }));
    }
    if method == "workflowImageRead" {
        let image = workflow_store::image(&state.root, a["id"].as_str().context("Missing image")?)?;
        return encode(if image.width() > 400 || image.height() > 240 {
            image.thumbnail(400, 240)
        } else {
            image
        });
    }
    ensure!(
        !state.jobs.busy(),
        "Stop the active operation before editing workflows"
    );
    match method {
        "workflowExport" => Ok(json!({"path": crate::workflow_export::save(
            &state.root,
            &state.settings.lock(),
            a["id"].as_str().context("Select a workflow")?,
        )?})),
        "workflowImport" => Ok(json!(crate::workflow_transfer::import(
            &state.root,
            serde_json::from_value(a)?,
        )?)),
        "workflowTest" => {
            let mut plan: Workflow = serde_json::from_value(a["plan"].clone())?;
            crate::workflow_validate::workflow(&plan, false)?;
            crate::workflow_inputs::resolve(&mut plan)?;
            let image = workflow_store::decode(a["image"].as_str().context("Capture an image")?)?;
            state.work("workflow test", move |state, token| {
                crate::workflow_preview::run(state, &plan, &image, token)
            })?;
            Ok(Value::Null)
        }
        "workflowSave" => {
            workflow_store::save(&state.root, serde_json::from_value(a)?)?;
            Ok(Value::Null)
        }
        "workflowDelete" => {
            workflow_store::remove(&state.root, a["id"].as_str().context("Missing workflow")?)?;
            Ok(Value::Null)
        }
        "workflowImage" => {
            let data = a["image"].as_str().context("Missing image")?;
            let id = workflow_store::add_image(&state.root, data)?;
            Ok(json!(id))
        }
        "workflowCapture" => {
            let scope: Scope = serde_json::from_value(a["scope"].clone())?;
            let main = app
                .get_webview_window("main")
                .context("Main window unavailable")?;
            main.hide()?;
            crate::overlay::suspend(app, true);
            let result = (|| {
                std::thread::sleep(std::time::Duration::from_millis(150));
                let (_, image) =
                    DesktopCapture::default().frame(&scope, true, &Cancel::default())?;
                encode(image)
            })();
            crate::overlay::suspend(app, false);
            let _ = main.show();
            let _ = main.set_focus();
            result
        }
        _ => bail!("Unknown workflow action"),
    }
}

fn encode(image: image::DynamicImage) -> Result<Value> {
    let mut png = Cursor::new(Vec::new());
    image.write_to(&mut png, image::ImageFormat::Png)?;
    Ok(json!({"image": STANDARD.encode(png.into_inner()),
        "width": image.width(), "height": image.height()}))
}
