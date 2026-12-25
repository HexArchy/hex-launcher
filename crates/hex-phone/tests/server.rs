//! The server from outside, on addresses of this PC only (127.x.x.x): what a phone does, and what each attacker of docs/phone.md would try.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use hex_phone::crypto::{client, code_key, Key, SessionKeys, PAIR_ID};
use hex_phone::{Action, Backend, Field, GameCard, Limits, Link, Phone, Playing, PowerCan, Question, Refusal, Reply, Step, Ui, Volume};
use hex_platform::lan::{LanKind, LanNet};
use hex_platform::secret::{KeySealer, MemoryStore};
use hex_platform::Sealer;
use serde_json::{json, Value};
use std::io::{ErrorKind, Read, Write};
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
    next: Mutex<Vec<String>>,
    note: Mutex<String>,
    /// A child's profile is open.
    child: AtomicBool,
    question: Mutex<Option<Question>>,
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
        ["steam:1", "steam:2"].contains(&id).then(|| GameCard {
            id: id.into(),
            title: "One".into(),
            installed: id == "steam:1",
            note: self.note.lock().unwrap().clone(),
            ..GameCard::default()
        })
    }
    fn picture(&self, id: &str, _: bool) -> Option<(&'static str, Vec<u8>)> {
        self.game(id).map(|_| ("image/png", vec![5; 100_000]))
    }
    fn next(&self) -> Vec<GameCard> {
        self.next.lock().unwrap().iter().filter_map(|id| self.game(id)).collect()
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
    fn place(&self, id: &str, on: bool, before: Option<&str>) -> Result<(), Refusal> {
        self.log(format!("place {id} {on} {before:?}"));
        let mut n = self.next.lock().unwrap();
        n.retain(|x| x != id);
        if on && n.len() >= 2 {
            return Err(Refusal::Full);
        }
        if on {
            let at = before.and_then(|b| n.iter().position(|x| x == b)).unwrap_or(n.len());
            n.insert(at, id.into());
        }
        Ok(())
    }
    fn set_note(&self, id: &str, was: &str, text: &str) -> Result<(), Refusal> {
        let mut n = self.note.lock().unwrap();
        if *n != was {
            return Err(Refusal::Changed);
        }
        *n = text.into();
        self.log(format!("note {id} {text}"));
        Ok(())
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
    fn only_questions(&self) -> bool {
        self.child.load(Ordering::SeqCst)
    }
    fn question(&self) -> Option<Question> {
        self.question.lock().unwrap().clone()
    }
    fn reply(&self, n: &str, a: Reply) -> bool {
        self.question.lock().unwrap().take_if(|q| q.n == n).is_some() && self.log(format!("reply {a:?}"))
    }
}

struct Rig {
    phone: Phone,
    fake: Arc<Fake>,
    net: LanNet,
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

/// An address of this PC for one test alone: a port that a test has closed and wants back must not go to its neighbour meanwhile.
/// macOS has only 127.0.0.1.
fn own_net() -> LanNet {
    static NR: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let [_, _, a, b] = std::process::id().to_be_bytes();
    let own = LanNet { addr: [127, a | 64, b, 1 + (NR.fetch_add(1, Ordering::SeqCst) % 250) as u8].into(), ..LanNet::this_pc() };
    if std::net::TcpListener::bind((own.addr, 0)).is_ok() {
        own
    } else {
        LanNet::this_pc()
    }
}

fn rig_with(name: &str, limits: Limits) -> Rig {
    let dir = std::env::temp_dir().join(format!("hex-phone-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (fake, sealer): (Arc<Fake>, Arc<dyn Sealer>) = (Arc::default(), Arc::new(KeySealer::new(MemoryStore::default())));
    fake.on("home", "", "");
    let phone = Phone::new(fake.clone(), &dir.join("phone.bin"), sealer.clone(), "place", limits);
    let net = own_net();
    assert!(phone.listen_on(std::slice::from_ref(&net), 0).is_empty());
    let addr = phone.addresses()[0];
    Rig { phone, fake, net, addr, dir, sealer }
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
    // as patient as the real one: the news below has to come before the end of `wait`
    let r = rig_with("flow", Limits { greetings: 1000, ..Limits::default() });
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
    assert_eq!(c.ask(&format!(r#"{{"c":"wait","rev":{known}}}"#))["rev"], known + 1, "not before there is news");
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
    // read before its end, also on a busy PC
    let code = std::iter::repeat_with(|| {
        short.phone.show_code();
        short.phone.view().code
    });
    let code = code.flatten().next().unwrap().code;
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
fn what_is_sent_reaches_one_phone_only() {
    use hex_phone::sent::{Data, PIECE};
    let r = rig("sent");
    let mut a = pair(&r);
    let mut b = pair(&r);
    let one = || Data::Bytes(Arc::new(vec![9; PIECE + 10]));
    assert!(!r.phone.send(&a.id, "Hades", "Hades.jpg", "image/jpeg", one()), "its page is not open yet");
    let rev = a.ask(r#"{"c":"wait"}"#)["rev"].as_u64().unwrap();
    b.ask(r#"{"c":"wait"}"#);
    assert!(!r.phone.send("nobody", "", "x.jpg", "image/jpeg", one()));
    assert!(r.phone.send(&a.id, "Hades", "Hades.jpg", "image/jpeg", one()));
    let s = a.ask(&format!(r#"{{"c":"wait","rev":{rev}}}"#));
    let c = &s["sent"][0];
    assert_eq!((c["title"].as_str(), c["name"].as_str(), c["size"].as_u64()), (Some("Hades"), Some("Hades.jpg"), Some(PIECE as u64 + 10)));
    let n = c["n"].as_u64().unwrap();
    let first = a.plain(&format!(r#"{{"c":"sent","n":{n}}}"#)).unwrap();
    assert_eq!((first[0], first.len()), (3, PIECE + 1));
    assert_eq!(a.plain(&format!(r#"{{"c":"sent","n":{n},"part":1}}"#)).unwrap().len(), 11);
    assert_eq!(a.ask(&format!(r#"{{"c":"sent","n":{n},"part":2}}"#))["e"], "gone");
    // the other phone is not told of it and cannot take it with the right number
    assert_eq!(b.ask(r#"{"c":"wait"}"#)["sent"], json!([]));
    assert_eq!(b.ask(&format!(r#"{{"c":"sent","n":{n}}}"#))["e"], "gone");
    b.ask(&format!(r#"{{"c":"got","n":{n}}}"#));
    assert_eq!(a.ask(r#"{"c":"wait"}"#)["sent"].as_array().unwrap().len(), 1);
    a.ask(&format!(r#"{{"c":"got","n":{n}}}"#));
    assert_eq!(a.ask(&format!(r#"{{"c":"sent","n":{n}}}"#))["e"], "gone");
    // a locked profile and a removed phone take it back
    assert!(r.phone.send(&a.id, "", "x.jpg", "image/jpeg", one()));
    r.phone.unsend();
    assert_eq!(a.ask(r#"{"c":"wait"}"#)["sent"], json!([]));
    assert!(r.phone.send(&a.id, "", "x.jpg", "image/jpeg", one()));
    r.phone.remove(&a.id);
    assert!(!r.phone.send(&a.id, "", "x.jpg", "image/jpeg", one()));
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

/// A connection that has a place at the server and keeps it: its first question was answered. It asks again where the place of an earlier one
/// is not free yet.
fn seated(r: &Rig) -> TcpStream {
    let ask = format!("GET /key HTTP/1.1\r\nHost: {}\r\n\r\n", r.addr);
    loop {
        let mut s = TcpStream::connect(r.addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        if s.write_all(ask.as_bytes()).is_ok() && answer(&mut s).0 == 200 {
            return s;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}
/// The server has a place for a new caller, in good time: less than its usual limits, so those of the test were at work.
fn served_soon(r: &Rig) {
    let end = Instant::now() + Duration::from_secs(15);
    while get(r.addr, "/", &r.addr.to_string(), "").0 != 200 {
        assert!(Instant::now() < end, "nobody makes room");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn threat_10_many_connections() {
    let r = rig_with("many", Limits { connections: 6, per_caller: 6, ..Limits::default() });
    let mut held: Vec<TcpStream> = (0..6).map(|_| seated(&r)).collect();
    assert_eq!(get(r.addr, "/", &r.addr.to_string(), "").0, 0, "the seventh is dropped");
    held.pop();
    served_soon(&r);
}

#[test]
fn threat_10_silent_and_slow_connections() {
    let r = rig_with(
        "slow",
        Limits { connections: 6, per_caller: 6, idle: Duration::from_millis(500), request: Duration::from_millis(300), greetings: 1000, ..Limits::default() },
    );
    let host = r.addr.to_string();
    let mut c = pair(&r);
    let soon = Duration::from_secs(15);
    // some that say nothing more, and one with a byte now and then
    let (silent, mut slow): (Vec<TcpStream>, _) = ((0..5).map(|_| seated(&r)).collect(), seated(&r));
    let at = Instant::now();
    let _ = slow.write_all(b"GET / HTTP/1.1\r\n");
    slow.set_read_timeout(Some(Duration::from_millis(40))).unwrap();
    let mut b = [0u8; 64];
    // until it gets its 408 or is cut off
    while slow.write_all(b"X").is_ok() && slow.read(&mut b).is_err_and(|e| matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)) {
        assert!(at.elapsed() < soon, "a request in drops goes on for ever");
    }
    for mut s in silent {
        // now and then macOS refuses it: then the server has closed the connection already
        if s.set_read_timeout(Some(soon)).is_ok() {
            let r = s.read(&mut b);
            assert!(!r.is_err_and(|e| matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)), "a silent one stays");
        }
    }
    served_soon(&r);
    assert_eq!(c.ask(r#"{"c":"nav","d":"up"}"#), json!({"ok":true}), "all of them are gone, the phone is served");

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
    served_soon(&r);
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
fn play_next_is_seen_and_ordered_but_never_with_a_hidden_game() {
    let r = rig("next");
    let mut c = pair(&r);
    let ids = |v: &Value| v.as_array().unwrap().iter().map(|g| g["id"].as_str().or(g.as_str()).unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(c.ask(r#"{"c":"next"}"#), json!({ "games": [] }));
    assert_eq!(c.ask(r#"{"c":"place","id":"steam:1","on":true}"#), json!({ "ok": true }));
    assert_eq!(c.ask(r#"{"c":"place","id":"steam:2","on":true,"before":"steam:1"}"#), json!({ "ok": true }));
    assert_eq!(ids(&c.ask(r#"{"c":"next"}"#)["games"]), ["steam:2", "steam:1"]);
    assert_eq!(ids(&c.ask(r#"{"c":"wait"}"#)["next"]), ["steam:2", "steam:1"], "the page hears of it");
    r.fake.took();
    // steam:9 is hidden: as unknown as any other, also as the neighbour
    for cmd in [
        r#"{"c":"place","id":"steam:9","on":true}"#,
        r#"{"c":"place","id":"steam:9","on":false}"#,
        r#"{"c":"place","id":"steam:1","on":true,"before":"steam:9"}"#,
    ] {
        assert_eq!(c.ask(cmd)["e"], "gone", "{cmd}");
    }
    assert!(r.fake.took().is_empty());
    *r.fake.next.lock().unwrap() = vec!["a".into(), "b".into()];
    assert_eq!(c.ask(r#"{"c":"place","id":"steam:1","on":true}"#)["e"], "full");
}

#[test]
fn a_note_is_written_unless_the_pc_has_another_one_by_now() {
    let r = rig("note");
    let mut c = pair(&r);
    let rev = c.ask(r#"{"c":"wait"}"#)["rev"].as_u64().unwrap();
    assert_eq!(c.ask(r#"{"c":"note","id":"steam:1","v":"boss\nleft","was":""}"#), json!({ "ok": true, "note": "boss\nleft" }));
    assert!(c.ask(&format!(r#"{{"c":"wait","rev":{rev}}}"#))["rev"].as_u64().unwrap() > rev, "other pages hear of it");
    // changed at the PC meanwhile: that text stays and is what the phone gets to see
    *r.fake.note.lock().unwrap() = "from the PC".into();
    assert_eq!(c.ask(r#"{"c":"note","id":"steam:1","v":"mine","was":"boss\nleft"}"#), json!({ "e": "changed", "note": "from the PC" }));
    assert_eq!(*r.fake.note.lock().unwrap(), "from the PC");
    assert_eq!(c.ask(r#"{"c":"note","id":"steam:1","v":"","was":"from the PC"}"#), json!({ "ok": true, "note": "" }), "and it can be taken away");
    r.fake.took();
    // a hidden game is as unknown as any other, and its note does not come back with the answer
    *r.fake.note.lock().unwrap() = "secret".into();
    assert_eq!(c.ask(r#"{"c":"note","id":"steam:9","v":"x","was":""}"#), json!({ "e": "gone" }));
    assert_eq!(c.ask(&json!({ "c": "note", "id": "steam:1", "v": "x".repeat(1001), "was": "secret" }).to_string())["e"], "bad");
    // the longest one fits into a message, whatever it is written in
    let long = "\u{1f3ae}".repeat(1000);
    *r.fake.note.lock().unwrap() = long.clone();
    assert_eq!(c.ask(&json!({ "c": "note", "id": "steam:1", "v": long, "was": long }).to_string())["ok"], true);
    // a running game changes nothing about it: the note is not the game
    r.fake.game.store(true, Ordering::SeqCst);
    assert_eq!(c.ask(&json!({ "c": "note", "id": "steam:1", "v": "x", "was": long }).to_string())["note"], "x");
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
    assert!(next.listen_on(std::slice::from_ref(&r.net), port).is_empty(), "the same port is free again");
    let mut back = enter(r.addr, &c.id, &c.device).unwrap();
    assert_eq!(back.ask(r#"{"c":"nav","d":"up"}"#), json!({"ok":true}));
    // the network goes and comes; what stays is not touched
    next.listen_on(&[], port);
    assert!(next.addresses().is_empty());
    std::thread::sleep(Duration::from_millis(400));
    assert!(next.listen_on(std::slice::from_ref(&r.net), port).is_empty());
    let now = next.addresses();
    next.listen_on(std::slice::from_ref(&r.net), port);
    assert_eq!(now, next.addresses());
    assert_eq!(back.ask(r#"{"c":"nav","d":"up"}"#), json!({"ok":true}), "the page goes on by itself");
    next.stop();
}

// ---------------------------------------------------------------- the review before the release

/// "Remove" while the phone is just greeting: the greeting read its key before, and must not leave a session behind.
#[test]
fn threat_8_a_greeting_on_its_way_does_not_outlive_the_removal() {
    let r = rig("race");
    let mut inside = 0;
    for i in 0..60u64 {
        let c = pair(&r);
        let (body, g) = greeting(r.addr, &c.id, &c.device);
        // on an open connection, so that the greeting is read at once
        let mut s = TcpStream::connect(r.addr).unwrap();
        s.write_all(format!("GET /key HTTP/1.1\r\nHost: {}\r\n\r\n", r.addr).as_bytes()).unwrap();
        assert_eq!(answer(&mut s).0, 200);
        let head = format!(
            "POST /open HTTP/1.1\r\nHost: {0}\r\nOrigin: http://{0}\r\nContent-Type: application/octet-stream\r\nContent-Length: {1}\r\n\r\n",
            r.addr,
            body.len()
        );
        s.write_all(&[head.as_bytes(), &body].concat()).unwrap();
        std::thread::sleep(Duration::from_micros(i * 100));
        r.phone.remove(&c.id);
        let (status, _, a) = answer(&mut s);
        if status != 200 {
            continue;
        }
        inside += 1;
        let v: Value = serde_json::from_slice(&a).unwrap();
        let keys = client::keys(&g.session, &unhex(v["salt"].as_str().unwrap()));
        let mut late = Client { addr: r.addr, id: c.id.clone(), device: c.device, sid: unhex(v["sid"].as_str().unwrap()), keys, n: 0 };
        assert_eq!(late.plain(r#"{"c":"nav","d":"ok"}"#), Err(401), "round {i}: a removed phone steers");
    }
    println!("{inside} greetings were answered");
    assert!(r.fake.took().is_empty() && r.phone.view().devices.is_empty());
}

/// The browser of a phone keeps its key per address and port: a switch turned off and on at once must not end on another port.
#[test]
fn the_port_is_free_again_at_once() {
    let r = rig("port");
    let port = r.addr.port();
    for _ in 0..5 {
        // a phone is connected and stays so
        let mut s = TcpStream::connect(r.addr).unwrap();
        s.write_all(format!("GET /key HTTP/1.1\r\nHost: {}\r\n\r\n", r.addr).as_bytes()).unwrap();
        assert_eq!(answer(&mut s).0, 200);
        r.phone.stop();
        let failed = r.phone.listen_on(std::slice::from_ref(&r.net), port);
        assert!(failed.is_empty(), "off and on: {failed:?}");
    }
    // Windows has just been told that the network is private, or the router gave another mask
    let other = LanNet { kind: LanKind::Unknown, ..r.net.clone() };
    let failed = r.phone.listen_on(&[other], port);
    assert!(failed.is_empty(), "the network has another kind now: {failed:?}");
}

/// The same phones, opened from a child's profile: another server on the same file.
fn childs(r: &Rig) -> (Phone, Arc<Fake>, SocketAddr) {
    let fake: Arc<Fake> = Arc::default();
    fake.on("home", "", "");
    fake.child.store(true, Ordering::SeqCst);
    let limits = Limits { greetings: 1000, wait: Duration::from_millis(400), ..Limits::default() };
    let phone = Phone::new(fake.clone(), &r.dir.join("phone.bin"), r.sealer.clone(), "place", limits);
    assert!(phone.listen_on(std::slice::from_ref(&r.net), 0).is_empty());
    let addr = phone.addresses()[0];
    (phone, fake, addr)
}
fn asks(fake: &Fake, n: &str) {
    *fake.question.lock().unwrap() = Some(Question { n: n.into(), who: "Kid".into(), game: None, used: 60 });
}

#[test]
fn threat_12_only_a_phone_a_parent_chose_answers_a_child_and_only_once() {
    let r = rig("child");
    let (parent, remote) = (pair(&r), pair(&r));
    assert!(r.phone.view().devices.iter().all(|d| !d.answers), "no phone may by itself");
    assert!(r.phone.set_answers(&parent.id, true) && !r.phone.set_answers("nope", true));
    let (phone, fake, addr) = childs(&r);
    let mut parent = enter(addr, &parent.id, &parent.device).unwrap();
    let mut remote = enter(addr, &remote.id, &remote.device).unwrap();
    assert_eq!(parent.ask(r#"{"c":"wait"}"#)["child"], json!({ "may": true, "question": null }));
    asks(&fake, "n1");
    // the phone that is only a remote (perhaps the child's own) hears nothing and says nothing
    assert_eq!(remote.ask(r#"{"c":"wait"}"#)["child"], json!({ "may": false, "question": null }));
    assert_eq!(remote.ask(r#"{"c":"answer","n":"n1","a":"30"}"#), json!({"e":"closed"}));
    let s = parent.ask(r#"{"c":"wait"}"#);
    assert_eq!(s["child"]["question"], json!({ "n": "n1", "who": "Kid", "game": null, "used": 60 }));
    assert_eq!(s.as_object().unwrap().keys().collect::<Vec<_>>(), ["child", "lang", "rev"], "nothing else is told");
    assert_eq!(parent.ask(r#"{"c":"answer","n":"n0","a":"30"}"#), json!({"e":"gone"}), "another question");
    assert!(fake.took().is_empty());
    // the recorded answer is sent again, and so is a new one with the old number
    let body = parent.body(r#"{"c":"answer","n":"n1","a":"15"}"#);
    assert_eq!(post(addr, "/m", &body).0, 200);
    assert_eq!(fake.took(), ["reply Quarter"]);
    asks(&fake, "n2");
    assert_eq!(post(addr, "/m", &body).0, 401, "replay");
    assert_eq!(parent.ask(r#"{"c":"answer","n":"n1","a":"15"}"#), json!({"e":"gone"}));
    assert!(fake.took().is_empty() && fake.question().is_some());
    // two pages at once: one answer counts
    let a = parent.ask(r#"{"c":"answer","n":"n2","a":"no"}"#);
    let b = parent.ask(r#"{"c":"answer","n":"n2","a":"30"}"#);
    assert_eq!((a, b), (json!({"ok":true}), json!({"e":"gone"})));
    phone.stop();
    // in a parent's own profile there is no question to answer
    let mut home = enter(r.addr, &parent.id, &parent.device).unwrap();
    assert_eq!(home.ask(r#"{"c":"answer","n":"n2","a":"30"}"#), json!({"e":"gone"}));
    assert!(home.ask(r#"{"c":"wait"}"#).get("child").is_none());
}

#[test]
fn threat_13_a_childs_profile_opens_nothing_else_to_a_phone() {
    let r = rig("childshut");
    let c = pair(&r);
    assert!(r.phone.set_answers(&c.id, true));
    let before = std::fs::read(r.dir.join("phone.bin")).unwrap();
    let (phone, fake, addr) = childs(&r);
    // no phone comes in, whatever the page of Hex would ask for
    assert!(!phone.show_code() && phone.view().code.is_none());
    assert_eq!(enter(addr, PAIR_ID, &code_key("00000000")).err(), Some(410));
    let mut c = enter(addr, &c.id, &c.device).unwrap();
    for cmd in [
        r#"{"c":"nav","d":"ok"}"#,
        r#"{"c":"nav","d":"back"}"#,
        r#"{"c":"text","field":7,"v":"1234","done":true}"#,
        r#"{"c":"games","n":45}"#,
        r#"{"c":"game","id":"steam:1"}"#,
        r#"{"c":"cover","id":"steam:1"}"#,
        r#"{"c":"next"}"#,
        r#"{"c":"place","id":"steam:1","on":true}"#,
        r#"{"c":"note","id":"steam:1","v":"x","was":""}"#,
        r#"{"c":"play","id":"steam:1"}"#,
        r#"{"c":"volume","v":30}"#,
        r#"{"c":"mute","on":true}"#,
        r#"{"c":"power","a":"shutdown"}"#,
        r#"{"c":"leave"}"#,
    ] {
        assert_eq!(c.ask(cmd), json!({"e":"closed"}), "{cmd}");
    }
    assert!(fake.took().is_empty());
    assert_eq!(std::fs::read(r.dir.join("phone.bin")).unwrap(), before, "the parent's list is only read");
    phone.stop();
}

/// How long each fuzz test runs: a moment in CI, minutes by hand with `HEX_FUZZ_SECS=300`.
fn fuzz_time() -> Duration {
    std::env::var("HEX_FUZZ_SECS").ok().and_then(|s| s.parse().ok()).map_or(Duration::from_millis(400), Duration::from_secs)
}
struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
    /// A few bytes changed, cut, doubled or put in.
    fn spoil(&mut self, b: &mut Vec<u8>) {
        const BITS: [&[u8]; 14] = [
            b"\r\n",
            b"\n",
            b"\0",
            b":",
            b" ",
            b"\r\n\r\n",
            b"Content-Length: 5\r\n",
            b"Transfer-Encoding: chunked\r\n",
            b"\xff",
            b"-1",
            b"%00",
            b"\t",
            b"99999999999999999999",
            b"\"",
        ];
        for _ in 0..=self.roll(4) {
            let at = self.roll(b.len().max(1)).min(b.len());
            match self.roll(5) {
                0 if at < b.len() => b[at] = self.roll(256) as u8,
                1 => b.truncate(at),
                2 => {
                    let end = (at + self.roll(40)).min(b.len());
                    let part = b[at..end].to_vec();
                    b.splice(at..at, part);
                }
                3 if at < b.len() => drop(b.remove(at)),
                _ => drop(b.splice(at..at, BITS[self.roll(BITS.len())].iter().copied())),
            }
        }
    }
}

/// Counts panics of any thread while it lives; the server's threads would else die without a word.
fn panics() -> &'static std::sync::atomic::AtomicUsize {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let old = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |p| {
            if std::thread::current().name().is_some_and(|n| n.starts_with("hex-phone")) {
                N.fetch_add(1, Ordering::SeqCst);
            }
            old(p);
        }));
    });
    &N
}

#[test]
fn fuzz_requests_from_the_network() {
    let r = rig("fuzzhttp");
    let mut c = pair(&r);
    let (before, end, mut d, mut n) = (panics().load(Ordering::SeqCst), Instant::now() + fuzz_time(), Dice(0x5eed), 0u64);
    let host = r.addr.to_string();
    while Instant::now() < end {
        let body = c.body(r#"{"c":"nav","d":"ok"}"#);
        let sealed = d.roll(2) == 0;
        let mut m = match d.roll(3) {
            0 => format!("GET /key HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nConnection: close\r\n\r\n").into_bytes(),
            1 => {
                let j = json!({ "id": c.id, "enc": B64.encode([7; 32]), "text": B64.encode([9; 40]) }).to_string();
                format!("POST /open HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{j}", j.len()).into_bytes()
            }
            _ => {
                let mut m = format!("POST /m HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).into_bytes();
                let mut b = body.clone();
                if sealed {
                    // only what is sealed is touched, so it always reaches the check
                    let at = 24 + d.roll(b.len() - 24);
                    b[at] ^= 1 + d.roll(255) as u8;
                } else {
                    b[..24].fill(d.roll(256) as u8);
                }
                m.extend_from_slice(&b);
                m
            }
        };
        if !sealed {
            d.spoil(&mut m);
        }
        let mut s = TcpStream::connect(r.addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let _ = s.write_all(&m);
        let _ = s.shutdown(std::net::Shutdown::Write);
        let mut back = Vec::new();
        let _ = s.take(300_000).read_to_end(&mut back);
        assert!(back.is_empty() || back.starts_with(b"HTTP/1.1 "), "{:?}", String::from_utf8_lossy(&m));
        assert!(!back.windows(9).any(|w| w == b"sk-secret"));
        n += 1;
    }
    println!("{n} requests");
    assert_eq!(panics().load(Ordering::SeqCst), before);
    assert!(r.fake.took().is_empty(), "nothing was done");
    assert_eq!(c.ask(r#"{"c":"nav","d":"up"}"#), json!({"ok":true}), "the phone is still served");
}

/// A hostile phone: every message is sealed right, what is in it is not. Only what the list allows on a closed screen may come of it.
#[test]
fn fuzz_commands_of_a_paired_phone() {
    let r = rig("fuzzcmd");
    let mut c = pair(&r);
    let (before, end, mut d, mut n) = (panics().load(Ordering::SeqCst), Instant::now() + fuzz_time(), Dice(0xfee1), 0u64);
    const SEEDS: [&str; 18] = [
        r#"{"c":"note","id":"steam:1","v":"abc","was":""}"#,
        r#"{"c":"next"}"#,
        r#"{"c":"place","id":"steam:1","on":true,"before":"steam:2"}"#,
        r#"{"c":"answer","n":"n1","a":"30"}"#,
        r#"{"c":"nav","d":"ok"}"#,
        r#"{"c":"nav","d":"back"}"#,
        r#"{"c":"text","field":7,"v":"abc","done":true}"#,
        r#"{"c":"text","field":7,"v":"abc"}"#,
        r#"{"c":"games","q":"x","installed":true,"from":0,"n":45}"#,
        r#"{"c":"game","id":"steam:1"}"#,
        r#"{"c":"cover","id":"steam:1","wide":true}"#,
        r#"{"c":"play","id":"steam:2"}"#,
        r#"{"c":"volume","v":30}"#,
        r#"{"c":"power","a":"shutdown"}"#,
        r#"{"c":"power","a":"sleep","yes":4294967295}"#,
        r#"{"c":"mute","on":false}"#,
        r#"{"c":"sent","n":7,"part":4294967295}"#,
        r#"{"c":"got","n":7}"#,
    ];
    let mut s = TcpStream::connect(r.addr).unwrap();
    while Instant::now() < end {
        r.fake.on("home", if n % 2 == 0 { "settings" } else { "wizard" }, "");
        let mut plain = SEEDS[d.roll(SEEDS.len())].as_bytes().to_vec();
        if d.roll(8) > 0 {
            d.spoil(&mut plain);
        }
        if plain.windows(5).any(|w| w == b"leave") {
            continue;
        }
        c.n += 1;
        let mut b = c.sid.to_vec();
        b.extend_from_slice(&c.n.to_be_bytes());
        b.extend_from_slice(&c.keys.seal(&c.sid, c.n, &plain).unwrap());
        let head = format!(
            "POST /m HTTP/1.1\r\nHost: {0}\r\nOrigin: http://{0}\r\nContent-Type: application/octet-stream\r\nContent-Length: {1}\r\n\r\n",
            r.addr,
            b.len()
        );
        s.write_all(&[head.as_bytes(), &b].concat()).unwrap();
        let (status, _, a) = answer(&mut s);
        assert_eq!(status, 200, "{:?}", String::from_utf8_lossy(&plain));
        assert!(!c.keys.open(&c.sid, c.n, &a).unwrap().is_empty());
        for did in r.fake.took() {
            let fine = did == "Back"
                || did.starts_with("place steam:1 ")
                || did.starts_with("place steam:2 ")
                || did.starts_with("note steam:1 ")
                || did.starts_with("note steam:2 ")
                || did.starts_with("volume ")
                || did.starts_with("mute ")
                || (did.starts_with("text 7 ") && did.ends_with(" false"));
            assert!(fine, "{did} came of {:?}", String::from_utf8_lossy(&plain));
        }
        n += 1;
    }
    println!("{n} commands");
    assert_eq!(panics().load(Ordering::SeqCst), before);
}
