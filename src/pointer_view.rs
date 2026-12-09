use crate::{input::Point, scope};
use anyhow::Result;
use image::{DynamicImage, Rgb, RgbImage, imageops};

pub const COLUMNS: u32 = 8;
pub const ROWS: u32 = 12;

const GOLD: Rgb<u8> = Rgb([255, 215, 0]);
const CYAN: Rgb<u8> = Rgb([33, 240, 255]);
const DIGITS: [[u8; 5]; 10] = [
    [7, 5, 5, 5, 7],
    [2, 6, 2, 2, 7],
    [7, 1, 7, 4, 7],
    [7, 1, 7, 1, 7],
    [5, 5, 7, 1, 1],
    [7, 4, 7, 1, 7],
    [7, 4, 7, 5, 7],
    [7, 1, 2, 2, 2],
    [7, 5, 7, 5, 7],
    [7, 5, 7, 1, 7],
];
const LETTERS: [[u8; 5]; COLUMNS as usize] = [
    [2, 5, 7, 5, 5],
    [6, 5, 6, 5, 6],
    [7, 4, 4, 4, 7],
    [6, 5, 5, 5, 6],
    [7, 4, 6, 4, 7],
    [7, 4, 6, 4, 4],
    [7, 4, 5, 5, 7],
    [5, 5, 7, 5, 5],
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Area {
    x: u32,
    y: u32,
    pub width: u32,
    pub height: u32,
}

impl Area {
    pub fn full(image: &DynamicImage) -> Self {
        Self {
            x: 0,
            y: 0,
            width: image.width(),
            height: image.height(),
        }
    }

    pub fn section(self, i: u32) -> Self {
        let x = i % 3;
        let y = i / 3;
        Self {
            x: self.x + self.width * x / 3,
            y: self.y + self.height * y / 3,
            width: self.width * (x + 1) / 3 - self.width * x / 3,
            height: self.height * (y + 1) / 3 - self.height * y / 3,
        }
    }

    pub fn around(self, point: Point, width: u32, height: u32) -> Self {
        let width = width.min(self.width);
        let height = height.min(self.height);
        Self {
            x: (point.x as u32)
                .saturating_sub(width / 2)
                .clamp(self.x, self.x + self.width - width),
            y: (point.y as u32)
                .saturating_sub(height / 2)
                .clamp(self.y, self.y + self.height - height),
            width,
            height,
        }
    }

    pub fn center(self) -> Point {
        Point {
            x: (self.x + self.width / 2) as i32,
            y: (self.y + self.height / 2) as i32,
        }
    }

    pub fn include(self, point: Point, full: Self) -> Self {
        let margin = (self.height / 8).max(1);
        let x = self.x.min((point.x as u32).saturating_sub(margin));
        let y = self.y.min((point.y as u32).saturating_sub(margin));
        let right = (self.x + self.width).max((point.x as u32 + margin + 1).min(full.width));
        let bottom = (self.y + self.height).max((point.y as u32 + margin + 1).min(full.height));
        Self {
            x,
            y,
            width: right - x,
            height: bottom - y,
        }
    }

    pub fn on_side_of(self, point: Point, side: &str) -> Self {
        let x = point.x as u32;
        let y = point.y as u32;
        let margin = self.height / 40;
        match side {
            "above" if y > self.y + margin => Self {
                height: y - self.y - margin,
                ..self
            },
            "below" if y + margin < self.y + self.height => Self {
                y: y + margin,
                height: self.y + self.height - y - margin,
                ..self
            },
            "left" if x > self.x + margin => Self {
                width: x - self.x - margin,
                ..self
            },
            "right" if x + margin < self.x + self.width => Self {
                x: x + margin,
                width: self.x + self.width - x - margin,
                ..self
            },
            _ => self,
        }
    }

    pub fn ruler_point(self, column: f64, row: f64) -> Point {
        let project = |offset, size, index: f64, divisions| {
            let pixel = ((index + 0.5) * f64::from(size) / f64::from(divisions)) as u32;
            (offset + pixel.min(size - 1)) as i32
        };
        Point {
            x: project(self.x, self.width, column, COLUMNS),
            y: project(self.y, self.height, row, ROWS),
        }
    }

    pub fn image(self, frame: &DynamicImage) -> RgbImage {
        frame
            .crop_imm(self.x, self.y, self.width, self.height)
            .to_rgb8()
    }
}

pub fn grid_view(image: &DynamicImage, area: Area) -> Result<String> {
    let mut image = DynamicImage::ImageRgb8(area.image(image))
        .thumbnail(1280, 900)
        .to_rgb8();
    let (w, h) = image.dimensions();
    let line = |n: u32| {
        if (n / 5).is_multiple_of(2) {
            Rgb([247; 3])
        } else {
            Rgb([20; 3])
        }
    };
    for i in [1, 2] {
        for x in 0..w {
            image.put_pixel(x, h * i / 3, line(x));
        }
        for y in 0..h {
            image.put_pixel(w * i / 3, y, line(y));
        }
    }
    scope::encode_jpeg(&image)
}

pub fn ruler_view(image: &DynamicImage, area: Area) -> Result<String> {
    let crop = DynamicImage::ImageRgb8(area.image(image))
        .thumbnail(1230, 850)
        .into_rgb8();
    let (width, height) = crop.dimensions();
    let pad = 24;
    let mut view = RgbImage::from_pixel(width + pad * 2, height + pad * 2, Rgb([22; 3]));
    imageops::replace(&mut view, &crop, pad as i64, pad as i64);
    for column in 0..COLUMNS {
        if column > 0 {
            let x = pad + width * column / COLUMNS;
            for y in (pad..pad + height).step_by(4) {
                view.put_pixel(x, y, Rgb([215; 3]));
            }
        }
        let x = pad + width * (2 * column + 1) / (2 * COLUMNS) - 3;
        glyph(&mut view, x, 7, LETTERS[column as usize]);
        glyph(&mut view, x, pad + height + 7, LETTERS[column as usize]);
    }
    for row in 0..ROWS {
        if row > 0 {
            let y = pad + height * row / ROWS;
            for x in (pad..pad + width).step_by(4) {
                view.put_pixel(x, y, Rgb([215; 3]));
            }
        }
        let y = pad + height * (2 * row + 1) / (2 * ROWS) - 5;
        for side in [0, pad + width] {
            let number = (row + 1) as usize;
            if number >= 10 {
                glyph(&mut view, side + 5, y, DIGITS[number / 10]);
            }
            glyph(&mut view, side + 13, y, DIGITS[number % 10]);
        }
    }
    scope::encode_jpeg(&view)
}

fn glyph(image: &mut RgbImage, x: u32, y: u32, rows: [u8; 5]) {
    for (row, bits) in rows.into_iter().enumerate() {
        for col in 0..3 {
            if bits & (4 >> col) != 0 {
                for dy in 0..2 {
                    for dx in 0..2 {
                        image.put_pixel(x + col * 2 + dx, y + row as u32 * 2 + dy, GOLD);
                    }
                }
            }
        }
    }
}

pub fn marker_view(
    image: &DynamicImage,
    area: Area,
    point: Point,
    radius: u32,
    magnification: u32,
) -> Result<String> {
    let mut crop = DynamicImage::ImageRgb8(area.image(image))
        .resize(
            (area.width * magnification).min(780),
            (area.height * magnification).min(480),
            imageops::FilterType::Nearest,
        )
        .into_rgb8();
    let project = |offset: u32, length: u32, preview: u32| {
        (u64::from(offset) * u64::from(preview) / u64::from(length)) as u32
    };
    let x = project(point.x as u32 - area.x, area.width, crop.width());
    let y = project(point.y as u32 - area.y, area.height, crop.height());
    square(&mut crop, x, y, radius, GOLD);
    scope::encode_jpeg(&crop)
}

pub fn mark_field(frame: &DynamicImage, point: Point) -> DynamicImage {
    let mut pixels = frame.to_rgb8();
    let radius = (pixels.height() / 62).max(6);
    square(&mut pixels, point.x as u32, point.y as u32, radius, CYAN);
    DynamicImage::ImageRgb8(pixels)
}

pub fn field_axes(frame: &DynamicImage, point: Point) -> Result<String> {
    let mut image = frame.thumbnail(1280, 900).into_rgb8();
    let x = (point.x as u64 * u64::from(image.width()) / u64::from(frame.width())) as u32;
    let y = (point.y as u64 * u64::from(image.height()) / u64::from(frame.height())) as u32;
    for column in (0..image.width()).filter(|n| n % 8 < 4) {
        image.put_pixel(column, y, CYAN);
    }
    for row in (0..image.height()).filter(|n| n % 8 < 4) {
        image.put_pixel(x, row, CYAN);
    }
    scope::encode_jpeg(&image)
}

fn square(crop: &mut RgbImage, x: u32, y: u32, radius: u32, color: Rgb<u8>) {
    for dx in x.saturating_sub(radius + 1)..=(x + radius + 1).min(crop.width() - 1) {
        for dy in y.saturating_sub(radius + 1)..=(y + radius + 1).min(crop.height() - 1) {
            let distance = dx.abs_diff(x).max(dy.abs_diff(y));
            if distance == radius {
                crop.put_pixel(dx, dy, color);
            } else if distance == radius + 1 {
                crop.put_pixel(dx, dy, Rgb([7, 7, 7]));
            }
        }
    }
}
