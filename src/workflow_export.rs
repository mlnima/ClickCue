use crate::{settings::Settings, storage, workflow_transfer};
use anyhow::{Context, Result, ensure};
use std::path::{Path, PathBuf};

pub fn directory(settings: &Settings) -> Result<PathBuf> {
    let path = settings
        .workflow_export_dir
        .clone()
        .or_else(dirs::download_dir)
        .context("Downloads folder unavailable; choose an export folder in Settings → Workflows")?;
    ensure!(path.is_absolute(), "Use an absolute workflow export folder");
    Ok(path)
}

pub fn save(root: &Path, settings: &Settings, id: &str) -> Result<PathBuf> {
    let bundle = workflow_transfer::export(root, id)?;
    let folder = directory(settings)?;
    let name: String = bundle
        .workflow
        .name
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let stem = format!("ClickCue - {}", name.trim_matches([' ', '.']));
    storage::export(&folder, &stem, &bundle)
        .with_context(|| format!("Could not export workflow to {}", folder.display()))
}
