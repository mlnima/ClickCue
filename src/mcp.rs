use crate::{protocol, settings::Mcp, state::Shared, storage};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{BufRead, Read, Write},
    net::IpAddr,
    path::Path,
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};
use subtle::ConstantTimeEq;
use tiny_http::{Header, Method, Request, Response, Server, SslConfig};

pub fn validate(m: &Mcp) -> Result<()> {
    if m.https {
        ensure!(m.port.is_some_and(|p| p != 0), "Set an HTTPS port");
        m.host
            .parse::<IpAddr>()
            .context("Enter a local IP address to bind")?;
        ensure!(
            m.auth_key.len() >= 16 && m.auth_key.bytes().all(|b| b.is_ascii_graphic()),
            "Use an authentication key of at least 16 printable characters"
        );
        ensure!(
            m.cert_path.is_empty() == m.key_path.is_empty(),
            "Supply both certificate and key paths"
        );
    }
    Ok(())
}

#[derive(Default)]
pub struct Servers {
    active: Vec<(Arc<Server>, Arc<AtomicBool>)>,
}
impl Drop for Servers {
    fn drop(&mut self) {
        self.stop();
    }
}
impl Servers {
    pub fn stop(&mut self) {
        for (s, on) in self.active.drain(..) {
            on.store(false, Ordering::SeqCst);
            s.unblock();
        }
    }
    fn listen(&mut self, s: Server, key: String, state: &Shared) {
        let s = Arc::new(s);
        let on = Arc::new(AtomicBool::new(true));
        self.active.push((s.clone(), on.clone()));
        let weak = Arc::downgrade(state);
        let workers = Arc::new(AtomicUsize::new(0));
        std::thread::spawn(move || {
            while on.load(Ordering::SeqCst) {
                let Ok(Some(req)) = s.recv_timeout(Duration::from_millis(150)) else {
                    continue;
                };
                if workers.fetch_add(1, Ordering::SeqCst) >= 8 {
                    workers.fetch_sub(1, Ordering::SeqCst);
                    reply(req, 429, "Busy");
                    continue;
                }
                let (w, k, state, active) =
                    (workers.clone(), key.clone(), weak.clone(), on.clone());
                std::thread::spawn(move || {
                    if active.load(Ordering::SeqCst) {
                        serve(req, &k, &state);
                    }
                    w.fetch_sub(1, Ordering::SeqCst);
                });
            }
        });
    }
}
#[derive(Serialize, Deserialize)]
struct Bridge {
    url: String,
    key: String,
}

fn tls(root: &Path, m: &Mcp) -> Result<SslConfig> {
    if !m.cert_path.is_empty() {
        return Ok(SslConfig {
            certificate: fs::read(&m.cert_path)?,
            private_key: fs::read(&m.key_path)?,
        });
    }
    let path = root.join("tls.json");
    #[derive(Serialize, Deserialize)]
    struct Identity {
        host: String,
        cert: String,
        key: String,
    }
    let host = public_host(m);
    let prev = if path.is_file() {
        Some(storage::load::<Identity>(&path)?)
    } else {
        None
    };
    let identity = if let Some(i) = prev.filter(|i| i.host == host) {
        i
    } else {
        let cert = rcgen::generate_simple_self_signed(vec![host.clone(), "localhost".into()])?;
        let i = Identity {
            host,
            cert: cert.cert.pem(),
            key: cert.key_pair.serialize_pem(),
        };
        storage::save(&path, &i)?;
        i
    };
    fs::write(root.join("clickcue-ca.pem"), &identity.cert)?;
    Ok(SslConfig {
        certificate: identity.cert.into_bytes(),
        private_key: identity.key.into_bytes(),
    })
}
pub fn public_host(m: &Mcp) -> String {
    if m.host.parse::<IpAddr>().is_ok_and(|ip| ip.is_unspecified())
        && let Ok(s) = std::net::UdpSocket::bind("0.0.0.0:0")
        && s.connect("192.0.2.1:9").is_ok()
        && let Ok(a) = s.local_addr()
    {
        return a.ip().to_string();
    }
    m.host.clone()
}
pub fn configure(state: &Shared, m: &Mcp) -> Result<()> {
    validate(m)?;
    let mut servers = state.servers.lock();
    servers.stop();
    let path = state.root.join("bridge.json");
    if path.try_exists()? {
        fs::remove_file(&path)?;
    }
    let mut next = Servers::default();
    if m.https {
        let config = tls(&state.root, m)?;
        let addr = (m.host.parse::<IpAddr>()?, m.port.unwrap());
        let s = std::panic::catch_unwind(|| Server::https(addr, config))
            .map_err(|_| anyhow::anyhow!("Invalid PEM certificate or unencrypted private key"))?
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        next.listen(s, m.auth_key.clone(), state);
    }
    if m.stdio {
        let s = Server::http("127.0.0.1:0").map_err(|e| anyhow::anyhow!("{e}"))?;
        let b = Bridge {
            url: format!("http://{}/mcp", s.server_addr()),
            key: uuid::Uuid::new_v4().simple().to_string(),
        };
        storage::save(&path, &b)?;
        next.listen(s, b.key, state);
    }
    *servers = next;
    Ok(())
}

fn reply(req: Request, status: u16, msg: &str) {
    let h = Header::from_bytes("Content-Type", "application/json").unwrap();
    let _ = req.respond(
        Response::from_string(msg)
            .with_header(h)
            .with_status_code(status),
    );
}
fn serve(mut req: Request, key: &str, state: &Weak<crate::state::State>) {
    if req.url() != "/mcp" {
        return reply(req, 404, "");
    }
    if req.headers().iter().any(|h| h.field.equiv("Origin")) {
        return reply(req, 403, "");
    }
    let auth = req
        .headers()
        .iter()
        .find(|h| h.field.equiv("Authorization"))
        .and_then(|h| h.value.as_str().strip_prefix("Bearer "))
        .unwrap_or("");
    if !bool::from(Sha256::digest(auth).ct_eq(&Sha256::digest(key))) {
        return reply(req, 401, "");
    }
    if req.method() != &Method::Post {
        return reply(req, 405, "");
    }
    let mut body = vec![];
    if req.as_reader().take(262145).read_to_end(&mut body).is_err() {
        return reply(req, 400, "");
    }
    if body.len() > 262144 {
        return reply(req, 413, "");
    }
    let Ok(data) = serde_json::from_slice(&body) else {
        return reply(req, 400, "");
    };
    let Some(state) = state.upgrade() else {
        return reply(req, 503, "");
    };
    match protocol::dispatch(&state, data) {
        Some(result) => reply(req, 200, &result.to_string()),
        None => reply(req, 202, ""),
    }
}
pub fn stdio(root: &Path) -> Result<()> {
    let b: Bridge =
        storage::load(&root.join("bridge.json")).context("Open ClickCue with STDIO enabled")?;
    let http = reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(180))
        .build()?;
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let req: Value = serde_json::from_str(&line)?;
        let res = http
            .post(&b.url)
            .bearer_auth(&b.key)
            .json(&req)
            .send()?
            .error_for_status()?;
        if res.status().as_u16() != 202 {
            let value: Value = res.json()?;
            writeln!(std::io::stdout().lock(), "{value}")?;
        }
    }
    Ok(())
}
pub fn snippets(m: &Mcp) -> Result<Value> {
    let host = public_host(m);
    let host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host
    };
    let url = m.port.map(|p| format!("https://{host}:{p}/mcp"));
    Ok(
        json!({"stdio":{"mcpServers":{"clickcue":{"command":std::env::current_exe()?,
        "args":["--mcp-stdio"]}}},"https":{"mcpServers":{"clickcue":{"url":url,
        "headers":{"Authorization":format!("Bearer {}",m.auth_key)}}}}}),
    )
}
