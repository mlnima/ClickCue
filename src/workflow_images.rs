use crate::{
    scope::Rect,
    workflow_types::{Condition, Detection},
};
use anyhow::{Result, ensure};
use image::RgbImage;
use opencv::{
    core::{self, Mat, MatTraitConst, MatTraitConstManual, Point, Size},
    imgproc,
};

pub struct Template {
    variants: Vec<Variant>,
    result: Mat,
}

struct Variant {
    pixels: Mat,
    gray: Mat,
    textured: bool,
}

fn grayscale(pixels: &Mat) -> Result<Mat> {
    let mut gray = Mat::default();
    imgproc::cvt_color_def(pixels, &mut gray, imgproc::COLOR_RGB2GRAY)?;
    Ok(gray)
}

pub fn mat(image: &RgbImage) -> Result<Mat> {
    Ok(Mat::from_slice(image.as_raw())?
        .reshape(3, image.height() as i32)?
        .try_clone()?)
}

impl Template {
    pub fn new(image: &RgbImage, scales: &[f64]) -> Result<Self> {
        ensure!(
            image.width() >= 2 && image.height() >= 2,
            "Template is too small"
        );
        let source = mat(image)?;
        let mut total = 0i64;
        let variants = scales
            .iter()
            .map(|scale| -> Result<Variant> {
                let width = (f64::from(image.width()) * scale).round() as i32;
                let height = (f64::from(image.height()) * scale).round() as i32;
                ensure!(width >= 2 && height >= 2, "Scaled template is too small");
                ensure!(
                    i64::from(width) * i64::from(height) <= 32_000_000 - total,
                    "Reduce the template resolution or number of scales"
                );
                total += i64::from(width) * i64::from(height);
                let mut resized = Mat::default();
                imgproc::resize(
                    &source,
                    &mut resized,
                    Size::new(width, height),
                    0.0,
                    0.0,
                    imgproc::INTER_LINEAR,
                )?;
                let gray = grayscale(&resized)?;
                let mut mean = Mat::default();
                let mut deviation = Mat::default();
                core::mean_std_dev_def(&gray, &mut mean, &mut deviation)?;
                let textured = deviation.data_typed::<f64>()?[0] > 0.001;
                Ok(Variant {
                    pixels: resized,
                    gray,
                    textured,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Self {
            variants,
            result: Mat::default(),
        })
    }

    pub fn locate(&mut self, frame: &Mat, threshold: f64) -> Result<Detection> {
        let gray = grayscale(frame)?;
        let mut best = Detection {
            matched: Some(false),
            score: Some(0.0),
            ..Default::default()
        };
        for variant in &self.variants {
            let template = &variant.pixels;
            if template.cols() > frame.cols() || template.rows() > frame.rows() {
                continue;
            }
            // Correlation distinguishes text and edges from a shared flat background. Validate
            // the candidate in RGB as well so a differently colored control is not accepted.
            if variant.textured {
                imgproc::match_template(
                    &gray,
                    &variant.gray,
                    &mut self.result,
                    imgproc::TM_CCOEFF_NORMED,
                    &core::no_array(),
                )?;
            } else {
                imgproc::match_template(
                    frame,
                    template,
                    &mut self.result,
                    imgproc::TM_SQDIFF,
                    &core::no_array(),
                )?;
            }
            let mut minimum = 0.0;
            let mut maximum = 0.0;
            let mut low = Point::default();
            let mut location = Point::default();
            core::min_max_loc(
                &self.result,
                Some(&mut minimum),
                Some(&mut maximum),
                Some(&mut low),
                Some(&mut location),
                &core::no_array(),
            )?;
            if !variant.textured {
                location = low;
            }
            let region = Mat::roi(
                frame,
                core::Rect::new(location.x, location.y, template.cols(), template.rows()),
            )?;
            let difference = core::norm2(&region, template, core::NORM_L2SQR, &core::no_array())?;
            let samples = f64::from(template.rows()) * f64::from(template.cols()) * 3.0;
            let color = 1.0 - (difference / samples).sqrt() / 255.0;
            let score = if variant.textured {
                maximum.min(color)
            } else {
                color
            };
            let score = score.clamp(0.0, 1.0);
            if score >= best.score.unwrap_or(0.0) {
                best.score = Some(score);
                best.matched = Some(score >= threshold);
                best.rect = (score >= threshold).then_some(Rect {
                    x: location.x,
                    y: location.y,
                    width: template.cols() as u32,
                    height: template.rows() as u32,
                });
            }
        }
        Ok(best)
    }
}

pub fn scales(condition: &Condition, width: u32, height: u32, values: &[f64]) -> Vec<f64> {
    let Some([w, h]) = condition.reference_size else {
        return values.to_vec();
    };
    let x = f64::from(width) / f64::from(w);
    let y = f64::from(height) / f64::from(h);
    let mut scales = Vec::new();
    for factor in [x.min(y), x.max(y)] {
        for &value in values {
            let scale = value * factor;
            if !scales.iter().any(|v: &f64| (v / scale - 1.0).abs() < 0.01) {
                scales.push(scale);
            }
        }
    }
    scales
}

pub fn region(condition: &Condition, width: u32, height: u32) -> Rect {
    let relative = crop(condition.region, width, height);
    let Some([w, h]) = condition.reference_size else {
        return relative;
    };
    // Include both proportional placement and a centered, aspect-preserving canvas.
    let scale = (f64::from(width) / f64::from(w)).min(f64::from(height) / f64::from(h));
    let fit_w = (f64::from(w) * scale).round().clamp(1.0, f64::from(width)) as u32;
    let fit_h = (f64::from(h) * scale).round().clamp(1.0, f64::from(height)) as u32;
    let mut fit = crop(condition.region, fit_w, fit_h);
    fit.x += ((width - fit_w) / 2) as i32;
    fit.y += ((height - fit_h) / 2) as i32;
    union(relative, fit)
}

pub fn union(a: Rect, b: Rect) -> Rect {
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    Rect {
        x,
        y,
        width: ((a.x - x) as u32 + a.width).max((b.x - x) as u32 + b.width),
        height: ((a.y - y) as u32 + a.height).max((b.y - y) as u32 + b.height),
    }
}

pub fn crop(region: Option<Rect>, width: u32, height: u32) -> Rect {
    let r = region.unwrap_or(Rect {
        x: 0,
        y: 0,
        width: 1000,
        height: 1000,
    });
    let x = u64::from(width) * r.x as u64 / 1000;
    let y = u64::from(height) * r.y as u64 / 1000;
    let right = (u64::from(width) * (r.x as u64 + u64::from(r.width)) / 1000).max(x + 1);
    let bottom = (u64::from(height) * (r.y as u64 + u64::from(r.height)) / 1000).max(y + 1);
    Rect {
        x: x as i32,
        y: y as i32,
        width: (right - x) as u32,
        height: (bottom - y) as u32,
    }
}
