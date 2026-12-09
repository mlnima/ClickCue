use crate::{
    download::{self, Manifest},
    jobs::Cancel,
    model_questions::{self, ModelQuestion},
    runtime,
    settings::{Format, Settings},
    state::Shared,
    storage,
    transfer::Transfer,
    watchdog::hidden,
};
use anyhow::{Context, Result, bail, ensure};
use reqwest::blocking::Client;
use serde_json::Value;
use std::{
    net::TcpListener,
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

pub struct Process(pub Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub struct Model {
    runner: Runner,
    questions: Vec<ModelQuestion>,
}

enum Runner {
    Http(HttpModel),
    Native(crate::decision_pipe::Pipe),
}

pub struct HttpModel {
    _child: Process,
    url: String,
    key: String,
    http: Client,
}

impl Model {
    fn new(runner: Runner) -> Self {
        Self {
            runner,
            questions: Vec::new(),
        }
    }

    pub fn is_native(&self) -> bool {
        matches!(&self.runner, Runner::Native(_))
    }

    pub fn take_questions(&mut self) -> Vec<ModelQuestion> {
        std::mem::take(&mut self.questions)
    }

    pub fn open(state: &Shared, settings: &Settings, token: &Cancel) -> Result<Self> {
        let repo = settings.repository()?;
        let dl = Transfer {
            token,
            jobs: &state.jobs,
        };
        let dir = download::install(&state.root, &settings.model_dir(&state.root), repo, &dl)?;
        let context = settings.context.unwrap_or(crate::settings::DEFAULT_CONTEXT);
        if repo.format != Format::Gguf && repo.runner.is_empty() {
            let mut cmd = match repo.format {
                Format::Onnx => {
                    ensure!(
                        dir.join("onnx/decision_quantized.onnx").is_file(),
                        "Use a d1-omni-600M ONNX repository or configure its native runner"
                    );
                    let mut cmd = Command::new(std::env::current_exe()?);
                    cmd.arg("--onnx-decision")
                        .arg(&dir)
                        .arg(crate::onnx_runtime::library(&state.root, &dl)?);
                    cmd
                }
                Format::Mlx => {
                    ensure!(
                        cfg!(all(target_os = "macos", target_arch = "aarch64")),
                        "Native MLX inference requires Apple silicon"
                    );
                    let exe = std::env::current_exe()?.with_file_name("clickcue-mlx");
                    let mut cmd = Command::new(exe);
                    cmd.arg(&dir);
                    cmd
                }
                _ => unreachable!(),
            };
            cmd.arg(context.to_string());
            state.jobs.status.lock().download = None;
            return Ok(Self::new(Runner::Native(crate::decision_pipe::Pipe::open(
                &mut cmd,
                &state.root,
                token,
            )?)));
        }
        let m: Manifest = storage::load(&dir.join("manifest.json"))?;
        let port = TcpListener::bind(("127.0.0.1", 0))?.local_addr()?.port();
        let key = uuid::Uuid::new_v4().simple().to_string();
        let mut cmd = if repo.format == Format::Gguf {
            let exe = if repo.runner.is_empty() {
                if settings.model_device.as_deref() == Some("cpu") {
                    runtime::llama(&state.root, &dl)?
                } else {
                    runtime::inference(&state.root, &dl)?
                }
            } else {
                Path::new(&repo.runner).to_path_buf()
            };
            let mut cmd = Command::new(&exe);
            crate::model_device::configure(&mut cmd, &exe, settings.model_device.as_deref())?;
            cmd.current_dir(exe.parent().context("Invalid runtime path")?);
            let weight = m
                .files
                .iter()
                .find(|f| !f.to_lowercase().contains("mmproj"))
                .context("Missing GGUF")?;
            let proj = m
                .files
                .iter()
                .find(|f| f.to_lowercase().contains("mmproj"))
                .context("Missing projector")?;
            cmd.arg("-m")
                .arg(dir.join(weight))
                .arg("--mmproj")
                .arg(dir.join(proj))
                .args([
                    "--parallel",
                    "1",
                    "--no-ui",
                    "-c",
                    &context.to_string(),
                    "-b",
                    "8192",
                    "-ub",
                    "8192",
                ])
                .args([
                    "-t",
                    &std::thread::available_parallelism()
                        .map_or(2, |n| n.get().min(4))
                        .to_string(),
                ]);
            cmd
        } else {
            ensure!(
                !repo.runner.trim().is_empty(),
                "This format needs a native System One runner in Models"
            );
            let mut cmd = Command::new(&repo.runner);
            cmd.arg("--model-dir")
                .arg(&dir)
                .arg("--context-size")
                .arg(context.to_string());
            cmd
        };
        state.jobs.status.lock().download = None;
        let log = std::fs::File::create(state.root.join("inference.log"))?;
        let mut child = Process(
            hidden(&mut cmd)
                .args([
                    "--host",
                    "127.0.0.1",
                    "--port",
                    &port.to_string(),
                    "--api-key",
                    &key,
                ])
                .stdin(Stdio::null())
                .stdout(log.try_clone()?)
                .stderr(log)
                .spawn()?,
        );
        let http = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(120))
            .build()?;
        let url = format!("http://127.0.0.1:{port}");
        let start = Instant::now();
        loop {
            token.check()?;
            if let Some(code) = child.0.try_wait()? {
                bail!("Model runtime exited ({code}). See inference.log");
            }
            if http
                .get(format!("{url}/health"))
                .bearer_auth(&key)
                .timeout(Duration::from_secs(1))
                .send()
                .is_ok_and(|r| r.status().is_success())
            {
                break;
            }
            ensure!(
                start.elapsed() < Duration::from_secs(180),
                "Model startup timed out"
            );
            token.wait(100)?;
        }
        Ok(Self::new(Runner::Http(HttpModel {
            _child: child,
            url,
            key,
            http,
        })))
    }

    pub(crate) fn request(&mut self, body: &Value, token: &Cancel) -> Result<Value> {
        let response = match &mut self.runner {
            Runner::Native(pipe) => pipe.request(body, token),
            Runner::Http(server) => server.request(body, token),
        };
        self.questions.extend(model_questions::from_request(
            body,
            response.as_ref().unwrap_or(&Value::Null),
        ));
        response
    }
}

impl HttpModel {
    fn request(&self, body: &Value, token: &Cancel) -> Result<Value> {
        let (send, recv) = std::sync::mpsc::channel();
        let request = self
            .http
            .post(format!("{}/v1/systemone", self.url))
            .bearer_auth(&self.key)
            .json(&body);
        std::thread::spawn(move || {
            let _ = send.send((|| -> Result<Value> {
                let response = request.send()?;
                let status = response.status();
                if !status.is_success() {
                    let body = response.text()?;
                    bail!(
                        "Decision runtime {status}: {}",
                        body.chars().take(400).collect::<String>()
                    );
                }
                Ok(response.json()?)
            })());
        });
        loop {
            token.check()?;
            match recv.recv_timeout(Duration::from_millis(40)) {
                Ok(r) => return r,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    bail!("Inference interrupted")
                }
                Err(_) => {}
            }
        }
    }
}
