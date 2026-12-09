use anyhow::{Result, ensure};
use parking_lot::{Condvar, Mutex};
use serde::Serialize;
use std::{sync::Arc, time::Duration};

#[derive(Default)]
pub struct Cancel {
    stopped: Mutex<bool>,
    wake: Condvar,
}

impl Cancel {
    pub fn stop(&self) {
        *self.stopped.lock() = true;
        self.wake.notify_all();
    }
    pub fn check(&self) -> Result<()> {
        ensure!(!*self.stopped.lock(), "Stopped");
        Ok(())
    }
    pub fn wait(&self, ms: u64) -> Result<()> {
        let mut stopped = self.stopped.lock();
        self.wake
            .wait_while_for(&mut stopped, |s| !*s, Duration::from_millis(ms));
        ensure!(!*stopped, "Stopped");
        Ok(())
    }
    pub fn dispatch<T>(&self, action: impl FnOnce() -> Result<T>) -> Result<T> {
        let stopped = self.stopped.lock();
        ensure!(!*stopped, "Stopped");
        action()
    }
}

#[derive(Clone, Default, Serialize)]
pub struct Status {
    pub job: Option<String>,
    pub message: String,
    pub count: u64,
    pub download: Option<(String, f64)>,
}

#[derive(Default)]
pub struct Jobs {
    live: Mutex<Option<Arc<Cancel>>>,
    pub status: Mutex<Status>,
}

impl Jobs {
    pub fn begin(&self, name: &str) -> Result<Arc<Cancel>> {
        let mut live = self.live.lock();
        ensure!(live.is_none(), "Stop the active operation first");
        let token = Arc::new(Cancel::default());
        *live = Some(token.clone());
        *self.status.lock() = Status {
            job: Some(name.into()),
            ..Status::default()
        };
        Ok(token)
    }
    pub fn finish(&self, result: Result<()>) {
        let mut live = self.live.lock();
        let mut status = self.status.lock();
        status.job = None;
        status.download = None;
        status.message = result
            .err()
            .map(|e| format!("{e:#}"))
            .unwrap_or_else(|| "Complete".into());
        *live = None;
    }
    pub fn stop(&self) {
        if let Some(token) = self.live.lock().as_ref() {
            token.stop();
        }
    }
    pub fn stop_agent(&self) {
        let live = self.live.lock();
        let agent = matches!(
            self.status.lock().job.as_deref(),
            Some("agent" | "decisionReplay")
        );
        if agent && let Some(token) = live.as_ref() {
            token.stop();
        }
    }
    pub fn busy(&self) -> bool {
        self.live.lock().is_some()
    }
}
