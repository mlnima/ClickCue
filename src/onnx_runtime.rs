use crate::{runtime, transfer::Transfer};
use anyhow::{Context, Result, bail};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub fn library(root: &Path, transfer: &Transfer) -> Result<PathBuf> {
    let (asset, name, sha) = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => (
            "win-x64",
            "onnxruntime.dll",
            "d2319fddfb6ea4db99ccc4b60c85c517bcd855721f5daa6a06d40d7cb2ee2357",
        ),
        ("windows", "aarch64") => (
            "win-arm64",
            "onnxruntime.dll",
            "47dc80aa39da792271af10be5993919536a4dab0965ec1e6043ef37f1df7a693",
        ),
        ("linux", "x86_64") => (
            "linux-x64",
            "libonnxruntime.so.1.24.4",
            "3a211fbea252c1e66290658f1b735b772056149f28321e71c308942cdb54b747",
        ),
        ("linux", "aarch64") => (
            "linux-aarch64",
            "libonnxruntime.so.1.24.4",
            "866109a9248d057671a039b9d725be4bd86888e3754140e6701ec621be9d4d7e",
        ),
        ("macos", "aarch64") => (
            "osx-arm64",
            "libonnxruntime.1.24.4.dylib",
            "93787795f47e1eee369182e43ed51b9e5da0878ab0346aecf4258979b8bba989",
        ),
        _ => bail!("Supply a native ONNX runner for this architecture"),
    };
    let dest = root.join("runtime").join("ort-1.24.4");
    let parent = dest.parent().unwrap();
    if let Some(p) = runtime::executable(&dest, name) {
        return Ok(p);
    }
    fs::create_dir_all(parent)?;
    let tmp = tempfile::tempdir_in(parent)?;
    let ext = if cfg!(windows) { "zip" } else { "tgz" };
    let base = "https://github.com/microsoft/onnxruntime/releases/download/v1.24.4";
    let url = format!("{base}/onnxruntime-{asset}-1.24.4.{ext}");
    let archive = tmp.path().join("archive");
    let unpack = tmp.path().join("unpacked");
    fs::create_dir(&unpack)?;
    transfer.file(&url, &archive, Some(sha), 0, (0, 0), "ONNX Runtime")?;
    runtime::extract(&archive, &unpack, cfg!(windows))?;
    runtime::executable(&unpack, name).context("ONNX Runtime library missing")?;
    transfer.token.check()?;
    fs::rename(unpack, &dest)?;
    runtime::executable(&dest, name).context("ONNX Runtime installation incomplete")
}
