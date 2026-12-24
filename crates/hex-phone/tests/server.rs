//! The server from outside, on 127.0.0.1 only: what a phone does, and what each attacker of docs/phone.md would try.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use hex_phone::crypto::{client, code_key, Key, SessionKeys, PAIR_ID};
use hex_phone::{Action, Backend, Field, GameCard, Limits, Link, Phone, Playing, PowerCan, Step, Ui, Volume};
use hex_platform::lan::{LanKind, LanNet};
use hex_platform::secret::{KeySealer, MemoryStore};
use hex_platform::Sealer;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Fake {
    ui: Mutex<Ui>,
    game: AtomicBool,
    did: Mutex<Vec<String>>,
    link: Mutex<Option<Link>>,
}
impl Fake {
    fn log(&self, s: String) -> bool {
        self.did.lock().unwrap().push(s);
        true
    }
    fn took(&self) -> Vec<String> {
        std::mem::take(&mut self.did.lock().unwrap())
    }
    fn on(&self, screen: &str, overlay: &str, layer: &str) {
        let field = Some(Field { id: 7, value: "sk-secret".into(), max: 10, ..Field::default() });
        *self.ui.lock().unwrap() = Ui { front: true, screen: screen.into(), overlay: overlay.into(), layer: layer.into(), field, ..Ui::default() };
    }
}
impl Backend for Fake {
    fn ui(&self) -> Ui {
        self.ui.lock().unwrap().clone()
    }
    fn lang(&self) -> String {
        "en".into()
    }
    fn game_active(&self) -> bool {
        self.game.load(Ordering::SeqCst)
    }
    fn playing(&self) -> Vec<Playing> {
        Vec::new()
    }
    fn games(&self, _: &str, _: bool, _: usize, _: usize) -> (usize, Vec<GameCard>) {
        (1, self.game("steam:1").into_iter().collect())
    }
    fn game(&self, id: &str) -> Option<GameCard> {
        ["steam:1", "steam:2"].contains(&id).then(|| GameCard { id: id.into(), title: "One".into(), installed: id == "steam:1", ..GameCard::default() })
    }
    fn picture(&self, id: &str, _: bool) -> Option<(&'static str, Vec<u8>)> {
        self.game(id).map(|_| ("image/png", vec![5; 100_000]))
    }
    fn link(&self) -> Option<Link> {
        self.link.lock().unwrap().clone()
    }
    fn volume(&self) -> Option<Volume> {
        Some(Volume { level: 40, muted: false })
    }
    fn power(&self) -> PowerCan {
        PowerCan { sleep: true, shutdown: true }
    }
    fn step(&self, s: Step, _: &Ui) {
        self.log(format!("{s:?}"));
    }
    fn text(&self, f: u64, t: &str, done: bool) {
        self.log(format!("text {f} {t} {done}"));
    }
    fn play(&self, id: &str) -> bool {
        self.log(format!("play {id}"))
    }
    fn set_volume(&self, v: u8) -> bool {
        self.log(format!("volume {v}"))
    }
    fn set_muted(&self, m: bool) -> bool {
        self.log(format!("mute {m}"))
    }
    fn run_power(&self, a: Action, g: bool) -> bool {
        self.log(format!("{a:?} game={g}"))
    }
    fn changed(&self, _: Option<&str>) {}
    fn now(&self) -> i64 {
        1_800_000_000
    }
}

struct Rig {
    phone: Phone,
    fake: Arc<Fake>,
    addr: SocketAddr,
    dir: PathBuf,
    sealer: Arc<dyn Sealer>,
}
impl Drop for Rig {
    fn drop(&mut self) {
        self.phone.stop();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn rig_with(name: &str, limits: Limits) -> Rig {
    let dir = std::env::temp_dir().join(format!("hex-phone-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (fake, sealer): (Arc<Fake>, Arc<dyn Sealer>) = (Arc::default(), Arc::new(KeySealer::new(MemoryStore::default())));
    fake.on("home", "", "");
    let phone = Phone::new(fake.clone(), &dir.join("phone.bin"), sealer.clone(), "place", limits);
    assert!(phone.listen_on(&[LanNet::this_pc()], 0).is_empty());
    let addr = phone.addresses()[0];
    Rig { phone, fake, addr, dir, sealer }
}
fn rig(name: &str) -> Rig {
    rig_with(name, Limits { greetings: 1000, wait: Duration::from_millis(400), ..Limits::default() })
}

/// Sends the bytes as they are. (status, head, body); status 0: closed without an answer.
fn raw(addr: SocketAddr, bytes: &[u8]) -> (u16, String, Vec<u8>) {
    let mut s = TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let _ = s.write_all(bytes);
    answer(&mut s)
}
fn answer(s: &mut TcpStream) -> (u16, String, Vec<u8>) {
    let (mut all, mut b) = (Vec::new(), [0u8; 4096]);
    loop {
        if let Some(at) = all.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&all[..at]).to_string();
            let n: usize = head.lines().find_map(|l| l.strip_prefix("Content-Length: ")).unwrap().parse().unwrap();
            if all.len() >= at + 4 + n {
                return (head[9..12].parse().unwrap(), head, all[at + 4..at + 4 + n].to_vec());
            }
        }
        match s.read(&mut b) {
            Ok(n) if n > 0 => all.extend_from_slice(&b[..n]),
            _ => return (0, String::new(), Vec::new()),
        }
    }
}
fn get(addr: SocketAddr, path: &str, host: &str, more: &str) -> (u16, String, Vec<u8>) {
    raw(addr, format!("GET {path} HTTP/1.1\r\nHost: {host}\r\n{more}Connection: close\r\n\r\n").as_bytes())
}
fn post_as(addr: SocketAddr, path: &str, host: &str, origin: &str, kind: &str, body: &[u8]) -> (u16, String, Vec<u8>) {
    let mut m = format!("POST {path} HTTP/1.1\r\nHost: {host}\r\n{origin}Content-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len())
        .into_bytes();
    m.extend_from_slice(body);
    raw(addr, &m)
}
fn post(addr: SocketAddr, path: &str, body: &[u8]) -> (u16, Vec<u8>) {
    let r = post_as(addr, path, &addr.to_string(), &format!("Origin: http://{addr}\r\n"), "application/octet-stream", body);
    (r.0, r.2)
}
fn unhex(s: &str) -> [u8; 16] {
    std::array::from_fn(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap())
}

struct Client {
    addr: SocketAddr,
    id: String,
    device: Key,
    sid: [u8; 16],
    keys: SessionKeys,
    n: u64,
}
fn host_key(addr: SocketAddr) -> Vec<u8> {
    let v: Value = serde_json::from_slice(&get(addr, "/key", &addr.to_string(), "").2).unwrap();
    B64.decode(v["key"].as_str().unwrap()).unwrap()
}
fn greeting(addr: SocketAddr, id: &str, psk: &Key) -> (Vec<u8>, client::Greeting) {
    let g = client::greet(&host_key(addr), id, psk, br#"{"name":"iPhone"}"#).unwrap();
    (json!({ "id": id, "enc": B64.encode(&g.enc), "text": B64.encode(&g.sealed) }).to_string().into_bytes(), g)
}
fn enter(addr: SocketAddr, id: &str, psk: &Key) -> Result<Client, u16> {
    let (body, g) = greeting(addr, id, psk);
    let (status, answer) = post(addr, "/open", &body);
    if status != 200 {
        return Err(status);
    }
    let v: Value = serde_json::from_slice(&answer).unwrap();
    let keys = client::keys(&g.session, &unhex(v["salt"].as_str().unwrap()));
    let device = if id == PAIR_ID { g.device } else { *psk };
    Ok(Client { addr, id: v["device"].as_str().unwrap().into(), device, sid: unhex(v["sid"].as_str().unwrap()), keys, n: 0 })
}
fn pair(r: &Rig) -> Client {
    assert!(r.phone.show_code());
    let code = r.phone.view().code.unwrap().code;
    enter(r.addr, PAIR_ID, &code_key(&code)).unwrap()
}
impl Client {
    fn body(&mut self, plain: &str) -> Vec<u8> {
        self.n += 1;
        let mut b = self.sid.to_vec();
        b.extend_from_slice(&self.n.to_be_bytes());
        b.extend_from_slice(&self.keys.seal(&self.sid, self.n, plain.as_bytes()).unwrap());
        b
    }
    fn plain(&mut self, cmd: &str) -> Result<Vec<u8>, u16> {
        let b = self.body(cmd);
        let (s, a) = post(self.addr, "/m", &b);
        if s == 200 {
            Ok(self.keys.open(&self.sid, self.n, &a).expect("sealed for this question"))
        } else {
            Err(s)
        }
    }
    fn ask(&mut self, cmd: &str) -> Value {
        serde_json::from_slice(&self.plain(cmd).unwrap()).unwrap()
    }
}

#[test]
fn a_phone_pairs_steers_and_comes_back() {
    let r = rig("flow");
    let mut c = pair(&r);
    let s = c.ask(r#"{"c":"wait"}"#);
    assert_eq!((&s["zone"], &s["volume"]["level"], &s["field"]["value"]), (&json!("open"), &json!(40), &json!("sk-secret")));
    assert_eq!(c.ask(r#"{"c":"nav","d":"right"}"#), json!({"ok":true}));
    assert_eq!(c.ask(r#"{"c":"text","field":7,"v":"hello wide\nworld","done":true}"#), json!({"ok":true}));
    assert_eq!(c.ask(r#"{"c":"play","id":"steam:1"}"#), json!({"ok":true}));
    assert_eq!(c.ask(r#"{"c":"volume","v":30}"#), json!({"ok":true}));
    assert_eq!(r.fake.took(), ["Right", "text 7 hello wide true", "play steam:1", "volume 30"], "cut to the field, one line");
    let pic = c.plain(r#"{"c":"cover","id":"steam:1"}"#).unwrap();
    assert_eq!((pic[0], pic.len()), (1, 100_001));
    let v = r.phone.view();
    assert_eq!((v.devices[0].name.as_str(), v.devices[0].here, v.code.is_none()), ("iPhone", true, true));

    // a page sent from the TV: only https, whatever the app says
    let link = |url: &str| Some(Link { n: 1, what: "wiki".into(), title: "One".into(), url: url.into() });
    assert_eq!(s["link"], Value::Null);
    *r.fake.link.lock().unwrap() = link("https://one.wiki.gg/");
    assert_eq!(c.ask(r#"{"c":"wait"}"#)["link"], json!({"n":1,"what":"wiki","title":"One","url":"https://one.wiki.gg/"}));
    for bad in ["http://one.wiki.gg/", "javascript:alert(1)", "intent://x"] {
        *r.fake.link.lock().unwrap() = link(bad);
        assert_eq!(c.ask(r#"{"c":"wait"}"#)["link"], Value::Null, "{bad}");
    }

    // held open until something changes
    let known = c.ask(r#"{"c":"wait"}"#)["rev"].as_u64().unwrap();
    let phone = r.phone.clone();
    let t = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        phone.poke();
    });
    let at = Instant::now();
    assert_eq!(c.ask(&format!(r#"{{"c":"wait","rev":{known}}}"#))["rev"], known + 1);
    assert!(at.elapsed() >= Duration::from_millis(80));
    t.join().unwrap();

    // the next visit: with its own key, and the older page ends
    let mut again = enter(r.addr, &c.id, &c.device).unwrap();
    assert_eq!(c.ask(r#"{"c":"nav","d":"up"}"#), json!({"ok":true}), "not before the new one has proven itself");
    again.ask(r#"{"c":"nav","d":"up"}"#);
    assert_eq!(c.plain(r#"{"c":"nav","d":"up"}"#), Err(401));
}

#[test]
fn threat_1_a_stranger_gets_a_page_without_data() {
    let r = rig("stranger");
    let c = pair(&r);
    let host = r.addr.to_string();
    let (s, head, page) = get(r.addr, "/", &host, "");
    assert_eq!(s, 200);
    assert!(
        head.contains("Content-Security-Policy: default-src 'none'")
            && head.contains("no-store")
            && head.contains("nosniff")
            && head.contains("DENY")
            && head.contains("no-referrer")
    );
    assert!(!head.contains("Access-Control") && !head.contains("Set-Cookie") && !head.contains("Server:"));
    let key = String::from_utf8(get(r.addr, "/key", &host, "").2).unwrap();
    for secret in ["iPhone", c.id.as_str(), "steam", "One"] {
        assert!(!String::from_utf8_lossy(&page).contains(secret) && !key.contains(secret));
    }
    for p in ["/../phone.bin", "/phone.bin", "/%2e%2e/phone.bin", "/m", "/open", "/state", "http://x/"] {
        assert_eq!(get(r.addr, p, &host, "").0, 404, "{p}");
    }
    assert_eq!(enter(r.addr, "0123456789abcdef0123456789abcdef", &[1; 32]).err(), Some(403), "unknown device");
    assert_eq!(enter(r.addr, &c.id, &[1; 32]).err(), Some(403), "known device, wrong key");
    assert_eq!(post(r.addr, "/m", &[0; 200]).0, 401);
    assert_eq!(post(r.addr, "/m", b"short").0, 401);
    assert!(r.fake.took().is_empty());
}

#[test]
fn threat_2_the_code_is_short_lived_single_use_and_not_guessable() {
    let r = rig("code");
    assert_eq!(enter(r.addr, PAIR_ID, &code_key("00000000")).err(), Some(410), "none is shown");
    r.phone.show_code();
    let code = r.phone.view().code.unwrap().code;
    for _ in 0..5 {
        assert_eq!(enter(r.addr, PAIR_ID, &code_key("WRONG000")).err(), Some(403));
    }
    assert_eq!(enter(r.addr, PAIR_ID, &code_key(&code)).err(), Some(410), "dead after five tries, for the right one too");
    assert!(r.phone.view().code.is_none());

    r.phone.show_code();
    let code = r.phone.view().code.unwrap().code;
    r.phone.hide_code();
    assert_eq!(enter(r.addr, PAIR_ID, &code_key(&code)).err(), Some(410), "the page in Settings was left");

    // eight phones at once with the same code: one gets in
    r.phone.show_code();
    let key = code_key(&r.phone.view().code.unwrap().code);
    let addr = r.addr;
    let all: Vec<_> = (0..8).map(|_| std::thread::spawn(move || enter(addr, PAIR_ID, &key).is_ok())).collect();
    assert_eq!(all.into_iter().map(|t| t.join().unwrap()).filter(|ok| *ok).count(), 1);

    let short = rig_with("codetime", Limits { code: Duration::from_millis(50), ..Limits::default() });
    short.phone.show_code();
    let code = short.phone.view().code.unwrap().code;
    std::thread::sleep(Duration::from_millis(80));
    assert_eq!(enter(short.addr, PAIR_ID, &code_key(&code)).err(), Some(410));
}

#[test]
fn threat_2_greetings_are_counted() {
    let r = rig_with("greetings", Limits { greetings: 3, ..Limits::default() });
    r.phone.show_code();
    let all: Vec<_> = (0..5).map(|_| enter(r.addr, "x", &[1; 32]).err().unwrap()).collect();
    assert_eq!(all, [403, 403, 403, 429, 429]);
}

#[test]
fn threat_3_nothing_readable_is_on_the_wire() {
    let r = rig("wire");
    r.phone.show_code();
    let code = r.phone.view().code.unwrap().code;
    let (body, _) = greeting(r.addr, PAIR_ID, &code_key(&code));
    assert!(!String::from_utf8_lossy(&body).contains(&code) && !String::from_utf8_lossy(&body).contains("iPhone"));
    let mut c = pair(&r);
    let typed = c.body(r#"{"c":"text","field":7,"v":"hunter2"}"#);
    let (_, back) = post(r.addr, "/m", &typed);
    for b in [&typed, &back] {
        assert!(!b.windows(7).any(|w| w == b"hunter2") && !b.windows(4).any(|w| w == b"\"ok\""));
    }
    // the code learned later opens neither the greeting nor the session: the host key is part of both, and another start has another
    let host = hex_phone::crypto::HostKey::new();
    let v: Value = serde_json::from_slice(&body).unwrap();
    let part = |k: &str| B64.decode(v[k].as_str().unwrap()).unwrap();
    assert!(host.open(PAIR_ID, &code_key(&code), &part("enc"), &part("text")).is_none());
}

#[test]
fn threat_4_replay_does_nothing() {
    let r = rig("replay");
    let mut c = pair(&r);
    let step = c.body(r#"{"c":"nav","d":"ok"}"#);
    assert_eq!(post(r.addr, "/m", &step).0, 200);
    assert_eq!(post(r.addr, "/m", &step).0, 401);
    let mut changed = c.body(r#"{"c":"nav","d":"ok"}"#);
    let last = changed.len() - 1;
    changed[last] ^= 1;
    assert_eq!(post(r.addr, "/m", &changed).0, 401);
    changed[last] ^= 1;
    changed[23] = 99;
    assert_eq!(post(r.addr, "/m", &changed).0, 401, "another number");
    assert_eq!(r.fake.took(), ["Ok"]);

    // a recorded greeting of a returning phone: it opens a session, but not for the listener, and the phone stays in
    let (hello, _) = greeting(r.addr, &c.id, &c.device);
    assert_eq!(post(r.addr, "/open", &hello).0, 200);
    let (s, a) = post(r.addr, "/open", &hello);
    let v: Value = serde_json::from_slice(&a).unwrap();
    assert_eq!(s, 200);
    let mut old = step.clone();
    old[..16].copy_from_slice(&unhex(v["sid"].as_str().unwrap()));
    assert_eq!(post(r.addr, "/m", &old).0, 401);
    assert_eq!(c.ask(r#"{"c":"nav","d":"up"}"#), json!({"ok":true}));
}

#[test]
fn threats_5_and_6_foreign_websites_and_rebinding() {
    let r = rig("web");
    let mut c = pair(&r);
    let host = r.addr.to_string();
    let own = format!("Origin: http://{host}\r\n");
    let port = r.addr.port();
    for bad in [
        "evil.example".to_string(),
        format!("evil.example:{port}"),
        format!("localhost:{port}"),
        "127.0.0.1".into(),
        format!("127.0.0.1:{}", port ^ 1),
        format!("127.1:{port}"),
        String::new(),
    ] {
        assert_eq!(get(r.addr, "/", &bad, "").0, 421, "{bad}");
        assert_eq!(get(r.addr, "/key", &bad, "").0, 421, "{bad}");
    }
    let kind = "application/octet-stream";
    for bad in
        ["", "Origin: null\r\n", "Origin: http://evil.example\r\n", &format!("Origin: https://{host}\r\n"), &format!("Origin: http://{host}.evil.example\r\n")]
    {
        let b = c.body(r#"{"c":"nav","d":"ok"}"#);
        assert_eq!(post_as(r.addr, "/m", &host, bad, kind, &b).0, 403, "{bad}");
    }
    assert_eq!(get(r.addr, "/key", &host, "Origin: http://evil.example\r\n").0, 403);
    // what a page may send without asking first
    for simple in ["text/plain", "application/x-www-form-urlencoded", "multipart/form-data", ""] {
        let b = c.body(r#"{"c":"nav","d":"ok"}"#);
        assert_eq!(post_as(r.addr, "/m", &host, &own, simple, &b).0, 415);
    }
    let (s, head, _) =
        raw(r.addr, format!("OPTIONS /m HTTP/1.1\r\nHost: {host}\r\nOrigin: http://evil.example\r\nAccess-Control-Request-Method: POST\r\n\r\n").as_bytes());
    assert!(s == 405 && !head.contains("Access-Control"));
    assert!(r.fake.took().is_empty());
}

#[test]
fn threat_8_a_removed_phone_is_out_at_once_and_for_good() {
    let r = rig("stolen");
    let mut c = pair(&r);
    c.ask(r#"{"c":"nav","d":"up"}"#);
    assert!(r.phone.remove(&c.id));
    assert_eq!(c.plain(r#"{"c":"nav","d":"up"}"#), Err(401));
    assert_eq!(enter(r.addr, &c.id, &c.device).err(), Some(403));
    let after = Phone::new(r.fake.clone(), &r.dir.join("phone.bin"), r.sealer.clone(), "place", Limits::default());
    assert!(after.view().devices.is_empty(), "also after a restart");
    // a phone can also leave by itself, and only itself
    let (mut a, mut b) = (pair(&r), pair(&r));
    a.ask(r#"{"c":"leave"}"#);
    assert_eq!(b.ask(r#"{"c":"nav","d":"up"}"#), json!({"ok":true}));
    assert_eq!(r.phone.view().devices.len(), 1);
}

#[test]
fn threat_9_only_private_networks_and_neighbours() {
    let r = rig("net");
    for (addr, kind) in [([192, 168, 1, 5], LanKind::Public), ([8, 8, 8, 8], LanKind::Private), ([0, 0, 0, 0], LanKind::Private)] {
        let failed = r.phone.listen_on(&[LanNet { addr: addr.into(), prefix: 24, kind }], 0);
        assert!(failed.is_empty() && r.phone.addresses().is_empty(), "not even tried: {addr:?}");
    }
    assert!(
        TcpStream::connect_timeout(&r.addr, Duration::from_millis(500))
            .map(|mut s| {
                let _ = s.write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n");
                answer(&mut s).0
            })
            .unwrap_or(0)
            == 0,
        "the old network is closed"
    );
    // a caller from outside the subnet (127.0.0.1 is none of 127.0.0.2/32); macOS has only the first of the two addresses
    let far = LanNet { addr: [127, 0, 0, 2].into(), prefix: 32, kind: LanKind::Private };
    if r.phone.listen_on(std::slice::from_ref(&far), 0).is_empty() {
        let addr = r.phone.addresses()[0];
        let mut s = TcpStream::connect(addr).unwrap();
        if s.local_addr().unwrap().ip() != addr.ip() {
            let _ = s.write_all(format!("GET / HTTP/1.1\r\nHost: {addr}\r\n\r\n").as_bytes());
            assert_eq!(answer(&mut s).0, 0, "dropped without a word");
        }
    }
}

#[test]
fn threat_10_many_and_slow_connections() {
    let r = rig_with(
        "slow",
        Limits { connections: 6, per_caller: 6, idle: Duration::from_millis(500), request: Duration::from_millis(300), greetings: 1000, ..Limits::default() },
    );
    let host = r.addr.to_string();
    let mut c = pair(&r);
    std::thread::sleep(Duration::from_millis(100));
    // six that say nothing, or a byte now and then
    let mut held: Vec<TcpStream> = (0..6).map(|_| TcpStream::connect(r.addr).unwrap()).collect();
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(get(r.addr, "/", &host, "").0, 0, "the seventh is dropped");
    let at = Instant::now();
    held[0].write_all(b"GET / HTTP/1.1\r\n").unwrap();
    let mut slow = held.remove(0);
    // now: macOS refuses it on a connection the server has closed
    slow.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let drip = std::thread::spawn(move || {
        for _ in 0..40 {
            if slow.write_all(b"X").is_err() {
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        let mut b = [0u8; 64];
        slow.read(&mut b).unwrap_or(0)
    });
    std::thread::sleep(Duration::from_millis(900));
    assert_eq!(c.ask(r#"{"c":"nav","d":"up"}"#), json!({"ok":true}), "all of them are gone, the phone is served");
    assert!(at.elapsed() < Duration::from_secs(2));
    drip.join().unwrap();

    let long = format!("GET / HTTP/1.1\r\nHost: {host}\r\nX: {}\r\n\r\n", "a".repeat(9000));
    assert_eq!(raw(r.addr, long.as_bytes()).0, 431);
    let big = format!("POST /m HTTP/1.1\r\nHost: {host}\r\nContent-Length: 999999999\r\n\r\n");
    assert_eq!(raw(r.addr, big.as_bytes()).0, 413, "refused before it is read");
    assert_eq!(raw(r.addr, b"\x16\x03\x01\x02\x00\x01").0, 400);
}

#[test]
fn threat_10_a_reader_who_does_not_read() {
    let r = rig_with("unread", Limits { connections: 2, per_caller: 2, answer: Duration::from_millis(300), ..Limits::default() });
    let host = r.addr.to_string();
    let ask = format!("GET /vendor/noble.js HTTP/1.1\r\nHost: {host}\r\n\r\n").repeat(200);
    let held: Vec<TcpStream> = (0..2)
        .map(|_| {
            let mut s = TcpStream::connect(r.addr).unwrap();
            let _ = s.set_write_timeout(Some(Duration::from_millis(200)));
            let _ = s.write_all(ask.as_bytes());
            s
        })
        .collect();
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(get(r.addr, "/", &host, "").0, 200);
    drop(held);
}

#[test]
fn threat_10_a_flood_of_a_paired_phone() {
    let r = rig("flood");
    let mut c = pair(&r);
    // on one connection, as fast as it goes
    let mut s = TcpStream::connect(r.addr).unwrap();
    let mut slow = 0;
    for _ in 0..400 {
        let b = c.body(r#"{"c":"nav","d":"up"}"#);
        let mut m = format!(
            "POST /m HTTP/1.1\r\nHost: {0}\r\nOrigin: http://{0}\r\nContent-Type: application/octet-stream\r\nContent-Length: {1}\r\n\r\n",
            r.addr,
            b.len()
        )
        .into_bytes();
        m.extend_from_slice(&b);
        s.write_all(&m).unwrap();
        let (_, _, a) = answer(&mut s);
        let v: Value = serde_json::from_slice(&c.keys.open(&c.sid, c.n, &a).unwrap()).unwrap();
        slow += usize::from(v["e"] == "slow");
    }
    let done = r.fake.took().len();
    assert!(slow > 0 && done + slow == 400, "{done} done");
}

#[test]
fn threat_11_a_hostile_phone_has_only_the_list() {
    let r = rig("hostile");
    let mut c = pair(&r);
    for bad in [
        r#"{"c":"run","path":"calc.exe"}"#,
        r#"{"c":"set_settings","language":"en"}"#,
        r#"{"c":"nav","d":"settings"}"#,
        r#"{"c":"play","id":"steam:1","args":"-x"}"#,
        "nonsense",
    ] {
        assert_eq!(c.ask(bad)["e"], "bad");
    }
    assert_eq!(c.ask(r#"{"c":"play","id":"steam:9"}"#)["e"], "gone", "hidden or unknown: the same answer");
    assert_eq!(c.ask(r#"{"c":"play","id":"steam:2"}"#)["e"], "gone", "not installed");
    assert_eq!(c.ask(r#"{"c":"cover","id":"../../phone.bin"}"#)["e"], "gone");
    // settings are open: no steering, no reading of the field, no confirming
    r.fake.on("home", "settings", "ask");
    assert_eq!(c.ask(r#"{"c":"wait"}"#)["field"]["value"], "");
    for (cmd, e) in
        [(r#"{"c":"nav","d":"ok"}"#, "closed"), (r#"{"c":"text","field":7,"v":"x","done":true}"#, "closed"), (r#"{"c":"text","field":8,"v":"x"}"#, "gone")]
    {
        assert_eq!(c.ask(cmd)["e"], e, "{cmd}");
    }
    // the question of a store is answered at the PC
    r.fake.on("home", "", "prompt");
    assert_eq!(c.ask(r#"{"c":"nav","d":"back"}"#)["e"], "closed");
    assert!(r.fake.took().is_empty());
    // a game runs: look, volume, power
    r.fake.on("home", "", "");
    r.fake.game.store(true, Ordering::SeqCst);
    for cmd in [r#"{"c":"nav","d":"up"}"#, r#"{"c":"nav","d":"back"}"#, r#"{"c":"text","field":7,"v":"x"}"#, r#"{"c":"play","id":"steam:1"}"#] {
        assert_eq!(c.ask(cmd)["e"], "game", "{cmd}");
    }
    assert!(r.fake.took().is_empty());
    assert_eq!(c.ask(r#"{"c":"mute","on":true}"#), json!({"ok":true}));
    assert_eq!(r.fake.took(), ["mute true"]);
}

#[test]
fn sleep_and_shutdown_need_their_own_yes() {
    let r = rig("power");
    let mut c = pair(&r);
    assert_eq!(c.ask(r#"{"c":"power","a":"shutdown","yes":1}"#)["e"], "gone", "a yes to nothing");
    let q = c.ask(r#"{"c":"power","a":"shutdown"}"#);
    assert!(r.fake.took().is_empty(), "only asked");
    r.fake.game.store(true, Ordering::SeqCst);
    let yes = |q: &Value| format!(r#"{{"c":"power","a":"shutdown","yes":{}}}"#, q["ask"]);
    assert_eq!(c.ask(&yes(&q))["e"], "gone", "a game has started since: asked again, with that in the question");
    let q = c.ask(r#"{"c":"power","a":"shutdown"}"#);
    assert_eq!(q["game"], true);
    assert_eq!(c.ask(&yes(&q)), json!({"ok":true}));
    assert_eq!(c.ask(&yes(&q))["e"], "gone", "once");
    assert_eq!(r.fake.took(), ["Shutdown game=true"]);
}

#[test]
fn a_restart_and_a_change_of_network_keep_the_phones() {
    let r = rig("restart");
    let c = pair(&r);
    let port = r.addr.port();
    r.phone.stop();
    std::thread::sleep(Duration::from_millis(400));
    assert!(TcpStream::connect_timeout(&r.addr, Duration::from_millis(1500)).is_err(), "off means closed");
    let next = Phone::new(r.fake.clone(), &r.dir.join("phone.bin"), r.sealer.clone(), "place", Limits::default());
    assert!(next.listen_on(&[LanNet::this_pc()], port).is_empty(), "the same port is free again");
    let mut back = enter(r.addr, &c.id, &c.device).unwrap();
    assert_eq!(back.ask(r#"{"c":"nav","d":"up"}"#), json!({"ok":true}));
    // the network goes and comes; what stays is not touched
    next.listen_on(&[], port);
    assert!(next.addresses().is_empty());
    std::thread::sleep(Duration::from_millis(400));
    assert!(next.listen_on(&[LanNet::this_pc()], port).is_empty());
    let now = next.addresses();
    next.listen_on(&[LanNet::this_pc()], port);
    assert_eq!(now, next.addresses());
    assert_eq!(back.ask(r#"{"c":"nav","d":"up"}"#), json!({"ok":true}), "the page goes on by itself");
    next.stop();
}
