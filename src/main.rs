#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod activity;
mod agent;
mod agent_replay;
mod agent_session;
mod browser;
mod browser_launch;
mod candidate_groups;
mod cdp;
mod choices;
mod decision_action;
mod decision_history;
mod decision_pipe;
mod desktop_capture;
#[cfg(debug_assertions)]
mod development;
mod device;
mod directed;
mod download;
mod foreground;
#[cfg(windows)]
mod fullscreen_win;
mod hotkeys;
mod input;
mod input_choices;
mod jobs;
mod key_watch;
mod keyboard;
mod mcp;
mod model;
mod model_choice;
mod model_device;
mod model_questions;
mod onnx;
mod onnx_runtime;
mod operations;
mod overlay;
mod overlay_settings;
mod overlay_window;
#[cfg(windows)]
mod overlay_windows;
mod picker;
mod pointer_axes;
mod pointer_intent;
mod pointer_review;
mod pointer_target;
mod pointer_view;
mod prompt;
mod prompt_library;
mod protocol;
mod recorder;
mod rpc;
mod runtime;
mod scope;
mod scoped_keyboard;
mod sensitivity;
mod settings;
mod state;
mod storage;
mod task_trace;
mod transfer;
mod voice;
mod watchdog;
mod window_layout;
mod window_state;
#[cfg(windows)]
mod windows_capture;
mod workflow;
mod workflow_detector;
mod workflow_execution;
mod workflow_export;
mod workflow_images;
mod workflow_inputs;
mod workflow_machine;
mod workflow_ocr;
mod workflow_ocr_worker;
mod workflow_operation;
mod workflow_preview;
mod workflow_protocol;
mod workflow_rpc;
mod workflow_store;
mod workflow_transfer;
mod workflow_types;
mod workflow_typing;
mod workflow_validate;

use anyhow::Result;
use serde_json::Value;
use state::{Shared, State};
use std::sync::atomic::Ordering;
use tauri::{Manager, WebviewWindow};

#[tauri::command]
async fn request(window: WebviewWindow, method: String, args: Value) -> Result<Value, String> {
    let app = window.app_handle().clone();
    let label = window.label().to_owned();
    tauri::async_runtime::spawn_blocking(move || rpc::handle(app, &label, &method, args))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}

fn main() -> Result<()> {
    let mode = std::env::args().nth(1);
    if mode.as_deref() == Some("--onnx-decision") {
        return onnx::serve(&std::env::args().skip(2).collect::<Vec<_>>());
    }
    if mode.as_deref() == Some("--input-watchdog") {
        return watchdog::serve();
    }
    if mode.as_deref() == Some("--record-input") {
        return recorder::listen();
    }
    let root = storage::root()?;
    let context = tauri::generate_context!();
    #[cfg(debug_assertions)]
    let (context, root) = {
        let mut context = context;
        let root = development::profile(&mut context, root)?;
        (context, root)
    };
    if mode.as_deref() == Some("--mcp-stdio") {
        return mcp::stdio(&root);
    }
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(hotkeys::plugin())
        .manage(picker::Selection::default())
        .setup(move |app| {
            let s = State::open(root)?;
            let config = s.settings.lock().clone();
            app.manage(s.clone());
            window_state::setup(app.handle(), &s)?;
            overlay::setup(app.handle(), &s);
            match hotkeys::apply(app.handle(), &Default::default(), &config.bindings) {
                Ok(()) => s.bindings_ready.store(true, Ordering::SeqCst),
                Err(e) => s.jobs.status.lock().message = format!("Keybindings: {e:#}"),
            }
            if let Err(e) = mcp::configure(&s, &config.mcp) {
                s.jobs.status.lock().message = format!("MCP: {e:#}");
            }
            Ok(())
        })
        .on_window_event(|w, e| {
            if let Some(s) = w.try_state::<Shared>() {
                window_state::event(w, e, &s);
                if w.label() == "main" && matches!(e, tauri::WindowEvent::Destroyed) {
                    overlay::close(w.app_handle());
                }
                #[cfg(windows)]
                if w.label() == "overlay" && matches!(e, tauri::WindowEvent::Destroyed) {
                    overlay_windows::closed();
                }
                if w.label() == "main"
                    && let tauri::WindowEvent::Focused(f) = e
                {
                    s.recorder.focused.store(*f, Ordering::Relaxed);
                }
                if w.label() == "picker"
                    && matches!(e, tauri::WindowEvent::Destroyed)
                    && let Some(main) = w.get_webview_window("main")
                {
                    let _ = main.show();
                    overlay::suspend(w.app_handle(), false);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![request])
        .build(context)?;
    app.run(|app, event| {
        if matches!(
            event,
            tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit
        ) && let Some(s) = app.try_state::<Shared>()
        {
            window_state::stop(app);
            s.stop();
            s.servers.lock().stop();
        }
    });
    Ok(())
}
