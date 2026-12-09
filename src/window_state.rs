use crate::{state::Shared, storage, window_layout as layout};
use anyhow::{Context, Result};
use parking_lot::Mutex;
use std::{
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread::JoinHandle,
    time::Duration,
};
use tauri::{AppHandle, Manager, Monitor, PhysicalPosition, PhysicalSize, Window, WindowEvent};

enum Update {
    Placement(layout::Placement),
    Stop,
}

pub struct Tracking {
    last: Mutex<Option<layout::Placement>>,
    sender: Sender<Update>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

fn display(monitor: &Monitor) -> layout::Display {
    let area = monitor.work_area();
    layout::Display {
        name: monitor.name().cloned(),
        x: area.position.x,
        y: area.position.y,
        width: area.size.width,
        height: area.size.height,
        scale: monitor.scale_factor(),
    }
}

fn capture(
    window: &Window,
    previous: Option<&layout::Placement>,
) -> Result<Option<layout::Placement>> {
    if window.is_minimized()? || window.is_fullscreen()? {
        return Ok(None);
    }
    let maximized = window.is_maximized()?;
    let monitor = window
        .current_monitor()?
        .context("Window display unavailable")?;
    if maximized && let Some(previous) = previous {
        let mut placement = layout::restore(Some(previous), display(&monitor), (0, 0));
        placement.maximized = true;
        return Ok(Some(placement));
    }
    let size = window.inner_size()?;
    if size.width == 0 || size.height == 0 {
        return Ok(None);
    }
    let position = window.outer_position()?;
    Ok(Some(layout::Placement {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
        scale: window.scale_factor()?,
        maximized,
        display: display(&monitor),
    }))
}

fn persist(state: &Shared, placement: &layout::Placement) -> Result<()> {
    let mut settings = state.settings.lock();
    if settings.layout.window.as_ref() == Some(placement) {
        return Ok(());
    }
    let mut next = settings.clone();
    next.layout.window = Some(placement.clone());
    storage::save(&state.root.join("settings.json"), &next)?;
    *settings = next;
    Ok(())
}

fn write_updates(owner: Shared, receiver: Receiver<Update>) {
    let mut pending = None;
    loop {
        let event = if pending.is_some() {
            receiver.recv_timeout(Duration::from_millis(350))
        } else {
            receiver.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        let stop = match event {
            Ok(Update::Placement(placement)) => {
                pending = Some(placement);
                continue;
            }
            Ok(Update::Stop) | Err(RecvTimeoutError::Disconnected) => true,
            Err(RecvTimeoutError::Timeout) => false,
        };
        if let Some(placement) = pending.take()
            && let Err(error) = persist(&owner, &placement)
        {
            owner.jobs.status.lock().message = format!("Saving window layout: {error:#}");
        }
        if stop {
            break;
        }
    }
}

pub fn setup(app: &AppHandle, state: &Shared) -> Result<()> {
    let window = app
        .get_webview_window("main")
        .context("Main window unavailable")?;
    let saved = state.settings.lock().layout.window.clone();
    let monitors = window.available_monitors()?;
    let displays: Vec<_> = monitors.iter().map(display).collect();
    let monitor = layout::select_display(saved.as_ref(), &displays)
        .map(|index| monitors[index].clone())
        .or(window.primary_monitor()?)
        .or(window.current_monitor()?)
        .context("No display available")?;
    // Move to the destination first so the native frame measurements use its DPI.
    window.set_position(*monitor.position())?;
    let outer = window.outer_size()?;
    let inner = window.inner_size()?;
    let frame = (
        outer.width.saturating_sub(inner.width),
        outer.height.saturating_sub(inner.height),
    );
    let placement = layout::restore(saved.as_ref(), display(&monitor), frame);
    if let Some(config) = app.config().app.windows.iter().find(|w| w.label == "main") {
        // The configured minimum must not override a placement fitted to a smaller display.
        let minimum = PhysicalSize::new(
            ((config.min_width.unwrap_or(0.0) * placement.scale).round() as u32)
                .min(placement.width),
            ((config.min_height.unwrap_or(0.0) * placement.scale).round() as u32)
                .min(placement.height),
        );
        window.set_min_size(Some(minimum))?;
    }
    window.set_size(PhysicalSize::new(placement.width, placement.height))?;
    window.set_position(PhysicalPosition::new(placement.x, placement.y))?;
    persist(state, &placement)?;
    let (sender, receiver) = mpsc::channel();
    let owner = state.clone();
    let worker = std::thread::Builder::new()
        .name("window-settings".into())
        .spawn(move || write_updates(owner, receiver))?;
    app.manage(Tracking {
        last: Mutex::new(Some(placement.clone())),
        sender,
        worker: Mutex::new(Some(worker)),
    });
    if placement.maximized {
        window.maximize()?;
    }
    window.show()?;
    Ok(())
}

pub fn event(window: &Window, event: &WindowEvent, state: &Shared) {
    if window.label() != "main"
        || !matches!(
            event,
            WindowEvent::Moved(_)
                | WindowEvent::Resized(_)
                | WindowEvent::ScaleFactorChanged { .. }
                | WindowEvent::CloseRequested { .. }
        )
    {
        return;
    }
    let Some(tracking) = window.try_state::<Tracking>() else {
        return;
    };
    let mut previous = tracking.last.lock();
    match capture(window, previous.as_ref()) {
        Ok(Some(placement)) if previous.as_ref() != Some(&placement) => {
            *previous = Some(placement.clone());
            let _ = tracking.sender.send(Update::Placement(placement));
        }
        Err(error) => state.jobs.status.lock().message = format!("Window layout: {error:#}"),
        _ => {}
    }
}

pub fn stop(app: &AppHandle) {
    if let Some(tracking) = app.try_state::<Tracking>() {
        let _ = tracking.sender.send(Update::Stop);
        if let Some(worker) = tracking.worker.lock().take() {
            let _ = worker.join();
        }
    }
}

pub fn save_sidebar(state: &Shared, width: Option<u32>) -> Result<layout::Layout> {
    let mut settings = state.settings.lock();
    let mut next = settings.clone();
    next.layout.sidebar_width = width;
    next.layout.validate()?;
    storage::save(&state.root.join("settings.json"), &next)?;
    *settings = next;
    Ok(settings.layout.clone())
}
