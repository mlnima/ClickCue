use crate::{
    input::{Action, Point, Step},
    state::Shared,
};
use anyhow::{Result, ensure};
use parking_lot::Mutex;
use rdev::{Button, EventType};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

#[derive(Default)]
pub struct Recorder {
    listening: AtomicBool,
    pub focused: AtomicBool,
    data: Mutex<Option<(Instant, Vec<Step>)>>,
}

impl Recorder {
    pub fn begin(state: &Shared) -> Result<()> {
        let recorder = &state.recorder;
        ensure!(recorder.data.lock().is_none(), "Already recording");
        *recorder.data.lock() = Some((Instant::now(), vec![]));
        if !recorder.listening.swap(true, Ordering::SeqCst) {
            let weak = Arc::downgrade(state);
            let owner = weak.clone();
            std::thread::spawn(move || {
                let err = rdev::listen(move |ev| {
                    let Some(state) = weak.upgrade() else { return };
                    if let Some(action) = translate(ev.event_type) {
                        state.recorder.capture(action);
                    }
                });
                if let Some(s) = owner.upgrade() {
                    s.recorder.listening.store(false, Ordering::SeqCst);
                    if let Err(e) = err {
                        *s.record_error.lock() = Some(format!("Recording hook unavailable: {e:?}"));
                        s.jobs.stop();
                    }
                }
            });
        }
        Ok(())
    }

    fn capture(&self, action: Action) {
        if self.focused.load(Ordering::Relaxed) {
            return;
        }
        let mut data = self.data.lock();
        let Some((last, steps)) = data.as_mut() else {
            return;
        };
        let delay = last.elapsed().as_millis() as u64;
        if steps.len() >= 20000 || matches!(action, Action::Move { .. }) && delay < 12 {
            return;
        }
        *last = Instant::now();
        steps.push(Step {
            delay_ms: delay,
            action,
        });
    }

    pub fn finish(&self, bindings: &std::collections::BTreeMap<String, String>) -> Vec<Step> {
        let Some((_, mut steps)) = self.data.lock().take() else {
            return vec![];
        };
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
        steps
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
