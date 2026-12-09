use crate::{
    browser_launch::{Launch, launch},
    cdp::Cdp,
    jobs::Cancel,
    operations::Op,
    scope::Rect,
    settings::Browser,
    state::Shared,
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::time::Duration;

#[cfg(windows)]
#[path = "browser_foreground.rs"]
mod foreground;
#[path = "browser_pointer.rs"]
mod pointer;

pub struct Tab {
    page: Cdp,
    control: Cdp,
    id: String,
    #[cfg(windows)]
    window: Option<foreground::BrowserWindow>,
    _launch: Launch,
}

#[derive(PartialEq, Eq)]
pub struct View {
    pub url: String,
    pub(crate) rect: Rect,
}

impl Tab {
    pub fn open(state: &Shared, b: &Browser, token: &Cancel) -> Result<Self> {
        let launch = launch(state, b, token)?;
        let time = Duration::from_millis(b.action_timeout_ms);
        let http = reqwest::blocking::Client::builder()
            .no_proxy()
            .timeout(time)
            .build()?;
        let version: Value = http
            .get(format!("{}/json/version", launch.endpoint))
            .send()?
            .error_for_status()?
            .json()?;
        let mut control = Cdp::open(
            version["webSocketDebuggerUrl"]
                .as_str()
                .context("Missing CDP URL")?,
            time,
        )?;
        let marker = format!(
            "data:text/html,ClickCue%20task%20tab#{}",
            uuid::Uuid::new_v4().simple()
        );
        let res = control.call(
            "Target.createTarget",
            json!({"url":marker,"newWindow":!b.headless}),
        )?;
        let id = res["targetId"]
            .as_str()
            .context("Browser did not create a task tab")?
            .to_owned();
        let setup = (|| -> Result<Cdp> {
            let list: Vec<Value> = http
                .get(format!("{}/json/list", launch.endpoint))
                .send()?
                .json()?;
            let tab = list
                .iter()
                .find(|t| t["id"] == id)
                .context("Task tab disappeared")?;
            let mut page = Cdp::open(
                tab["webSocketDebuggerUrl"]
                    .as_str()
                    .context("Missing tab URL")?,
                time,
            )?;
            page.call("Page.enable", json!({}))?;
            page.call(
                "Emulation.setDeviceMetricsOverride",
                json!({"width":b.viewport.width,
                "height":b.viewport.height,"deviceScaleFactor":1,"mobile":false}),
            )?;
            Ok(page)
        })();
        let page = match setup {
            Ok(p) => p,
            Err(e) => {
                let _ = control.call("Target.closeTarget", json!({"targetId":id}));
                return Err(e);
            }
        };
        let tab = Self {
            page,
            control,
            id,
            #[cfg(windows)]
            window: None,
            _launch: launch,
        };
        #[cfg(windows)]
        let tab = tab.identify_window(b.headless, token)?;
        Ok(tab)
    }
    pub fn controls(&mut self) -> Result<Value> {
        self.page.eval(include_str!("observe.js"), None)
    }

    pub fn screenshot(&mut self, token: &Cancel) -> Result<String> {
        self.page
            .send("Page.bringToFront", json!({}), Some(token))?;
        #[cfg(windows)]
        if let Some(window) = &self.window {
            window.request(&mut self.control, &self.id, token)?;
        }
        let capture = |page: &mut Cdp, surface| {
            page.call(
                "Page.captureScreenshot",
                json!({"format":"jpeg","quality":72,
            "fromSurface":surface,"captureBeyondViewport":false,"optimizeForSpeed":true}),
            )
        };
        let img = capture(&mut self.page, true).or_else(|first| {
            capture(&mut self.page, false).with_context(|| format!("Browser frame: {first:#}"))
        })?;
        img["data"]
            .as_str()
            .filter(|data| !data.is_empty())
            .map(str::to_owned)
            .context("Missing browser screenshot")
    }

    pub fn view(&mut self, token: &Cancel) -> Result<View> {
        let value = self.page.eval(
            "({url:location.href,w:innerWidth,h:innerHeight})",
            Some(token),
        )?;
        Ok(View {
            url: value["url"].as_str().context("Missing page URL")?.into(),
            rect: Rect {
                x: 0,
                y: 0,
                width: value["w"].as_u64().context("Missing viewport width")? as u32,
                height: value["h"].as_u64().context("Missing viewport height")? as u32,
            },
        })
    }
    pub fn act(&mut self, op: &Op, observed: Option<&View>, token: &Cancel) -> Result<Value> {
        token.check()?;
        let view = self.view(token)?;
        ensure!(
            observed.is_none_or(|observed| *observed == view),
            "Browser page or viewport changed since observation"
        );
        let r = view.rect;
        match op {
            Op::Navigate { url } => {
                let url = url::Url::parse(url)?;
                ensure!(
                    matches!(url.scheme(), "http" | "https"),
                    "Use an HTTP(S) page URL"
                );
                let out =
                    self.page
                        .send("Page.navigate", json!({"url":url.as_str()}), Some(token))?;
                ensure!(
                    out["errorText"].is_null(),
                    "Navigation failed: {}",
                    out["errorText"]
                );
            }
            Op::Read => {
                return self
                    .page
                    .eval("document.body?.innerText.slice(0,16000) || ''", Some(token));
            }
            Op::Click { point } | Op::Hold { point, .. } | Op::Fill { point, .. } => {
                let p = r.point(*point)?;
                let (ms, text) = match op {
                    Op::Hold { ms, .. } => (*ms, None),
                    Op::Fill { text, .. } => (10, Some(text.as_str())),
                    _ => (10, None),
                };
                self.click(p, ms, text, token)?;
            }
            Op::ClickPixel { target, text } => {
                let p = r.pixel(target)?;
                self.mouse("mouseMoved", p, "none", 0, Some(token))?;
                if text.is_some() {
                    ensure!(
                        self.editable_at(p, token)?,
                        "The verified pixel no longer hits an editable field"
                    );
                }
                self.click(p, 0, text.as_deref(), token)?;
            }
            Op::Select { point, value } => {
                let p = r.point(*point)?;
                ensure!(value.len() <= 4096, "Option value is too long");
                let select = include_str!("select-option.js")
                    .trim()
                    .trim_end_matches(';');
                let args = json!([p.x, p.y, value]);
                let selected = self
                    .page
                    .eval(&format!("({select})(...{args})"), Some(token))?;
                ensure!(selected == true, "The selected option is unavailable");
            }
            Op::Scroll { point, dy } => {
                let p = r.point(*point)?;
                self.page.send(
                    "Input.dispatchMouseEvent",
                    json!({"type":"mouseWheel","x":p.x,"y":p.y,
                    "deltaX":0,"deltaY":dy.clamp(&-100,&100)*100}),
                    Some(token),
                )?;
            }
            Op::Move { point } => {
                self.mouse("mouseMoved", r.point(*point)?, "none", 0, Some(token))?
            }
            Op::Key { key, ms } => {
                ensure!(*ms <= 60000, "Hold exceeds 60 seconds");
                let (name, code) = match key.as_str() {
                    "Return" | "Enter" => ("Enter", 13),
                    "Tab" => ("Tab", 9),
                    "Escape" => ("Escape", 27),
                    "Space" => (" ", 32),
                    "Backspace" => ("Backspace", 8),
                    "DownArrow" => ("ArrowDown", 40),
                    "UpArrow" => ("ArrowUp", 38),
                    "LeftArrow" => ("ArrowLeft", 37),
                    "RightArrow" => ("ArrowRight", 39),
                    k if k.len() == 1 => (k, i32::from(k.as_bytes()[0].to_ascii_uppercase())),
                    _ => bail!("Unsupported browser key"),
                };
                let down = self.page.send(
                    "Input.dispatchKeyEvent",
                    json!({"type":"keyDown","key":name,
                    "windowsVirtualKeyCode":code}),
                    Some(token),
                );
                let wait = down.and_then(|_| token.wait(*ms));
                self.page.call(
                    "Input.dispatchKeyEvent",
                    json!({"type":"keyUp","key":name,
                    "windowsVirtualKeyCode":code}),
                )?;
                wait?;
            }
            Op::Drag { from, to, ms } => {
                ensure!(*ms <= 60000, "Drag exceeds 60 seconds");
                let from = r.point(*from)?;
                let to = r.point(*to)?;
                let down = self.mouse("mousePressed", from, "left", 1, Some(token));
                let result = down
                    .and_then(|_| token.wait(*ms))
                    .and_then(|_| self.mouse("mouseMoved", to, "left", 1, Some(token)));
                self.mouse("mouseReleased", to, "left", 0, None)?;
                result?;
            }
            Op::Relative { .. } => bail!("Relative motion requires a desktop target"),
        }
        Ok(Value::Null)
    }
}
impl Drop for Tab {
    fn drop(&mut self) {
        let _ = self
            .control
            .call("Target.closeTarget", json!({"targetId":self.id}));
    }
}
