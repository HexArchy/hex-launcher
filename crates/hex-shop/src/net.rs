//! Blocking HTTP with a host allow-list of its own (hex-shop never widens `hex_store::steamart::url_allowed`).

use std::collections::{HashMap, VecDeque};
use std::fmt::Write as _;
use std::io::Read;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NetError {
    #[error("blocked host")]
    Blocked,
    #[error("not found")]
    NotFound,
    #[error("forbidden")]
    Forbidden,
    #[error("http status {0}")]
    Status(u16),
    #[error("network: {0}")]
    Net(String),
    /// Our own request budget is used up. Nothing was sent, so the host is not marked down.
    #[error("rate cap reached")]
    Capped,
}

pub trait Http: Send + Sync {
    fn get(&self, url: &str) -> Result<Vec<u8>, NetError>;
    /// POST a JSON body. The default refuses: not every transport supports it.
    fn post_json(&self, _url: &str, _headers: &[(&str, &str)], _body: &str) -> Result<Vec<u8>, NetError> {
        Err(NetError::Blocked)
    }
    /// POST form fields, for the few reads of Steam that take their question this way.
    fn post_form(&self, _url: &str, _fields: &[(&str, &str)]) -> Result<Vec<u8>, NetError> {
        Err(NetError::Blocked)
    }
}

const HOSTS: [&str; 14] = [
    "steamcommunity.com",
    "store.epicgames.com",
    "store.steampowered.com",
    "api.steampowered.com",
    "store-site-backend-static.ak.epicgames.com",
    "www.cbr.ru",
    "plati.market",
    "plati.io",
    "catalog.gog.com",
    "www.pcgamingwiki.com",
    "howlongtobeat.com",
    // Riot sites: facts for Riot games, which are not on Steam
    "playvalorant.com",
    "www.leagueoflegends.com",
    // facts for games that are not on Steam
    "www.wikidata.org",
];

/// https only, no credentials / odd ports / backslashes in the authority, host exactly one of [`HOSTS`], `*.steamstatic.com`, or the
/// Wikipedia of a language of the interface.
pub fn allowed(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    if url.chars().any(|c| c.is_control() || c.is_whitespace() || c == '\\') {
        return false;
    }
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let auth = &rest[..end];
    if auth.is_empty() || auth.contains('@') {
        return false;
    }
    let host = match auth.rsplit_once(':') {
        Some((h, "443")) => h,
        Some(_) => return false,
        None => auth,
    };
    let host = host.to_ascii_lowercase();
    let wiki = |l: &str| hex_core::Lang::ALL.iter().any(|x| x.short() == l);
    HOSTS.contains(&host.as_str())
        || host.strip_suffix(".steamstatic.com").is_some_and(|h| !h.is_empty())
        || host.strip_suffix(".wikipedia.org").is_some_and(wiki)
}

fn host_of(url: &str) -> &str {
    let rest = url.strip_prefix("https://").unwrap_or(url);
    rest.split(['/', '?', '#', ':']).next().unwrap_or("")
}

/// Steam courtesy limit: at least `gap` between calls and `cap` calls per `window`. Over the cap the caller serves its cache only.
pub struct RateGate {
    gap: Duration,
    cap: usize,
    window: Duration,
    log: Mutex<VecDeque<Instant>>,
    /// When it was last said that the window is full.
    told: Mutex<Option<Instant>>,
}

impl RateGate {
    pub fn new(gap: Duration, cap: usize, window: Duration) -> Self {
        RateGate { gap, cap, window, log: Mutex::new(VecDeque::new()), told: Mutex::new(None) }
    }
    pub fn steam() -> Self {
        RateGate::new(Duration::from_millis(200), 150, Duration::from_secs(300))
    }
    /// Reserves the next start slot (at least `gap` after the previous one) and waits for it outside the lock, so calls
    /// from several threads overlap in flight while their starts stay spaced; `false` when the window is full (no call).
    pub fn acquire(&self) -> bool {
        let wait = {
            let mut log = self.log.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let now = Instant::now();
            while log.front().is_some_and(|t| now.saturating_duration_since(*t) > self.window) {
                log.pop_front();
            }
            if log.len() >= self.cap {
                return false;
            }
            let slot = match log.back() {
                Some(last) if *last + self.gap > now => *last + self.gap,
                _ => now,
            };
            log.push_back(slot);
            slot.saturating_duration_since(now)
        };
        if !wait.is_zero() {
            std::thread::sleep(wait);
        }
        true
    }

    /// Whether a full window is news: once per window.
    fn first_full(&self) -> bool {
        let mut told = self.told.lock().unwrap_or_else(PoisonError::into_inner);
        let news = told.is_none_or(|t| t.elapsed() > self.window);
        if news {
            *told = Some(Instant::now());
        }
        news
    }
}

/// The budgets of Steam's two addresses. The store pages answer with 403 for minutes when asked too much; the service for names and news
/// is another machine with a limit of its own, so neither uses up the calls of the other.
struct Gates {
    store: RateGate,
    store_bg: RateGate,
    api: RateGate,
    api_bg: RateGate,
}

impl Gates {
    fn new(front: impl Fn() -> RateGate, back: impl Fn() -> RateGate) -> Gates {
        Gates { store: front(), store_bg: back(), api: front(), api_bg: back() }
    }

    fn pass(&self, url: &str) -> Result<(), NetError> {
        let (gate, name) = match (host_of(url), is_background()) {
            ("store.steampowered.com", false) => (&self.store, "steam store"),
            ("store.steampowered.com", true) => (&self.store_bg, "steam store, background"),
            ("api.steampowered.com", false) => (&self.api, "steam api"),
            ("api.steampowered.com", true) => (&self.api_bg, "steam api, background"),
            _ => return Ok(()),
        };
        if gate.acquire() {
            return Ok(());
        }
        if let Some(note) = ON_FULL.get().filter(|_| gate.first_full()) {
            note(name);
        }
        Err(NetError::Capped)
    }
}

static ON_FULL: std::sync::OnceLock<fn(&str)> = std::sync::OnceLock::new();

/// Who is told, once per window, that a budget is used up; it gets the name of the budget, never an address.
pub fn on_full(note: fn(&str)) {
    let _ = ON_FULL.set(note);
}

thread_local! {
    static BACKGROUND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `f` as background work: its Steam calls use a separate, smaller budget, so warm-ups and refresh passes never use up
/// the calls a search or a game page (the user waiting) needs.
pub fn as_background<R>(f: impl FnOnce() -> R) -> R {
    let prev = BACKGROUND.with(|b| b.replace(true));
    let r = f();
    BACKGROUND.with(|b| b.set(prev));
    r
}

pub fn is_background() -> bool {
    BACKGROUND.with(std::cell::Cell::get)
}

pub struct UreqHttp {
    agent: ureq::Agent,
    gates: Gates,
}

/// Of an answer as it is read, unpacked: a small one cannot grow beyond it.
const MAX_BYTES: u64 = 2 * 1024 * 1024;

impl UreqHttp {
    pub fn new() -> Result<Self, String> {
        let tls = hex_sources::tls::connector().map_err(|e| e.to_string())?;
        let agent = ureq::AgentBuilder::new()
            .tls_connector(std::sync::Arc::new(tls))
            .timeout_connect(Duration::from_secs(10))
            .timeout(Duration::from_secs(25))
            .redirects(0)
            // a store page asks Steam for several things at once: their connections are kept for the next page
            .max_idle_connections_per_host(4)
            // Wikimedia answers generic agents with 429: say who we are and link the public project page.
            .user_agent(concat!("HexLauncher/", env!("CARGO_PKG_VERSION"), " (+https://github.com/HexArchy/hex-launcher)"))
            .build();
        let background = || RateGate::new(Duration::from_millis(600), 60, Duration::from_secs(300));
        Ok(UreqHttp { agent, gates: Gates::new(RateGate::steam, background) })
    }

    fn once(&self, url: &str) -> Result<Result<Vec<u8>, String>, NetError> {
        self.gates.pass(url)?;
        match self.agent.get(url).call() {
            // With `redirects(0)` ureq 2 returns a 3xx as Ok (only >= 400 is an Err): follow it, never read it as the body.
            Ok(r) if (300..400).contains(&r.status()) => redirect_target(url, &r),
            Ok(r) => Ok(Ok(read_body(r)?)),
            Err(ureq::Error::Status(301 | 302 | 303 | 307 | 308, r)) => redirect_target(url, &r),
            Err(e) => Err(map_error(e)),
        }
    }
}

fn redirect_target(url: &str, r: &ureq::Response) -> Result<Result<Vec<u8>, String>, NetError> {
    match r.header("Location") {
        Some(l) => Ok(Err(resolve(url, l))),
        None => Err(NetError::Status(r.status())),
    }
}

fn read_body(r: ureq::Response) -> Result<Vec<u8>, NetError> {
    let mut buf = Vec::new();
    match r.into_reader().take(MAX_BYTES).read_to_end(&mut buf) {
        // an empty answer that says it is packed; one that broke off carries ureq's own words in the error
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof && buf.is_empty() && e.get_ref().is_none() => Ok(buf),
        Err(e) => Err(NetError::Net(e.to_string())),
        Ok(_) => Ok(buf),
    }
}

fn map_error(e: ureq::Error) -> NetError {
    match e {
        ureq::Error::Status(404 | 410, _) => NetError::NotFound,
        ureq::Error::Status(400 | 403, _) => NetError::Forbidden,
        ureq::Error::Status(code, _) => NetError::Status(code),
        e => NetError::Net(e.to_string()),
    }
}

fn resolve(base: &str, loc: &str) -> String {
    if loc.starts_with("https://") || loc.starts_with("http://") {
        loc.to_string()
    } else if let Some(p) = loc.strip_prefix('/') {
        format!("https://{}/{p}", host_of(base))
    } else {
        String::new() // relative paths are not followed
    }
}

impl Http for UreqHttp {
    fn post_form(&self, url: &str, fields: &[(&str, &str)]) -> Result<Vec<u8>, NetError> {
        if !allowed(url) {
            return Err(NetError::Blocked);
        }
        self.gates.pass(url)?;
        read_body(self.agent.post(url).send_form(fields).map_err(map_error)?)
    }
    fn post_json(&self, url: &str, headers: &[(&str, &str)], body: &str) -> Result<Vec<u8>, NetError> {
        if !allowed(url) {
            return Err(NetError::Blocked);
        }
        let mut req = self.agent.post(url).set("Content-Type", "application/json");
        for (k, v) in headers {
            req = req.set(k, v);
        }
        read_body(req.send_string(body).map_err(map_error)?)
    }
    fn get(&self, url: &str) -> Result<Vec<u8>, NetError> {
        if !allowed(url) {
            return Err(NetError::Blocked);
        }
        let mut cur = url.to_string();
        for _ in 0..4 {
            match self.once(&cur)? {
                Ok(b) => return Ok(b),
                Err(next) => {
                    if !allowed(&next) {
                        return Err(NetError::Blocked);
                    }
                    cur = next;
                }
            }
        }
        Err(NetError::Net("too many redirects".into()))
    }
}

/// Percent-encode a query component (UTF-8).
pub fn enc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            o.push(b as char);
        } else {
            let _ = write!(o, "%{b:02X}");
        }
    }
    o
}

/// Test double: exact URL -> body; anything else is `NotFound`. Counts calls.
#[derive(Default)]
pub struct FakeHttp {
    pub map: Mutex<HashMap<String, Vec<u8>>>,
    /// Substring routes, tried after the exact map (`set_contains` for an existing needle replaces its body in place).
    pub routes: Mutex<Vec<(String, Vec<u8>)>>,
    pub calls: Mutex<Vec<String>>,
}

impl FakeHttp {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn with(self, url: &str, body: impl Into<Vec<u8>>) -> Self {
        self.map.lock().unwrap().insert(url.to_string(), body.into());
        self
    }
    pub fn set(&self, url: &str, body: impl Into<Vec<u8>>) {
        self.map.lock().unwrap().insert(url.to_string(), body.into());
    }
    pub fn with_contains(self, needle: &str, body: impl Into<Vec<u8>>) -> Self {
        self.set_contains(needle, body);
        self
    }
    pub fn set_contains(&self, needle: &str, body: impl Into<Vec<u8>>) {
        let mut r = self.routes.lock().unwrap();
        match r.iter_mut().find(|(n, _)| n == needle) {
            Some(e) => e.1 = body.into(),
            None => r.push((needle.to_string(), body.into())),
        }
    }
    pub fn count(&self) -> usize {
        self.calls.lock().unwrap().len()
    }
}

impl Http for FakeHttp {
    fn get(&self, url: &str) -> Result<Vec<u8>, NetError> {
        if !allowed(url) {
            return Err(NetError::Blocked);
        }
        self.calls.lock().unwrap().push(url.to_string());
        if let Some(b) = self.map.lock().unwrap().get(url) {
            return Ok(b.clone());
        }
        let routes = self.routes.lock().unwrap();
        routes.iter().find(|(n, _)| url.contains(n.as_str())).map(|(_, b)| b.clone()).ok_or(NetError::NotFound)
    }
}

/// The next thing sent, waiting until `until` at most (without one: for as long as somebody can still send).
pub(crate) fn next_by<T>(rx: &Receiver<T>, until: Option<Instant>) -> Option<T> {
    match until {
        Some(t) => rx.recv_timeout(t.saturating_duration_since(Instant::now())).ok(),
        None => rx.recv().ok(),
    }
}

/// Work done once at a time on a thread of its own. Whoever needs its result gives it a moment at most.
#[derive(Default)]
pub(crate) struct Errand {
    began: Mutex<Option<Instant>>,
    done: Condvar,
}

impl Errand {
    /// Starts `work`, unless one is under way.
    pub fn start(self: &Arc<Self>, work: impl FnOnce() + Send + 'static) {
        /// Ends the errand even when the work panics.
        struct End(Arc<Errand>);
        impl Drop for End {
            fn drop(&mut self) {
                *self.0.began() = None;
                self.0.done.notify_all();
            }
        }
        {
            let mut began = self.began();
            if began.is_some() {
                return;
            }
            *began = Some(Instant::now());
        }
        let end = End(self.clone());
        std::thread::spawn(move || {
            let _end = end;
            work();
        });
    }

    fn began(&self) -> MutexGuard<'_, Option<Instant>> {
        self.began.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Returns when the work under way has ended, or `most` after it began.
    pub fn wait(&self, most: Duration) {
        let began = self.began();
        let Some(at) = *began else { return };
        let _ = self.done.wait_timeout_while(began, Self::left(most, at.elapsed()), |b| *b == Some(at));
    }

    /// Of `most`, counted from the start of the work: the second caller does not wait again.
    fn left(most: Duration, since: Duration) -> Duration {
        most.saturating_sub(since)
    }
}

/// Failure memory: after a transport error (timeout, DNS, refused) a host is not asked again for a while, so one dead host
/// (CBR, plati...) cannot add its connect timeout to every command. HTTP status errors do not count.
pub struct Backoff {
    inner: std::sync::Arc<dyn Http>,
    failed: Mutex<HashMap<String, Instant>>,
}

/// When the failures of all of them stopped counting.
static FORGIVEN: Mutex<Option<Instant>> = Mutex::new(None);

/// The network is back: every host may be asked again.
pub fn forget_failures() {
    *FORGIVEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Instant::now());
}

impl Backoff {
    pub fn new(inner: std::sync::Arc<dyn Http>) -> Backoff {
        Backoff { inner, failed: Mutex::new(HashMap::default()) }
    }

    fn pause(host: &str) -> Duration {
        Duration::from_secs(if host == "www.cbr.ru" { 600 } else { 60 })
    }
}

impl Http for Backoff {
    fn get(&self, url: &str) -> Result<Vec<u8>, NetError> {
        let host = url.strip_prefix("https://").unwrap_or(url).split(['/', '?', '#']).next().unwrap_or("").to_ascii_lowercase();
        if let Some(t) = self.failed.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&host) {
            let forgiven = FORGIVEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner).is_some_and(|f| f >= *t);
            if t.elapsed() < Self::pause(&host) && !forgiven {
                return Err(NetError::Net("host recently unreachable".into()));
            }
        }
        let r = self.inner.get(url);
        let mut f = self.failed.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        match &r {
            Err(NetError::Net(_)) => {
                f.insert(host, Instant::now());
            }
            Ok(_) => {
                f.remove(&host);
            }
            _ => {}
        }
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allow_list() {
        assert!(allowed("https://store.steampowered.com/api/appdetails?appids=1"));
        assert!(allowed("https://plati.market/api/search.ashx?query=x"));
        assert!(allowed("https://shared.akamai.steamstatic.com/a.jpg"));
        assert!(allowed("https://www.cbr.ru:443/scripts/XML_daily.asp"));
        assert!(!allowed("http://plati.market/x"));
        assert!(!allowed("https://plati.market@evil.com/x"));
        assert!(!allowed("https://plati.market.evil.com/x"));
        assert!(!allowed("https://evil.com/plati.market"));
        assert!(!allowed("https://plati.market:8443/x"));
        assert!(!allowed("https://plati.market\\@evil.com/"));
        assert!(!allowed("https://steamstatic.com/x"));
        assert!(!allowed("https://evilsteamstatic.com/x"));
        assert!(!allowed("https://localhost/x"));
        assert!(!allowed("file:///c:/x"));
        assert!(!allowed(""));
        // the article about a game is read in the language of the interface
        for l in hex_core::Lang::ALL {
            assert!(allowed(&format!("https://{}.wikipedia.org/w/api.php?titles=x", l.short())), "{l:?}");
        }
        for h in ["wikipedia.org", "xx.wikipedia.org", "ru.m.wikipedia.org", "evil.com.wikipedia.org", "ru.wikipedia.org.evil.com", "ruwikipedia.org"] {
            assert!(!allowed(&format!("https://{h}/x")), "{h}");
        }
    }

    #[test]
    fn rate_gate_caps() {
        let g = RateGate::new(Duration::from_millis(0), 3, Duration::from_secs(60));
        assert!(g.acquire() && g.acquire() && g.acquire());
        assert!(!g.acquire());
    }

    #[test]
    fn each_address_of_steam_has_its_own_budget() {
        let (store, api) = ("https://store.steampowered.com/api/x", "https://api.steampowered.com/IStoreBrowseService/x");
        let free = |cap| move || RateGate::new(Duration::ZERO, cap, Duration::from_secs(60));
        let full = |url: &str| {
            let g = Gates::new(free(2), free(1));
            assert!(g.pass(url).is_ok() && g.pass(url).is_ok());
            assert_eq!(g.pass(url), Err(NetError::Capped));
            g
        };
        let g = full(api);
        assert!(g.pass(store).is_ok(), "a full window of one leaves the other free");
        assert!(as_background(|| g.pass(api)).is_ok(), "and that of the background");
        assert_eq!(as_background(|| g.pass(api)), Err(NetError::Capped));
        assert!(as_background(|| g.pass(store)).is_ok());
        assert!(g.pass(store).is_ok());
        assert!(full(store).pass(api).is_ok());
        for _ in 0..5 {
            assert!(g.pass("https://catalog.gog.com/v1").is_ok(), "nobody else is counted");
        }
        assert!(!allowed("https://api.steampowered.com.evil/x"));
        assert!(g.api.first_full() && !g.api.first_full(), "said once per window");
    }

    #[test]
    fn rate_gate_spaces_starts_without_serialising_threads() {
        let gap = Duration::from_millis(20);
        let g = std::sync::Arc::new(RateGate::new(gap, 100, Duration::from_secs(60)));
        let hs: Vec<_> = (0..4)
            .map(|_| {
                std::thread::spawn({
                    let g = g.clone();
                    move || g.acquire()
                })
            })
            .collect();
        assert!(hs.into_iter().all(|h| h.join().unwrap()));
        let slots: Vec<Instant> = g.log.lock().unwrap().iter().copied().collect();
        assert!(slots.len() == 4 && slots.windows(2).all(|w| w[1] - w[0] >= gap), "{slots:?}");

        // who waits holds no lock: the slot is taken and can be read long before its hour has passed (nobody joins that thread)
        let g = std::sync::Arc::new(RateGate::new(Duration::from_secs(3600), 100, Duration::from_secs(7200)));
        assert!(g.acquire());
        std::thread::spawn({
            let g = g.clone();
            move || g.acquire()
        });
        let t0 = Instant::now();
        while g.log.try_lock().map_or(0, |l| l.len()) < 2 {
            assert!(t0.elapsed() < Duration::from_secs(60), "the second start never took its slot");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn our_own_rate_cap_does_not_mark_the_host_down() {
        struct Seq(Mutex<Vec<Result<Vec<u8>, NetError>>>);
        impl Http for Seq {
            fn get(&self, _: &str) -> Result<Vec<u8>, NetError> {
                self.0.lock().unwrap().remove(0)
            }
        }
        let url = "https://store.steampowered.com/api/storesearch/?term=x";
        let b = Backoff::new(std::sync::Arc::new(Seq(Mutex::new(vec![
            Err(NetError::Capped),
            Ok(b"{}".to_vec()),
            Err(NetError::Net("reset".into())),
            Ok(Vec::new()),
        ]))));
        assert!(matches!(b.get(url), Err(NetError::Capped)));
        assert!(b.get(url).is_ok(), "a cap is no reason to pause the host");
        assert!(matches!(b.get(url), Err(NetError::Net(_))));
        assert!(matches!(b.get(url), Err(NetError::Net(m)) if m.contains("recently")), "a real network error still pauses it");
        forget_failures();
        assert!(b.get(url).is_ok(), "the network is back");
    }

    #[test]
    fn an_errand_runs_once_at_a_time_and_nobody_waits_longer_than_said() {
        let e = Arc::new(Errand::default());
        e.wait(Duration::from_secs(60)); // nothing is under way
        let (go, gate) = std::sync::mpsc::channel::<()>();
        e.start(move || {
            let _ = gate.recv();
        });
        e.start(|| panic!("a second one must not start"));
        let t0 = Instant::now();
        e.wait(Duration::from_millis(60));
        assert!(t0.elapsed() >= Duration::from_millis(50) && e.began().is_some(), "back although the work goes on: {:?}", t0.elapsed());
        let ms = Duration::from_millis;
        assert_eq!((Errand::left(ms(60), ms(20)), Errand::left(ms(60), ms(60)), Errand::left(ms(60), ms(90))), (ms(40), ms(0), ms(0)));
        go.send(()).unwrap();
        e.wait(Duration::from_secs(60));
        assert!(e.began().is_none(), "over");
    }

    /// 64 KB of zeros, packed. Packed pieces may follow one another: many of them are one long answer.
    fn packed() -> Vec<u8> {
        let head = [31, 139, 8, 0, 0, 0, 0, 0, 2, 10, 237, 193, 1, 1, 0, 0, 0, 128, 144, 254, 175, 238, 8, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let tail = [0, 0, 0, 0, 0, 106, 235, 142, 151, 215, 0, 0, 1, 0];
        [&head[..], &[0u8; 49], &tail].concat()
    }

    /// Asks a server of this test that answers with `head` and `body`; the request it saw comes back too.
    fn ask(head: &str, body: Vec<u8>) -> (String, Result<Vec<u8>, NetError>) {
        use std::io::{BufRead, BufReader, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/x", server.local_addr().unwrap());
        let head = format!("HTTP/1.1 200 OK\r\n{head}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len());
        let serve = std::thread::spawn(move || {
            let (mut s, _) = server.accept().unwrap();
            let seen: Vec<String> = BufReader::new(s.try_clone().unwrap()).lines().map(Result::unwrap).take_while(|l| !l.is_empty()).collect();
            // whoever has read enough hangs up
            let _ = s.write_all(head.as_bytes()).and_then(|()| s.write_all(&body));
            seen.join("\n").to_lowercase()
        });
        let r = ureq::AgentBuilder::new().timeout(Duration::from_secs(20)).build().get(&url).call().unwrap();
        let got = read_body(r);
        (serve.join().unwrap(), got)
    }

    #[test]
    fn packed_answers_are_asked_for_and_cut_at_the_limit_once_unpacked() {
        let (seen, got) = ask("Content-Encoding: gzip\r\n", packed());
        assert!(seen.contains("accept-encoding: gzip"), "{seen}");
        assert_eq!(got.unwrap(), vec![0u8; 64 * 1024]);
        // 6 KB that would be 4 MB
        let (_, got) = ask("Content-Encoding: gzip\r\n", packed().repeat(64));
        assert_eq!(got.unwrap().len() as u64, MAX_BYTES);
        // an answer that broke off is no answer
        let (_, got) = ask("Content-Encoding: gzip\r\n", packed()[..60].to_vec());
        assert!(matches!(got, Err(NetError::Net(_))), "{got:?}");
        let (_, got) = ask("Content-Encoding: gzip\r\n", vec![]);
        assert_eq!(got.unwrap(), b"", "nothing, said to be packed");
        let (_, got) = ask("Content-Length: 9\r\n", vec![]);
        assert!(matches!(got, Err(NetError::Net(_))), "{got:?}");
    }

    #[test]
    fn encodes_utf8() {
        assert_eq!(enc("Elden Ring"), "Elden%20Ring");
        assert_eq!(enc("Метро"), "%D0%9C%D0%B5%D1%82%D1%80%D0%BE");
    }

    #[test]
    fn redirect_targets_are_resolved_and_checked() {
        assert_eq!(resolve("https://a.b/x", "/y"), "https://a.b/y");
        assert!(!allowed(&resolve("https://plati.market/x", "https://evil.com/")));
        assert_eq!(resolve("https://a.b/x", "y"), "");
    }
}
