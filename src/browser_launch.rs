use crate::{
    download::client, jobs::Cancel, model::Process, runtime, settings::Browser, state::Shared,
    transfer::Transfer, watchdog::hidden,
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::{
    fs,
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use url::Url;

pub fn local(url: &Url) -> Result<()> {
    ensure!(
        matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
            && url.username().is_empty()
            && url.password().is_none(),
        "CDP must use a loopback endpoint"
    );
    Ok(())
}

pub struct Launch {
    pub endpoint: String,
    _child: Option<Process>,
    _temp: Option<tempfile::TempDir>,
}

fn system_browser() -> Option<PathBuf> {
    let names = if cfg!(windows) {
        vec![
            ("PROGRAMFILES(X86)", "Microsoft/Edge/Application/msedge.exe"),
            ("PROGRAMFILES", "Google/Chrome/Application/chrome.exe"),
            ("LOCALAPPDATA", "Google/Chrome/Application/chrome.exe"),
        ]
    } else if cfg!(target_os = "macos") {
        vec![
            (
                "",
                "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            ),
            (
                "",
                "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            ),
            ("", "/Applications/Chromium.app/Contents/MacOS/Chromium"),
        ]
    } else {
        vec![
            ("", "/usr/bin/chromium"),
            ("", "/usr/bin/chromium-browser"),
            ("", "/usr/bin/google-chrome"),
        ]
    };
    names
        .into_iter()
        .map(|(env, p)| PathBuf::from(std::env::var_os(env).unwrap_or_default()).join(p))
        .find(|p| p.is_file())
}

fn provision(state: &Shared, token: &Cancel) -> Result<PathBuf> {
    let (platform, name) = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", _) => ("win64", "chrome.exe"),
        ("linux", "x86_64") => ("linux64", "chrome"),
        ("macos", "aarch64") => ("mac-arm64", "Google Chrome for Testing"),
        ("macos", "x86_64") => ("mac-x64", "Google Chrome for Testing"),
        _ => bail!("Set the installed Chromium executable for this platform"),
    };
    let dest = state.root.join("chromium");
    if let Some(p) = runtime::executable(&dest, name) {
        return Ok(p);
    }
    let url = concat!(
        "https://googlechromelabs.github.io/chrome-for-testing/",
        "last-known-good-versions-with-downloads.json"
    );
    let feed: Value = client()?.get(url).send()?.error_for_status()?.json()?;
    let list = feed["channels"]["Stable"]["downloads"]["chrome"]
        .as_array()
        .context("Missing Chrome release")?;
    let file = list
        .iter()
        .find(|f| f["platform"] == platform)
        .and_then(|f| f["url"].as_str())
        .context("Chrome for Testing unavailable")?;
    let tmp = tempfile::tempdir_in(&state.root)?;
    let zip = tmp.path().join("chrome.zip");
    Transfer {
        token,
        jobs: &state.jobs,
    }
    .file(file, &zip, None, 0, (0, 0), "Downloading Chromium")?;
    let files = tmp.path().join("browser");
    runtime::extract(&zip, &files, true)?;
    token.check()?;
    ensure!(
        runtime::executable(&files, name).is_some(),
        "Browser archive incomplete"
    );
    fs::rename(files, &dest)?;
    state.jobs.status.lock().download = None;
    runtime::executable(&dest, name).context("Chromium executable unavailable")
}

pub fn launch(state: &Shared, b: &Browser, token: &Cancel) -> Result<Launch> {
    if !b.cdp_endpoint.is_empty() {
        let url = Url::parse(&b.cdp_endpoint)?;
        local(&url)?;
        ensure!(
            url.scheme() == "http",
            "Use the loopback HTTP CDP discovery URL"
        );
        return Ok(Launch {
            endpoint: b.cdp_endpoint.trim_end_matches('/').into(),
            _child: None,
            _temp: None,
        });
    }
    let exe = if !b.executable_path.is_empty() {
        PathBuf::from(&b.executable_path)
    } else if let Some(p) = system_browser() {
        p
    } else {
        provision(state, token)?
    };
    let temp = if b.profile_mode == "isolated" {
        Some(tempfile::tempdir_in(&state.root)?)
    } else {
        None
    };
    let profile = if let Some(t) = &temp {
        t.path().to_owned()
    } else if b.user_data_dir.is_empty() {
        state.root.join("browser-profile")
    } else {
        PathBuf::from(&b.user_data_dir)
    };
    fs::create_dir_all(&profile)?;
    let port = TcpListener::bind(("127.0.0.1", 0))?.local_addr()?.port();
    let mut cmd = Command::new(&exe);
    let ext = state.root.join("tab-group");
    fs::create_dir_all(&ext)?;
    fs::write(
        ext.join("manifest.json"),
        include_str!("../browser-group/manifest.json"),
    )?;
    fs::write(
        ext.join("group.js"),
        include_str!("../browser-group/group.js"),
    )?;
    cmd.args(&b.extra_args)
        .arg(format!("--load-extension={}", ext.display()))
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(format!("--remote-debugging-port={port}"))
        .arg("--remote-debugging-address=127.0.0.1")
        .args(["--no-first-run", "--no-default-browser-check"]);
    if !b.profile_directory.is_empty() {
        ensure!(
            Path::new(&b.profile_directory).components().count() == 1,
            "Invalid profile name"
        );
        cmd.arg(format!("--profile-directory={}", b.profile_directory));
    }
    if b.headless {
        cmd.args([
            "--headless=new",
            "--disable-renderer-backgrounding",
            "--disable-backgrounding-occluded-windows",
            "--disable-background-timer-throttling",
        ]);
    }
    let mut child = Process(
        hidden(&mut cmd)
            .arg("about:blank")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| format!("Opening {}", exe.display()))?,
    );
    let endpoint = format!("http://127.0.0.1:{port}");
    let http = reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(Duration::from_millis(300))
        .build()?;
    let start = Instant::now();
    loop {
        token.check()?;
        if http
            .get(format!("{endpoint}/json/version"))
            .send()
            .is_ok_and(|r| r.status().is_success())
        {
            break;
        }
        ensure!(
            child.0.try_wait()?.is_none(),
            "Browser did not open a debugging session. \
            Use a dedicated profile or attach its enabled CDP endpoint"
        );
        ensure!(
            start.elapsed() < Duration::from_millis(b.timeout_ms),
            "Browser startup timed out"
        );
        token.wait(80)?;
    }
    Ok(Launch {
        endpoint,
        _child: Some(child),
        _temp: temp,
    })
}
