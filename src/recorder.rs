use crate::{
    input::{Action, Point, Step},
    jobs::Cancel,
    model::Process,
    watchdog::hidden,
};
use anyhow::{Context, Result, ensure};
use rdev::{Button, EventType};
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

#[derive(Default)]
pub struct Recorder {
    pub focused: AtomicBool,
}

// rdev has no portable unsubscribe. Keep the hook in a worker owned by one recording.
pub fn listen() -> Result<()> {
    std::thread::spawn(|| {
        let _ = std::io::stdin().lock().read_line(&mut String::new());
        std::process::exit(0);
    });
    rdev::listen(|event| {
        if let Some(action) = translate(event.event_type) {
            let mut out = std::io::stdout().lock();
            if serde_json::to_writer(&mut out, &action).is_err()
                || out.write_all(b"\n").is_err()
                || out.flush().is_err()
            {
                std::process::exit(1);
            }
        }
    })
    .map_err(|error| anyhow::anyhow!("Recording hook unavailable: {error:?}"))
}

impl Recorder {
    pub fn record(&self, token: &Cancel, bindings: &BTreeMap<String, String>) -> Result<Vec<Step>> {
        token.check()?;
        let mut worker = Process(
            hidden(&mut Command::new(std::env::current_exe()?))
                .arg("--record-input")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()?,
        );
        let pipe = worker.0.stdout.take().context("Missing recording pipe")?;
        let mut steps = Vec::new();
        let mut last = Instant::now();
        std::thread::scope(|threads| -> Result<()> {
            let reader = threads.spawn(|| -> Result<()> {
                for line in BufReader::new(pipe).lines() {
                    if token.check().is_err() {
                        break;
                    }
                    if self.focused.load(Ordering::Relaxed) || steps.len() >= 20000 {
                        continue;
                    }
                    let action: Action = serde_json::from_str(&line?)?;
                    let delay_ms = last.elapsed().as_millis() as u64;
                    if matches!(action, Action::Move { .. }) && delay_ms < 12 {
                        continue;
                    }
                    last = Instant::now();
                    steps.push(Step { delay_ms, action });
                }
                Ok(())
            });
            while !reader.is_finished() && token.wait(50).is_ok() {}
            drop(worker);
            reader
                .join()
                .map_err(|_| anyhow::anyhow!("Recording interrupted"))??;
            ensure!(token.check().is_err(), "Recording hook unavailable");
            Ok(())
        })?;
        // A stop hotkey is captured by the OS hook before the registered shortcut is delivered.
        if let Some(last) = steps.last()
            && let Action::KeyEdge { key, .. } = last.action
        {
            let name = format!("{key:?}");
            if bindings
                .values()
                .any(|v| v.rsplit('+').next().is_some_and(|k| k == name))
            {
                steps.pop();
            }
        }
        Ok(steps)
    }
}

fn translate(ev: EventType) -> Option<Action> {
    let button = |b| match b {
        Button::Left => Some(enigo::Button::Left),
        Button::Right => Some(enigo::Button::Right),
        Button::Middle => Some(enigo::Button::Middle),
        _ => None,
    };
    Some(match ev {
        EventType::MouseMove { x, y } => Action::Move {
            point: Point {
                x: x.round() as i32,
                y: y.round() as i32,
            },
        },
        EventType::ButtonPress(b) => Action::ButtonEdge {
            button: button(b)?,
            down: true,
        },
        EventType::ButtonRelease(b) => Action::ButtonEdge {
            button: button(b)?,
            down: false,
        },
        EventType::KeyPress(key) => Action::KeyEdge { key, down: true },
        EventType::KeyRelease(key) => Action::KeyEdge { key, down: false },
        EventType::Wheel { delta_x, delta_y } => Action::Scroll {
            dx: delta_x as i32,
            dy: -delta_y as i32,
        },
    })
}
