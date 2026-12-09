use crate::input::Point;
use anyhow::{Context, Result, ensure};
use image::DynamicImage;
use serde::{Deserialize, Serialize};
use xcap::{Monitor, Window};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub fn contains(&self, p: Point) -> bool {
        let dx = i64::from(p.x) - i64::from(self.x);
        let dy = i64::from(p.y) - i64::from(self.y);
        dx >= 0 && dy >= 0 && dx < i64::from(self.width) && dy < i64::from(self.height)
    }
    pub fn point(&self, p: Point) -> Result<Point> {
        ensure!(
            self.width > 0
                && self.height > 0
                && (0..=1000).contains(&p.x)
                && (0..=1000).contains(&p.y),
            "Point lies outside the selected area"
        );
        let project = |a: i32, s: u32, v: i32| -> Result<i32> {
            Ok((i64::from(a) + i64::from(s - 1) * i64::from(v) / 1000).try_into()?)
        };
        Ok(Point {
            x: project(self.x, self.width, p.x)?,
            y: project(self.y, self.height, p.y)?,
        })
    }
    pub fn pixel(&self, target: &PixelTarget) -> Result<Point> {
        ensure!(
            self.width == target.width && self.height == target.height,
            "The screenshot and input area have different pixel dimensions"
        );
        let p = Point {
            x: self
                .x
                .checked_add(target.x)
                .context("Pixel X is out of range")?,
            y: self
                .y
                .checked_add(target.y)
                .context("Pixel Y is out of range")?,
        };
        ensure!(self.contains(p), "Pixel lies outside the selected area");
        Ok(p)
    }

    fn union(&self, b: Self) -> Result<Self> {
        let x = self.x.min(b.x);
        let y = self.y.min(b.y);
        let max = |a: i32, n: u32, b: i32, m: u32| {
            (i64::from(a) + i64::from(n)).max(i64::from(b) + i64::from(m))
        };
        Ok(Self {
            x,
            y,
            width: (max(self.x, self.width, b.x, b.width) - i64::from(x)).try_into()?,
            height: (max(self.y, self.height, b.y, b.height) - i64::from(y)).try_into()?,
        })
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct PixelTarget {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Scope {
    All,
    Monitor { id: u32 },
    Region { id: u32, rect: Rect },
    Window { id: u32, pid: u32 },
    Browser,
}

#[derive(Serialize)]
pub struct Target {
    pub name: String,
    pub scope: Scope,
    pub rect: Rect,
}

pub fn monitor_rect(m: &Monitor) -> Result<Rect> {
    Ok(Rect {
        x: m.x()?,
        y: m.y()?,
        width: m.width()?,
        height: m.height()?,
    })
}
pub fn window_rect(w: &Window) -> Result<Rect> {
    Ok(Rect {
        x: w.x()?,
        y: w.y()?,
        width: w.width()?,
        height: w.height()?,
    })
}
pub fn monitor(id: u32) -> Result<Monitor> {
    Monitor::all()?
        .into_iter()
        .find(|m| m.id().ok() == Some(id))
        .context("Display disconnected")
}
pub fn window(id: u32, pid: u32) -> Result<Window> {
    let window = owned_window(id, pid)?;
    ensure!(!window.is_minimized()?, "Selected window is minimized");
    Ok(window)
}

pub fn owned_window(id: u32, pid: u32) -> Result<Window> {
    Window::all()?
        .into_iter()
        .find(|w| w.id().ok() == Some(id) && w.pid().ok() == Some(pid))
        .context("Selected window closed")
}

pub fn targets() -> Result<Vec<Target>> {
    let mut list = vec![];
    for m in Monitor::all()? {
        list.push(Target {
            name: m.friendly_name()?,
            scope: Scope::Monitor { id: m.id()? },
            rect: monitor_rect(&m)?,
        });
    }
    for w in Window::all()? {
        let Ok(title) = w.title() else { continue };
        if title.is_empty() || w.is_minimized().unwrap_or(true) {
            continue;
        }
        if let (Ok(id), Ok(pid), Ok(rect)) = (w.id(), w.pid(), window_rect(&w))
            && pid != std::process::id()
        {
            list.push(Target {
                name: title,
                scope: Scope::Window { id, pid },
                rect,
            });
        }
    }
    Ok(list)
}

pub fn bounds(scope: &Scope) -> Result<Rect> {
    match *scope {
        Scope::Window { id, pid } => window_rect(&window(id, pid)?),
        Scope::Monitor { id } => monitor_rect(&monitor(id)?),
        Scope::Region { id, rect } => {
            let m = monitor_rect(&monitor(id)?)?;
            ensure!(
                m.contains(rect.point(Point { x: 0, y: 0 })?)
                    && m.contains(rect.point(Point { x: 1000, y: 1000 })?),
                "Region no longer fits its display"
            );
            Ok(rect)
        }
        Scope::All => {
            let ms = Monitor::all()?;
            let first = monitor_rect(ms.first().context("No connected displays")?)?;
            ms.iter()
                .skip(1)
                .try_fold(first, |r, m| r.union(monitor_rect(m)?))
        }
        Scope::Browser => anyhow::bail!("Browser geometry belongs to its tab"),
    }
}

pub fn capture(scope: &Scope) -> Result<(Rect, DynamicImage)> {
    crate::desktop_capture::DesktopCapture::default().frame(
        scope,
        false,
        &crate::jobs::Cancel::default(),
    )
}

pub fn jpeg(im: &DynamicImage) -> Result<String> {
    let thumb = im.thumbnail(1280, 900).to_rgb8();
    encode_jpeg(&thumb)
}

pub fn encode_jpeg(im: &image::RgbImage) -> Result<String> {
    use base64::Engine;
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 78).encode_image(im)?;
    Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
}
