use crate::{cdp::Cdp, fullscreen_win::Fullscreen, jobs::Cancel};
use anyhow::Result;
use serde_json::json;

impl super::Tab {
    pub(super) fn identify_window(mut self, headless: bool, token: &Cancel) -> Result<Self> {
        if !headless {
            // Some attached CDP endpoints expose a tab without a local desktop window.
            self.window =
                BrowserWindow::identify(&mut self.control, &mut self.page, &self.id, token)
                    .ok()
                    .flatten();
            token.check()?;
        }
        Ok(self)
    }
}

pub(super) struct BrowserWindow {
    native: Fullscreen,
    window_id: i64,
}

impl BrowserWindow {
    pub(super) fn identify(
        control: &mut Cdp,
        page: &mut Cdp,
        target: &str,
        token: &Cancel,
    ) -> Result<Option<Self>> {
        let info = control.call("SystemInfo.getProcessInfo", json!({}))?;
        let pid = info["processInfo"].as_array().and_then(|processes| {
            let browser = processes.iter().find(|p| p["type"] == "browser")?;
            u32::try_from(browser["id"].as_u64()?).ok()
        });
        let Some(pid) = pid else { return Ok(None) };
        let bounds = control.call("Browser.getWindowForTarget", json!({"targetId":target}))?;
        let Some(window_id) = bounds["windowId"].as_i64() else {
            return Ok(None);
        };
        let marker = format!("ClickCue task {target}");
        let tag = format!(
            "location.protocol === 'data:' && (document.title = {})",
            json!(marker)
        );
        if page.eval(&tag, Some(token))? != marker {
            return Ok(None);
        }
        let mut native = None;
        for _ in 0..15 {
            if let Some(id) = xcap::Window::all()?.into_iter().find_map(|w| {
                (w.pid().ok() == Some(pid) && w.title().ok()?.contains(&marker))
                    .then(|| w.id().ok())
                    .flatten()
            }) {
                native = Some(Self {
                    native: Fullscreen::window(id, pid),
                    window_id,
                });
                break;
            }
            token.wait(25)?;
        }
        let clear = format!(
            "if (document.title === {}) document.title = 'ClickCue task tab'",
            json!(marker)
        );
        page.eval(&clear, Some(token))?;
        Ok(native)
    }

    pub(super) fn request(&self, control: &mut Cdp, target: &str, token: &Cancel) -> Result<()> {
        let window = control.call("Browser.getWindowForTarget", json!({"targetId":target}))?;
        if window["windowId"].as_i64() == Some(self.window_id) {
            // CDP input stays on this tab even when Windows denies desktop activation.
            self.native.request_foreground(token)?;
        }
        Ok(())
    }
}
