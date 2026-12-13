use crate::{
    input::Point,
    scope::{self, Rect, Scope},
    state::Shared,
};
use anyhow::{Context, Result, ensure};
use parking_lot::Mutex;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

struct Picker {
    mode: String,
    id: u32,
    rect: Rect,
    image: String,
}
#[derive(Default)]
pub struct Selection(Mutex<Option<Picker>>);
pub fn close(app: &AppHandle) {
    crate::overlay::suspend(app, false);
    app.state::<Selection>().0.lock().take();
    if let Some(w) = app.get_webview_window("picker") {
        let _ = w.close();
    }
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
    }
}
pub fn open(app: &AppHandle, state: &Shared, id: u32, mode: &str) -> Result<()> {
    ensure!(
        !state.jobs.busy(),
        "Stop the active operation before picking"
    );
    ensure!(mode == "point" || mode == "region", "Unknown picker mode");
    ensure!(
        app.get_webview_window("picker").is_none(),
        "Picker already open"
    );
    let main = app
        .get_webview_window("main")
        .context("Main window unavailable")?;
    main.hide()?;
    crate::overlay::suspend(app, true);
    let result = (|| -> Result<()> {
        std::thread::sleep(std::time::Duration::from_millis(160));
        let (rect, im) = scope::capture(&Scope::Monitor { id })?;
        let data = Picker {
            mode: mode.into(),
            id,
            rect,
            image: scope::jpeg(&im)?,
        };
        *app.state::<Selection>().0.lock() = Some(data);
        let win = WebviewWindowBuilder::new(app, "picker", WebviewUrl::App("picker.html".into()))
            .title("Select a ClickCue target")
            .decorations(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .visible(false)
            .build()?;
        #[cfg(target_os = "macos")]
        {
            win.set_position(tauri::LogicalPosition::new(rect.x, rect.y))?;
            win.set_size(tauri::LogicalSize::new(rect.width, rect.height))?;
        }
        #[cfg(not(target_os = "macos"))]
        {
            win.set_position(tauri::PhysicalPosition::new(rect.x, rect.y))?;
            win.set_size(tauri::PhysicalSize::new(rect.width, rect.height))?;
        }
        win.show()?;
        win.set_focus()?;
        Ok(())
    })();
    if result.is_err() {
        close(app);
    }
    result
}
pub fn info(app: &AppHandle) -> Result<Value> {
    let s = app.state::<Selection>();
    let lock = s.0.lock();
    let p = lock.as_ref().context("Picker closed")?;
    Ok(json!({"mode":p.mode,"image":p.image}))
}
pub fn select(app: &AppHandle, state: &Shared, a: &Value) -> Result<()> {
    let selection = app.state::<Selection>();
    let lock = selection.0.lock();
    let p = lock.as_ref().context("Picker closed")?;
    let pos = |n: &str, start: i32, size: u32| -> Result<i32> {
        let f = a[n].as_f64().context("Missing picker coordinate")?;
        ensure!((0.0..=1.0).contains(&f), "Selection outside monitor");
        Ok(start + (f * f64::from(size)).floor().min(f64::from(size - 1)) as i32)
    };
    let x = pos("x", p.rect.x, p.rect.width)?;
    let y = pos("y", p.rect.y, p.rect.height)?;
    let region = if p.mode == "region" {
        let x2 = pos("x2", p.rect.x, p.rect.width)?;
        let y2 = pos("y2", p.rect.y, p.rect.height)?;
        let rect = Rect {
            x: x.min(x2),
            y: y.min(y2),
            width: x.abs_diff(x2) + 1,
            height: y.abs_diff(y2) + 1,
        };
        ensure!(
            rect.width >= 2 && rect.height >= 2,
            "Drag to select a rectangular area"
        );
        Some(Scope::Region { id: p.id, rect })
    } else {
        None
    };
    drop(lock);
    crate::rpc::save(app, state, |next| {
        if let Some(region) = region {
            next.scope = Some(region);
        } else {
            next.click.point = Some(Point { x, y });
        }
        Ok(())
    })?;
    close(app);
    Ok(())
}
