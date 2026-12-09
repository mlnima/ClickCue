use crate::browser_launch::local;
use crate::jobs::Cancel;
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    net::{TcpStream, ToSocketAddrs},
    time::{Duration, Instant},
};
use tungstenite::{Message, WebSocket};
use url::Url;

pub struct Cdp {
    ws: WebSocket<TcpStream>,
    next: u64,
    timeout: Duration,
}
impl Cdp {
    pub fn open(address: &str, timeout: Duration) -> Result<Self> {
        let url = Url::parse(address)?;
        local(&url)?;
        ensure!(url.scheme() == "ws", "Use a local browser websocket");
        let host = url
            .host_str()
            .context("Missing CDP hostname")?
            .trim_matches(['[', ']']);
        let port = url.port_or_known_default().context("Missing CDP port")?;
        let addr = (host, port)
            .to_socket_addrs()?
            .find(|a| a.ip().is_loopback())
            .context("Nonlocal CDP")?;
        let stream = TcpStream::connect_timeout(&addr, timeout)?;
        stream.set_read_timeout(Some(timeout))?;
        stream.set_write_timeout(Some(timeout))?;
        let (ws, _) = tungstenite::client(address, stream).map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(Self {
            ws,
            next: 0,
            timeout,
        })
    }
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        self.send(method, params, None)
    }

    pub fn send(&mut self, method: &str, params: Value, token: Option<&Cancel>) -> Result<Value> {
        self.next += 1;
        let msg = json!({"id":self.next,"method":method,"params":params}).to_string();
        let write = || -> Result<()> { Ok(self.ws.send(Message::Text(msg.into()))?) };
        match token {
            Some(token) => token.dispatch(write)?,
            None => write()?,
        }
        let start = Instant::now();
        loop {
            ensure!(start.elapsed() < self.timeout, "Browser action timed out");
            let msg = self
                .ws
                .read()
                .with_context(|| format!("Waiting for browser {method}"))?;
            if !msg.is_text() {
                continue;
            }
            let v: Value = serde_json::from_str(msg.to_text()?)?;
            if v["id"].as_u64() != Some(self.next) {
                continue;
            }
            if !v["error"].is_null() {
                bail!("Browser {method}: {}", v["error"]["message"]);
            }
            return Ok(v["result"].clone());
        }
    }
    pub fn eval(&mut self, js: &str, token: Option<&Cancel>) -> Result<Value> {
        let v = self.send(
            "Runtime.evaluate",
            json!({"expression":js,"returnByValue":true}),
            token,
        )?;
        ensure!(
            v["exceptionDetails"].is_null(),
            "The page observation was interrupted"
        );
        Ok(v["result"]["value"].clone())
    }
}
