//! Chrome DevTools Protocol client over a plain websocket (WebView2 exposes it with --remote-debugging-port).
//! Same approach as `hex-e2e/src/cdp.rs`, extended with an event queue (Tracing, Performance) and stream reads.
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};
use tungstenite::{stream::MaybeTlsStream, Message, WebSocket};

pub type Res<T> = Result<T, Box<dyn std::error::Error>>;

/// Tiny HTTP GET (the DevTools HTTP endpoint only serves /json/*).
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
        Some(n) => {
            body.resize(n, 0);
            r.read_exact(&mut body)?;
        }
        None => {
            r.read_to_end(&mut body)?;
        }
    }
    Ok(String::from_utf8_lossy(&body).into_owned())
}

pub struct Cdp {
    ws: WebSocket<MaybeTlsStream<TcpStream>>,
    next: u64,
    /// events whose method starts with one of `keep` (everything else is dropped)
    events: Vec<Value>,
    pub keep: Vec<String>,
    console: Vec<String>,
    pub page_url: String,
}

impl Cdp {
    /// Is a page target there yet (the app's webview)?
    pub fn page_target(port: u16) -> Option<(String, String)> {
        let body = http_get(port, "/json/list").ok()?;
        let Ok(Value::Array(list)) = serde_json::from_str::<Value>(&body) else { return None };
        let t =
            list.iter().find(|t| t["type"] == "page" && t["webSocketDebuggerUrl"].is_string() && t["url"].as_str().is_some_and(|u| u.starts_with("http")))?;
        Some((t["webSocketDebuggerUrl"].as_str()?.to_string(), t["url"].as_str()?.to_string()))
    }

    pub fn connect(port: u16, timeout: Duration) -> Res<Cdp> {
        let t0 = Instant::now();
        loop {
            if let Some((url, page_url)) = Self::page_target(port) {
                let (ws, _) = tungstenite::connect(url.as_str())?;
                if let MaybeTlsStream::Plain(s) = ws.get_ref() {
                    s.set_read_timeout(Some(Duration::from_millis(500)))?;
                }
                return Ok(Cdp { ws, next: 1, events: vec![], keep: vec![], console: vec![], page_url });
            }
            if t0.elapsed() > timeout {
                return Err(format!("no DevTools page target on port {port} after {timeout:?}").into());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn note(&mut self, v: Value) {
        let m = v["method"].as_str().unwrap_or("");
        if m == "Runtime.exceptionThrown" {
            let d = &v["params"]["exceptionDetails"];
            self.console.push(format!(
                "uncaught: {}",
                d["exception"]["description"].as_str().or(d["text"].as_str()).unwrap_or("exception").lines().next().unwrap_or("")
            ));
        } else if m == "Runtime.consoleAPICalled" && v["params"]["type"] == "error" {
            let a = v["params"]["args"]
                .as_array()
                .map(|a| a.iter().map(|x| x["value"].as_str().or(x["description"].as_str()).unwrap_or("").to_string()).collect::<Vec<_>>().join(" "))
                .unwrap_or_default();
            self.console.push(format!("console.error: {a}"));
        } else if self.keep.iter().any(|k| m.starts_with(k.as_str())) {
            self.events.push(v);
        }
    }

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
            if t0.elapsed() > Duration::from_secs(120) {
                return Err(format!("CDP {method}: no answer in 120 s").into());
            }
            let Some(v) = self.read_one()? else { continue };
            if v["id"].as_u64() == Some(id) {
                if let Some(e) = v.get("error") {
                    return Err(format!("CDP {method}: {e}").into());
                }
                return Ok(v["result"].clone());
            }
            self.note(v);
        }
    }

    /// Evaluates JS in the page (promises are awaited) and returns the JSON value.
    pub fn eval(&mut self, js: &str) -> Res<Value> {
        let r = self.call("Runtime.evaluate", json!({ "expression": js, "awaitPromise": true, "returnByValue": true }))?;
        if let Some(d) = r.get("exceptionDetails") {
            let msg = d["exception"]["description"].as_str().or(d["text"].as_str()).unwrap_or("exception");
            return Err(format!("page script failed: {msg}").into());
        }
        Ok(r["result"]["value"].clone())
    }

    /// Sleeps `ms`, reading events meanwhile.
    pub fn pump(&mut self, ms: u64) -> Res<()> {
        let t0 = Instant::now();
        let total = Duration::from_millis(ms);
        while t0.elapsed() < total {
            let left = total.saturating_sub(t0.elapsed()).clamp(Duration::from_millis(1), Duration::from_millis(250));
            if let MaybeTlsStream::Plain(s) = self.ws.get_ref() {
                s.set_read_timeout(Some(left))?;
            }
            if let Some(v) = self.read_one()? {
                self.note(v);
            }
        }
        if let MaybeTlsStream::Plain(s) = self.ws.get_ref() {
            s.set_read_timeout(Some(Duration::from_millis(500)))?;
        }
        Ok(())
    }

    /// Waits for an event of `method` (kept events only), up to `timeout`.
    pub fn wait_event(&mut self, method: &str, timeout: Duration) -> Res<Option<Value>> {
        let t0 = Instant::now();
        loop {
            if let Some(i) = self.events.iter().position(|e| e["method"] == method) {
                return Ok(Some(self.events.remove(i)));
            }
            if t0.elapsed() > timeout {
                return Ok(None);
            }
            self.pump(50)?;
        }
    }

    pub fn take_console(&mut self) -> Vec<String> {
        std::mem::take(&mut self.console)
    }

    /// Reads a whole IO stream (trace output) as text.
    pub fn read_stream(&mut self, handle: &str) -> Res<String> {
        let mut out = String::new();
        loop {
            let r = self.call("IO.read", json!({ "handle": handle, "size": 4_000_000 }))?;
            out.push_str(r["data"].as_str().unwrap_or(""));
            if r["eof"].as_bool().unwrap_or(true) {
                break;
            }
        }
        let _ = self.call("IO.close", json!({ "handle": handle }));
        Ok(out)
    }
}
