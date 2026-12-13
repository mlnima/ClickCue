use anyhow::{Context, Result};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    fs,
    io::{BufReader, Write},
    path::{Path, PathBuf},
};

pub fn root() -> Result<PathBuf> {
    let root = dirs::home_dir()
        .context("Home directory unavailable")?
        .join(".ClickCue");
    if !root.try_exists()?
        && let Some(previous) = dirs::data_local_dir().map(|dir| dir.join(".ClickCue"))
        && previous != root
        && previous.try_exists()?
    {
        fs::rename(&previous, &root).with_context(|| {
            format!(
                "Move {} to {} before starting",
                previous.display(),
                root.display()
            )
        })?;
    }
    Ok(root)
}

pub fn load<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let file = fs::File::open(path)?;
    serde_json::from_reader(BufReader::new(file))
        .with_context(|| format!("Reading {}", path.display()))
}

pub fn save<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let parent = path.parent().context("Missing data directory")?;
    fs::create_dir_all(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer_pretty(&mut tmp, value)?;
    tmp.write_all(b"\n")?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}

pub fn initial<T: Default + Serialize + DeserializeOwned>(path: &Path) -> Result<T> {
    if path.try_exists()? {
        return load(path);
    }
    let value = T::default();
    save(path, &value)?;
    Ok(value)
}

pub fn export<T: Serialize>(folder: &Path, stem: &str, value: &T) -> Result<std::path::PathBuf> {
    fs::create_dir_all(folder)?;
    let mut tmp = tempfile::NamedTempFile::new_in(folder)?;
    serde_json::to_writer_pretty(&mut tmp, value)?;
    tmp.write_all(b"\n")?;
    tmp.as_file().sync_all()?;
    for number in 1..=10000 {
        let suffix = if number == 1 {
            String::new()
        } else {
            format!(" ({number})")
        };
        let path = folder.join(format!("{stem}{suffix}.clickcue.json"));
        match tmp.persist_noclobber(&path) {
            Ok(_) => return Ok(path),
            Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {
                tmp = error.file;
            }
            Err(error) => return Err(error.error.into()),
        }
    }
    anyhow::bail!("Too many exports with this name; choose another folder or rename the workflow")
}
