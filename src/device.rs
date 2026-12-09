use crate::input::{Action, Point};
use crate::jobs::Cancel;
use crate::watchdog::Held;
use anyhow::{Context, Result, bail, ensure};
use enigo::{Axis, Button, Coordinate, Direction, Enigo, Key, Keyboard, Mouse};
use serde::{Deserialize, Serialize};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Control {
    Mouse(Button),
    Named(Key),
    Scan(u16),
    Recorded(rdev::Key),
}

pub fn parse_key(name: &str) -> Result<Control> {
    if let Some(raw) = name.strip_prefix("scan:") {
        return Ok(Control::Scan(raw.parse()?));
    }
    if name.chars().count() == 1 {
        return Ok(Control::Named(Key::Unicode(name.chars().next().unwrap())));
    }
    let alias = match name {
        "Enter" => "Return",
        "ArrowUp" => "UpArrow",
        "ArrowDown" => "DownArrow",
        "ArrowLeft" => "LeftArrow",
        "ArrowRight" => "RightArrow",
        other => other,
    };
    serde_json::from_value(serde_json::Value::String(alias.into()))
        .map(Control::Named)
        .context("Use a character, key name such as Space, or scan:<physical code>")
}

pub fn connect() -> Result<Enigo> {
    Ok(Enigo::new(&enigo::Settings {
        windows_subject_to_mouse_speed_and_acceleration_level: true,
        linux_delay: 0,
        ..Default::default()
    })?)
}

pub fn edge(io: &mut Enigo, control: Control, down: bool) -> Result<()> {
    let dir = if down {
        Direction::Press
    } else {
        Direction::Release
    };
    match control {
        Control::Mouse(b) => io.button(b, dir)?,
        Control::Named(k) => io.key(k, dir)?,
        Control::Scan(k) => io.raw(k, dir)?,
        Control::Recorded(k) => {
            let e = if down {
                rdev::EventType::KeyPress(k)
            } else {
                rdev::EventType::KeyRelease(k)
            };
            rdev::simulate(&e).map_err(|e| anyhow::anyhow!("{e:?}"))?;
        }
    }
    Ok(())
}

pub fn absolute(io: &mut Enigo, p: Point) -> Result<()> {
    #[cfg(windows)]
    {
        let _ = io;
        // SetCursorPos accepts signed physical coordinates across the entire virtual desktop.
        if unsafe { windows_sys::Win32::UI::WindowsAndMessaging::SetCursorPos(p.x, p.y) } == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
    }
    #[cfg(not(windows))]
    io.move_mouse(p.x, p.y, Coordinate::Abs)?;
    Ok(())
}

pub struct Device {
    pub io: Enigo,
    held: Vec<(Control, Instant)>,
    guard: crate::watchdog::Guard,
}

impl Device {
    pub fn new() -> Result<Self> {
        Ok(Self {
            io: connect()?,
            held: vec![],
            guard: crate::watchdog::Guard::start()?,
        })
    }

    pub(crate) fn set(&mut self, control: Control, down: bool) -> Result<()> {
        let existing = self.held.iter().position(|(c, _)| *c == control);
        if down && existing.is_none() {
            self.guard.update(Held::Global(control), true)?;
            self.held.push((control, Instant::now()));
        }
        if down || existing.is_some() {
            edge(&mut self.io, control, down)?;
        }
        if !down && let Some(i) = existing {
            self.guard.update(Held::Global(control), false)?;
            self.held.remove(i);
        }
        Ok(())
    }

    pub fn wait(&self, token: &Cancel, ms: u64) -> Result<()> {
        if let Some((_, start)) = self.held.first() {
            let elapsed = start.elapsed().as_millis() as u64;
            let left = crate::input::MAX_HOLD.saturating_sub(elapsed);
            if ms > left {
                token.wait(left)?;
                bail!("A recorded hold reached its 60-second limit");
            }
        }
        token.wait(ms)
    }

    pub fn run(&mut self, token: &Cancel, action: &Action) -> Result<()> {
        let held = match action {
            Action::Click { button, hold_ms } => Some((Control::Mouse(*button), *hold_ms)),
            Action::Key { key, hold_ms } => Some((parse_key(key)?, *hold_ms)),
            _ => None,
        };
        if let Some((c, ms)) = held {
            ensure!(ms <= crate::input::MAX_HOLD, "Hold exceeds 60 seconds");
            token.dispatch(|| self.set(c, true))?;
            let result = token.wait(ms);
            self.set(c, false)?;
            return result;
        }
        if let Action::Drag {
            from,
            to,
            button,
            duration_ms,
        } = action
        {
            ensure!(
                *duration_ms <= crate::input::MAX_HOLD,
                "Drag exceeds 60 seconds"
            );
            token.dispatch(|| absolute(&mut self.io, *from))?;
            let c = Control::Mouse(*button);
            token.dispatch(|| self.set(c, true))?;
            let n = (duration_ms / 12).clamp(1, 5000);
            for i in 1..=n {
                token.wait(duration_ms * i / n - duration_ms * (i - 1) / n)?;
                let interpolate = |a: i32, b: i32| {
                    (i64::from(a) + (i64::from(b) - i64::from(a)) * i as i64 / n as i64) as i32
                };
                token.dispatch(|| {
                    absolute(
                        &mut self.io,
                        Point {
                            x: interpolate(from.x, to.x),
                            y: interpolate(from.y, to.y),
                        },
                    )
                })?;
            }
            return self.set(c, false);
        }
        token.dispatch(|| {
            match action {
                Action::Move { point } => absolute(&mut self.io, *point)?,
                Action::Relative { dx, dy } => self.io.move_mouse(*dx, *dy, Coordinate::Rel)?,
                Action::Scroll { dx, dy } => {
                    self.io.scroll(*dx, Axis::Horizontal)?;
                    self.io.scroll(*dy, Axis::Vertical)?;
                }
                Action::Text { text } => self.io.text(text)?,
                Action::ButtonEdge { button, down } => self.set(Control::Mouse(*button), *down)?,
                Action::KeyEdge { key, down } => self.set(Control::Recorded(*key), *down)?,
                _ => unreachable!(),
            }
            Ok(())
        })
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        for (c, _) in self.held.drain(..).rev() {
            if edge(&mut self.io, c, false).is_ok() {
                let _ = self.guard.update(Held::Global(c), false);
            }
        }
    }
}
