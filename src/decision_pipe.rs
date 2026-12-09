use crate::{jobs::Cancel, model::Process, watchdog::hidden};
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    time::{Duration, Instant},
};

pub struct Pipe {
    _child: Process,
    input: ChildStdin,
    output: Receiver<String>,
}
impl Pipe {
    pub fn open(cmd: &mut Command, root: &Path, token: &Cancel) -> Result<Self> {
        let log = std::fs::File::create(root.join("inference.log"))?;
        let mut child = Process(
            hidden(cmd)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(log)
                .spawn()?,
        );
        let input = child.0.stdin.take().context("Missing model input")?;
        let output = child.0.stdout.take().context("Missing model output")?;
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let pipe = Self {
            _child: child,
            input,
            output: rx,
        };
        ensure!(
            pipe.read(token)?["ready"] == true,
            "Decision worker failed to initialize"
        );
        Ok(pipe)
    }
    fn read(&self, token: &Cancel) -> Result<Value> {
        let start = Instant::now();
        loop {
            token.check()?;
            ensure!(
                start.elapsed() < Duration::from_secs(180),
                "Model worker timed out"
            );
            match self.output.recv_timeout(Duration::from_millis(40)) {
                Ok(line) => {
                    let value: Value = serde_json::from_str(&line)?;
                    if let Some(e) = value["error"].as_str() {
                        bail!("{e}")
                    }
                    return Ok(value);
                }
                Err(RecvTimeoutError::Disconnected) => {
                    bail!("Model worker exited. See inference.log")
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }
    pub fn request(&mut self, req: &Value, token: &Cancel) -> Result<Value> {
        token.check()?;
        serde_json::to_writer(&mut self.input, req)?;
        self.input.write_all(b"\n")?;
        self.input.flush()?;
        self.read(token)
    }
}
