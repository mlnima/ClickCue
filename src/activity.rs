use crate::{input::Action, operations::Op};
use serde::Serialize;
use std::{collections::VecDeque, time::SystemTime};

#[derive(Clone, Serialize)]
pub struct Entry {
    id: u64,
    label: String,
    time: u64,
}

#[derive(Default)]
pub struct Activity {
    sequence: u64,
    entries: VecDeque<Entry>,
}

impl Activity {
    pub fn record(&mut self, label: &str) {
        self.sequence = self.sequence.saturating_add(1);
        self.entries.push_front(Entry {
            id: self.sequence,
            label: label.chars().take(240).collect(),
            time: SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
        });
        self.entries.truncate(5);
    }

    pub fn recent(&self) -> Vec<Entry> {
        self.entries.iter().cloned().collect()
    }
}

pub fn input_label(action: &Action) -> String {
    match action {
        Action::Move { point } => format!("Move pointer to {}, {}", point.x, point.y),
        Action::Relative { dx, dy } => format!("Move pointer by {dx}, {dy}"),
        Action::Click { button, hold_ms } => format!("{button:?} click · {hold_ms} ms"),
        Action::Key { key, hold_ms } => format!("Press {key} · {hold_ms} ms"),
        Action::Drag {
            button,
            duration_ms,
            ..
        } => {
            format!("{button:?} drag · {duration_ms} ms")
        }
        Action::Scroll { dx, dy } => format!("Scroll {dx}, {dy}"),
        Action::Text { .. } => "Enter text".into(),
        Action::ButtonEdge { button, down } => {
            format!(
                "{} {button:?} mouse button",
                if *down { "Hold" } else { "Release" }
            )
        }
        Action::KeyEdge { key, down } => {
            format!("{} {key:?}", if *down { "Hold" } else { "Release" })
        }
    }
}

pub fn operation_label(op: &Op) -> String {
    match op {
        Op::Click { .. } | Op::ClickPixel { text: None, .. } => "Click target".into(),
        Op::ClickPixel { text: Some(_), .. } | Op::Fill { .. } => "Fill target field".into(),
        Op::Hold { ms, .. } => format!("Hold mouse · {ms} ms"),
        Op::Key { key, ms } => format!("Press {key} · {ms} ms"),
        Op::Relative { dx, dy } => format!("Move pointer by {dx}, {dy}"),
        Op::Drag { ms, .. } => format!("Drag pointer · {ms} ms"),
        Op::Move { .. } => "Move pointer to target".into(),
        Op::Scroll { dy, .. } => format!("Scroll {dy}"),
        Op::Select { .. } => "Select an option".into(),
        Op::Navigate { .. } => "Navigate browser".into(),
        Op::Read => "Read page".into(),
    }
}
