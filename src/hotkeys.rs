use crate::state::Shared;
use anyhow::{Context, Result, ensure};
use std::collections::{BTreeMap, HashSet};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

pub fn parse(values: &BTreeMap<String, String>) -> Result<BTreeMap<String, Shortcut>> {
    let mut ids = HashSet::new();
    let mut result = BTreeMap::new();
    for name in [
        "stop", "click", "key", "agent", "record", "replay", "workflow",
    ] {
        if name == "workflow" && values.get(name).is_none_or(|value| value.is_empty()) {
            continue;
        }
        let text = values.get(name).context("Missing tool shortcut")?;
        let key: Shortcut = text
            .parse()
            .with_context(|| format!("Invalid shortcut for {name}"))?;
        ensure!(ids.insert(key.id()), "Each tool needs a different shortcut");
        result.insert(name.into(), key);
    }
    Ok(result)
}
pub fn apply(
    app: &AppHandle,
    old: &BTreeMap<String, String>,
    new: &BTreeMap<String, String>,
) -> Result<()> {
    let new = parse(new)?;
    let prior = if old.is_empty() {
        BTreeMap::new()
    } else {
        parse(old)?
    };
    let previous: HashSet<_> = prior.values().copied().collect();
    let next: HashSet<_> = new.values().copied().collect();
    let mut added = vec![];
    for key in next.difference(&previous) {
        if let Err(e) = app.global_shortcut().register(*key) {
            for k in added {
                let _ = app.global_shortcut().unregister(k);
            }
            anyhow::bail!("Could not register {key}: {e}")
        }
        added.push(*key);
    }
    for key in previous.difference(&next) {
        app.global_shortcut().unregister(*key)?;
    }
    Ok(())
}
pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            let Some(state) = app.try_state::<Shared>() else {
                return;
            };
            let Ok(keys) = parse(&state.settings.lock().bindings) else {
                return;
            };
            let Some((kind, _)) = keys.iter().find(|(_, k)| *k == shortcut) else {
                return;
            };
            let active = state.jobs.status.lock().job.clone();
            if kind == "stop" || active.as_ref() == Some(kind) {
                state.stop();
                return;
            }
            let result = match kind.as_str() {
                "agent" | "workflow" if active.is_some() => {
                    Err(anyhow::anyhow!("Stop the active operation first"))
                }
                "agent" => app
                    .emit_to("main", "agent-shortcut", ())
                    .map_err(Into::into),
                "workflow" => app
                    .emit_to("main", "workflow-shortcut", ())
                    .map_err(Into::into),
                _ => state.start(kind, None, Default::default()),
            };
            if let Err(e) = result {
                state.jobs.status.lock().message = e.to_string();
            }
        })
        .build()
}
