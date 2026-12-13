use crate::{
    desktop_capture::DesktopCapture,
    jobs::Cancel,
    protocol::{content, schema},
    scope,
    state::Shared,
    workflow, workflow_inputs, workflow_preview, workflow_store,
    workflow_types::{self, Detector, Workflow},
    workflow_validate,
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};

pub fn tools() -> Vec<(&'static str, &'static str, Value)> {
    let empty = schema(json!({}), &[]);
    let id = json!({"type":"string","format":"uuid"});
    let one = schema(json!({"id":id}), &["id"]);
    let plan = schema(json!({"plan":{"type":"object"}}), &["plan"]);
    let inputs = json!({"type":"object","additionalProperties":{"type":"string"},
        "description":"Optional per-run values keyed by input UUID"});
    vec![
        (
            "clickcue_workflow_list",
            "List saved workflow IDs, names, selected targets and inputs.",
            empty.clone(),
        ),
        (
            "clickcue_workflow_get",
            "Load a saved workflow graph, timing, conditions and actions.",
            one.clone(),
        ),
        (
            "clickcue_workflow_defaults",
            "Get a new editable graph and node defaults. Use UUIDs for graph identifiers.",
            empty,
        ),
        (
            "clickcue_workflow_validate",
            "Check a graph, resolved inputs and image references without running it.",
            plan.clone(),
        ),
        (
            "clickcue_workflow_save",
            "Save a graph by ID. Keep its saved target or use the selected agent target.",
            plan,
        ),
        (
            "clickcue_workflow_observe",
            "See the saved workflow target, including during a run. Sends no input.",
            one.clone(),
        ),
        (
            "clickcue_workflow_image",
            "Read a reference image used by this workflow condition.",
            schema(json!({"id":id,"condition":id}), &["id", "condition"]),
        ),
        (
            "clickcue_workflow_preview",
            "Check live matches without input. Poll clickcue_status for detections and timing.",
            schema(json!({"id":id,"condition":id,"inputs":inputs}), &["id"]),
        ),
        (
            "clickcue_workflow_run",
            "Run a saved workflow. Poll clickcue_status or use clickcue_stop.",
            schema(json!({"id":id,"inputs":inputs}), &["id"]),
        ),
        (
            "clickcue_workflow_import",
            "Import a portable bundle as a new untargeted copy. Request limit is 256 KiB.",
            schema(json!({"bundle":{"type":"object"}}), &["bundle"]),
        ),
        (
            "clickcue_workflow_delete",
            "Delete a workflow. Supply the saved ID and exact name to confirm deletion.",
            schema(json!({"id":id,"name":{"type":"string"}}), &["id", "name"]),
        ),
        (
            "clickcue_workflow_reference",
            "Capture a template for an image condition. Crop units are 0–1000 within its target.",
            schema(
                json!({"id":id,"condition":id,"crop":{"type":"object","properties":{
                "x":{"type":"integer"},"y":{"type":"integer"},"width":{"type":"integer"},
                "height":{"type":"integer"}},"required":["x","y","width","height"]}}),
                &["id", "condition", "crop"],
            ),
        ),
        (
            "clickcue_workflow_export",
            "Export a portable copy into the configured export folder.",
            one,
        ),
    ]
}

fn selected(state: &Shared, args: &Value) -> Result<Workflow> {
    let id = args["id"].as_str().context("Specify a saved workflow ID")?;
    workflow_store::find(&state.root, id)
}

fn with_inputs(state: &Shared, args: &Value) -> Result<Workflow> {
    let mut plan = selected(state, args)?;
    if let Some(values) = args.get("inputs") {
        for (key, value) in values.as_object().context("Expected an inputs object")? {
            let item = plan
                .inputs
                .iter_mut()
                .find(|i| i.id == *key)
                .context("Unknown input")?;
            item.value = value.as_str().context("Expected a text value")?.to_owned();
        }
    }
    Ok(plan)
}

fn screenshot(data: Value, image: String, mime: &str) -> Value {
    json!({"content":[{"type":"text","text":data.to_string()},
        {"type":"image","data":image,"mimeType":mime}]})
}

pub fn call(state: &Shared, name: &str, a: &Value) -> Result<Value> {
    if name == "clickcue_workflow_run" {
        workflow::start(state, with_inputs(state, a)?)?;
        return Ok(content(json!({"started":true})));
    }
    let guard = state.control.lock();
    let root = &state.root;
    let value = match name {
        "clickcue_workflow_list" => {
            let plans = workflow_store::list(root)?;
            Value::Array(
                plans
                    .iter()
                    .map(|p| json!({"id":p.id,"name":p.name,"scope":p.scope,"inputs":p.inputs}))
                    .collect(),
            )
        }
        "clickcue_workflow_get" => json!(selected(state, a)?),
        "clickcue_workflow_defaults" => {
            let scope = state
                .settings
                .lock()
                .scope
                .clone()
                .filter(|s| *s != scope::Scope::Browser);
            let plan = Workflow {
                scope,
                ..Default::default()
            };
            json!({"workflow":plan,"condition":workflow_types::condition_default(),
                "step":workflow_types::step_default()})
        }
        "clickcue_workflow_save" | "clickcue_workflow_validate" => {
            let mut plan: Workflow = serde_json::from_value(a["plan"].clone())?;
            let save = name == "clickcue_workflow_save";
            workflow_validate::workflow(&plan, !save)?;
            if save {
                ensure!(
                    !state.jobs.busy(),
                    "Stop the active operation before editing"
                );
                let previous = workflow_store::list(root)?
                    .into_iter()
                    .find(|p| p.id == plan.id);
                ensure!(
                    plan.scope.is_none()
                        || plan.scope == state.settings.lock().scope
                        || previous.is_some_and(|p| p.scope == plan.scope),
                    "Select this target in ClickCue first"
                );
                let id = plan.id.clone();
                workflow_store::save(root, plan)?;
                json!({"saved":id})
            } else {
                workflow_inputs::resolve(&mut plan)?;
                for condition in &plan.conditions {
                    if let Detector::Image { template, .. } = &condition.detector {
                        workflow_store::image(root, template)?;
                    }
                }
                json!({"valid":true})
            }
        }
        "clickcue_workflow_observe" => {
            let plan = selected(state, a)?;
            let target = plan.scope.context("Choose a workflow target")?;
            drop(guard);
            let (area, frame) =
                DesktopCapture::default().frame(&target, true, &Cancel::default())?;
            return Ok(screenshot(
                json!({"id":plan.id,"target":target,"bounds":area}),
                scope::jpeg(&frame)?,
                "image/jpeg",
            ));
        }
        "clickcue_workflow_image" => {
            let plan = selected(state, a)?;
            let condition = plan
                .conditions
                .iter()
                .find(|c| c.id == a["condition"])
                .context("Unknown condition")?;
            let Detector::Image { template, .. } = &condition.detector else {
                bail!("Choose an image condition");
            };
            workflow_validate::identifier(template)?;
            let path = root
                .join("workflows/images")
                .join(format!("{template}.json"));
            return Ok(screenshot(
                json!(condition),
                crate::storage::load(&path)?,
                "image/png",
            ));
        }
        "clickcue_workflow_preview" => {
            let mut plan = with_inputs(state, a)?;
            workflow_validate::workflow(&plan, false)?;
            if let Some(id) = a.get("condition") {
                plan.conditions.retain(|c| c.id == *id);
            }
            ensure!(!plan.conditions.is_empty(), "Choose a visual condition");
            workflow_inputs::resolve(&mut plan)?;
            let target = plan.scope.clone().context("Choose a workflow target")?;
            state.work("workflow test", move |state, token| {
                let (_, image) = DesktopCapture::default().frame(&target, true, token)?;
                workflow_preview::run(state, &plan, &image, token)
            })?;
            json!({"started":true})
        }
        "clickcue_workflow_import" => {
            ensure!(
                !state.jobs.busy(),
                "Stop the active operation before importing"
            );
            let bundle = serde_json::from_value(a["bundle"].clone())?;
            json!(crate::workflow_transfer::import(root, bundle)?)
        }
        "clickcue_workflow_delete" => {
            ensure!(
                !state.jobs.busy(),
                "Stop the active operation before deleting"
            );
            let plan = selected(state, a)?;
            ensure!(a["name"] == plan.name, "Confirm the current workflow name");
            workflow_store::remove(root, &plan.id)?;
            json!({"removed":plan.id})
        }
        "clickcue_workflow_reference" => {
            ensure!(
                !state.jobs.busy(),
                "Stop the active operation before editing"
            );
            let mut plan = selected(state, a)?;
            let target = plan.scope.as_ref().context("Choose a workflow target")?;
            let condition = plan
                .conditions
                .iter_mut()
                .find(|c| c.id == a["condition"])
                .context("Unknown condition")?;
            let Detector::Image { template, .. } = &mut condition.detector else {
                bail!("Choose an image condition");
            };
            let crop = serde_json::from_value(a["crop"].clone())?;
            workflow_validate::region(crop)?;
            let (_, frame) = DesktopCapture::default().frame(target, true, &Cancel::default())?;
            let area = crate::workflow_images::crop(Some(crop), frame.width(), frame.height());
            ensure!(
                area.width >= 2 && area.height >= 2,
                "Select a larger reference"
            );
            let pixels = frame.crop_imm(area.x as u32, area.y as u32, area.width, area.height);
            let mut staged = workflow_store::Images::new(root);
            *template = staged.add(pixels)?;
            condition.reference_size = Some([frame.width(), frame.height()]);
            let result = json!(condition);
            workflow_store::save(root, plan)?;
            staged.commit();
            result
        }
        "clickcue_workflow_export" => {
            let plan = selected(state, a)?;
            let path = crate::workflow_export::save(root, &state.settings.lock(), &plan.id)?;
            json!({"path":path})
        }
        _ => bail!("Unknown workflow tool"),
    };
    Ok(content(value))
}
