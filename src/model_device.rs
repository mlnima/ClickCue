use crate::{runtime, state::Shared, transfer::Transfer, watchdog::hidden};
use anyhow::{Result, ensure};
use serde::Serialize;
use std::{path::Path, process::Command};

#[derive(Serialize)]
pub struct Device {
    id: String,
    name: String,
}

pub fn available(exe: &Path) -> Result<Vec<Device>> {
    let output = hidden(&mut Command::new(exe))
        .arg("--list-devices")
        .output()?;
    ensure!(
        output.status.success(),
        "The model runner could not enumerate devices"
    );
    let listing = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(listing
        .lines()
        .skip_while(|line| line.trim() != "Available devices:")
        .skip(1)
        .take_while(|line| line.starts_with(char::is_whitespace))
        .filter_map(|line| {
            let (id, description) = line.trim().split_once(": ")?;
            let name = description
                .rsplit_once(" (")
                .map_or(description, |(name, _)| name);
            Some(Device {
                id: id.into(),
                name: name.into(),
            })
        })
        .collect())
}

pub fn list(state: &Shared, url: &str, detect: bool) -> Result<Vec<Device>> {
    let runner = state
        .settings
        .lock()
        .models
        .iter()
        .find(|repo| repo.url == url && repo.format == crate::settings::Format::Gguf)
        .map(|repo| repo.runner.clone())
        .unwrap_or_default();
    if !runner.is_empty() {
        return available(Path::new(&runner));
    }
    if !detect {
        return runtime::installed(&state.root).map_or_else(|| Ok(vec![]), |exe| available(&exe));
    }
    let token = state.jobs.begin("detect devices")?;
    let transfer = Transfer {
        token: &token,
        jobs: &state.jobs,
    };
    let result = runtime::inference(&state.root, &transfer).and_then(|exe| available(&exe));
    state.jobs.finish(
        result
            .as_ref()
            .map(|_| ())
            .map_err(|error| anyhow::anyhow!("{error}")),
    );
    result
}

pub fn configure(cmd: &mut Command, exe: &Path, selected: Option<&str>) -> Result<()> {
    match selected {
        None => (),
        Some("cpu") => {
            cmd.args(["--device", "none", "-ngl", "0", "--no-mmproj-offload"]);
        }
        Some(id) => {
            ensure!(
                available(exe)?.iter().any(|dev| dev.id == id),
                "Selected GPU {id} is unavailable. Choose a device in Models"
            );
            cmd.args([
                "--device",
                id,
                "--mmproj-device",
                id,
                "--split-mode",
                "none",
            ]);
        }
    }
    Ok(())
}
