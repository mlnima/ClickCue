use crate::window_layout::Display;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

pub const DEFAULT_TRANSPARENCY: u8 = 12;
pub const DEFAULT_INSET: u32 = 20;
pub const DEFAULT_POSITION: Position = Position::TopRight;
pub const WIDTH: f64 = 360.0;
pub const HEIGHT: f64 = 384.0;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Position {
    TopLeft,
    TopCenter,
    TopRight,
    CenterLeft,
    Center,
    CenterRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl Position {
    pub fn alignment(self) -> (f64, f64) {
        match self {
            Self::TopLeft => (0.0, 0.0),
            Self::TopCenter => (0.5, 0.0),
            Self::TopRight => (1.0, 0.0),
            Self::CenterLeft => (0.0, 0.5),
            Self::Center => (0.5, 0.5),
            Self::CenterRight => (1.0, 0.5),
            Self::BottomLeft => (0.0, 1.0),
            Self::BottomCenter => (0.5, 1.0),
            Self::BottomRight => (1.0, 1.0),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Overlay {
    pub enabled: Option<bool>,
    pub position: Option<Position>,
    pub display: Option<Display>,
    pub transparency: Option<u8>,
    pub inset: Option<u32>,
}

impl Overlay {
    pub fn first_run() -> Self {
        let mut settings = Self::default();
        settings.initialize();
        settings
    }

    pub fn initialize(&mut self) -> bool {
        let previous = self.clone();
        self.enabled.get_or_insert(false);
        self.position.get_or_insert(DEFAULT_POSITION);
        self.transparency.get_or_insert(DEFAULT_TRANSPARENCY);
        self.inset.get_or_insert(DEFAULT_INSET);
        *self != previous
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.transparency.is_none_or(|value| value <= 100),
            "Overlay transparency must be between 0 and 100 percent"
        );
        ensure!(
            self.inset.is_none_or(|value| value <= 1000),
            "Overlay edge spacing must be between 0 and 1000 pixels"
        );
        if let Some(display) = &self.display {
            ensure!(
                display.width > 0
                    && display.height > 0
                    && display.scale.is_finite()
                    && display.scale > 0.0,
                "Invalid overlay display"
            );
        }
        Ok(())
    }

    pub fn opacity(&self) -> f64 {
        1.0 - f64::from(self.transparency.unwrap_or(DEFAULT_TRANSPARENCY)) / 100.0
    }
}
