use crate::{
    jobs::Cancel,
    scope::{self, Rect, Scope},
};
use anyhow::{Result, bail, ensure};
use image::{
    DynamicImage, RgbaImage,
    imageops::{self, FilterType},
};
use xcap::Monitor;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    Window { id: u32, pid: u32 },
    Display { id: u32 },
}

#[derive(Default)]
pub struct DesktopCapture {
    #[cfg(windows)]
    windows: crate::windows_capture::WindowsCapture,
}

impl DesktopCapture {
    #[cfg(windows)]
    pub fn require_next_frame(
        &mut self,
        scope: &Scope,
        point: crate::input::Point,
        rendered_after: i64,
    ) -> Result<()> {
        let source = match *scope {
            Scope::Window { id, pid } => Source::Window { id, pid },
            Scope::Monitor { id } | Scope::Region { id, .. } => Source::Display { id },
            Scope::All => Source::Display {
                id: Monitor::from_point(point.x, point.y)?.id()?,
            },
            Scope::Browser => return Ok(()),
        };
        self.windows.require_next_frame(source, rendered_after);
        Ok(())
    }

    pub fn frame(
        &mut self,
        scope: &Scope,
        native: bool,
        token: &Cancel,
    ) -> Result<(Rect, DynamicImage)> {
        token.check()?;
        let area = scope::bounds(scope)?;
        let pixels = match *scope {
            Scope::Window { id, pid } => {
                let source = Source::Window { id, pid };
                self.keep(&[source]);
                self.read(source, area, relative(area, area), token)?
            }
            Scope::Monitor { id } => {
                let source = Source::Display { id };
                self.keep(&[source]);
                self.read(source, area, relative(area, area), token)?
            }
            Scope::Region { id, rect } => {
                let display = scope::monitor_rect(&scope::monitor(id)?)?;
                let source = Source::Display { id };
                self.keep(&[source]);
                self.read(source, display, relative(rect, display), token)?
            }
            Scope::All => self.all(area, native, token)?,
            Scope::Browser => bail!("Browser frames belong to its tab"),
        };
        ensure!(
            scope::bounds(scope)? == area,
            "Target geometry changed during capture"
        );
        Ok((area, DynamicImage::ImageRgba8(pixels)))
    }

    fn keep(&mut self, _sources: &[Source]) {
        #[cfg(windows)]
        self.windows.retain(_sources);
    }

    fn all(&mut self, area: Rect, native: bool, token: &Cancel) -> Result<RgbaImage> {
        let ratio = if native {
            1.0
        } else {
            (1600.0 / f64::from(area.width))
                .min(1000.0 / f64::from(area.height))
                .min(1.0)
        };
        let scaled = |n: u32| ((f64::from(n) * ratio).round() as u32).max(1);
        let monitors = Monitor::all()?
            .into_iter()
            .map(|m| Ok((Source::Display { id: m.id()? }, scope::monitor_rect(&m)?)))
            .collect::<Result<Vec<_>>>()?;
        let sources = monitors.iter().map(|(src, _)| *src).collect::<Vec<_>>();
        self.keep(&sources);
        let mut canvas = RgbaImage::new(scaled(area.width), scaled(area.height));
        for (source, display) in monitors {
            let image = self.read(source, display, relative(display, display), token)?;
            let image = if native {
                ensure!(
                    image.dimensions() == (display.width, display.height),
                    "Display geometry does not match the capture"
                );
                image
            } else {
                imageops::resize(
                    &image,
                    scaled(display.width),
                    scaled(display.height),
                    FilterType::Triangle,
                )
            };
            let x = (f64::from(display.x - area.x) * ratio).round() as i64;
            let y = (f64::from(display.y - area.y) * ratio).round() as i64;
            imageops::replace(&mut canvas, &image, x, y);
        }
        Ok(canvas)
    }

    #[cfg(windows)]
    fn read(
        &mut self,
        source: Source,
        area: Rect,
        crop: Rect,
        token: &Cancel,
    ) -> Result<RgbaImage> {
        self.windows.read(source, area, crop, token)
    }

    #[cfg(not(windows))]
    fn read(
        &mut self,
        source: Source,
        area: Rect,
        crop: Rect,
        token: &Cancel,
    ) -> Result<RgbaImage> {
        token.check()?;
        match source {
            Source::Window { id, pid } => Ok(scope::window(id, pid)?.capture_image()?),
            Source::Display { id } if crop == relative(area, area) => {
                Ok(scope::monitor(id)?.capture_image()?)
            }
            Source::Display { id } => Ok(scope::monitor(id)?.capture_region(
                u32::try_from(crop.x)?,
                u32::try_from(crop.y)?,
                crop.width,
                crop.height,
            )?),
        }
    }
}

fn relative(area: Rect, origin: Rect) -> Rect {
    Rect {
        x: area.x - origin.x,
        y: area.y - origin.y,
        ..area
    }
}
