use crate::{settings::Repository, storage, transfer::Transfer};
use anyhow::{Context, Result, bail, ensure};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Component, Path, PathBuf},
    time::Duration,
};

pub fn client() -> Result<Client> {
    Ok(Client::builder()
        .user_agent("ClickCue/0.1")
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .build()?)
}

pub fn safe_file(name: &str) -> Result<&Path> {
    let path = Path::new(name);
    ensure!(
        !name.contains(['\\', ':'])
            && path.components().all(|c| matches!(c, Component::Normal(_)))
            && !name.is_empty(),
        "Unsafe repository filename"
    );
    Ok(path)
}

#[derive(Deserialize)]
struct Hub {
    sha: String,
    siblings: Vec<FileInfo>,
}
#[derive(Deserialize)]
struct FileInfo {
    rfilename: String,
    size: u64,
    lfs: Option<Lfs>,
}
#[derive(Deserialize)]
struct Lfs {
    sha256: String,
}
#[derive(Serialize, Deserialize)]
pub struct Manifest {
    pub repository: String,
    pub revision: String,
    pub files: Vec<String>,
}

pub fn location(base: &Path, repo: &Repository) -> Result<PathBuf> {
    let digest = Sha256::digest(repo.slug()?.as_bytes());
    let parent = base.join("ClickCue-models");
    let mut path = parent.join(format!("{digest:x}"));
    // A previous uninstall can leave user-owned files in the original directory.
    for next in 1u32.. {
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(path),
            Err(e) => return Err(e.into()),
            Ok(meta) if meta.is_dir() && path.join("manifest.json").is_file() => return Ok(path),
            Ok(_) => path = parent.join(format!("{digest:x}-{next}")),
        }
    }
    bail!("No available model directory")
}

fn choose(repo: &Repository, all: &[FileInfo]) -> Result<Vec<String>> {
    use crate::settings::Format;
    let names: Vec<&str> = all.iter().map(|f| f.rfilename.as_str()).collect();
    if repo.format == Format::Gguf {
        let pick = |projector: bool| -> Result<String> {
            let mut candidates: Vec<_> = names
                .iter()
                .copied()
                .filter(|n| {
                    n.ends_with(".gguf")
                        && n.to_lowercase().contains("mmproj") == projector
                        && !n.contains("-of-")
                })
                .collect();
            let rank = |n: &str| {
                ["Q4_K_M", "Q4_0", "Q5_K_M", "Q8_0", "F16"]
                    .iter()
                    .position(|q| n.to_uppercase().contains(q))
                    .unwrap_or(100)
            };
            candidates.sort_by_key(|s| rank(s));
            Ok(candidates
                .first()
                .context("Repository needs both a vision GGUF and its mmproj")?
                .to_string())
        };
        return Ok(vec![pick(false)?, pick(true)?]);
    }
    let compact_onnx = names.contains(&"onnx/decision_quantized.onnx");
    let graphs: &[&str] = if compact_onnx {
        &[
            "vision_encoder.onnx",
            "embed_tokens_fp16.onnx",
            "decision_quantized.onnx",
        ]
    } else {
        &["decoder_q4.onnx", "vision_encoder_q8.onnx"]
    };
    let mut files = vec![];
    for name in names {
        let config = name.ends_with(".json") || name.ends_with(".model") || name == "merges.txt";
        let weight = match repo.format {
            Format::Onnx => graphs.iter().any(|base| {
                name.rsplit('/').next().is_some_and(|s| {
                    s == *base || s.strip_prefix(base).is_some_and(|t| t.starts_with("_data"))
                })
            }),
            Format::Mlx => name.ends_with(".safetensors"),
            Format::Gguf => false,
        };
        if config || weight {
            files.push(name.to_string());
        }
    }
    match repo.format {
        Format::Onnx => ensure!(
            graphs
                .iter()
                .all(|graph| files.iter().any(|f| f.ends_with(graph))),
            "Missing D1 ONNX vision graphs"
        ),
        Format::Mlx => ensure!(
            files.iter().any(|f| f.ends_with(".safetensors")),
            "Missing MLX weights"
        ),
        _ => unreachable!(),
    }
    Ok(files)
}

pub fn install(root: &Path, base: &Path, repo: &Repository, dl: &Transfer) -> Result<PathBuf> {
    let dest = location(base, repo)?;
    let compact =
        repo.url == crate::settings::DEFAULT_REPO && repo.format == crate::settings::Format::Gguf;
    let previous = if dest.is_dir() {
        let m: Manifest = storage::load(&dest.join("manifest.json"))?;
        ensure!(
            m.repository == repo.slug()?
                && !m.files.is_empty()
                && m.files
                    .iter()
                    .all(|f| safe_file(f).is_ok_and(|p| dest.join(p).is_file())),
            "Incomplete local model. Delete it from Models and download it again"
        );
        let installed = |name| m.files.iter().any(|f| Path::new(f).ends_with(name));
        if !compact
            || (installed("d1-Omni-2B-Q4_0.gguf") && installed("mmproj-d1-Omni-2B-Q8_0.gguf"))
        {
            return Ok(dest);
        }
        Some(m)
    } else {
        None
    };
    let parent = dest.parent().unwrap();
    fs::create_dir_all(parent)?;
    let tmp = tempfile::tempdir_in(parent)?;
    let slug = repo.slug()?;
    let revision = if repo.url == crate::settings::DEFAULT_REPO {
        "36707287af55fc9ab03e34bda6a6cc82075499b1"
    } else {
        "main"
    };
    dl.jobs.status.lock().download = Some(("Reading model repository".into(), 0.0));
    let api = format!("https://huggingface.co/api/models/{slug}/revision/{revision}?blobs=true");
    let hub: Hub = client()?.get(api).send()?.error_for_status()?.json()?;
    ensure!(
        hub.sha.len() == 40 && hub.sha.bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid revision"
    );
    let mut files = choose(repo, &hub.siblings)?;
    if compact {
        ensure!(
            files[0].contains("Q8_0"),
            "Missing pinned Q8 source for Q4 installation"
        );
    }
    let selected: Vec<_> = hub
        .siblings
        .iter()
        .filter(|f| files.contains(&f.rfilename))
        .collect();
    let total = selected.iter().map(|f| f.size).sum();
    let mut prior = 0;
    for file in selected {
        let path = tmp.path().join(safe_file(&file.rfilename)?);
        fs::create_dir_all(path.parent().unwrap())?;
        let url = format!(
            "https://huggingface.co/{slug}/resolve/{}/{}",
            hub.sha, file.rfilename
        );
        if file.size > 10_000_000 && file.lfs.is_none() {
            bail!("Large file lacks a repository checksum")
        }
        dl.file(
            &url,
            &path,
            file.lfs.as_ref().map(|l| l.sha256.as_str()),
            file.size,
            (prior, total),
            &file.rfilename,
        )?;
        prior += file.size;
    }
    if compact {
        files[0] = crate::runtime::quantize(root, tmp.path(), &files[0], dl)?;
    }
    let mut manifest = Manifest {
        repository: slug,
        revision: hub.sha,
        files,
    };
    dl.token.check()?;
    if let Some(previous) = previous {
        let version = format!("q4-{}", uuid::Uuid::new_v4().simple());
        let folder = dest.join(&version);
        fs::rename(tmp.path(), &folder)?;
        for file in &mut manifest.files {
            *file = format!("{version}/{file}");
        }
        if let Err(error) = storage::save(&dest.join("manifest.json"), &manifest) {
            fs::rename(folder, tmp.path())?;
            return Err(error);
        }
        for file in previous.files {
            if !file.ends_with(".gguf") || !hub.siblings.iter().any(|f| f.rfilename == file) {
                continue;
            }
            let path = dest.join(safe_file(&file)?);
            ensure!(
                path.canonicalize()?.starts_with(dest.canonicalize()?),
                "Invalid model path"
            );
            fs::remove_file(path)?;
        }
    } else {
        storage::save(&tmp.path().join("manifest.json"), &manifest)?;
        fs::rename(tmp.path(), &dest)?;
    }
    Ok(dest)
}

pub fn remove(base: &Path, repo: &Repository) -> Result<()> {
    let dest = location(base, repo)?;
    let meta = fs::symlink_metadata(&dest)?;
    ensure!(
        meta.is_dir() && !meta.is_symlink(),
        "Invalid managed model directory"
    );
    let manifest: Manifest = storage::load(&dest.join("manifest.json"))?;
    ensure!(
        manifest.repository == repo.slug()?,
        "Model ownership mismatch"
    );
    for name in manifest.files {
        let path = dest.join(safe_file(&name)?);
        if path.try_exists()? {
            ensure!(
                path.canonicalize()?.starts_with(dest.canonicalize()?),
                "File outside model directory"
            );
            fs::remove_file(path)?;
        }
    }
    // Remove only empty directories after deleting the files recorded by this installer.
    fn empty(path: &Path) -> Result<()> {
        for entry in fs::read_dir(path)? {
            let item = entry?;
            if item.file_type()?.is_dir() {
                empty(&item.path())?;
            }
        }
        if fs::read_dir(path)?.next().is_none() {
            fs::remove_dir(path)?;
        }
        Ok(())
    }
    fs::remove_file(dest.join("manifest.json"))?;
    empty(&dest)
}
