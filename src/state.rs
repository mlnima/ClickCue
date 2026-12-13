use crate::{
    input::{Action, Step},
    jobs::{Cancel, Jobs},
    recorder::Recorder,
    sensitivity::Sensitivity,
    settings::Settings,
    storage,
    task_trace::TaskTrace,
};
use anyhow::{Result, bail, ensure};
use parking_lot::Mutex;
use std::{path::PathBuf, sync::Arc, time::Instant};

pub type Shared = Arc<State>;
pub struct State {
    pub control: Mutex<()>,
    pub workflow: Mutex<crate::workflow_types::Report>,
    pub bindings_ready: std::sync::atomic::AtomicBool,
    pub root: PathBuf,
    pub settings: Mutex<Settings>,
    pub jobs: Jobs,
    pub recorder: Recorder,
    pub trace: Mutex<TaskTrace>,
    pub remote: Mutex<Option<crate::agent_session::Session>>,
    pub remote_view: Mutex<Option<crate::agent_session::Observation>>,
    pub servers: Mutex<crate::mcp::Servers>,
}

impl State {
    pub fn open(root: PathBuf) -> Result<Shared> {
        let mut settings: Settings = storage::initial(&root.join("settings.json"))?;
        settings.validate()?;
        let mut changed = settings.overlay.initialize();
        if !settings.bindings.contains_key("workflow") {
            let key = Settings::default().bindings["workflow"].clone();
            settings.bindings.insert("workflow".into(), key);
            if crate::hotkeys::parse(&settings.bindings).is_ok() {
                changed = true;
            } else {
                settings.bindings.remove("workflow");
            }
        }
        if changed {
            storage::save(&root.join("settings.json"), &settings)?;
        }
        Ok(Arc::new(Self {
            control: Mutex::default(),
            workflow: Mutex::default(),
            bindings_ready: false.into(),
            root,
            settings: Mutex::new(settings),
            jobs: Jobs::default(),
            recorder: Recorder::default(),
            trace: Mutex::default(),
            remote: Mutex::default(),
            remote_view: Mutex::default(),
            servers: Mutex::default(),
        }))
    }

    pub fn stop(&self) {
        self.jobs.stop();
        self.remote_view.lock().take();
        if let Some(mut remote) = self.remote.try_lock() {
            remote.take();
        }
    }

    pub fn reset_agent(&self) {
        let _guard = self.control.lock();
        self.jobs.stop_agent();
        self.trace.lock().reset();
    }

    pub fn work<F>(self: &Shared, name: &str, run: F) -> Result<()>
    where
        F: FnOnce(&Shared, &Cancel) -> Result<()> + Send + 'static,
    {
        let token = self.jobs.begin(name)?;
        self.remote_view.lock().take();
        self.remote.lock().take();
        let is_agent = name == "agent";
        let owner = self.clone();
        let spawn = std::thread::Builder::new()
            .name(format!("clickcue-{name}"))
            .spawn(move || {
                let res =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&owner, &token)))
                        .unwrap_or_else(|_| Err(anyhow::anyhow!("Worker interrupted")));
                if is_agent {
                    owner.trace.lock().finish(&res);
                }
                owner.jobs.finish(res);
            });
        if let Err(e) = spawn {
            self.jobs.finish(Err(anyhow::anyhow!("{e}")));
            return Err(e.into());
        }
        Ok(())
    }

    pub fn start_remote_tool(self: &Shared, kind: &str) -> Result<()> {
        let _guard = self.control.lock();
        ensure!(
            matches!(kind, "click" | "key" | "replay" | "decisionReplay"),
            "Unknown tool"
        );
        ensure!(
            kind == "decisionReplay"
                || self.settings.lock().scope == Some(crate::scope::Scope::All),
            "Global input requires All displays selected in ClickCue"
        );
        self.start_locked(kind, None, Default::default())
    }

    pub fn start(
        self: &Shared,
        kind: &str,
        prompt: Option<&str>,
        sensitivity: Sensitivity,
    ) -> Result<()> {
        let _guard = self.control.lock();
        self.start_locked(kind, prompt, sensitivity)
    }

    fn start_locked(
        self: &Shared,
        kind: &str,
        prompt: Option<&str>,
        sensitivity: Sensitivity,
    ) -> Result<()> {
        ensure!(
            self.bindings_ready
                .load(std::sync::atomic::Ordering::SeqCst),
            "Register the emergency shortcut in Settings before starting"
        );
        let config = self.settings.lock().clone();
        match kind {
            "agent" => {
                let prompt = prompt.unwrap_or_default().to_owned();
                ensure!(
                    config.scope.is_some() && !prompt.trim().is_empty(),
                    "Select a task area and enter a task"
                );
                ensure!(prompt.len() <= 16000, "Prompt is too long");
                sensitivity.validate()?;
                self.work(kind, move |s, t| {
                    crate::agent::run(s, config, prompt, sensitivity, t)
                })
            }
            "decisionReplay" => self.work(kind, move |s, t| crate::agent_replay::run(s, config, t)),
            "download" => self.work(kind, move |s, t| {
                crate::download::install(
                    &s.root,
                    &config.model_dir(&s.root),
                    config.repository()?,
                    &crate::transfer::Transfer {
                        token: t,
                        jobs: &s.jobs,
                    },
                )?;
                Ok(())
            }),
            "record" => self.work(kind, move |s, t| {
                let data = s.recorder.record(t, &config.bindings)?;
                if !data.is_empty() {
                    storage::save(&s.root.join("recording.json"), &data)?;
                }
                s.jobs.status.lock().count = data.len() as u64;
                Ok(())
            }),
            "replay" => self.work(kind, |s, t| {
                let steps: Vec<Step> = storage::load(&s.root.join("recording.json"))?;
                crate::input::validate_steps(&steps)?;
                let mut device = crate::device::Device::new()?;
                for step in steps {
                    device.wait(t, step.delay_ms)?;
                    device.run(t, &step.action)?;
                    s.jobs
                        .record_action(&crate::activity::input_label(&step.action));
                    s.jobs.status.lock().count += 1;
                }
                Ok(())
            }),
            "click" | "key" => {
                let click = kind == "click";
                self.work(kind, move |s, t| {
                    let mut d = crate::device::Device::new()?;
                    let c = &config.click;
                    let k = &config.key;
                    let (count, interval) = if click {
                        (c.repeat, c.interval_ms)
                    } else {
                        (k.repeat, k.interval_ms)
                    };
                    let mut n = 0;
                    loop {
                        let start = Instant::now();
                        if click {
                            if let Some(point) = c.point {
                                d.run(t, &Action::Move { point })?;
                                s.jobs.record_action(&format!(
                                    "Move pointer to {}, {}",
                                    point.x, point.y
                                ));
                            }
                            for i in 0..c.clicks {
                                if i > 0 {
                                    t.wait(35)?;
                                }
                                d.run(
                                    t,
                                    &Action::Click {
                                        button: c.button,
                                        hold_ms: c.hold_ms,
                                    },
                                )?;
                                s.jobs.record_action(&format!(
                                    "{:?} click · {} ms",
                                    c.button, c.hold_ms
                                ));
                            }
                        } else {
                            d.run(
                                t,
                                &Action::Key {
                                    key: k.key.clone(),
                                    hold_ms: k.hold_ms,
                                },
                            )?;
                            s.jobs
                                .record_action(&format!("Press {} · {} ms", k.key, k.hold_ms));
                        }
                        n += 1;
                        s.jobs.status.lock().count = n;
                        if count == Some(n) {
                            break;
                        }
                        t.wait(interval.saturating_sub(start.elapsed().as_millis() as u64))?;
                    }
                    Ok(())
                })
            }
            _ => bail!("Unknown tool"),
        }
    }
}
