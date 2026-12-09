use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Layout {
    pub sidebar_width: Option<u32>,
    pub window: Option<Placement>,
}

impl Layout {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.sidebar_width.is_none_or(|n| (160..=4096).contains(&n)),
            "Sidebar width must be between 160 and 4096 pixels"
        );
        if let Some(window) = &self.window {
            ensure!(
                window.width > 0
                    && window.height > 0
                    && window.scale.is_finite()
                    && window.scale > 0.0,
                "Invalid saved window dimensions"
            );
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Display {
    pub name: Option<String>,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Placement {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub maximized: bool,
    pub display: Display,
}

pub fn select_display(saved: Option<&Placement>, displays: &[Display]) -> Option<usize> {
    let saved = &saved?.display;
    displays
        .iter()
        .position(|d| d.name == saved.name && d.x == saved.x && d.y == saved.y)
        .or_else(|| {
            displays
                .iter()
                .position(|d| saved.name.is_some() && d.name == saved.name)
        })
        .or_else(|| {
            displays
                .iter()
                .position(|d| d.x == saved.x && d.y == saved.y)
        })
}

pub fn restore(saved: Option<&Placement>, display: Display, frame: (u32, u32)) -> Placement {
    let available = (
        display.width.saturating_sub(frame.0).max(1),
        display.height.saturating_sub(frame.1).max(1),
    );
    let (width, height) = if let Some(saved) = saved {
        let ratio = display.scale / saved.scale;
        (
            ((saved.width as f64 * ratio).round() as u32).clamp(1, available.0),
            ((saved.height as f64 * ratio).round() as u32).clamp(1, available.1),
        )
    } else {
        // Include native decorations in the first-launch 16:9 window dimensions.
        let unit = (80.0 * display.scale)
            .min(display.width as f64 * 0.9 / 16.0)
            .min(display.height as f64 * 0.9 / 9.0)
            .floor()
            .max(1.0) as u32;
        (
            (16 * unit).saturating_sub(frame.0).max(1),
            (9 * unit).saturating_sub(frame.1).max(1),
        )
    };
    let (offset_x, offset_y) = if let Some(saved) = saved {
        let ratio = display.scale / saved.scale;
        (
            ((i64::from(saved.x) - i64::from(saved.display.x)) as f64 * ratio).round(),
            ((i64::from(saved.y) - i64::from(saved.display.y)) as f64 * ratio).round(),
        )
    } else {
        (
            (available.0 - width) as f64 / 2.0,
            (available.1 - height) as f64 / 2.0,
        )
    };
    Placement {
        x: display
            .x
            .saturating_add(offset_x.clamp(0.0, (available.0 - width) as f64) as i32),
        y: display
            .y
            .saturating_add(offset_y.clamp(0.0, (available.1 - height) as f64) as i32),
        width,
        height,
        scale: display.scale,
        maximized: saved.is_some_and(|s| s.maximized),
        display,
    }
}
