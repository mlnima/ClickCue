use anyhow::{Result, ensure};
use enigo::Button;
use serde::{Deserialize, Serialize};

pub const MAX_HOLD: u64 = 60_000;
pub const MAX_DELAY: u64 = 604_800_000;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClickPlan {
    pub button: Button,
    pub clicks: u8,
    pub interval_ms: u64,
    pub hold_ms: u64,
    pub repeat: Option<u64>,
    pub point: Option<Point>,
}

impl Default for ClickPlan {
    fn default() -> Self {
        Self {
            button: Button::Left,
            clicks: 1,
            interval_ms: 100,
            hold_ms: 0,
            repeat: None,
            point: None,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyPlan {
    pub key: String,
    pub interval_ms: u64,
    pub hold_ms: u64,
    pub repeat: Option<u64>,
}

impl Default for KeyPlan {
    fn default() -> Self {
        Self {
            key: "Space".into(),
            interval_ms: 100,
            hold_ms: 30,
            repeat: None,
        }
    }
}

fn timing(interval: u64, hold: u64, repeat: Option<u64>) -> Result<()> {
    ensure!(
        (1..=MAX_DELAY).contains(&interval),
        "Set an interval between 1 ms and 7 days"
    );
    ensure!(
        hold <= MAX_HOLD,
        "A single hold can last at most 60 seconds"
    );
    ensure!(repeat != Some(0), "Repeat count must be at least one");
    Ok(())
}

impl ClickPlan {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            (1..=3).contains(&self.clicks),
            "Choose single, double or triple click"
        );
        timing(self.interval_ms, self.hold_ms, self.repeat)
    }
}
impl KeyPlan {
    pub fn validate(&self) -> Result<()> {
        crate::device::parse_key(&self.key)?;
        timing(self.interval_ms, self.hold_ms, self.repeat)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    Move {
        point: Point,
    },
    Relative {
        dx: i32,
        dy: i32,
    },
    Click {
        button: Button,
        hold_ms: u64,
    },
    Key {
        key: String,
        hold_ms: u64,
    },
    Drag {
        from: Point,
        to: Point,
        button: Button,
        duration_ms: u64,
    },
    Scroll {
        dx: i32,
        dy: i32,
    },
    Text {
        text: String,
    },
    ButtonEdge {
        button: Button,
        down: bool,
    },
    KeyEdge {
        key: rdev::Key,
        down: bool,
    },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Step {
    pub delay_ms: u64,
    pub action: Action,
}

pub fn validate_steps(steps: &[Step]) -> Result<()> {
    ensure!(
        !steps.is_empty() && steps.len() <= 20000,
        "Use a sequence of 1–20000 actions"
    );
    for step in steps {
        ensure!(
            step.delay_ms <= MAX_DELAY,
            "Recorded delay is longer than seven days"
        );
        match &step.action {
            Action::Click { hold_ms, .. } | Action::Key { hold_ms, .. } => {
                ensure!(*hold_ms <= MAX_HOLD, "Hold exceeds 60 seconds")
            }
            Action::Drag { duration_ms, .. } => {
                ensure!(*duration_ms <= MAX_HOLD, "Drag exceeds 60 seconds")
            }
            Action::Text { text } => ensure!(text.len() <= 4096, "Text is too long"),
            _ => {}
        }
        if let Action::Key { key, .. } = &step.action {
            crate::device::parse_key(key)?;
        }
    }
    Ok(())
}
