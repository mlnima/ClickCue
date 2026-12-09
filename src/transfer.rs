use crate::jobs::{Cancel, Jobs};
use anyhow::{Result, bail, ensure};
use reqwest::{
    Client, StatusCode,
    header::{CONTENT_RANGE, RANGE},
};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Seek, Write},
    path::Path,
    time::Duration,
};

pub struct Transfer<'a> {
    pub token: &'a Cancel,
    pub jobs: &'a Jobs,
}

impl Transfer<'_> {
    pub fn file(
        &self,
        url: &str,
        path: &Path,
        hash: Option<&str>,
        size: u64,
        progress: (u64, u64),
        label: &str,
    ) -> Result<()> {
        self.token.check()?;
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        rt.block_on(async {
            tokio::select! {
                result=self.receive(url,path,hash,size,progress,label)=>result,
                _=async{while self.token.check().is_ok(){
                    tokio::time::sleep(Duration::from_millis(40)).await;
                }}=>Err(anyhow::anyhow!("Stopped"))
            }
        })
    }

    async fn receive(
        &self,
        url: &str,
        path: &Path,
        hash: Option<&str>,
        size: u64,
        progress: (u64, u64),
        label: &str,
    ) -> Result<()> {
        let http = Client::builder()
            .user_agent("ClickCue/0.1")
            .connect_timeout(Duration::from_secs(12))
            .read_timeout(Duration::from_secs(45))
            .build()?;
        let mut out = fs::File::create_new(path)?;
        let mut digest = Sha256::new();
        let mut received = 0u64;
        for attempt in 0..3 {
            let mut request = http.get(url);
            if received > 0 {
                request = request.header(RANGE, format!("bytes={received}-"));
            }
            let mut response = match request.send().await.and_then(|r| r.error_for_status()) {
                Ok(r) => r,
                Err(e) if attempt < 2 && e.status().is_none_or(|s| s.is_server_error()) => {
                    tokio::time::sleep(Duration::from_millis(300)).await;
                    continue;
                }
                Err(e) => return Err(e.without_url().into()),
            };
            let resumed = response.status() == StatusCode::PARTIAL_CONTENT;
            if resumed {
                let range = response
                    .headers()
                    .get(CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                ensure!(
                    range.starts_with(&format!("bytes {received}-")),
                    "Unexpected download range"
                );
            } else if received > 0 {
                out.set_len(0)?;
                out.rewind()?;
                received = 0;
                digest = Sha256::new();
            }
            let expected = if size == 0 {
                response.content_length().unwrap_or(0) + received
            } else {
                size
            };
            let (prior, total) = progress;
            let total = if total == 0 { expected } else { total };
            loop {
                match response.chunk().await {
                    Ok(Some(chunk)) => {
                        received += chunk.len() as u64;
                        ensure!(
                            expected == 0 || received <= expected,
                            "File exceeds repository metadata"
                        );
                        out.write_all(&chunk)?;
                        digest.update(&chunk);
                        let pct = if total == 0 {
                            0.0
                        } else {
                            100.0 * (prior + received) as f64 / total as f64
                        };
                        self.jobs.status.lock().download = Some((label.into(), pct.min(100.0)));
                    }
                    Ok(None) if expected == 0 || received == expected => {
                        if let Some(sha) = hash {
                            ensure!(
                                format!("{:x}", digest.finalize()) == sha,
                                "Checksum mismatch"
                            );
                        }
                        out.sync_all()?;
                        return self.token.check();
                    }
                    Ok(None) => break,
                    Err(_) if attempt < 2 => break,
                    Err(e) => return Err(e.without_url().into()),
                }
            }
        }
        bail!("Download interrupted. Start again to retry.")
    }
}
