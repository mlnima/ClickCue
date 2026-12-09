use crate::{
    browser::{Tab, View},
    choices::Grid,
    desktop_capture::DesktopCapture,
    input::Point,
    jobs::Cancel,
    operations::{self, Op},
    scope::{self, Rect, Scope},
    settings::Settings,
    state::Shared,
};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use image::{DynamicImage, Rgba};
use serde_json::{Value, json};

pub struct Observation {
    pub data: Value,
    pub image: String,
    rect: Option<Rect>,
    page: Option<View>,
}

impl Observation {
    pub fn url(&self) -> Option<&str> {
        self.page.as_ref().map(|view| view.url.as_str())
    }
}

pub struct PointerFrame {
    pub pixels: DynamicImage,
    pub observation: Observation,
}

impl PointerFrame {
    pub fn check_pixel_dimensions(&self) -> Result<()> {
        let bounds = self
            .observation
            .rect
            .or_else(|| self.observation.page.as_ref().map(|page| page.rect))
            .context("Missing target bounds")?;
        ensure!(
            (self.pixels.width(), self.pixels.height()) == (bounds.width, bounds.height),
            "The screenshot and input area have different pixel dimensions"
        );
        Ok(())
    }
}

pub struct Session {
    scope: Scope,
    tab: Option<Tab>,
    capture: DesktopCapture,
    #[cfg(windows)]
    last_click: Option<(Point, i64)>,
}

impl Session {
    pub fn open(state: &Shared, s: &Settings, token: &Cancel) -> Result<Self> {
        let scope = s.scope.clone().context("Select a task area first")?;
        let tab = if scope == Scope::Browser {
            Some(Tab::open(state, &s.browser, token)?)
        } else {
            None
        };
        Ok(Self {
            scope,
            tab,
            capture: DesktopCapture::default(),
            #[cfg(windows)]
            last_click: None,
        })
    }

    pub fn browser_controls(&mut self) -> Result<Option<Value>> {
        self.tab.as_mut().map(Tab::controls).transpose()
    }

    pub fn observe_manual(&mut self, token: &Cancel) -> Result<Observation> {
        let controls = self.browser_controls()?;
        let snapshot = self.observe(Grid::default(), false, token);
        self.capture = DesktopCapture::default();
        let mut obs = snapshot?;
        if let Some(controls) = controls {
            obs.data = controls;
        }
        Ok(obs)
    }

    pub fn observe(
        &mut self,
        grid: Grid,
        mark_positions: bool,
        token: &Cancel,
    ) -> Result<Observation> {
        if let Some(tab) = &mut self.tab {
            let page = tab.view(token)?;
            let mut image = tab.screenshot(token)?;
            if grid != Grid::default() || mark_positions {
                let frame = image::load_from_memory(&STANDARD.decode(image)?)?;
                image = prepare_image(frame, grid, mark_positions)?;
            }
            return Ok(Observation {
                data: Value::Null,
                image,
                rect: None,
                page: Some(page),
            });
        }
        let (rect, image) = self.capture.frame(&self.scope, false, token)?;
        Ok(Observation {
            data: json!({"target":self.scope,"bounds":rect,
                "view":{"x":grid.x,"y":grid.y,"size":grid.size}}),
            image: prepare_image(image, grid, mark_positions)?,
            rect: Some(rect),
            page: None,
        })
    }

    pub fn pointer_frame(&mut self, grid: Grid, token: &Cancel) -> Result<PointerFrame> {
        token.check()?;
        #[cfg(windows)]
        if let Some((point, rendered_after)) = self.last_click.take() {
            self.capture
                .require_next_frame(&self.scope, point, rendered_after)?;
        }
        let (pixels, bounds, page, screenshot) = if let Some(tab) = &mut self.tab {
            let page = tab.view(token)?;
            let screenshot = tab.screenshot(token)?;
            let pixels = image::load_from_memory(&STANDARD.decode(&screenshot)?)?;
            (pixels, page.rect, Some(page), Some(screenshot))
        } else {
            let (bounds, pixels) = self.capture.frame(&self.scope, true, token)?;
            (pixels, bounds, None, None)
        };
        let image = match (grid, screenshot) {
            (grid, Some(screenshot)) if grid == Grid::default() => screenshot,
            (grid, _) if grid == Grid::default() => scope::jpeg(&pixels)?,
            _ => scope::jpeg(&crop(pixels.clone(), grid))?,
        };
        Ok(PointerFrame {
            pixels,
            observation: Observation {
                data: Value::Null,
                image,
                rect: page.is_none().then_some(bounds),
                page,
            },
        })
    }

    pub fn editable_at(
        &mut self,
        observation: &Observation,
        point: Point,
        token: &Cancel,
    ) -> Result<Option<bool>> {
        let Some(tab) = &mut self.tab else {
            return Ok(None);
        };
        let current = tab.view(token)?;
        ensure!(
            observation.page.as_ref() == Some(&current),
            "The browser target changed"
        );
        tab.editable_at(point, token).map(Some)
    }

    pub fn act(&mut self, op: &Op, obs: &Observation, token: &Cancel) -> Result<Value> {
        if let Some(tab) = &mut self.tab {
            return tab.act(op, obs.page.as_ref(), token);
        }
        let rect = obs.rect.context("Missing target bounds")?;
        if let Op::Key { key, ms } = op {
            crate::scoped_keyboard::apply(&self.scope, rect, key, *ms, token)?;
        } else {
            let _rendered_after = operations::desktop(&self.scope, rect, op, token)?;
            #[cfg(windows)]
            if let (Some(rendered_after), Op::ClickPixel { target, .. }) = (_rendered_after, op) {
                self.last_click = Some((rect.pixel(target)?, rendered_after));
            }
        }
        Ok(Value::Null)
    }

    pub fn key_preview(&mut self, token: &Cancel) -> Result<Observation> {
        observe_key_cue(&mut self.capture, &self.scope, Grid::default(), token)
    }

    pub fn take_capture(&mut self) -> DesktopCapture {
        std::mem::take(&mut self.capture)
    }
}

pub fn observe_key_cue(
    capture: &mut DesktopCapture,
    scope: &Scope,
    grid: Grid,
    token: &Cancel,
) -> Result<Observation> {
    let (rect, image) = capture.frame(scope, false, token)?;
    Ok(Observation {
        data: Value::Null,
        image: key_cue_image(image, grid)?,
        rect: Some(rect),
        page: None,
    })
}

pub fn key_cue_image(image: DynamicImage, grid: Grid) -> Result<String> {
    let image = crop(image, grid).resize(768, 768, image::imageops::FilterType::CatmullRom);
    scope::encode_jpeg(&image.into_rgb8())
}

fn crop(image: DynamicImage, grid: Grid) -> DynamicImage {
    if grid == Grid::default() {
        return image;
    }
    let (w, h) = (image.width(), image.height());
    let scaled = |n: i32, s: u32| (i64::from(n) * i64::from(s) / 1000) as u32;
    image.crop_imm(
        scaled(grid.x, w),
        scaled(grid.y, h),
        scaled(grid.size, w).max(1),
        scaled(grid.size, h).max(1),
    )
}

fn prepare_image(image: DynamicImage, grid: Grid, mark_positions: bool) -> Result<String> {
    let image = crop(image, grid);
    if !mark_positions {
        return scope::jpeg(&image);
    }

    let mut image = image.into_rgba8();
    let (width, height) = image.dimensions();
    let mark = |n: u32| {
        let shade = if (n / 4).is_multiple_of(2) { 0 } else { 255 };
        Rgba([shade, shade, shade, 255])
    };
    for third in 1..=2 {
        for y in 0..height {
            image.put_pixel(width * third / 3, y, mark(y));
        }
        for x in 0..width {
            image.put_pixel(x, height * third / 3, mark(x));
        }
    }
    let radius = (width.min(height) / 55).clamp(1, 7);
    let marker = Rgba([255, 99, 0, 255]);
    for column in [1, 3, 5] {
        for row in [1, 3, 5] {
            let x = width * column / 6;
            let y = height * row / 6;
            for dx in x.saturating_sub(radius)..=(x + radius).min(width - 1) {
                image.put_pixel(dx, y, marker);
            }
            for dy in y.saturating_sub(radius)..=(y + radius).min(height - 1) {
                image.put_pixel(x, dy, marker);
            }
        }
    }
    scope::jpeg(&DynamicImage::ImageRgba8(image))
}
