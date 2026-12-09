use crate::{
    agent_session::{Observation, observe_key_cue},
    choices::Grid,
    desktop_capture::DesktopCapture,
    jobs::Cancel,
    scope::Scope,
};
use anyhow::{Result, ensure};
use parking_lot::{Condvar, Mutex};
use std::{
    sync::Arc,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

#[derive(Default)]
struct Pending {
    latest: Option<Result<Observation>>,
    closed: bool,
}

pub struct KeyFrames {
    pending: Arc<(Mutex<Pending>, Condvar)>,
    capture: Option<JoinHandle<()>>,
    stop: Arc<Cancel>,
}

impl KeyFrames {
    pub fn open(scope: Scope, grid: Grid, mut source: DesktopCapture) -> Result<Self> {
        let pending = Arc::new((Mutex::new(Pending::default()), Condvar::new()));
        let slot = pending.clone();
        let stop = Arc::new(Cancel::default());
        let worker_stop = stop.clone();
        let capture = thread::Builder::new()
            .name("clickcue-capture".into())
            .spawn(move || {
                let (state, available) = &*slot;
                while !state.lock().closed {
                    let start = Instant::now();
                    let frame = observe_key_cue(&mut source, &scope, grid, &worker_stop);
                    let failed = frame.is_err();
                    state.lock().latest = Some(frame);
                    available.notify_one();
                    if failed {
                        break;
                    }
                    thread::sleep(Duration::from_millis(40).saturating_sub(start.elapsed()));
                }
            })?;
        Ok(Self {
            pending,
            capture: Some(capture),
            stop,
        })
    }

    pub fn next(&self, token: &Cancel) -> Result<Observation> {
        let (state, available) = &*self.pending;
        let mut pending = state.lock();
        loop {
            token.check()?;
            if let Some(frame) = pending.latest.take() {
                return frame;
            }
            ensure!(
                self.capture
                    .as_ref()
                    .is_some_and(|capture| !capture.is_finished()),
                "Screenshot capture stopped"
            );
            available.wait_for(&mut pending, Duration::from_millis(20));
        }
    }
}

impl Drop for KeyFrames {
    fn drop(&mut self) {
        self.pending.0.lock().closed = true;
        self.stop.stop();
        if let Some(capture) = self.capture.take() {
            let _ = capture.join();
        }
    }
}
