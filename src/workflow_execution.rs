use crate::{
    jobs::Cancel,
    operations::{self, Op},
    scope::{Rect, Scope},
};
use anyhow::{Result, anyhow};
use parking_lot::Mutex;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
};

#[derive(Default)]
pub struct Controls {
    action: Mutex<Option<Arc<Cancel>>>,
    done: AtomicBool,
}

impl Controls {
    pub fn relay(&self, parent: &Cancel) {
        while !self.done.load(Ordering::Acquire) {
            if parent.wait(5).is_err() {
                self.cancel();
                break;
            }
        }
    }
    fn cancel(&self) {
        if let Some(action) = self.action.lock().as_ref() {
            action.stop();
        }
    }
}

pub struct Executor {
    controls: Arc<Controls>,
    worker: Option<JoinHandle<Result<()>>>,
}

impl Executor {
    pub fn new(controls: Arc<Controls>) -> Self {
        Self {
            controls,
            worker: None,
        }
    }
    pub fn start(
        &mut self,
        scope: Scope,
        area: Rect,
        operation: Op,
        replace_text: bool,
        parent: &Cancel,
    ) -> Result<()> {
        parent.check()?;
        let token = Arc::new(Cancel::default());
        *self.controls.action.lock() = Some(token.clone());
        self.worker = Some(
            std::thread::Builder::new()
                .name("workflow-input".into())
                .spawn(move || match operation {
                    Op::Fill { point, text } if replace_text => {
                        crate::workflow_typing::replace(&scope, area, point, &text, &token)
                    }
                    Op::Key { key, ms } => {
                        crate::scoped_keyboard::apply(&scope, area, &key, ms, &token)
                    }
                    _ => operations::desktop(&scope, area, &operation, &token),
                })?,
        );
        // Cover a stop that arrived between the first check and publishing the child token.
        if parent.check().is_err() {
            self.controls.cancel();
        }
        Ok(())
    }
    pub fn wait(&mut self) -> Option<Result<()>> {
        let worker = self.worker.take()?;
        let result = worker
            .join()
            .unwrap_or_else(|_| Err(anyhow!("Workflow input worker interrupted")));
        self.controls.action.lock().take();
        Some(result)
    }

    pub fn finished(&mut self) -> Option<Result<()>> {
        if !self
            .worker
            .as_ref()
            .is_some_and(|worker| worker.is_finished())
        {
            return None;
        }
        self.wait()
    }
    pub fn interrupt(&mut self) {
        self.controls.cancel();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        self.controls.action.lock().take();
    }
}

impl Drop for Executor {
    fn drop(&mut self) {
        self.interrupt();
        self.controls.done.store(true, Ordering::Release);
    }
}
