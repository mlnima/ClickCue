use crate::{
    agent::Recorded, hotkeys, input::Step, mcp, picker, scope, settings::Settings, state::Shared,
    storage,
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use tauri::{AppHandle, Manager};

pub fn save(
    app: &AppHandle,
    state: &Shared,
    update: impl FnOnce(&mut Settings) -> Result<()>,
) -> Result<()> {
    let _guard = state.control.lock();
    ensure!(
        !state.jobs.busy(),
        "Stop the active operation before changing settings"
    );
    let prev = state.settings.lock().clone();
    let mut next = prev.clone();
    update(&mut next)?;
    next.validate()?;
    let registered = state
        .bindings_ready
        .load(std::sync::atomic::Ordering::SeqCst);
    let old = if registered {
        prev.bindings.clone()
    } else {
        BTreeMap::new()
    };
    if old != next.bindings {
        hotkeys::apply(app, &old, &next.bindings)?;
    }
    let changed = prev.mcp != next.mcp;
    let apply = (|| -> Result<()> {
        if changed {
            mcp::configure(state, &next.mcp)?;
        }
        let mut current = state.settings.lock();
        next.layout = current.layout.clone();
        storage::save(&state.root.join("settings.json"), &next)?;
        *current = next.clone();
        Ok(())
    })();
    if let Err(e) = apply {
        if changed {
            let _ = mcp::configure(state, &prev.mcp);
        }
        if old != next.bindings && registered {
            hotkeys::apply(app, &next.bindings, &old)?;
        }
        return Err(e);
    }
    state
        .bindings_ready
        .store(true, std::sync::atomic::Ordering::SeqCst);
    state.remote.lock().take();
    state.remote_view.lock().take();
    Ok(())
}

fn param<'a>(a: &'a Value, k: &str) -> Result<&'a str> {
    a[k].as_str().context("Missing text parameter")
}
pub fn handle(app: AppHandle, label: &str, method: &str, a: Value) -> Result<Value> {
    let owner = app.state::<Shared>();
    let state = owner.inner();
    if label == "overlay" {
        return match method {
            "overlaySnapshot" => Ok(crate::overlay::snapshot(&app, state)),
            _ => bail!("The activity overlay is read-only"),
        };
    }
    if label == "picker" {
        return match method {
            "pickerInfo" => picker::info(&app),
            "select" => {
                picker::select(&app, state, &a)?;
                Ok(Value::Null)
            }
            "cancelPicker" => {
                picker::close(&app);
                Ok(Value::Null)
            }
            _ => bail!("Unknown picker action"),
        };
    }
    ensure!(label == "main", "Unknown app window");
    if method.starts_with("workflow") {
        return crate::workflow_rpc::handle(&app, state, method, a);
    }
    match method {
        "settings" => Ok(serde_json::to_value(state.settings.lock().clone())?),
        "overlayOptions" => crate::overlay::options(&app),
        "overlaySnapshot" => Ok(crate::overlay::snapshot(&app, state)),
        "saveOverlay" => crate::overlay::save(&app, state, serde_json::from_value(a)?),
        "saveLayout" => Ok(json!(crate::window_state::save_sidebar(
            state,
            serde_json::from_value(a["sidebarWidth"].clone())?,
        )?)),
        "save" => {
            save(&app, state, |next| {
                let mut fields = a;
                if fields.get("prompts").is_none() {
                    fields["prompts"] = json!(next.prompts);
                }
                fields["layout"] = json!(next.layout);
                fields["overlay"] = json!(next.overlay);
                *next = serde_json::from_value(fields)?;
                Ok(())
            })?;
            Ok(Value::Null)
        }
        "editPrompt" => crate::prompt_library::edit(state, serde_json::from_value(a)?),
        "parsePrompts" => Ok(json!(crate::prompt_library::parse(param(&a, "text")?)?)),
        "importPrompts" => crate::prompt_library::import(state, param(&a, "text")?),
        "sensitivityFields" => Ok(crate::sensitivity::fields()),
        "status" => Ok(serde_json::to_value(state.jobs.status.lock().clone())?),
        "focusDownload" => {
            if state.jobs.status.lock().download.is_some()
                && let Some(main) = app.get_webview_window("main")
            {
                main.show()?;
                main.set_focus()?;
            }
            Ok(Value::Null)
        }
        "targets" => Ok(serde_json::to_value(scope::targets()?)?),
        "start" => {
            let kind = param(&a, "kind")?;
            let sensitivity = a.get("sensitivity").cloned().unwrap_or_else(|| json!({}));
            state.start(
                kind,
                a["prompt"].as_str(),
                serde_json::from_value(sensitivity)?,
            )?;
            Ok(Value::Null)
        }
        "dictate" => Ok(json!(crate::voice::dictate(state, param(&a, "pcm")?)?)),
        "stop" => {
            state.stop();
            Ok(Value::Null)
        }
        "stopAgent" => {
            state.jobs.stop_agent();
            Ok(Value::Null)
        }
        "resetAgent" => {
            state.reset_agent();
            Ok(Value::Null)
        }
        "pick" => {
            picker::open(
                &app,
                state,
                a["id"].as_u64().context("Select a display")?.try_into()?,
                param(&a, "mode")?,
            )?;
            Ok(Value::Null)
        }
        "chat" => Ok(state.trace.lock().chat(&a)),
        "chatQuestions" => Ok(state.trace.lock().questions(&a)),
        "trace" => {
            let after = a["after"].as_u64().unwrap_or(0);
            Ok(json!(state.trace.lock().after(after)))
        }
        "recording" | "saveRecording" => {
            let ai = param(&a, "kind")? == "agent";
            let path = state.root.join(if ai {
                "decisions.json"
            } else {
                "recording.json"
            });
            if method == "recording" {
                return if path.try_exists()? {
                    storage::load(&path)
                } else {
                    Ok(Value::Null)
                };
            }
            ensure!(!state.jobs.busy(), "Stop the active operation first");
            if ai {
                let record: Recorded = serde_json::from_value(a["data"].clone())?;
                ensure!(
                    Some(&record.scope) == state.settings.lock().scope.as_ref(),
                    "Recording target changed"
                );
                ensure!(
                    !record.ops.is_empty() && record.ops.len() <= 1000,
                    "Invalid decision recording"
                );
                storage::save(&path, &record)?;
            } else {
                let steps: Vec<Step> = serde_json::from_value(a["data"].clone())?;
                crate::input::validate_steps(&steps)?;
                storage::save(&path, &steps)?;
            }
            Ok(Value::Null)
        }
        "modelDevices" => Ok(json!(crate::model_device::list(
            state,
            param(&a, "url")?,
            a["detect"] == true
        )?)),
        "modelFiles" => {
            let s = state.settings.lock();
            let mut urls = vec![];
            for repo in &s.models {
                if crate::download::location(&s.model_dir(&state.root), repo)?
                    .join("manifest.json")
                    .is_file()
                {
                    urls.push(&repo.url);
                }
            }
            Ok(json!(urls))
        }
        "deleteModel" => {
            let s = state.settings.lock().clone();
            let url = param(&a, "url")?.to_owned();
            state.work("delete model", move |state, _| {
                let repo = s
                    .models
                    .iter()
                    .find(|r| r.url == url)
                    .context("Repository missing")?;
                crate::download::remove(&s.model_dir(&state.root), repo)
            })?;
            Ok(Value::Null)
        }
        "snippets" => mcp::snippets(&state.settings.lock().mcp),
        "root" => Ok(json!(state.root)),
        _ => bail!("Unknown ClickCue action"),
    }
}
