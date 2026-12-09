use crate::device::{Control, connect, edge};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    io::{BufRead, Write},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
pub enum Held {
    Global(Control),
    Window(crate::directed::Release),
}

#[derive(Deserialize, Serialize)]
struct Change(Held, bool);

pub struct Guard {
    child: Child,
    pipe: Option<ChildStdin>,
}

pub fn hidden(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd
}

impl Guard {
    pub fn start() -> Result<Self> {
        let mut child = hidden(&mut Command::new(std::env::current_exe()?))
            .arg("--input-watchdog")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()?;
        let pipe = child
            .stdin
            .take()
            .context("Input watchdog pipe unavailable")?;
        Ok(Self {
            child,
            pipe: Some(pipe),
        })
    }

    pub fn update(&mut self, c: Held, down: bool) -> Result<()> {
        let pipe = self.pipe.as_mut().context("Input watchdog closed")?;
        serde_json::to_writer(&mut *pipe, &Change(c, down))?;
        pipe.write_all(b"\n")?;
        pipe.flush()?;
        Ok(())
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.pipe.take();
        let _ = self.child.wait();
    }
}

pub fn serve() -> Result<()> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let Ok(event) = serde_json::from_str::<Change>(&line) else {
                break;
            };
            if tx.send(event).is_err() {
                break;
            }
        }
    });
    let mut held: Vec<(Held, Instant)> = vec![];
    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(Change(c, down)) => {
                if down {
                    if !held.iter().any(|(k, _)| *k == c) {
                        held.push((c, Instant::now()));
                    }
                } else {
                    held.retain(|(k, _)| *k != c);
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if held
            .iter()
            .any(|(_, t)| t.elapsed() > Duration::from_secs(61))
        {
            break;
        }
    }
    let mut last_error = None;
    for (control, _) in held.into_iter().rev() {
        let result = match control {
            Held::Global(c) => connect().and_then(|mut io| edge(&mut io, c, false)),
            Held::Window(release) => release.send(),
        };
        if let Err(e) = result {
            last_error = Some(e);
        }
    }
    last_error.map_or(Ok(()), Err)
}
