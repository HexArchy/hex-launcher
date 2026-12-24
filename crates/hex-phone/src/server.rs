//! The server: one listener per private address, one thread per connection, every limit in [`Limits`].
use crate::command::{Command, Refusal};
use crate::crypto::{hex, random, HostKey, SessionKeys, PAIR_ID};
use crate::devices::{AddError, Devices};
use crate::http::{self, ReadError, Request, Response};
use crate::pairing::{self, Offer};
use crate::sent::{self, Data, Outbox};
use crate::session::{Session, IDLE};
use crate::{files, policy, Backend};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use hex_platform::lan::LanNet;
use hex_platform::Sealer;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct Limits {
    pub connections: usize,
    pub per_caller: usize,
    /// Silence between two requests of a connection.
    pub idle: Duration,
    /// A whole request, and a whole answer.
    pub request: Duration,
    pub answer: Duration,
    /// How long `wait` is held open.
    pub wait: Duration,
    /// Greetings of one caller a minute.
    pub greetings: u32,
    pub sessions: usize,
    pub code: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            connections: 32,
            per_caller: 10,
            idle: Duration::from_secs(30),
            request: Duration::from_secs(5),
            answer: Duration::from_secs(20),
            wait: Duration::from_secs(25),
            greetings: 20,
            sessions: 32,
            code: pairing::LIFE,
        }
    }
}

/// For the page in Settings. The code is the only secret in it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// `192.168.1.20:47815`, the adapter with the way to the internet first.
    pub addresses: Vec<String>,
    pub code: Option<CodeView>,
    pub devices: Vec<DeviceView>,
    pub full: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeView {
    pub code: String,
    /// Seconds.
    pub left: u64,
}

impl std::fmt::Debug for CodeView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CodeView").field("left", &self.left).finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceView {
    pub id: String,
    pub name: String,
    pub seen: i64,
    pub here: bool,
    /// May answer a child's question.
    pub answers: bool,
}

struct Listening {
    net: LanNet,
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    loop_: JoinHandle<()>,
}

impl Listening {
    /// Comes back when the port is free again. Without the wait the same port, opened again at once, counts as taken, Hex moves to the next
    /// one, and every paired phone has lost its page: a browser keeps its key per address and port.
    fn close(self) {
        self.stop.store(true, Ordering::SeqCst);
        // a call from here ends its wait; where the address is gone it looks by itself, see `WAIT`
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(200));
        let _ = self.loop_.join();
    }
}

struct Inner {
    backend: Arc<dyn Backend>,
    limits: Limits,
    host: HostKey,
    /// Tells the page which PC and profile it talks to: a phone may know several behind the same address.
    place: String,
    devices: Mutex<Devices>,
    offer: Mutex<Option<Offer>>,
    sessions: Mutex<HashMap<[u8; 16], Session>>,
    outbox: Mutex<Outbox>,
    listening: Mutex<Vec<Listening>>,
    callers: Mutex<HashMap<IpAddr, usize>>,
    greetings: Mutex<HashMap<IpAddr, (u32, Instant)>>,
    /// Counts changes of what `wait` answers.
    rev: Mutex<u64>,
    news: Condvar,
}

#[derive(Clone)]
pub struct Phone(Arc<Inner>);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Phone {
    /// `place`: a random name of this installation and profile, kept by the caller.
    pub fn new(backend: Arc<dyn Backend>, file: &Path, sealer: Arc<dyn Sealer>, place: &str, limits: Limits) -> Phone {
        let devices = Devices::open(file, sealer, backend.now());
        Phone(Arc::new(Inner {
            backend,
            limits,
            host: HostKey::new(),
            place: place.into(),
            devices: Mutex::new(devices),
            offer: Mutex::default(),
            sessions: Mutex::default(),
            outbox: Mutex::default(),
            listening: Mutex::default(),
            callers: Mutex::default(),
            greetings: Mutex::default(),
            rev: Mutex::new(1),
            news: Condvar::new(),
        }))
    }

    /// Listens on exactly these networks: new ones are opened, gone ones closed, the others are not touched. Answers what could not be opened.
    /// Port 0 takes any free one (tests).
    pub fn listen_on(&self, nets: &[LanNet], port: u16) -> Vec<std::io::Error> {
        let mut now = lock(&self.0.listening);
        let (keep, gone) = now.drain(..).partition(|l| nets.contains(&l.net) && (port == 0 || l.addr.port() == port));
        *now = keep;
        gone.into_iter().for_each(Listening::close);
        let mut failed = Vec::new();
        for net in nets.iter().filter(|n| n.usable() || n.addr.is_loopback()) {
            if now.iter().any(|l| l.net == *net) {
                continue;
            }
            match self.open(net, port) {
                Ok(l) => now.push(l),
                Err(e) => failed.push(e),
            }
        }
        now.sort_by_key(|l| nets.iter().position(|n| *n == l.net));
        failed
    }

    fn open(&self, net: &LanNet, port: u16) -> std::io::Result<Listening> {
        // this one address, never "all addresses"
        let socket = TcpListener::bind((net.addr, port))?;
        // the loop looks for `stop` by itself, too: a listener whose address is gone cannot be woken from outside
        socket.set_nonblocking(true)?;
        let (addr, stop) = (socket.local_addr()?, Arc::new(AtomicBool::new(false)));
        let (inner, net2, stop2) = (self.0.clone(), net.clone(), stop.clone());
        let loop_ = std::thread::Builder::new().name("hex-phone".into()).spawn(move || accept(&inner, &socket, &net2, addr, &stop2))?;
        Ok(Listening { net: net.clone(), addr, stop, loop_ })
    }

    /// Closes everything: the port, the open pages, the code. Paired phones stay in the list.
    pub fn stop(&self) {
        lock(&self.0.listening).drain(..).for_each(Listening::close);
        lock(&self.0.offer).take();
        lock(&self.0.sessions).clear();
        lock(&self.0.outbox).clear();
        self.poke();
    }

    pub fn addresses(&self) -> Vec<SocketAddr> {
        lock(&self.0.listening).iter().map(|l| l.addr).collect()
    }

    /// Something `wait` tells has changed.
    pub fn poke(&self) {
        self.0.poke();
    }

    /// Somebody has a page open right now.
    pub fn in_use(&self) -> bool {
        lock(&self.0.sessions).values().any(|s| s.proven && s.used.elapsed() < Duration::from_secs(60))
    }

    /// Puts a picture or a clip on the page of one phone, whose page has to be open. `title`: empty for a game whose name stays here.
    pub fn send(&self, device: &str, title: &str, name: &str, kind: &'static str, data: Data) -> bool {
        let here = lock(&self.0.sessions).values().any(|s| s.proven && s.device == device && s.used.elapsed() < Duration::from_secs(60));
        let ok = here && lock(&self.0.outbox).add(device, title, name, kind, data, Instant::now());
        if ok {
            self.poke();
        }
        ok
    }

    /// Takes back whatever was sent and not fetched yet (the profile was locked).
    pub fn unsend(&self) {
        lock(&self.0.outbox).clear();
        self.poke();
    }

    /// Shows a new code; an older one is dead.
    pub fn show_code(&self) -> bool {
        // a child lets no phone in
        if self.0.backend.only_questions() {
            return false;
        }
        let o = Offer::new(Instant::now(), self.0.limits.code);
        let ok = o.is_some();
        *lock(&self.0.offer) = o;
        ok
    }

    pub fn hide_code(&self) {
        lock(&self.0.offer).take();
    }

    /// The phone is out at once: its key and its open page are gone. False: the file on disk could not be changed.
    pub fn remove(&self, id: &str) -> bool {
        self.0.remove(id)
    }

    /// Whether this phone may answer a child. False: not written, and nothing has changed.
    pub fn set_answers(&self, id: &str, on: bool) -> bool {
        lock(&self.0.devices).set_answers(id, on)
    }

    pub fn view(&self) -> View {
        let now = Instant::now();
        let here: Vec<String> =
            lock(&self.0.sessions).values().filter(|s| s.proven && s.used.elapsed() < Duration::from_secs(60)).map(|s| s.device.clone()).collect();
        let devices: Vec<DeviceView> = lock(&self.0.devices)
            .list()
            .iter()
            .map(|d| DeviceView { id: d.id.clone(), name: d.name.clone(), seen: d.seen, here: here.contains(&d.id), answers: d.answers })
            .collect();
        View {
            addresses: self.addresses().iter().map(ToString::to_string).collect(),
            code: lock(&self.0.offer).as_ref().filter(|o| o.alive(now)).map(|o| CodeView { code: o.code().into(), left: o.left(now).as_secs() }),
            full: devices.len() >= crate::devices::MAX,
            devices,
        }
    }
}

/// Counts a connection for as long as it lives.
struct Slot<'a>(&'a Inner, IpAddr);
impl<'a> Slot<'a> {
    fn take(i: &'a Inner, ip: IpAddr) -> Option<Slot<'a>> {
        let mut c = lock(&i.callers);
        if c.values().sum::<usize>() >= i.limits.connections || c.get(&ip).is_some_and(|n| *n >= i.limits.per_caller) {
            return None;
        }
        *c.entry(ip).or_default() += 1;
        Some(Slot(i, ip))
    }
}
impl Drop for Slot<'_> {
    fn drop(&mut self) {
        let mut c = lock(&self.0.callers);
        if let Some(n) = c.get_mut(&self.1) {
            *n -= 1;
            if *n == 0 {
                c.remove(&self.1);
            }
        }
    }
}

/// The longest wait for a caller, and so for the end of a listener whose address is gone.
const WAIT: Duration = Duration::from_secs(5);

fn accept(i: &Arc<Inner>, socket: &TcpListener, net: &LanNet, addr: SocketAddr, stop: &Arc<AtomicBool>) {
    while !stop.load(Ordering::SeqCst) {
        let Ok((s, peer)) = socket.accept() else {
            let from = Instant::now();
            // a socket in trouble answers at once and for ever
            if hex_platform::lan::wait_for_caller(socket, WAIT) && from.elapsed() < Duration::from_millis(1) {
                std::thread::sleep(Duration::from_millis(20));
            }
            continue;
        };
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let IpAddr::V4(ip) = peer.ip() else { continue };
        if !net.contains(ip) {
            continue;
        }
        let (i, stop) = (i.clone(), stop.clone());
        // no thread, no answer: the connection is dropped
        let _ = std::thread::Builder::new().name("hex-phone-page".into()).stack_size(512 * 1024).spawn(move || {
            if let Some(_slot) = Slot::take(&i, peer.ip()) {
                talk(&i, s, ip, addr, &stop);
            }
        });
    }
}

fn talk(i: &Inner, mut s: TcpStream, ip: Ipv4Addr, addr: SocketAddr, stop: &AtomicBool) {
    if s.set_nonblocking(false).is_err() {
        return;
    }
    let _ = s.set_nodelay(true);
    let mut rest = Vec::new();
    while !stop.load(Ordering::SeqCst) {
        let (answer, keep) = match http::read(&mut s, &mut rest, i.limits.idle, i.limits.request) {
            // switched off while this connection was silent
            Ok(_) if stop.load(Ordering::SeqCst) => return,
            Ok(r) => (i.answer(&r, ip, addr, stop), !r.close),
            Err(ReadError::Status(n)) => (Response::status(n), false),
            Err(ReadError::Quiet) => return,
        };
        if !http::write(&mut s, &answer, keep, i.limits.answer) {
            return;
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Greeting {
    id: String,
    enc: String,
    text: String,
}

#[derive(Default, Deserialize)]
struct Hello {
    #[serde(default)]
    name: String,
}

const BINARY: &str = "application/octet-stream";
const JSON: &str = "application/json";

impl Inner {
    fn poke(&self) {
        *lock(&self.rev) += 1;
        self.news.notify_all();
    }

    fn remove(&self, id: &str) -> bool {
        // first the key, then the pages: `greet` looks for the key again when it adds a page
        let ok = lock(&self.devices).remove(id);
        lock(&self.sessions).retain(|_, s| s.device != id);
        lock(&self.outbox).forget(id);
        self.poke();
        self.backend.changed(None);
        ok
    }

    fn answer(&self, r: &Request, ip: Ipv4Addr, addr: SocketAddr, stop: &AtomicBool) -> Response {
        // the literal address of this connection: a name that points here (DNS rebinding) is refused
        let host = addr.to_string();
        if r.host != host {
            return Response::status(421);
        }
        let own = format!("http://{host}");
        if r.origin.as_ref().is_some_and(|o| *o != own) || (r.post && r.origin.is_none()) {
            return Response::status(403);
        }
        if !r.post {
            if r.path == "/key" {
                return self.json(&json!({ "key": B64.encode(self.host.public()), "place": self.place }));
            }
            return files::find(&r.path).map_or_else(|| Response::status(404), |(kind, body)| Response { status: 200, kind, body: body.to_vec() });
        }
        // a foreign page would have to ask before sending this type, and the question (OPTIONS) is refused
        if r.kind != BINARY {
            return Response::status(415);
        }
        match r.path.as_str() {
            "/open" => self.greet(&r.body, ip),
            "/m" => self.message(&r.body, stop),
            _ => Response::status(404),
        }
    }

    fn json(&self, v: &Value) -> Response {
        Response { status: 200, kind: JSON, body: v.to_string().into_bytes() }
    }

    fn too_many_greetings(&self, ip: Ipv4Addr) -> bool {
        let (mut g, now) = (lock(&self.greetings), Instant::now());
        g.retain(|_, (_, since)| now.duration_since(*since) < Duration::from_secs(60));
        let e = g.entry(ip.into()).or_insert((0, now));
        e.0 += 1;
        e.0 > self.limits.greetings
    }

    /// A phone comes in: with the code, or with the key it got the last time.
    fn greet(&self, body: &[u8], ip: Ipv4Addr) -> Response {
        if self.too_many_greetings(ip) {
            return Response::status(429);
        }
        let Ok(g) = serde_json::from_slice::<Greeting>(body) else { return Response::status(400) };
        let (Ok(enc), Ok(sealed)) = (B64.decode(&g.enc), B64.decode(&g.text)) else { return Response::status(400) };
        let now = self.backend.now();
        let (device, session) = if g.id == PAIR_ID {
            match self.pair(&enc, &sealed, now) {
                Ok(x) => x,
                Err(n) => return Response::status(n),
            }
        } else {
            let Some(key) = lock(&self.devices).key(&g.id, now) else { return Response::status(403) };
            let Some(o) = self.host.open(&g.id, &key, &enc, &sealed) else { return Response::status(403) };
            (g.id, o.session)
        };
        let (Some(sid), Some(salt)) = (random::<16>(), random::<16>()) else { return Response::status(500) };
        let mut all = lock(&self.sessions);
        // removed on the PC while its greeting was read
        if !lock(&self.devices).has(&device) {
            return Response::status(403);
        }
        // sweep, then make room: greetings nobody followed up go first
        all.retain(|_, s| s.used.elapsed() < IDLE);
        while all.len() >= self.limits.sessions {
            let Some(old) = all.iter().min_by_key(|(_, s)| (s.proven, s.used)).map(|(k, _)| *k) else { break };
            all.remove(&old);
        }
        all.insert(sid, Session::new(&device, SessionKeys::new(&session, &salt), Instant::now()));
        self.json(&json!({ "sid": hex(&sid), "salt": hex(&salt), "device": device }))
    }

    fn pair(&self, enc: &[u8], sealed: &[u8], now: i64) -> Result<(String, crate::crypto::Key), u16> {
        // held to the end: of two phones with the same code one gets in
        let mut offer = lock(&self.offer);
        let Some(key) = offer.as_ref().and_then(|o| o.key(Instant::now())) else { return Err(410) };
        let Some(o) = self.host.open(PAIR_ID, &key, enc, sealed) else {
            let over = offer.as_mut().is_some_and(Offer::missed);
            drop(offer);
            if over {
                self.backend.changed(None);
            }
            return Err(403);
        };
        let hello: Hello = serde_json::from_slice(&o.text).unwrap_or_default();
        let added = lock(&self.devices).add(&hello.name, o.device, now);
        *offer = None;
        drop(offer);
        match added {
            Ok(d) => {
                self.backend.changed(Some(&d.name));
                Ok((d.id, o.session))
            }
            Err(e) => {
                self.backend.changed(None);
                Err(if e == AddError::Full { 409 } else { 500 })
            }
        }
    }

    /// `session id | number | sealed command`. Whatever is wrong with it, the answer is the same: this session does not exist.
    fn message(&self, body: &[u8], stop: &AtomicBool) -> Response {
        let gone = || Response::status(401);
        if body.len() < 24 + 16 {
            return gone();
        }
        let (Ok(sid), Ok(seq)) = (<[u8; 16]>::try_from(&body[..16]), <[u8; 8]>::try_from(&body[16..24]).map(u64::from_be_bytes)) else { return gone() };
        let now = Instant::now();
        let (keys, device, plain, first, fast) = {
            let mut all = lock(&self.sessions);
            let Some(s) = all.get_mut(&sid).filter(|s| s.used.elapsed() < IDLE) else { return gone() };
            let Some(plain) = s.window.fresh(seq).then(|| s.keys.open(&sid, seq, &body[24..])).flatten() else { return gone() };
            s.window.take(seq);
            s.used = now;
            (s.keys.clone(), s.device.clone(), plain, !std::mem::replace(&mut s.proven, true), s.spend(now))
        };
        if first {
            // one page per phone: the older one ends
            lock(&self.sessions).retain(|k, s| *k == sid || s.device != device);
            // the list belongs to a parent: from a child's profile nothing is written to it
            if !self.backend.only_questions() {
                lock(&self.devices).seen(&device, self.backend.now());
            }
            self.news.notify_all();
            self.backend.changed(None);
        }
        let out = if fast { Command::parse(&plain).and_then(|c| self.run(c, &sid, &device, stop)) } else { Err(Refusal::Slow) };
        let out = out.unwrap_or_else(|e| Out::Json(json!({ "e": e })));
        // one byte says what follows: { a JSON object, 3 a piece of what was sent, else the kind of picture
        let text = match out {
            Out::Json(v) => v.to_string().into_bytes(),
            Out::Piece(mut b) => {
                b.insert(0, 3);
                b
            }
            Out::Picture(kind, mut b) => {
                b.insert(
                    0,
                    match kind {
                        "image/png" => 1,
                        "image/webp" => 2,
                        _ => 0,
                    },
                );
                b
            }
        };
        keys.seal(&sid, seq, &text).map_or_else(gone, |body| Response { status: 200, kind: BINARY, body })
    }

    fn run(&self, c: Command, sid: &[u8; 16], device: &str, stop: &AtomicBool) -> Result<Out, Refusal> {
        let b = &self.backend;
        let done = |ok: bool| if ok { Ok(Out::Json(json!({ "ok": true }))) } else { Err(Refusal::Failed) };
        if b.only_questions() && !matches!(c, Command::Wait { .. } | Command::Answer { .. }) {
            return Err(Refusal::Closed);
        }
        match c {
            Command::Wait { rev } => self.wait(rev, sid, device, stop),
            Command::Answer { n, a } => {
                if !lock(&self.devices).answers(device) {
                    return Err(Refusal::Closed);
                }
                let ok = b.reply(&n, a);
                self.poke(); // another phone stops asking
                if ok {
                    done(true)
                } else {
                    Err(Refusal::Gone)
                }
            }
            Command::Nav { d } => {
                let ui = b.ui();
                policy::may_step(&ui, b.game_active(), d)?;
                b.step(d, &ui);
                done(true)
            }
            Command::Text { field, v, done: enter } => {
                let ui = b.ui();
                let confirm = policy::may_type(&ui, b.game_active(), field)?;
                if enter && !confirm {
                    return Err(Refusal::Closed);
                }
                let f = ui.field.unwrap_or_default();
                let one_line = if f.lines { v } else { v.replace('\n', " ") };
                let max = if f.max == 0 { crate::command::MAX_TEXT } else { f.max as usize };
                b.text(field, &one_line.chars().take(max).collect::<String>(), enter);
                done(true)
            }
            Command::Games { q, installed, from, n } => {
                let (total, games) = b.games(q.trim(), installed, from, n);
                Ok(Out::Json(json!({ "total": total, "games": games })))
            }
            Command::Game { id } => b.game(&id).map(|g| Out::Json(json!({ "game": g }))).ok_or(Refusal::Gone),
            Command::Cover { id, wide } => b.picture(&id, wide).map(|(k, p)| Out::Picture(k, p)).ok_or(Refusal::Gone),
            Command::Play { id } => {
                if b.game_active() {
                    return Err(Refusal::Game);
                }
                if !b.game(&id).is_some_and(|g| g.installed) {
                    return Err(Refusal::Gone);
                }
                done(b.play(&id))
            }
            Command::Next {} => Ok(Out::Json(json!({ "games": b.next() }))),
            Command::Place { id, on, before } => {
                // a hidden game must not be told from an unknown one, not even as a neighbour
                if [Some(&id), before.as_ref()].into_iter().flatten().any(|id| b.game(id).is_none()) {
                    return Err(Refusal::Gone);
                }
                b.place(&id, on, before.as_deref())?;
                self.poke();
                done(true)
            }
            Command::Note { id, v, was } => {
                if b.game(&id).is_none() {
                    return Err(Refusal::Gone);
                }
                let done = b.set_note(&id, &was, &v);
                let note = || b.game(&id).map(|g| g.note).unwrap_or_default();
                match done {
                    Ok(()) => {
                        self.poke();
                        Ok(Out::Json(json!({ "ok": true, "note": note() })))
                    }
                    Err(Refusal::Changed) => Ok(Out::Json(json!({ "e": Refusal::Changed, "note": note() }))),
                    Err(e) => Err(e),
                }
            }
            Command::Volume { v } => done(b.set_volume(v)),
            Command::Mute { on } => {
                let ok = b.set_muted(on);
                self.poke(); // the button shows what the PC says
                done(ok)
            }
            Command::Power { a, yes } => {
                let (can, game, now) = (b.power(), b.game_active(), Instant::now());
                if !(match a {
                    crate::Action::Sleep => can.sleep,
                    crate::Action::Shutdown => can.shutdown,
                }) {
                    return Err(Refusal::Failed);
                }
                let mut all = lock(&self.sessions);
                let s = all.get_mut(sid).ok_or(Refusal::Gone)?;
                let Some(n) = yes else {
                    let number = random::<4>().map(u32::from_be_bytes).ok_or(Refusal::Failed)?;
                    s.ask(number, a, game, now);
                    return Ok(Out::Json(json!({ "ask": number, "game": game })));
                };
                let ok = s.answer(n, a, game, now);
                drop(all);
                if !ok {
                    return Err(Refusal::Gone);
                }
                done(b.run_power(a, game))
            }
            Command::Sent { n, part } => {
                // the disk is read without the lock
                let data = lock(&self.outbox).data(device, n, Instant::now()).ok_or(Refusal::Gone)?;
                sent::piece(&data, part).map(Out::Piece).ok_or(Refusal::Gone)
            }
            Command::Got { n } => {
                if lock(&self.outbox).done(device, n) {
                    self.poke();
                }
                done(true)
            }
            Command::Leave {} => {
                self.remove(device);
                done(true)
            }
        }
    }

    /// Answers at once when the phone does not know the present state, else when it changes or the time is over.
    fn wait(&self, known: Option<u64>, sid: &[u8; 16], device: &str, stop: &AtomicBool) -> Result<Out, Refusal> {
        let my = {
            let mut all = lock(&self.sessions);
            let s = all.get_mut(sid).ok_or(Refusal::Gone)?;
            s.wait += 1;
            s.wait
        };
        self.news.notify_all(); // an older `wait` of this page ends
        let until = Instant::now() + self.limits.wait;
        let mut rev = lock(&self.rev);
        while Some(*rev) == known {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() || stop.load(Ordering::SeqCst) || lock(&self.sessions).get(sid).is_none_or(|s| s.wait != my) {
                break;
            }
            // a second at most: `stop` has no way to wake this
            rev = self.news.wait_timeout(rev, left.min(Duration::from_secs(1))).unwrap_or_else(std::sync::PoisonError::into_inner).0;
        }
        let at = *rev;
        drop(rev);
        if let Some(s) = lock(&self.sessions).get_mut(sid) {
            s.used = Instant::now();
        } else {
            return Err(Refusal::Gone);
        }
        let b = &self.backend;
        if b.only_questions() {
            let may = lock(&self.devices).answers(device);
            let question = b.question().filter(|_| may);
            return Ok(Out::Json(json!({ "rev": at, "lang": b.lang(), "child": { "may": may, "question": question } })));
        }
        let (ui, game) = (b.ui(), b.game_active());
        Ok(Out::Json(json!({
            "rev": at, "lang": b.lang(), "zone": policy::zone(&ui, game), "field": policy::shown_field(&ui, game),
            "next": b.next().into_iter().map(|g| g.id).collect::<Vec<_>>(),
            "now": b.playing(), "link": b.link().filter(|l| l.url.starts_with("https://")), "volume": b.volume(), "power": b.power(),
            "sent": lock(&self.outbox).list(device, Instant::now()),
        })))
    }
}

enum Out {
    Json(Value),
    Picture(&'static str, Vec<u8>),
    Piece(Vec<u8>),
}
