use crate::{overlay_settings as config, overlay_window, state::Shared, storage};
use anyhow::{Context, Result};
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};

pub struct Runtime {
    control: Mutex<()>,
    suspended: AtomicBool,
    placement: Mutex<Option<overlay_window::Placement>>,
    checked: Mutex<Instant>,
    error: Mutex<Option<String>>,
}

pub fn setup(app: &AppHandle, state: &Shared) {
    app.manage(Runtime {
        control: Mutex::new(()),
        suspended: AtomicBool::new(false),
        placement: Mutex::new(None),
        checked: Mutex::new(Instant::now()),
        error: Mutex::new(None),
    });
    let settings = state.settings.lock().overlay.clone();
    if let Err(error) = apply(app, &settings) {
        *app.state::<Runtime>().error.lock() = Some(format!("{error:#}"));
        state.jobs.status.lock().message = format!("Overlay: {error:#}");
    }
}

fn position(app: &AppHandle, settings: &config::Overlay) -> Result<()> {
    let Some(window) = app.get_webview_window("overlay") else {
        return Ok(());
    };
    let runtime = app.state::<Runtime>();
    let next = overlay_window::placement(app, settings)?;
    let mut previous = runtime.placement.lock();
    if previous.as_ref() != Some(&next) {
        overlay_window::place(&window, &next)?;
        *previous = Some(next);
    }
    Ok(())
}

fn apply(app: &AppHandle, settings: &config::Overlay) -> Result<()> {
    let runtime = app.state::<Runtime>();
    let _guard = runtime.control.lock();
    if settings.enabled != Some(true) {
        if let Some(window) = app.get_webview_window("overlay") {
            window.hide()?;
            window.destroy()?;
        }
        runtime.placement.lock().take();
        return Ok(());
    }
    if app.get_webview_window("overlay").is_none() {
        runtime.placement.lock().take();
        overlay_window::create(app)?;
    }
    position(app, settings)?;
    if !runtime.suspended.load(Ordering::SeqCst) {
        overlay_window::show(
            &app.get_webview_window("overlay")
                .context("Overlay window unavailable")?,
        )?;
    }
    Ok(())
}

fn persist(state: &Shared, overlay: config::Overlay) -> Result<()> {
    let mut settings = state.settings.lock();
    let mut next = settings.clone();
    next.overlay = overlay;
    storage::save(&state.root.join("settings.json"), &next)?;
    *settings = next;
    Ok(())
}

pub fn save(app: &AppHandle, state: &Shared, mut settings: config::Overlay) -> Result<Value> {
    settings.initialize();
    settings.validate()?;
    let _guard = state.control.lock();
    let previous = state.settings.lock().overlay.clone();
    persist(state, settings.clone())?;
    if let Err(error) = apply(app, &settings) {
        persist(state, previous.clone()).context("Restoring overlay settings")?;
        let _ = apply(app, &previous);
        *app.state::<Runtime>().error.lock() = Some(format!("{error:#}"));
        return Err(error);
    }
    *app.state::<Runtime>().error.lock() = None;
    Ok(json!(settings))
}

pub fn snapshot(app: &AppHandle, state: &Shared) -> Value {
    let (settings, stop_key) = {
        let settings = state.settings.lock();
        (
            settings.overlay.clone(),
            settings.bindings.get("stop").cloned(),
        )
    };
    let runtime = app.state::<Runtime>();
    let mut checked = runtime.checked.lock();
    if checked.elapsed() >= Duration::from_secs(2) && app.get_webview_window("overlay").is_some() {
        *checked = Instant::now();
        let _guard = runtime.control.lock();
        let result = (|| -> Result<()> {
            position(app, &settings)?;
            if settings.enabled == Some(true)
                && !runtime.suspended.load(Ordering::SeqCst)
                && let Some(window) = app.get_webview_window("overlay")
            {
                overlay_window::show(&window)?;
            }
            Ok(())
        })();
        *runtime.error.lock() = result.err().map(|error| format!("{error:#}"));
    }
    drop(checked);
    let status = state.jobs.status.lock().clone();
    let pending = if status.job.as_deref() == Some("agent") {
        state
            .trace
            .lock()
            .pending()
            .map(|label| label.chars().take(240).collect::<String>())
    } else {
        None
    };
    json!({
        "status": status, "actions": state.jobs.activity.lock().recent(), "pending": pending,
        "opacity": settings.opacity(), "enabled": settings.enabled == Some(true),
        "stopKey": stop_key, "error": runtime.error.lock().clone(),
    })
}

pub fn options(app: &AppHandle) -> Result<Value> {
    Ok(json!({
        "displays": overlay_window::displays(app)?,
        "defaults": {"position":config::DEFAULT_POSITION,
            "transparency":config::DEFAULT_TRANSPARENCY,"inset":config::DEFAULT_INSET},
    }))
}

pub fn suspend(app: &AppHandle, suspended: bool) {
    let Some(runtime) = app.try_state::<Runtime>() else {
        return;
    };
    runtime.suspended.store(suspended, Ordering::SeqCst);
    if let Some(window) = app.get_webview_window("overlay") {
        if suspended {
            let _ = window.hide();
        } else if app.state::<Shared>().settings.lock().overlay.enabled == Some(true)
            && let Err(error) = overlay_window::show(&window)
        {
            *runtime.error.lock() = Some(format!("{error:#}"));
        }
    }
}

pub fn close(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("overlay") {
        let _ = window.hide();
        let _ = window.destroy();
    }
}
