//! Hex on the phone, the app's side: the switch, what the server may read and do, and the commands of Settings > Phone.
//! The server, the pairing and the rules about what is allowed when: crate `hex-phone`. Design and threats: docs/phone.md.
//!
//! A step from the phone becomes an event for the launcher's own page (js/phone.js); no key press of the system is ever made.

use crate::state::AppState;
use hex_core::{Game, GameRunState};
use hex_phone::{Action, Backend, GameCard, Limits, Link, Phone, Playing, PowerCan, Refusal, Step, Ui, Volume};
use hex_platform::couch::{NetworkKind, PowerAction};
use hex_platform::lan::{LanKind, LanNet};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

type CmdResult<T> = Result<T, String>;

const CFG_FILE: &str = "phone.json";
pub(crate) const DEVICES_FILE: &str = "phone.bin";
/// The state of Settings > Phone changed, or a phone came or went. Payload: `{ active, paired }`.
const EVENT_CHANGED: &str = "phone-changed";
const EVENT_STEP: &str = "phone-step";
const EVENT_TEXT: &str = "phone-text";
const EVENT_PLAY: &str = "phone-play";

/// The page presses Play itself, with every question that belongs to it.
pub fn press_play(app: &AppHandle, id: &str) -> bool {
    // it may be hidden behind a game or in a minimised window
    crate::background::page_asked(app);
    // the engine stopped: that brings the page back, and the phone may press again
    if crate::webcrash::page_is_gone() {
        return false;
    }
    app.emit_to("main", EVENT_PLAY, id).is_ok()
}
/// The note of this game was written on the phone.
const EVENT_NOTE: &str = "phone-note";
/// How often the networks are looked at while the switch is on.
pub(crate) const LOOK: Duration = Duration::from_secs(5);
const PORTS_TRIED: u16 = 10;
/// How long a link stays on the phone page when nobody closes it.
const LINK_LIFE: Duration = Duration::from_secs(3 * 3600);
const MAX_PICTURE: u64 = 6 * 1024 * 1024;

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Cfg {
    pub enabled: bool,
    port: u16,
    /// Random name of this profile on this PC: the page keeps one key per place.
    pub place: String,
}

impl Cfg {
    pub fn port(&self) -> u16 {
        Some(self.port).filter(|p| *p >= 1024).unwrap_or(hex_phone::DEFAULT_PORT)
    }
}

/// Why the page can or cannot be reached.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Net {
    #[default]
    Off,
    On,
    /// Connected, but the system calls every network public.
    Public,
    /// Not in a home network.
    None,
    /// No port could be opened.
    Busy,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    enabled: bool,
    /// A phone has the page open.
    active: bool,
    net: Net,
    /// The system tells private and public networks apart.
    knows_public: bool,
    /// Hex can open the page of the system where a network is made private.
    network_settings: bool,
    #[serde(flatten)]
    view: Option<hex_phone::View>,
}

struct Shared {
    app: AppHandle,
    root: PathBuf,
    cfg: Mutex<Cfg>,
    /// Made when the switch is on for the first time: opening the list of phones asks the secret store.
    server: OnceLock<Phone>,
    net: Mutex<Net>,
    ui: Mutex<Ui>,
    lang: Mutex<String>,
    /// Counts switches: the thread that looks after the networks ends when it is not the newest.
    turn: AtomicU64,
    active: AtomicBool,
    games: Mutex<Option<(Instant, Arc<Vec<Game>>)>>,
    /// The page the user sent to the phone ("Guides and maps").
    link: Mutex<Option<(Instant, String, Link)>>,
}

static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();
/// Games that are starting (None) or running (since when). Kept with the switch off too: the phone may come in the middle of a game.
static PLAYING: Mutex<Vec<(String, Option<Instant>)>> = Mutex::new(Vec::new());

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn shared() -> CmdResult<Arc<Shared>> {
    SHARED.get().cloned().ok_or_else(|| "not ready".into())
}

/// Reads the switch and opens the port when it was left on. Called once the window exists.
pub fn start_if_enabled(app: &AppHandle) {
    // no phone steers a child's profile: it would be a way around the screen. A parent's phone may answer the child there (`phoneask.rs`)
    if crate::family::is_child() {
        return;
    }
    let state = app.state::<AppState>();
    let Ok((root, lang)) = state.store.lock().map(|s| (s.paths().root.clone(), s.settings().language.clone())) else { return };
    // until the launcher's page says it: a phone may be there first
    let lang = if lang == "auto" { crate::setup::system_language().into() } else { lang };
    let cfg = read_cfg(&root);
    let on = cfg.enabled && std::env::var("HEX_NO_PHONE").as_deref() != Ok("1");
    let s = Arc::new(Shared {
        app: app.clone(),
        root,
        cfg: Mutex::new(cfg),
        server: OnceLock::new(),
        net: Mutex::default(),
        ui: Mutex::default(),
        lang: Mutex::new(page_lang(&lang)),
        turn: AtomicU64::new(0),
        active: AtomicBool::new(false),
        games: Mutex::default(),
        link: Mutex::default(),
    });
    if SHARED.set(s.clone()).is_ok() && on {
        // the first look at the network and the secret store may take a moment: not on the way to the first picture
        std::thread::spawn(move || s.switch_on());
    }
}

pub(crate) fn read_cfg(root: &Path) -> Cfg {
    // not a plain read: one that is only held right now would count as empty, and be written over with a new place no phone knows.
    // A damaged one is "off", and no older copy with the switch on takes its place
    hex_store::persist::read_json(&root.join(CFG_FILE)).ok().flatten().unwrap_or_default()
}

/// Games that are starting (`false`) or running.
pub fn playing() -> Vec<(String, bool)> {
    lock(&PLAYING).iter().map(|(id, since)| (id.clone(), since.is_some())).collect()
}

/// How long this game runs already; nothing for one that does not.
pub fn played(id: &str) -> Duration {
    lock(&PLAYING).iter().find(|(i, _)| i == id).and_then(|(_, since)| *since).map(|s| s.elapsed()).unwrap_or_default()
}

/// The launch service told that a game starts, runs or ended.
pub fn on_game_state(id: &str, state: GameRunState) {
    {
        let mut p = lock(&PLAYING);
        let at = p.iter().position(|(i, _)| i == id);
        match (state, at) {
            (GameRunState::Launching, None) => p.push((id.into(), None)),
            (GameRunState::Launching, Some(_)) => {}
            (GameRunState::Running, None) => p.push((id.into(), Some(Instant::now()))),
            (GameRunState::Running, Some(i)) => p[i].1 = p[i].1.or_else(|| Some(Instant::now())),
            (GameRunState::Stopped, Some(i)) => drop(p.remove(i)),
            (GameRunState::Stopped, None) => {}
        }
    }
    poke();
}

/// Something an open phone page shows has changed.
pub fn poke() {
    if let Some(s) = SHARED.get().and_then(|s| s.server.get()) {
        s.poke();
    }
}

/// The language of Hex as the phone page takes it.
pub(crate) fn page_lang(tag: &str) -> String {
    hex_core::Lang::from_tag(tag).unwrap_or_default().code().into()
}

/// The library changed: an open phone page may show "Play next".
pub fn on_library() {
    if let Some((s, server)) = SHARED.get().and_then(|s| Some((s, s.server.get()?))) {
        lock(&s.games).take();
        server.poke();
    }
}

/// Shows a link on the phone, to be tapped there. False: no phone has the page open, or the game is none a phone may know of.
pub fn send_link(id: &str, what: &str, url: &str) -> bool {
    let Some(s) = SHARED.get() else { return false };
    let Some(server) = s.server.get().filter(|p| p.in_use()) else { return false };
    let games = s.games(true);
    let Some(game) = tile_of(&games, id) else { return false };
    // the page shows a link it has not shown yet, so every one gets a number of its own
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    *lock(&s.link) = Some((Instant::now(), game.id.clone(), Link { n, what: what.into(), title: game.title.clone(), url: url.into() }));
    server.poke();
    true
}

/// The networks to listen on, and why there is none.
pub(crate) fn choose(nets: &[LanNet]) -> (Vec<LanNet>, Net) {
    let good: Vec<LanNet> = nets.iter().filter(|n| n.usable()).cloned().collect();
    let net = match good.is_empty() {
        false => Net::On,
        true if nets.iter().any(|n| n.kind == LanKind::Public) => Net::Public,
        true => Net::None,
    };
    (good, net)
}

pub(crate) fn dry() -> bool {
    crate::devenv::is_set("HEX_DRY_RUN")
}

impl Shared {
    fn save(&self) -> bool {
        let c = lock(&self.cfg).clone();
        hex_store::persist::write_json_atomic(&self.root.join(CFG_FILE), &c).is_ok()
    }

    fn server(self: &Arc<Self>) -> &Phone {
        self.server.get_or_init(|| {
            let place = {
                let mut c = lock(&self.cfg);
                if c.place.is_empty() {
                    c.place = hex_phone::crypto::random::<16>().map(|b| hex_phone::crypto::hex(&b)).unwrap_or_default();
                }
                c.place.clone()
            };
            Phone::new(self.clone(), &self.root.join(DEVICES_FILE), hex_platform::Platform::shared().sealer_arc(), &place, Limits::default())
        })
    }

    fn switch_on(self: Arc<Self>) {
        let turn = self.turn.fetch_add(1, Ordering::SeqCst) + 1;
        self.server();
        self.look(turn);
        // a pairing code is shown at once while there is no phone yet; Settings asks for it when its page is open
        let me = self.clone();
        let _ = std::thread::Builder::new().name("hex-phone-net".into()).spawn(move || {
            while me.turn.load(Ordering::SeqCst) == turn {
                // with a phone at hand the page wants to know at once; else a changed network can wait while nobody looks
                if me.active.load(Ordering::SeqCst) {
                    std::thread::sleep(LOOK);
                } else {
                    crate::pulse::nap(LOOK, LOOK * 6);
                }
                me.look(turn);
                me.note_active();
            }
        });
    }

    fn switch_off(&self) {
        self.turn.fetch_add(1, Ordering::SeqCst);
        if let Some(s) = self.server.get() {
            s.stop();
        }
        *lock(&self.net) = Net::Off;
        lock(&self.link).take();
        self.note_active();
    }

    /// Follows the networks of the PC: a new address is opened, one that is gone or became public is closed.
    fn look(self: &Arc<Self>, turn: u64) {
        let (nets, mut net) = if dry() {
            (vec![LanNet::this_pc()], Net::On)
        } else {
            match hex_platform::Platform::shared().lan().nets() {
                Ok(all) => choose(&all),
                // the system does not answer: nobody says that this is not a public network
                Err(_) => (Vec::new(), Net::None),
            }
        };
        let phone = self.server();
        let first = lock(&self.cfg).port();
        let mut was = lock(&self.net);
        // switched off meanwhile: under the same lock as switch_off's last word
        if self.turn.load(Ordering::SeqCst) != turn {
            return;
        }
        let failed = phone.listen_on(&nets, first);
        if !failed.is_empty() && phone.addresses().is_empty() {
            // another program has the port (or Windows keeps it for itself): the next ones, and the found one is kept
            net = Net::Busy;
            for port in (1..=PORTS_TRIED).map(|i| first.saturating_add(i)) {
                if phone.listen_on(&nets, port).is_empty() {
                    lock(&self.cfg).port = port;
                    self.save();
                    net = Net::On;
                    break;
                }
            }
        }
        let changed = *was != net;
        *was = net;
        drop(was);
        if self.turn.load(Ordering::SeqCst) != turn {
            phone.stop();
            return;
        }
        if changed {
            crate::diag::note(&format!("phone: network {net:?}").to_lowercase());
            self.tell(None);
        }
    }

    /// The page of Hex reports what is on screen only while a phone looks at it.
    fn note_active(&self) {
        let now = self.server.get().is_some_and(Phone::in_use);
        if self.active.swap(now, Ordering::SeqCst) != now {
            if !now {
                // an old report must not say later that Hex is in front
                *lock(&self.ui) = Ui::default();
            }
            self.tell(None);
        }
    }

    fn tell(&self, paired: Option<&str>) {
        let _ = self.app.emit_to("main", EVENT_CHANGED, json!({ "active": self.active.load(Ordering::SeqCst), "paired": paired }));
    }

    fn status(&self) -> Status {
        let p = hex_platform::Platform::shared();
        let enabled = lock(&self.cfg).enabled;
        Status {
            enabled,
            active: self.active.load(Ordering::SeqCst),
            net: *lock(&self.net),
            knows_public: p.lan().support() == hex_platform::Support::Full,
            network_settings: p.os() == hex_platform::Os::Windows,
            view: self.server.get().filter(|_| enabled).map(Phone::view),
        }
    }

    /// The games a phone may know of. `fresh`: not from the copy that saves a grid of covers from reading the library each time.
    fn games(&self, fresh: bool) -> Arc<Vec<Game>> {
        // a profile that waits for its PIN shows nothing on the phone either
        if crate::family::is_shut() {
            return Arc::default();
        }
        let mut kept = lock(&self.games);
        if let Some((at, g)) = kept.as_ref() {
            if !fresh && at.elapsed() < Duration::from_secs(1) {
                return g.clone();
            }
        }
        let state = self.app.state::<AppState>();
        let list = state.store.lock().map(|st| allowed(st.shown_games(), &st.settings().disabled_sources)).unwrap_or_default();
        let list = Arc::new(list);
        *kept = Some((Instant::now(), list.clone()));
        list
    }

    fn note(&self, id: &str) -> String {
        let state = self.app.state::<AppState>();
        let note = state.store.lock().ok().and_then(|st| st.note(id).ok().flatten());
        note.unwrap_or_default()
    }

    fn card(&self, g: &Game) -> GameCard {
        // an emulated game that is not installed waits for its drive too
        let away = g.away || (g.system.is_some() && !g.installed);
        GameCard {
            id: g.id.clone(),
            title: g.title.clone(),
            installed: g.is_ready(),
            away,
            favorite: g.favorite,
            minutes: g.playtime_secs / 60,
            note: String::new(),
        }
    }
}

/// Without hidden games and switched-off stores; what was played last comes first.
fn allowed(games: Vec<Game>, off: &[hex_core::Source]) -> Vec<Game> {
    let mut v: Vec<Game> = games.into_iter().filter(|g| !g.hidden && !off.contains(&g.source)).collect();
    v.sort_by_cached_key(|g| (std::cmp::Reverse(g.last_played), g.title.to_lowercase()));
    v
}

/// "Play next" in its order, of the games a phone may know of.
fn next_of(games: &[Game]) -> Vec<&Game> {
    let mut v: Vec<&Game> = games.iter().filter(|g| g.play_next.is_some()).collect();
    v.sort_by_key(|g| (g.play_next, &g.id));
    v
}

/// For comparing: small letters, and the Turkish dotted and dotless i are one letter.
fn plain(text: &str) -> String {
    text.to_lowercase().replace('ı', "i").replace("i\u{307}", "i")
}

fn matches(g: &Game, text: &str) -> bool {
    let has = |t: &str| plain(t).contains(text);
    text.is_empty() || has(&g.title) || g.original_title.as_deref().is_some_and(has)
}

/// The tile a running copy belongs to.
fn tile_of<'a>(games: &'a [Game], id: &str) -> Option<&'a Game> {
    games.iter().find(|g| g.id == id || g.copies.iter().any(|c| c.id == id))
}

impl Backend for Shared {
    fn ui(&self) -> Ui {
        lock(&self.ui).clone()
    }

    fn lang(&self) -> String {
        lock(&self.lang).clone()
    }

    fn game_active(&self) -> bool {
        self.app.state::<AppState>().launch.any_active()
    }

    fn playing(&self) -> Vec<Playing> {
        let list = lock(&PLAYING).clone();
        if list.is_empty() {
            return Vec::new();
        }
        let games = self.games(true);
        let one = |(id, since): (String, Option<Instant>)| {
            let known = tile_of(&games, &id);
            Playing {
                id: known.map(|g| g.id.clone()).unwrap_or_default(),
                title: known.map(|g| g.title.clone()).unwrap_or_default(),
                note: known.map(|g| self.note(&g.id)).unwrap_or_default(),
                starting: since.is_none(),
                secs: since.map_or(0, |t| t.elapsed().as_secs()),
            }
        };
        list.into_iter().map(one).collect()
    }

    fn games(&self, text: &str, installed: bool, from: usize, count: usize) -> (usize, Vec<GameCard>) {
        let (all, text) = (self.games(from == 0), plain(text));
        let hits: Vec<&Game> = all.iter().filter(|g| (g.installed || !installed) && matches(g, &text)).collect();
        (hits.len(), hits.iter().skip(from).take(count).map(|g| self.card(g)).collect())
    }

    fn game(&self, id: &str) -> Option<GameCard> {
        let games = self.games(true);
        let g = games.iter().find(|g| g.id == id)?;
        Some(GameCard { note: self.note(id), ..self.card(g) })
    }

    fn picture(&self, id: &str, wide: bool) -> Option<(&'static str, Vec<u8>)> {
        let games = self.games(false);
        let g = games.iter().find(|g| g.id == id)?;
        let path = if wide { g.hero.clone() } else { g.cover.clone().or_else(|| g.square.clone()) }?;
        let state = self.app.state::<AppState>();
        if hex_store::is_unc(&path) || !state.images.allowed(&path) {
            return None;
        }
        let path = crate::images::pick_file(&state, path, Some(if wide { 1280 } else { 320 }));
        let kind = crate::images::mime(&path);
        let small = std::fs::metadata(&path).is_ok_and(|m| m.len() <= MAX_PICTURE);
        (small && matches!(kind, "image/jpeg" | "image/png" | "image/webp")).then(|| std::fs::read(&path).ok()).flatten().map(|b| (kind, b))
    }

    fn next(&self) -> Vec<GameCard> {
        next_of(&self.games(false)).into_iter().map(|g| self.card(g)).collect()
    }

    fn link(&self) -> Option<Link> {
        let (_, id, link) = lock(&self.link).clone().filter(|(at, ..)| at.elapsed() < LINK_LIFE)?;
        // hidden since then: its name is not for the phone any more
        tile_of(&self.games(false), &id).map(|_| link)
    }

    fn volume(&self) -> Option<Volume> {
        crate::couch::sound().map(|a| Volume { level: a.volume, muted: a.muted })
    }

    fn power(&self) -> PowerCan {
        let p = crate::couch::abilities();
        PowerCan { sleep: p.sleep, shutdown: p.shutdown }
    }

    fn step(&self, step: Step, at: &Ui) {
        let _ = self.app.emit_to("main", EVENT_STEP, json!({ "step": step, "screen": at.screen, "overlay": at.overlay, "layer": at.layer }));
    }

    fn text(&self, field: u64, text: &str, done: bool) {
        // only to the launcher's own page: what is typed may be a key
        let _ = self.app.emit_to("main", EVENT_TEXT, json!({ "field": field, "text": text, "done": done }));
    }

    fn play(&self, id: &str) -> bool {
        crate::diag::note("phone: play");
        if !crate::sysmod::WEBVIEW_HIDDEN.load(Ordering::SeqCst) {
            // the same way as the Play button: a licence, another Steam account or a chosen launcher is asked for on the TV
            return press_play(&self.app, id);
        }
        // Hex sits in the tray and its page sleeps
        crate::saves::travel::play_asked(&self.app, id).is_ok()
    }

    fn place(&self, id: &str, on: bool, before: Option<&str>) -> Result<(), Refusal> {
        let state = self.app.state::<AppState>();
        let done = state.store.lock().map_err(|_| Refusal::Failed)?.set_play_next(id, on, before);
        done.map_err(|e| if e.to_string() == "full" { Refusal::Full } else { Refusal::Failed })?;
        // the TV shows it, and through `on_library` every open phone page
        crate::commands::emit_library_changed(&self.app).map_err(|_| Refusal::Failed)
    }

    fn set_note(&self, id: &str, was: &str, text: &str) -> Result<(), Refusal> {
        crate::family::may("set_game_note", &json!({ "id": id })).map_err(|_| Refusal::Closed)?;
        let state = self.app.state::<AppState>();
        {
            let mut st = state.store.lock().map_err(|_| Refusal::Failed)?;
            let now = st.note(id).map_err(|_| Refusal::Gone)?.unwrap_or_default();
            if now == text {
                return Ok(());
            }
            if now != was {
                return Err(Refusal::Changed);
            }
            st.set_note(id, text).and_then(|()| st.flush()).map_err(|_| Refusal::Failed)?;
        }
        let _ = self.app.emit_to("main", EVENT_NOTE, id);
        Ok(())
    }

    fn set_volume(&self, level: u8) -> bool {
        crate::couch::couch_volume(Some(level), None).is_ok()
    }

    fn set_muted(&self, muted: bool) -> bool {
        crate::couch::couch_volume(None, Some(muted)).is_ok()
    }

    fn run_power(&self, action: Action, with_game: bool) -> bool {
        let app = self.app.clone();
        let action = match action {
            Action::Sleep => PowerAction::Sleep,
            Action::Shutdown => PowerAction::Shutdown,
        };
        // the phone gets its answer before the network is gone
        std::thread::Builder::new()
            .name("hex-phone-power".into())
            .spawn(move || {
                std::thread::sleep(Duration::from_millis(400));
                if let Err(e) = crate::couch::couch_power(app.clone(), action, with_game) {
                    crate::diag::note(&format!("phone: {action:?} refused: {e}"));
                }
            })
            .is_ok()
    }

    fn changed(&self, paired: Option<&str>) {
        self.active.store(self.server.get().is_some_and(Phone::in_use), Ordering::SeqCst);
        self.tell(paired);
    }

    fn now(&self) -> i64 {
        hex_store::now_unix()
    }
}

// ---- commands: Settings > Phone and the launcher's own page

async fn off_thread(work: impl FnOnce(Arc<Shared>) -> CmdResult<()> + Send + 'static) -> CmdResult<Status> {
    let s = shared()?;
    tauri::async_runtime::spawn_blocking(move || {
        work(s.clone())?;
        Ok(s.status())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn phone_status() -> CmdResult<Status> {
    off_thread(|_| Ok(())).await
}

#[tauri::command]
pub async fn phone_set_enabled(enabled: bool) -> CmdResult<Status> {
    off_thread(move |s| {
        let was = {
            let mut c = lock(&s.cfg);
            if c.place.is_empty() {
                // the file was held at the start: its place and port, the switch as it is now
                *c = Cfg { enabled: c.enabled, ..read_cfg(&s.root) };
            }
            std::mem::replace(&mut c.enabled, enabled)
        };
        if !s.save() {
            // a switch that would be back after a restart is not moved
            lock(&s.cfg).enabled = was;
            return Err("not saved".into());
        }
        match (was, enabled) {
            (false, true) => {
                s.clone().switch_on();
                s.save(); // the name of the place, made just now
            }
            (true, false) => s.switch_off(),
            _ => {}
        }
        Ok(())
    })
    .await
}

/// Shows a new pairing code, or takes the shown one back.
#[tauri::command]
pub async fn phone_code(show: bool) -> CmdResult<Status> {
    off_thread(move |s| {
        let on = lock(&s.cfg).enabled;
        match s.server.get().filter(|_| on) {
            Some(p) if show => p.show_code().then_some(()).ok_or_else(|| "no random numbers".to_string()),
            Some(p) => {
                p.hide_code();
                Ok(())
            }
            None => Ok(()),
        }
    })
    .await
}

#[tauri::command]
pub async fn phone_remove(id: String) -> CmdResult<Status> {
    off_thread(move |s| match s.server.get() {
        Some(p) if !p.remove(&id) => Err("not saved".into()),
        _ => Ok(()),
    })
    .await
}

/// Whether this phone may answer a child's question. A parent's to say, with the PIN: a phone paired as a remote may be the child's own.
#[tauri::command]
pub async fn phone_answers(id: String, on: bool) -> CmdResult<Status> {
    crate::family::as_parent()?;
    off_thread(move |s| match s.server.get() {
        Some(p) if p.set_answers(&id, on) => Ok(()),
        _ => Err("not saved".into()),
    })
    .await
}

/// What is on the screen of Hex. The launcher's page sends it while a phone is connected, each time it changes.
#[tauri::command]
pub fn phone_report(report: Ui, lang: String) -> CmdResult<()> {
    let s = shared()?;
    let lang = page_lang(&lang);
    let other = std::mem::replace(&mut *lock(&s.lang), lang.clone()) != lang;
    if std::mem::replace(&mut *lock(&s.ui), report.clone()) != report || other {
        poke();
    }
    Ok(())
}

/// A phone with its page open, to choose where a picture goes.
#[derive(Serialize)]
pub struct Here {
    id: String,
    name: String,
}

#[tauri::command(async)]
pub fn phone_here() -> Vec<Here> {
    let Some(s) = SHARED.get().filter(|_| !crate::family::is_shut()) else { return Vec::new() };
    let on = lock(&s.cfg).enabled;
    let view = s.server.get().filter(|_| on).map(Phone::view);
    view.map(|v| v.devices.into_iter().filter(|d| d.here).map(|d| Here { id: d.id, name: d.name }).collect()).unwrap_or_default()
}

/// Puts a picture or a clip of the gallery on the page of one phone.
pub fn send(device: &str, title: &str, name: &str, kind: &'static str, data: hex_phone::sent::Data) -> bool {
    SHARED.get().and_then(|s| s.server.get()).is_some_and(|p| p.send(device, title, name, kind, data))
}

/// What was sent and not fetched yet is taken back.
pub fn unsend() {
    if let Some(p) = SHARED.get().and_then(|s| s.server.get()) {
        p.unsend();
    }
}

/// The page of Windows where a network is made private. Hex changes nothing there.
#[tauri::command(async)]
pub fn phone_network_settings() -> CmdResult<()> {
    if hex_platform::Platform::shared().os() != hex_platform::Os::Windows || dry() {
        return Ok(());
    }
    let p = hex_platform::Platform::shared();
    let page = network_page(p.status().network().map(|n| n.kind));
    p.launcher().open_uri(page).map_err(|e| e.to_string())
}

/// With a cable the switch "private" is on the page of the cable itself, one step nearer.
fn network_page(kind: Option<NetworkKind>) -> &'static str {
    match kind {
        Some(NetworkKind::Wired) => "ms-settings:network-ethernet",
        Some(NetworkKind::Wifi | NetworkKind::Other | NetworkKind::Offline) | None => "ms-settings:network-status",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turkish_keyboard_finds_an_english_title() {
        assert_eq!(["INSIDE", "ınside", "İnside"].map(plain), ["inside", "inside", "inside"]);
    }

    #[test]
    fn a_public_network_is_never_listened_on() {
        let n = |a: [u8; 4], kind| LanNet { addr: a.into(), prefix: 24, kind };
        let (home, cafe) = (n([192, 168, 1, 2], LanKind::Private), n([10, 0, 0, 2], LanKind::Public));
        assert_eq!(choose(&[]), (vec![], Net::None));
        assert_eq!(choose(std::slice::from_ref(&cafe)), (vec![], Net::Public));
        assert_eq!(choose(&[cafe, home.clone()]), (vec![home], Net::On));
        assert_eq!(choose(&[n([8, 8, 8, 8], LanKind::Private)]).1, Net::None);
    }

    #[test]
    fn hidden_games_and_switched_off_stores_do_not_exist_for_a_phone() {
        let game = |id: &str, source: &str, hidden: bool, last: Option<i64>| -> Game {
            serde_json::from_value(json!({
                "id": id, "source": source, "title": id, "installed": true, "sizeBytes": null, "installDir": null, "playtimeSecs": 0, "lastPlayed": last,
                "cover": null, "hero": null, "logo": null, "icon": null, "favorite": false, "hidden": hidden, "exeHint": null
            }))
            .unwrap()
        };
        let all = vec![
            game("steam:1", "steam", false, None),
            game("steam:2", "steam", true, Some(9)),
            game("epic:3", "epic", false, Some(8)),
            game("gog:4", "gog", false, Some(7)),
        ];
        let got: Vec<String> = allowed(all, &[hex_core::Source::Epic]).into_iter().map(|g| g.id).collect();
        assert_eq!(got, ["gog:4", "steam:1"]);
        // nor in "Play next", where they keep their place for the day they come back
        let mut all = [
            game("steam:1", "steam", false, None),
            game("steam:2", "steam", true, None),
            game("epic:3", "epic", false, None),
            game("gog:4", "gog", false, None),
        ];
        for (g, place) in all.iter_mut().zip([40, 10, 20, 30]) {
            g.play_next = Some(place);
        }
        let games = allowed(all.to_vec(), &[hex_core::Source::Epic]);
        assert_eq!(next_of(&games).iter().map(|g| g.id.as_str()).collect::<Vec<_>>(), ["gog:4", "steam:1"]);
    }

    #[test]
    fn the_clock_of_a_game_starts_when_it_runs() {
        let of = |id: &str| lock(&PLAYING).iter().find(|(i, _)| i == id).cloned();
        on_game_state("t:1", GameRunState::Launching);
        assert_eq!(of("t:1"), Some(("t:1".into(), None)));
        on_game_state("t:1", GameRunState::Running);
        let since = of("t:1").unwrap().1.unwrap();
        on_game_state("t:1", GameRunState::Running);
        assert_eq!(of("t:1").unwrap().1, Some(since), "told twice");
        on_game_state("t:1", GameRunState::Stopped);
        on_game_state("t:1", GameRunState::Stopped);
        assert!(of("t:1").is_none());
    }

    #[test]
    fn the_phone_page_gets_a_language_tag_and_nothing_else() {
        for (tag, want) in [("ru", "ru"), ("pt-BR", "pt-BR"), ("", "en"), ("../x", "en")] {
            assert_eq!(page_lang(tag), want);
        }
    }

    #[test]
    fn a_note_has_the_same_length_on_both_sides() {
        assert_eq!(hex_phone::command::MAX_NOTE, hex_core::NOTE_MAX);
    }

    /// A backup program reads the file while Hex starts.
    #[cfg(windows)]
    #[test]
    fn a_file_in_use_is_not_written_over() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = std::env::temp_dir().join(format!("hex-test-phone-held-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let file = d.join(CFG_FILE);
        std::fs::write(&file, r#"{"enabled":true,"port":0,"place":"abc"}"#).unwrap();
        let hold = std::fs::File::options().read(true).share_mode(0).open(&file).unwrap();
        let c = read_cfg(&d);
        assert!(!c.enabled);
        drop(hold);
        assert!(hex_store::persist::write_json_atomic(&file, &c).is_err());
        assert_eq!(read_cfg(&d).place, "abc");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_damaged_file_does_not_open_the_port() {
        let d = std::env::temp_dir().join(format!("hex-test-phone-damaged-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("phone.json.bak"), r#"{"enabled":true}"#).unwrap();
        std::fs::write(d.join(CFG_FILE), "{").unwrap();
        assert!(!read_cfg(&d).enabled, "it may have been switched off since that copy");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_switch_is_off_until_somebody_turns_it() {
        assert!(!read_cfg(Path::new("Z:/not/here")).enabled);
        assert!(!serde_json::from_str::<Cfg>("{}").unwrap().enabled);
    }
}
