use crate::{overlay_settings as config, window_layout::Display};
use anyhow::{Context, Result};
use tauri::{
    AppHandle, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

#[derive(Clone, PartialEq)]
pub struct Placement {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

fn display(monitor: &Monitor) -> Display {
    let area = monitor.work_area();
    Display {
        name: monitor.name().cloned(),
        x: area.position.x,
        y: area.position.y,
        width: area.size.width,
        height: area.size.height,
        scale: monitor.scale_factor(),
    }
}

pub fn displays(app: &AppHandle) -> Result<Vec<Display>> {
    let main = app
        .get_webview_window("main")
        .context("Main window unavailable")?;
    Ok(main.available_monitors()?.iter().map(display).collect())
}

pub fn placement(app: &AppHandle, settings: &config::Overlay) -> Result<Placement> {
    let main = app
        .get_webview_window("main")
        .context("Main window unavailable")?;
    let monitors = main.available_monitors()?;
    let selected = settings.display.as_ref().and_then(|saved| {
        monitors
            .iter()
            .find(|monitor| {
                let current = display(monitor);
                current.name == saved.name && current.x == saved.x && current.y == saved.y
            })
            .or_else(|| {
                monitors
                    .iter()
                    .find(|monitor| saved.name.is_some() && monitor.name() == saved.name.as_ref())
            })
    });
    let monitor = selected
        .cloned()
        .or(main.current_monitor()?)
        .or(main.primary_monitor()?)
        .or_else(|| monitors.first().cloned())
        .context("No display available for the overlay")?;
    let screen = display(&monitor);
    let width = (config::WIDTH * screen.scale).round().max(1.0) as u32;
    let height = (config::HEIGHT * screen.scale).round().max(1.0) as u32;
    let width = width.min(screen.width);
    let height = height.min(screen.height);
    let inset = f64::from(settings.inset.unwrap_or(config::DEFAULT_INSET)) * screen.scale;
    let (align_x, align_y) = settings
        .position
        .unwrap_or(config::DEFAULT_POSITION)
        .alignment();
    let offset = |space: u32, alignment: f64| {
        let space = f64::from(space);
        let margin = inset.min(space / 2.0);
        (margin + (space - 2.0 * margin) * alignment).round() as i32
    };
    Ok(Placement {
        x: screen
            .x
            .saturating_add(offset(screen.width - width, align_x)),
        y: screen
            .y
            .saturating_add(offset(screen.height - height, align_y)),
        width,
        height,
    })
}

pub fn place(window: &WebviewWindow, placement: &Placement) -> Result<()> {
    let position = PhysicalPosition::new(placement.x, placement.y);
    window.set_position(position)?;
    window.set_size(PhysicalSize::new(placement.width, placement.height))?;
    window.set_position(position)?;
    Ok(())
}

pub fn create(app: &AppHandle) -> Result<WebviewWindow> {
    let builder = WebviewWindowBuilder::new(app, "overlay", WebviewUrl::App("overlay.html".into()))
        .title("ClickCue activity")
        .inner_size(config::WIDTH, config::HEIGHT)
        .decorations(false)
        .transparent(true)
        .background_color(tauri::window::Color(0, 0, 0, 0))
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .resizable(false)
        .visible_on_all_workspaces(true)
        .visible(false)
        .disable_drag_drop_handler();
    #[cfg(not(windows))]
    let builder = builder.content_protected(true);
    let window = builder.build()?;
    let configured = (|| -> Result<()> {
        window.set_ignore_cursor_events(true)?;
        #[cfg(windows)]
        crate::overlay_windows::prepare(&window)?;
        Ok(())
    })();
    if let Err(error) = configured {
        let _ = window.destroy();
        return Err(error);
    }
    Ok(window)
}

pub fn show(window: &WebviewWindow) -> Result<()> {
    #[cfg(windows)]
    crate::overlay_windows::raise(window)?;
    window.show()?;
    #[cfg(windows)]
    crate::overlay_windows::raise(window)?;
    Ok(())
}
