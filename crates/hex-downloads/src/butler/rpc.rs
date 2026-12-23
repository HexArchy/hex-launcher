//! JSON-RPC 2.0 with butler: one JSON object per line over a local TCP connection.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// Longest message accepted (a big library page is well below that).
const MAX_LINE: u64 = 32 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    /// Butler is not there, was changed, or did not start.
    Tool,
    /// The connection ended.
    Gone,
    Timeout,
    /// Butler's own answer. The text is for people who read logs; it is not shown and not written down.
    Refused {
        code: i64,
        message: String,
    },
}

pub type Answer = Result<Value, Fault>;

/// Everything butler sends without being asked. Called on the reading thread, so it must be quick.
pub trait Events: Send + Sync {
    fn notice(&self, method: &str, params: &Value);
}

/// Butler asks for a decision (a licence, which program of the game to run) and waits for the answer.
#[derive(Debug)]
pub struct Request {
    pub id: i64,
    pub method: String,
    pub params: Value,
}

pub struct Rpc {
    out: Mutex<TcpStream>,
    waiting: Mutex<HashMap<i64, Sender<Answer>>>,
    /// Who takes butler's questions now. Nobody: they are refused.
    asks: Mutex<Option<Sender<Request>>>,
    next: AtomicI64,
    alive: AtomicBool,
}

impl Rpc {
    pub fn connect(addr: SocketAddr, secret: &str, events: Arc<dyn Events>) -> Result<Arc<Rpc>, Fault> {
        let s = TcpStream::connect_timeout(&addr, Duration::from_secs(5)).map_err(|_| Fault::Gone)?;
        let _ = s.set_nodelay(true);
        let _ = s.set_write_timeout(Some(Duration::from_secs(10)));
        let input = s.try_clone().map_err(|_| Fault::Gone)?;
        let rpc = Arc::new(Rpc { out: Mutex::new(s), waiting: Mutex::default(), asks: Mutex::default(), next: 1.into(), alive: true.into() });
        let me = rpc.clone();
        std::thread::Builder::new().name("hex-butler-in".into()).spawn(move || me.read(input, &*events)).map_err(|_| Fault::Gone)?;
        rpc.call("Meta.Authenticate", json!({ "secret": secret }), Duration::from_secs(10))?;
        Ok(rpc)
    }

    pub fn alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    fn read(&self, input: TcpStream, events: &dyn Events) {
        let mut r = BufReader::new(input);
        let mut line = String::new();
        loop {
            line.clear();
            match (&mut r).take(MAX_LINE).read_line(&mut line) {
                Ok(n) if n > 0 && line.ends_with('\n') => {}
                _ => break,
            }
            let Ok(mut m) = serde_json::from_str::<Value>(&line) else { continue };
            let id = m["id"].as_i64();
            match (m["method"].as_str().map(str::to_string), id) {
                (Some(method), None) => events.notice(&method, &m["params"]),
                (Some(method), Some(id)) => {
                    let to = self.asks.lock().unwrap_or_else(PoisonError::into_inner).clone();
                    let r = Request { id, method, params: m["params"].take() };
                    if to.is_none_or(|to| to.send(r).is_err()) {
                        let _ = self.refuse(id);
                    }
                }
                (None, Some(id)) => {
                    let to = self.waiting.lock().unwrap_or_else(PoisonError::into_inner).remove(&id);
                    if let Some(to) = to {
                        let e = &m["error"];
                        let answer = if e.is_null() {
                            Ok(m["result"].take())
                        } else {
                            Err(Fault::Refused { code: e["code"].as_i64().unwrap_or(0), message: e["message"].as_str().unwrap_or("").into() })
                        };
                        let _ = to.send(answer);
                    }
                }
                _ => {}
            }
        }
        self.alive.store(false, Ordering::SeqCst);
        // drops the senders: whoever waits gets `Gone`
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner).clear();
        self.deaf();
    }

    fn write(&self, m: &Value) -> Result<(), Fault> {
        let mut out = self.out.lock().unwrap_or_else(PoisonError::into_inner);
        out.write_all(format!("{m}\n").as_bytes()).map_err(|_| Fault::Gone)
    }

    /// Butler's questions go here from now on; whoever listens answers each of them.
    pub fn listen(&self) -> Receiver<Request> {
        let (tx, rx) = channel();
        *self.asks.lock().unwrap_or_else(PoisonError::into_inner) = Some(tx);
        rx
    }
    pub fn deaf(&self) {
        *self.asks.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
    pub fn reply(&self, id: i64, result: Value) -> Result<(), Fault> {
        self.write(&json!({ "jsonrpc": "2.0", "id": id, "result": result }))
    }
    pub fn refuse(&self, id: i64) -> Result<(), Fault> {
        self.write(&json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": "not supported" } }))
    }

    /// For calls that last (`Downloads.Drive`).
    pub fn start(&self, method: &str, params: Value) -> Result<Receiver<Answer>, Fault> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = channel();
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner).insert(id, tx);
        let sent = self.write(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        if sent.is_err() || !self.alive() {
            self.waiting.lock().unwrap_or_else(PoisonError::into_inner).remove(&id);
            return Err(Fault::Gone);
        }
        Ok(rx)
    }

    pub fn call(&self, method: &str, params: Value, timeout: Duration) -> Answer {
        use std::sync::mpsc::RecvTimeoutError as E;
        match self.start(method, params)?.recv_timeout(timeout) {
            Ok(a) => a,
            Err(E::Timeout) => Err(Fault::Timeout),
            Err(E::Disconnected) => Err(Fault::Gone),
        }
    }

    /// Ends the connection; the reading thread stops with it.
    pub fn close(&self) {
        let _ = self.out.lock().unwrap_or_else(PoisonError::into_inner).shutdown(std::net::Shutdown::Both);
    }
}
