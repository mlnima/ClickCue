use crate::transfer::Transfer;
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
};

const RELEASE: &str = "b12359";

pub fn quantize(root: &Path, dir: &Path, source: &str, dl: &Transfer) -> Result<String> {
    use std::process::{Command, Stdio};
    let server = llama(root, dl)?;
    let folder = server
        .parent()
        .context("Missing native runtime directory")?;
    let name = if cfg!(windows) {
        "llama-quantize.exe"
    } else {
        "llama-quantize"
    };
    let file = source.replace("Q8_0", "Q4_0");
    ensure!(file != source, "Expected Q8 model input");
    dl.jobs.status.lock().download = Some(("Optimizing weights to Q4_0".into(), 100.0));
    let child = crate::watchdog::hidden(&mut Command::new(folder.join(name)))
        .current_dir(folder)
        .arg("--allow-requantize")
        .arg(dir.join(source))
        .arg(dir.join(&file))
        .args(["Q4_0", "4"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let mut process = crate::model::Process(child);
    loop {
        dl.token.check()?;
        if let Some(result) = process.0.try_wait()? {
            ensure!(result.success(), "The native quantizer failed ({result})");
            break;
        }
        dl.token.wait(100)?;
    }
    fs::remove_file(dir.join(source))?;
    Ok(file)
}
pub fn executable(dir: &Path, name: &str) -> Option<PathBuf> {
    let here = dir.join(name);
    if here.is_file() {
        return Some(here);
    }
    for entry in fs::read_dir(dir).ok()?.flatten() {
        if entry.file_type().ok()?.is_dir()
            && let Some(p) = executable(&entry.path(), name)
        {
            return Some(p);
        }
    }
    None
}

pub fn extract(path: &Path, dest: &Path, is_zip: bool) -> Result<()> {
    if is_zip {
        zip::ZipArchive::new(fs::File::open(path)?)?.extract(dest)?;
    } else {
        tar::Archive::new(flate2::read::GzDecoder::new(fs::File::open(path)?)).unpack(dest)?;
    }
    Ok(())
}

pub fn llama(root: &Path, dl: &Transfer) -> Result<PathBuf> {
    let (platform, hash) = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => (
            "win-cpu-x64.zip",
            "837c1655e87df3b66989f4be33a792a1399c785bf259038dc75c900096683e69",
        ),
        ("windows", "aarch64") => (
            "win-cpu-arm64.zip",
            "d27564c754478d2832789dfcebfc5ace018e36a224c41d810b7cbc1ba8243ec0",
        ),
        ("linux", "x86_64") => (
            "ubuntu-x64.tar.gz",
            "0bc1f091e8916102b6d8f2cf944233a620e90a0f856c72d0ce41150c65c2e72e",
        ),
        ("linux", "aarch64") => (
            "ubuntu-vulkan-arm64.tar.gz",
            "3f8ae812a58ac92e5a596ca9fbc988f52854d147c5a7fe1264dddc90c1d085b4",
        ),
        ("macos", "aarch64") => (
            "macos-arm64.tar.gz",
            "82b00abc740160e1b9980e6cc79c117345fa34af058c80e6c0a69aa8ddccde75",
        ),
        ("macos", "x86_64") => (
            "macos-x64.tar.gz",
            "25320d529077ef5a3d16e7b5da26438f221d88c8c0930a32b0c79457f5eede56",
        ),
        _ => bail!("Supply a compatible llama-server executable in Models"),
    };
    install_package(root, dl, platform, hash, RELEASE)
}

pub fn inference(root: &Path, dl: &Transfer) -> Result<PathBuf> {
    let spec = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Some((
            "win-vulkan-x64.zip",
            "e8d18c6e4210cca87e7307c2ea78363ac8d158e4e1397358ec96ab70b53a0d5e",
        )),
        ("windows", "aarch64") => Some((
            "win-vulkan-arm64.zip",
            "62cd50089cffdd825524a91c5a8819041eb75d8e2beacd6eca68194dba50574f",
        )),
        ("linux", "x86_64") => Some((
            "ubuntu-vulkan-x64.tar.gz",
            "19b60f00395a3f4954e46a5037695bc1d843404fc9d3124f82a612ecd8fbe9f0",
        )),
        _ => None,
    };
    if let Some((platform, hash)) = spec {
        if let Ok(exe) = install_package(root, dl, platform, hash, &format!("{RELEASE}-vulkan"))
            && crate::model_device::available(&exe).is_ok_and(|devices| !devices.is_empty())
        {
            return Ok(exe);
        }
        dl.token.check()?;
    }
    llama(root, dl)
}

pub fn installed(root: &Path) -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "llama-server.exe"
    } else {
        "llama-server"
    };
    let base = root.join("runtime");
    executable(&base.join(format!("{RELEASE}-vulkan")), name)
        .or_else(|| executable(&base.join(RELEASE), name))
}

fn install_package(
    root: &Path,
    dl: &Transfer,
    platform: &str,
    hash: &str,
    label: &str,
) -> Result<PathBuf> {
    let name = if cfg!(windows) {
        "llama-server.exe"
    } else {
        "llama-server"
    };
    let base = root.join("runtime");
    fs::create_dir_all(&base)?;
    let dest = base.join(label);
    if let Some(p) = executable(&dest, name) {
        return Ok(p);
    }
    let temp = tempfile::tempdir_in(&base)?;
    let github = "https://github.com/ggml-org/llama.cpp/releases/download";
    let url = format!("{github}/{RELEASE}/llama-{RELEASE}-bin-{platform}");
    let archive = temp.path().join("archive");
    dl.jobs.status.lock().download = Some(("Downloading inference runtime".into(), 0.0));
    dl.file(
        &url,
        &archive,
        Some(hash),
        0,
        (0, 0),
        "Downloading inference runtime",
    )?;
    let unpacked = temp.path().join("runtime");
    fs::create_dir(&unpacked)?;
    extract(&archive, &unpacked, platform.ends_with(".zip"))?;
    ensure!(
        executable(&unpacked, name).is_some(),
        "Archive is missing llama-server"
    );
    dl.token.check()?;
    fs::rename(unpacked, &dest)?;
    executable(&dest, name).context("Runtime unavailable after install")
}
