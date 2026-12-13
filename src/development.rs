use anyhow::{Context, Result, ensure};
use std::path::PathBuf;

pub fn profile(context: &mut tauri::Context<tauri::Wry>, root: PathBuf) -> Result<PathBuf> {
    let Some(name) = std::env::var_os("CLICKCUE_DEV_PROFILE") else {
        return Ok(root);
    };
    let name = name.to_str().context("Development profile must be UTF-8")?;
    ensure!(
        !name.is_empty()
            && name.len() <= 48
            && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'),
        "Development profile must contain 1–48 letters, digits or hyphens"
    );
    context.config_mut().identifier = format!("app.clickcue.desktop.dev.{name}");
    Ok(root.join("development").join(name))
}
