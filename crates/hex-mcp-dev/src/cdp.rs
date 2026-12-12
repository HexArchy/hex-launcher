//! Minimal Chrome DevTools Protocol client over a plain websocket (WebView2 serves it with --remote-debugging-port).
//!
//! Self-contained on purpose (serde_json + tungstenite only): the hex-e2e crate has the same client, and the two are meant to be
//! unified into one shared module later. Keep the public API (`Cdp::connect/call/eval/pump/take_console/screenshot`) aligned.
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};
use tungstenite::{stream::MaybeTlsStream, Message, WebSocket};

pub type Res<T> = Result<T, Box<dyn std::error::Error>>;

/// Tiny HTTP GET against the DevTools endpoint (only `/json/*`), loopback only. Reads exactly Content-Length bytes.
pub fn http_get(port: u16, path: &str) -> Res<String> {
    use std::io::BufRead;
    let mut s = TcpStream::connect(("127.0.0.1", port))?;
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    write!(s, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n")?;
    let mut r = std::io::BufReader::new(s);
    let mut len = None;
    loop {
        let mut line = String::new();
        if r.read_line(&mut line)? == 0 || line == "\r\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                len = v.trim().parse::<usize>().ok();
            }
        }
    }
    let mut body = Vec::new();
    match len {
        Some(n) if n <= 8 * 1024 * 1024 => {
            body.resize(n, 0);
            r.read_exact(&mut body)?;
        }
        Some(_) => return Err("DevTools answer too large".into()),
        None => {
            r.take(8 * 1024 * 1024).read_to_end(&mut body)?;
        }
    }
    Ok(String::from_utf8_lossy(&body).into_owned())
}

pub struct Cdp {
    ws: WebSocket<MaybeTlsStream<TcpStream>>,
    next: u64,
    /// console errors and uncaught exceptions seen since the last `take_console`
    console: Vec<String>,
}

impl Cdp {
    /// Waits (up to `timeout`) for the app's page target, then connects to it. Loopback only.
    pub fn connect(port: u16, timeout: Duration) -> Res<Cdp> {
        let t0 = Instant::now();
        loop {
            if let Ok(body) = http_get(port, "/json/list") {
                if let Ok(Value::Array(list)) = serde_json::from_str::<Value>(&body) {
                    let page = list
                        .iter()
                        .find(|t| t["type"] == "page" && t["webSocketDebuggerUrl"].is_string() && t["url"].as_str().is_some_and(|u| u.starts_with("http")));
                    if let Some(t) = page {
                        let url = t["webSocketDebuggerUrl"].as_str().unwrap_or_default().to_string();
                        if !url.starts_with(&format!("ws://127.0.0.1:{port}/")) && !url.starts_with(&format!("ws://localhost:{port}/")) {
                            return Err("DevTools target is not on loopback".into());
                        }
                        let (ws, _) = tungstenite::connect(url.as_str())?;
                        if let MaybeTlsStream::Plain(s) = ws.get_ref() {
                            s.set_read_timeout(Some(Duration::from_millis(500)))?;
                        }
                        return Ok(Cdp { ws, next: 1, console: vec![] });
                    }
                }
            }
            if t0.elapsed() > timeout {
                return Err(format!("no DevTools page target on port {port} after {timeout:?}").into());
            }
            std::thread::sleep(Duration::from_millis(300));
        }
    }

    fn note(&mut self, v: &Value) {
        match v["method"].as_str() {
            Some("Runtime.exceptionThrown") => {
                let d = &v["params"]["exceptionDetails"];
                let text = d["exception"]["description"].as_str().or(d["text"].as_str()).unwrap_or("exception");
                self.console.push(format!("uncaught: {}", text.lines().next().unwrap_or(text)));
            }
            Some("Runtime.consoleAPICalled") => {
                let ty = v["params"]["type"].as_str().unwrap_or("");
                if ty == "error" || ty == "assert" {
                    let args = v["params"]["args"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .map(|x| x["value"].as_str().map(str::to_string).or_else(|| x["description"].as_str().map(str::to_string)).unwrap_or_default())
                                .collect::<Vec<_>>()
                                .join(" ")
                        })
                        .unwrap_or_default();
                    self.console.push(format!("console.{ty}: {args}"));
                }
            }
            Some("Log.entryAdded") => {
                let e = &v["params"]["entry"];
                if e["level"] == "error" {
                    self.console.push(format!("log: {} ({})", e["text"].as_str().unwrap_or(""), e["url"].as_str().unwrap_or("")));
                }
            }
            _ => {}
        }
    }

    /// Reads one frame; Ok(None) on read timeout.
    fn read_one(&mut self) -> Res<Option<Value>> {
        match self.ws.read() {
            Ok(Message::Text(t)) => Ok(Some(serde_json::from_str(t.as_str())?)),
            Ok(_) => Ok(Some(Value::Null)),
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub fn call(&mut self, method: &str, params: Value) -> Res<Value> {
        let id = self.next;
        self.next += 1;
        self.ws.send(Message::text(json!({ "id": id, "method": method, "params": params }).to_string()))?;
        let t0 = Instant::now();
        loop {
            if t0.elapsed() > Duration::from_secs(30) {
                return Err(format!("CDP {method}: no answer in 30 s").into());
            }
            let Some(v) = self.read_one()? else { continue };
            if v["id"].as_u64() == Some(id) {
                if let Some(e) = v.get("error") {
                    return Err(format!("CDP {method}: {e}").into());
                }
                return Ok(v["result"].clone());
            }
            self.note(&v);
        }
    }

    /// Evaluates JS in the page (promises are awaited) and returns the JSON value. Callers pass fixed scripts only.
    pub fn eval(&mut self, js: &str) -> Res<Value> {
        let r = self.call("Runtime.evaluate", json!({ "expression": js, "awaitPromise": true, "returnByValue": true }))?;
        if let Some(d) = r.get("exceptionDetails") {
            let msg = d["exception"]["description"].as_str().or(d["text"].as_str()).unwrap_or("exception");
            return Err(format!("page script failed: {msg}").into());
        }
        Ok(r["result"]["value"].clone())
    }

    /// Lets events arrive for `ms` (console errors are collected meanwhile).
    pub fn pump(&mut self, ms: u64) -> Res<()> {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_millis(ms) {
            if let Some(v) = self.read_one()? {
                self.note(&v);
            }
        }
        Ok(())
    }

    pub fn take_console(&mut self) -> Vec<String> {
        std::mem::take(&mut self.console)
    }

    /// PNG of the page itself (Page.captureScreenshot): never the screen.
    pub fn screenshot(&mut self) -> Res<Vec<u8>> {
        use base64::Engine;
        let r = self.call("Page.captureScreenshot", json!({ "format": "png" }))?;
        Ok(base64::engine::general_purpose::STANDARD.decode(r["data"].as_str().ok_or("no screenshot data")?)?)
    }
}
