use crate::{jobs::Cancel, scope::Rect, state::Shared, workflow_ocr::Text};
use anyhow::{Context, Result};
use image::{RgbImage, imageops};
use std::path::Path;
use windows::{
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Security::Cryptography::CryptographicBuffer,
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
};

struct Apartment;

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}

pub struct Engine {
    inner: OcrEngine,
    _apartment: Apartment,
}

pub fn install(_state: &Shared, token: &Cancel) -> Result<()> {
    token.check()
}

pub fn engine(_root: &Path) -> Result<Engine> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let apartment = Apartment;
    let inner = OcrEngine::TryCreateFromUserProfileLanguages().context(
        "Windows OCR is unavailable; install an OCR language in Windows Language settings",
    )?;
    Ok(Engine {
        inner,
        _apartment: apartment,
    })
}

pub fn recognize(engine: &Engine, image: &RgbImage) -> Result<Vec<Text>> {
    let maximum = OcrEngine::MaxImageDimension()?;
    // Narrow search strips can contain glyphs too small for the native recognizer.
    let scale = (80.0 / f64::from(image.height())).clamp(1.0, 3.0);
    let factor = (f64::from(maximum) / f64::from(image.width().max(image.height()))).min(scale);
    let resized;
    let pixels = if factor != 1.0 {
        resized = imageops::resize(
            image,
            (f64::from(image.width()) * factor).floor().max(1.0) as u32,
            (f64::from(image.height()) * factor).floor().max(1.0) as u32,
            imageops::FilterType::Triangle,
        );
        &resized
    } else {
        image
    };
    let mut bgra = Vec::with_capacity(pixels.len() / 3 * 4);
    for pixel in pixels.pixels() {
        bgra.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
    }
    let buffer = CryptographicBuffer::CreateFromByteArray(&bgra)?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        pixels.width() as i32,
        pixels.height() as i32,
    )?;
    let recognized = engine.inner.RecognizeAsync(&bitmap)?.join()?;
    let mut result = vec![];
    let scale_x = f64::from(image.width()) / f64::from(pixels.width());
    let scale_y = f64::from(image.height()) / f64::from(pixels.height());
    for line in recognized.Lines()? {
        let mut line_rect: Option<Rect> = None;
        for word in line.Words()? {
            let bounds = word.BoundingRect()?;
            let x = (f64::from(bounds.X) * scale_x).floor().max(0.0) as i32;
            let y = (f64::from(bounds.Y) * scale_y).floor().max(0.0) as i32;
            let right = (f64::from(bounds.X + bounds.Width) * scale_x).ceil() as i32;
            let bottom = (f64::from(bounds.Y + bounds.Height) * scale_y).ceil() as i32;
            let rect = Rect {
                x,
                y,
                width: (right.min(image.width() as i32) - x).max(0) as u32,
                height: (bottom.min(image.height() as i32) - y).max(0) as u32,
            };
            line_rect = Some(line_rect.map_or(rect, |previous| union(previous, rect)));
            result.push(Text {
                value: word.Text()?.to_string(),
                rect,
            });
        }
        if let Some(rect) = line_rect {
            result.push(Text {
                value: line.Text()?.to_string(),
                rect,
            });
        }
    }
    Ok(result)
}

fn union(a: Rect, b: Rect) -> Rect {
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    Rect {
        x,
        y,
        width: (a.x + a.width as i32).max(b.x + b.width as i32) as u32 - x as u32,
        height: (a.y + a.height as i32).max(b.y + b.height as i32) as u32 - y as u32,
    }
}
