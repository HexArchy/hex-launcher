//! Questions the stores ask: an agreement, an install folder, a sign-in, a missing component. Hex is in front in full screen, so a
//! window of a store could open behind it and never be seen. Here Hex follows the store it has just asked for something, brings that
//! store's window to the front, says in one line what is waited for, and comes back when it closes.
//!
//! The user answers, never Hex: no window is read, clicked, typed into, moved or closed from here. (With a pad in the hand the user
//! clicks through `padmouse`, which starts when a window was brought forward here.) Which window counts is decided by the
//! program's path and parent ([`who`]), when it is raised by [`watch`]; [`steamtasks`] reads what Steam says about it in its log.
//! Nothing is raised while a game runs or while the user is in another program; the system's permission prompt is only noticed.
//! The windows come from `hex_platform::ClientWindows`; where that is not there, nothing is followed and the UI says so.

mod after;
pub mod steamtasks;
pub mod watch;
pub mod who;

use crate::commands::CmdResult;
use crate::state::AppState;
use hex_core::{DownloadsView, Source};
use hex_platform::clientwin::{ClientProc, ClientWindow, Raised};
use hex_platform::{ClientWindows, Support};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use watch::{Ask, Before, Do, End, Kind, Look, Watch, Why};
use who::Role;

const EVENT: &str = "prompts-changed";

/// One question, for the UI.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Prompt {
    pub source: Source,
    pub id: Option<String>,
    pub title: Option<String>,
    pub kind: Kind,
    /// Hex can do something to make it seen. Not where the system's own prompt is above everything already.
    pub can_show: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Changed {
    items: Vec<Prompt>,
    /// The store's client closed with its question open.
    died: Option<Source>,
}

struct Desk {
    watches: BTreeMap<&'static str, Watch>,
    /// Which windows of those stores are new, to be moved to Hex's display.
    came: BTreeMap<&'static str, crate::samescreen::Newcomers>,
    /// What the UI was told last.
    shown: Vec<Prompt>,
    /// Games the stores download now.
    working: Vec<String>,
    /// The one that looks, to wake it.
    thread: Option<std::thread::Thread>,
    /// The last game that closed: whether anybody touched anything since, and the launch screen's count then.
    after: Option<(after::Quiet, u64)>,
    /// The downloads were asked to look again.
    rung: Option<Instant>,
}

static DESK: Mutex<Desk> =
    Mutex::new(Desk { watches: BTreeMap::new(), came: BTreeMap::new(), shown: Vec::new(), working: Vec::new(), thread: None, after: None, rung: None });
/// How often the stores' downloads are looked at while the answer to an install or a check may come.
const RING: Duration = Duration::from_secs(2);
/// How often the desktop is looked at: a question may come any moment; a store that downloads by itself; nothing is raised over a game.
const SOON: Duration = Duration::from_millis(300);
const LATER: Duration = Duration::from_secs(2);
const IN_GAME: Duration = Duration::from_secs(10);
static RUNS: AtomicBool = AtomicBool::new(false);
/// Hex made itself small to show the taskbar with the blinking permission prompt, and has to come back.
static SMALL: AtomicBool = AtomicBool::new(false);

fn with<T>(f: impl FnOnce(&mut Desk) -> T) -> T {
    f(&mut DESK.lock().unwrap_or_else(PoisonError::into_inner))
}

fn windows() -> &'static dyn ClientWindows {
    crate::platform::get().client_windows()
}

/// Tests, dry runs and the off-screen checks never touch the desktop.
fn off() -> bool {
    cfg!(test) || crate::devenv::is_set("HEX_DRY_RUN") || crate::devenv::is_set("HEX_OFFSCREEN") || !windows().support().is_usable()
}

pub fn source_of(id: &str) -> Option<Source> {
    let (s, _) = id.split_once(':')?;
    Source::ALL.iter().copied().find(|x| x.as_str() == s)
}

fn can_show(kind: Kind) -> bool {
    kind != Kind::Admin || !windows().permission_on_top()
}

/// The windows of the store, front to back, and whether its client is up.
fn store_windows(w: &dyn ClientWindows, s: Source, procs: &[ClientProc]) -> (Vec<(ClientWindow, Role)>, bool) {
    let roles = who::roles(s, procs);
    let pids: Vec<u32> = roles.keys().copied().collect();
    let up = roles.values().any(|r| *r == Role::Client);
    (w.windows(&pids).into_iter().filter_map(|x| Some((x, *roles.get(&x.pid)?))).collect(), up)
}

/// The store's windows the user can see now.
pub(crate) fn open_windows(s: Source) -> Vec<u64> {
    if off() {
        return Vec::new();
    }
    store_windows(windows(), s, &windows().procs()).0.iter().filter(|(w, _)| !w.minimised).map(|(w, _)| w.id).collect()
}

/// Hex can see the stores' windows here.
pub(crate) fn sees_windows() -> bool {
    !off()
}

/// The user looks at a window of this store.
pub(crate) fn in_front(s: Source) -> bool {
    if off() {
        return false;
    }
    let w = windows();
    w.foreground().is_some_and(|f| f.id != 0 && who::roles(s, &w.procs()).contains_key(&f.pid))
}

/// The store downloads this game now.
pub(crate) fn is_working(id: &str) -> bool {
    with(|d| d.working.iter().any(|w| w == id))
}

/// Hex is about to ask this store for something. Call it before the command goes out: the windows open now are not questions.
pub fn expect(app: &AppHandle, source: Source, game: Option<&str>, why: Why) {
    if off() {
        return;
    }
    // looking at the client does not end the wait for an answer
    if matches!(why, Why::Open | Why::Chat) && with(|d| d.watches.get(source.as_str()).is_some_and(|w| w.window().is_some())) {
        return;
    }
    let title = game.and_then(|id| app.state::<AppState>().store.lock().ok()?.shown_title(id));
    let agreement = why == Why::Install && game.is_some_and(|id| crate::downloads::has_agreement(app, id));
    let (open, up) = store_windows(windows(), source, &windows().procs());
    let ask = Ask { source, game: game.map(str::to_string), title, why, kind: agreement.then_some(Kind::Agreement) };
    crate::diag::note(&format!("prompts: watching {} ({why:?})", source.as_str()));
    let mut w = Watch::new(ask, &open, up, Instant::now());
    w.exact = windows().support() == Support::Full;
    with(|d| d.watches.insert(source.as_str(), w));
    run(app);
}

/// The launch screen gave up on a store's window: the wait goes on here. `client`: whose window that was, when it is known.
pub fn after_launch(app: &AppHandle, id: &str, client: Option<Source>) {
    if let Some(s) = client.or_else(|| source_of(id)) {
        expect(app, s, Some(id), Why::Play);
    }
}

/// The store's windows open now.
pub fn windows_now(id: &str) -> Vec<u64> {
    let Some(s) = source_of(id).filter(|_| !off()) else { return Vec::new() };
    store_windows(windows(), s, &windows().procs()).0.iter().map(|(w, _)| w.id).collect()
}

/// A game has closed and Hex is back. For ten seconds its store may take the front with its main window (`known`: the windows it had
/// while the game ran); Hex then comes forward once more. A new window is a question.
pub fn after_play(app: &AppHandle, id: &str, known: &HashSet<u64>) {
    let Some(source) = source_of(id).filter(|_| !off()) else { return };
    let begun = crate::stage::begun();
    if streamed() || with(|d| d.watches.get(source.as_str()).is_some_and(|w| w.window().is_some())) {
        return;
    }
    // the activation of a moment ago goes through the window's own thread; what comes after it counts
    let hex = app.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(false));
    if !hex {
        return;
    }
    let quiet = after::Quiet::start();
    let title = app.state::<AppState>().store.lock().ok().and_then(|s| s.shown_title(id));
    let ask = Ask { source, game: Some(id.to_string()), title, why: Why::After, kind: None };
    let mut w = Watch::new(ask, &[], true, Instant::now());
    w.know(known);
    w.exact = windows().support() == Support::Full;
    w.hex_seen = windows().foreground().is_some_and(|f| f.pid == std::process::id());
    with(|d| {
        d.after = Some((quiet, begun));
        d.watches.insert(source.as_str(), w);
    });
    run(app);
}

/// Somebody plays from this PC on another device: the picture there is theirs.
fn streamed() -> bool {
    crate::platform::get().streaming().session_active()
}

/// The downloads changed. A store that works may bring up a question by itself.
pub fn downloads(app: &AppHandle, view: &DownloadsView) {
    let busy: Vec<_> = view.active.iter().filter(|i| i.state.is_busy()).collect();
    let watched = with(|d| {
        d.working = busy.iter().map(|i| i.id.clone()).collect();
        d.watches.keys().copied().collect::<Vec<_>>()
    });
    if let Some(i) = busy.iter().find(|i| i.source != Source::Itch && !watched.contains(&i.source.as_str())) {
        // called under the download service's lock, and looking at the desktop takes a moment
        let (app, source, id) = (app.clone(), i.source, i.id.clone());
        let _ = std::thread::Builder::new().name("hex-prompts-start".into()).spawn(move || expect(&app, source, Some(&id), Why::Download));
    }
}

/// The game an open question of this store is about, or an empty text when that is not known.
pub fn question(s: Source) -> Option<String> {
    with(|d| d.shown.iter().find(|p| p.source == s && p.kind != Kind::Silent).map(|p| p.id.clone().unwrap_or_default()))
}

fn run(app: &AppHandle) {
    if RUNS.swap(true, Ordering::SeqCst) {
        if let Some(t) = with(|d| d.thread.clone()) {
            t.unpark();
        }
        return;
    }
    let a = app.clone();
    let t = std::thread::Builder::new().name("hex-prompts".into()).spawn(move || {
        let mut pause = SOON;
        loop {
            // `expect` ends the wait
            std::thread::park_timeout(pause);
            match look(&a) {
                Some(p) => pause = p,
                None => break,
            }
        }
    });
    if let Ok(t) = &t {
        with(|d| d.thread = Some(t.thread().clone()));
    }
    if t.is_err() {
        RUNS.store(false, Ordering::SeqCst);
    }
}

fn game_runs(app: &AppHandle, w: &Ask) -> bool {
    let st = app.state::<AppState>();
    // a launch that waits for the store's answer is no running game yet
    let ours = match (&w.game, w.why) {
        (Some(id), Why::Play) => !st.launch.game_pids(id).is_empty(),
        // its own end takes the tracker a few seconds; the next launch of it shows by the launch screen
        (Some(id), Why::After) => {
            st.launch.active().iter().any(|x| x != id && st.launch.is_active(x)) || with(|d| d.after.as_ref().is_none_or(|a| a.1 != crate::stage::begun()))
        }
        _ => st.launch.any_active() || crate::stage::is_showing(),
    };
    ours || crate::steamswitch::steam_running_app(app) != 0
}

fn pause(slow: bool, game: bool) -> Duration {
    match (game, slow) {
        (true, _) => IN_GAME,
        (_, true) => LATER,
        _ => SOON,
    }
}

/// Does Hex still wait for the answer to an uninstall of this game? `None`: it cannot tell here.
pub fn asks_removal(source: Source, id: &str) -> Option<bool> {
    (!off()).then(|| with(|d| d.watches.get(source.as_str()).is_some_and(|w| w.ask.why == Why::Uninstall && w.ask.game.as_deref() == Some(id))))
}

/// One look at the desktop. `None`: nothing is left to follow, else how long until the next.
fn look(app: &AppHandle) -> Option<Duration> {
    let all: Vec<(&'static str, Ask, bool)> = with(|d| d.watches.iter().map(|(k, w)| (*k, w.ask.clone(), w.window().is_some())).collect());
    let sys = windows();
    let procs = sys.procs();
    let permission = sys.permission_asked(&procs);
    let (mut died, mut slow, mut in_game, mut signed_out, mut ring) = (None, true, true, false, false);
    for (key, ask, open) in all {
        let (list, client) = store_windows(sys, ask.source, &procs);
        for id in with(|d| d.came.entry(key).or_default().step(list.iter().map(|(w, _)| w))) {
            crate::samescreen::bring(app, id);
        }
        let front = match sys.foreground() {
            None => Before::Nothing,
            Some(f) if f.pid == std::process::id() => Before::Hex,
            Some(f) if list.iter().any(|(w, _)| w.pid == f.pid) => Before::Store(f.id),
            // the store's program is active and shows no window: the user has just closed the last one
            Some(f) if f.id == 0 && who::roles(ask.source, &procs).contains_key(&f.pid) => Before::Store(0),
            Some(_) => Before::Other,
        };
        let after = ask.why == Why::After;
        let game = game_runs(app, &ask) || after && matches!(front, Before::Store(_)) && streamed();
        in_game &= game;
        signed_out |= open && ask.source == Source::Steam && crate::steamswitch::nobody_signed_in(app);
        let steps = with(|d| {
            let working = ask.game.as_ref().is_some_and(|g| d.working.contains(g));
            let input = after && d.after.as_ref().is_none_or(|a| a.0.touched());
            // dismissed in the meantime
            let Some(w) = d.watches.get_mut(key) else { return Vec::new() };
            let steps = w.step(&Look { now: Instant::now(), windows: &list, front, game, permission, client, working, input });
            ring |= w.awaits_work(Instant::now());
            slow &= working && w.window().is_none();
            steps
        });
        for s in steps {
            act(app, &ask, s);
        }
        with(|d| {
            if let Some(end) = d.watches.get(key).and_then(Watch::end) {
                d.watches.remove(key);
                if after {
                    d.after = None;
                }
                died = (end == End::Died).then_some(ask.source).or(died);
            }
        });
    }
    if !permission {
        come_back(app);
    }
    if ring && with(|d| d.rung.is_none_or(|t| t.elapsed() >= RING).then(|| d.rung = Some(Instant::now()))).is_some() {
        crate::downloads::look_soon();
    }
    publish(app, signed_out, died);
    with(|d| d.came.retain(|k, _| d.watches.contains_key(k)));
    // under the lock, so an `expect` right now either is seen here or starts a new thread
    let over = with(|d| {
        let over = d.watches.is_empty();
        if over {
            RUNS.store(false, Ordering::SeqCst);
        }
        over
    });
    (!over).then(|| pause(slow, in_game))
}

fn act(app: &AppHandle, ask: &Ask, d: Do) {
    match d {
        Do::Raise(id) => {
            crate::samescreen::bring(app, id);
            let r = windows().raise(id);
            crate::diag::note(&format!("prompts: {} window brought forward: {r:?}", ask.source.as_str()));
            if r == Raised::Front {
                crate::padmouse::allow(app, ask.source);
            }
        }
        Do::Return => {
            if ask.why == Why::After {
                crate::diag::note(&format!("prompts: {} came to the front after the game, Hex takes it back once", ask.source.as_str()));
            }
            to_front(app);
        }
        Do::Tell => {
            let st = app.state::<AppState>();
            if st.shop.settings().notify_toast && !st.launch.any_active() {
                let _ = crate::platform::get().notifier().notify("Hex Launcher", &words(app, ask.source));
            }
        }
    }
}

fn words(app: &AppHandle, s: Source) -> String {
    crate::texts::say(app, crate::texts::T::note_answer, &[("store", s.display_name())])
}

pub fn to_front(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        if w.is_visible().unwrap_or(false) {
            let _ = w.unminimize();
            let _ = w.set_focus();
        }
    }
}

/// Hex closes a client or starts it in the tray while the user looks at Hex. On a Mac the client becomes the active program for that, at
/// times without any window: Hex is still seen, but the keyboard is gone. It comes back a few times, unless the client asks something
/// or the user went elsewhere.
pub fn stay_in_front(app: &AppHandle, source: Source) {
    let me = std::process::id();
    if off() || windows().support() == Support::Full || !windows().foreground().is_some_and(|f| f.pid == me) {
        return;
    }
    let app = app.clone();
    let _ = std::thread::Builder::new().name("hex-stay".into()).spawn(move || {
        let (from, mut left) = (Instant::now(), 6);
        while from.elapsed() < Duration::from_secs(40) && left > 0 {
            std::thread::sleep(Duration::from_millis(400));
            let asks = with(|d| d.watches.get(source.as_str()).is_some_and(|w| w.window().is_some()));
            match windows().foreground() {
                Some(f) if f.pid != me && !asks => {
                    // anew: the client that was just started is not in a list of a second ago
                    if !who::roles(source, &windows().procs_now()).contains_key(&f.pid) {
                        return;
                    }
                    left -= 1;
                    to_front(&app);
                }
                _ => {}
            }
        }
    });
}

/// Hex gets small, so the taskbar with the blinking permission prompt can be reached. [`come_back`] when the prompt is over.
pub fn make_way(app: &AppHandle) {
    if off() || windows().permission_on_top() {
        return;
    }
    if let Some(w) = app.get_webview_window("main") {
        SMALL.store(true, Ordering::SeqCst);
        let _ = w.minimize();
    }
}

pub fn come_back(app: &AppHandle) {
    if SMALL.swap(false, Ordering::SeqCst) {
        to_front(app);
    }
}

/// Tells the UI and the downloads when the questions are not the same as before.
fn publish(app: &AppHandle, signed_out: bool, died: Option<Source>) {
    let now = Instant::now();
    let (items, changed) = with(|d| {
        let item = |w: &Watch| {
            let kind = w.kind(now, signed_out && w.ask.source == Source::Steam)?;
            Some(Prompt { source: w.ask.source, id: w.ask.game.clone(), title: w.ask.title.clone(), kind, can_show: can_show(kind) })
        };
        let items: Vec<Prompt> = d.watches.values().filter_map(item).collect();
        let changed = items != d.shown;
        d.shown.clone_from(&items);
        (items, changed)
    });
    if !changed && died.is_none() {
        return;
    }
    crate::sysmod::tray_tip(app, items.first().map(|p| words(app, p.source)).as_deref());
    let _ = app.emit(EVENT, Changed { items, died });
    if changed {
        crate::downloads::questions_changed();
    }
}

#[tauri::command(async)]
pub fn prompts_view() -> Vec<Prompt> {
    with(|d| d.shown.clone())
}

/// How the user gets to see a question.
#[derive(Debug, PartialEq)]
enum Way {
    /// The prompt belongs to the system: Hex only gets out of the way, so its button in the taskbar can be reached.
    Aside,
    Raise(u64),
    /// No window (any more): the store itself opens.
    Store,
    Closed,
}

fn way(kind: Option<Kind>, window: Option<u64>, child: bool) -> Way {
    match (kind, window) {
        (Some(Kind::Admin), _) => Way::Aside,
        (_, Some(id)) => Way::Raise(id),
        // the rule of `open_launcher` in `family/gate.rs`
        _ if child => Way::Closed,
        _ => Way::Store,
    }
}

/// The user wants to see the question. False: the system kept Hex in front (the window blinks in the taskbar).
#[tauri::command(async)]
pub fn prompt_show(app: AppHandle, source: Source) -> CmdResult<bool> {
    if off() {
        return Ok(false);
    }
    let (kind, window, game) = with(|d| {
        let kind = d.shown.iter().find(|p| p.source == source).map(|p| p.kind);
        let w = d.watches.get(source.as_str());
        (kind, w.and_then(Watch::window), w.and_then(|w| w.ask.game.clone()))
    });
    match way(kind, window, crate::family::is_child()) {
        Way::Closed => Ok(false),
        Way::Aside => {
            make_way(&app);
            Ok(true)
        }
        Way::Raise(id) => {
            crate::samescreen::bring(&app, id);
            let front = windows().raise(id) == Raised::Front;
            if front {
                crate::padmouse::allow(&app, source);
            }
            Ok(front)
        }
        Way::Store => {
            let st = app.state::<AppState>();
            let adapter = st.sources.iter().find(|s| s.id() == source).ok_or("no adapter for this launcher")?;
            let cmd = adapter.open_launcher_cmd().map_err(|e| e.to_string())?;
            expect(&app, source, game.as_deref(), Why::Install);
            st.launch.run_untracked(&cmd).map_err(|e| e.to_string())?;
            Ok(true)
        }
    }
}

/// The store was not asked for anything after all: Hex did it by itself.
pub fn nothing_asked(app: &AppHandle, source: Source) {
    with(|d| d.watches.remove(source.as_str()));
    publish(app, false, None);
}

/// The user does not want to wait. The store's window is left as it is: only the user closes it.
#[tauri::command(async)]
pub fn prompt_dismiss(app: AppHandle, source: Source) {
    nothing_asked(&app, source);
}

/// What the launch screen needs to know about the store of the game it starts.
#[derive(Default)]
pub struct LaunchEyes {
    source: Option<Source>,
    console: Option<steamtasks::Console>,
    asked: Option<(steamtasks::Task, Instant)>,
    installers: HashMap<u64, Instant>,
    /// Windows from before the launch, where "minimised" says little (see `Watch::exact`).
    before: Option<Vec<u64>>,
    last: Seen,
    open: Vec<(u64, Role)>,
    /// Every window the store had since the launch began.
    pub known: HashSet<u64>,
    /// The clients of all stores that run, and since when each of their windows is there (`None`: from before the launch).
    clients: HashMap<u32, Source>,
    came: HashMap<u64, Option<Instant>>,
    looked: bool,
    waits: Vec<(u64, Source, Instant)>,
    came_up: crate::samescreen::Newcomers,
    /// The store's windows that came up since the last time somebody took this list.
    pub fresh: Vec<u64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Seen {
    /// The window that wants the user, and what it asks.
    pub window: Option<(u64, Kind)>,
    pub permission: bool,
}

/// An installer's box that stays this long wants something (or takes so long that the user should see it).
const INSTALLER_STAYS: Duration = Duration::from_secs(8);
/// Smaller than this it is a splash or a note, nothing to sign in to.
const LEAST_WINDOW: (i32, i32) = (300, 200);

impl LaunchEyes {
    pub fn new(app: &AppHandle, id: &str) -> LaunchEyes {
        let source = source_of(id).filter(|_| !off());
        let appid = id.strip_prefix("steam:").and_then(|n| n.parse().ok()).filter(|_| source.is_some());
        let root = appid.and_then(|_| hex_store::steamart::steam_root_from(&app.state::<AppState>().sources));
        let console = root.zip(appid).map(|(r, a)| steamtasks::Console::new(&r, a));
        let vague = source.filter(|_| windows().support() != Support::Full);
        let before = vague.map(|s| store_windows(windows(), s, &windows().procs()).0.iter().map(|(w, _)| w.id).collect());
        LaunchEyes { source, console, before, ..LaunchEyes::default() }
    }

    /// The store whose client this process is, as of the last look.
    pub fn client(&self, pid: u32) -> Option<Source> {
        self.clients.get(&pid).copied()
    }

    /// A window that a client opened for this launch and that has been there for so long. Steam's never count: its questions are known
    /// from its log.
    pub fn stays(&self, now: Instant, hold: Duration) -> Option<(u64, Source)> {
        self.waits.iter().find(|(.., since)| now.duration_since(*since) >= hold).map(|(id, s, _)| (*id, *s))
    }

    fn see_clients(&mut self, now: Instant, w: &dyn ClientWindows, procs: &[ClientProc]) {
        self.clients = procs.iter().filter_map(|p| Some((p.info.pid, who::client_of(p)?))).collect();
        let pids: Vec<u32> = self.clients.iter().filter(|(_, s)| **s != Source::Steam).map(|(p, _)| *p).collect();
        let list = if pids.is_empty() { Vec::new() } else { w.windows(&pids) };
        self.came.retain(|id, _| list.iter().any(|x| x.id == *id));
        let first = !std::mem::replace(&mut self.looked, true);
        self.waits.clear();
        for x in &list {
            let since = self.came.entry(x.id).or_insert((!first).then_some(now));
            if x.minimised || x.width < LEAST_WINDOW.0 || x.height < LEAST_WINDOW.1 {
                // the time counts from when the user could see it
                *since = since.map(|_| now);
            } else if let (Some(at), Some(s)) = (*since, self.clients.get(&x.pid)) {
                self.waits.push((x.id, *s, at));
            }
        }
    }

    /// This question is not over: its window is there, and Steam still waits for the answer.
    pub fn still(&self, id: u64) -> bool {
        self.open.iter().any(|(w, r)| *w == id && (*r == Role::Installer || self.asked.is_some()))
    }

    /// `procs`: the programs that run, when they were read anew since the last look. Without them nothing is asked and the last answer holds.
    pub fn look(&mut self, now: Instant, procs: Option<&[ClientProc]>) -> Seen {
        let Some(source) = self.source else { return Seen::default() };
        let Some(procs) = procs else { return self.last };
        let w = windows();
        let (list, _) = store_windows(w, source, procs);
        self.open = list.iter().map(|(w, r)| (w.id, *r)).collect();
        self.known.extend(list.iter().map(|(w, _)| w.id));
        self.fresh.extend(self.came_up.step(list.iter().map(|(w, _)| w)));
        // where the system does not tell the windows apart well enough, none is lifted for its age
        if w.support() == Support::Full {
            self.see_clients(now, w, procs);
        }
        let task = self.console.as_mut().and_then(steamtasks::Console::waiting);
        self.last = Seen { window: self.choose(now, &list, task), permission: w.permission_asked(procs) };
        self.last
    }

    fn choose(&mut self, now: Instant, list: &[(ClientWindow, Role)], task: Option<steamtasks::Task>) -> Option<(u64, Kind)> {
        self.installers.retain(|id, _| list.iter().any(|(w, _)| w.id == *id));
        self.asked = task.map(|t| (t, self.asked.filter(|(o, _)| *o == t).map_or(now, |(_, at)| at)));
        let old = self.before.take();
        let counts = |w: &ClientWindow| old.as_ref().map_or(!w.minimised, |b| !b.contains(&w.id));
        let mut found = None;
        for (w, _) in list.iter().filter(|(w, r)| *r == Role::Installer && counts(w)) {
            if now.duration_since(*self.installers.entry(w.id).or_insert(now)) >= INSTALLER_STAYS {
                found = found.or(Some((w.id, Kind::Installer)));
            }
        }
        if let (None, Some((t, since))) = (found, self.asked) {
            // Steam opens each question in a window of its own, in front of its others; the big one is its library
            let small = list.iter().find(|(w, r)| *r == Role::Client && counts(w) && w.cover < 0.5);
            found = small.filter(|_| now.duration_since(since) >= t.hold).map(|(w, _)| (w.id, t.kind));
        }
        self.before = old;
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_platform::clientwin::FakeWindows;
    use who::proc;

    fn win(id: u64, pid: u32, cover: f32) -> ClientWindow {
        ClientWindow { id, pid, width: 600, height: 400, cover, minimised: false }
    }

    #[test]
    fn only_the_stores_windows_are_seen() {
        let f = FakeWindows::default();
        let procs = vec![
            proc(1, 0, r"C:\Steam\steam.exe"),
            proc(2, 1, r"C:\Steam\steamapps\common\_CommonRedist\vcredist\vc_redist.x64.exe"),
            proc(3, 0, r"C:\Tools\Steam helper tool\editor.exe"),
        ];
        f.state().windows = vec![win(30, 3, 0.2), win(10, 1, 0.2), win(20, 2, 0.1)];
        let (list, up) = store_windows(&f, Source::Steam, &procs);
        assert!(up);
        assert_eq!(list.iter().map(|(w, r)| (w.id, *r)).collect::<Vec<_>>(), [(10, Role::Client), (20, Role::Installer)]);
        assert!(!store_windows(&f, Source::Epic, &procs).1);
    }

    #[test]
    fn a_child_sees_the_window_of_a_question_and_never_opens_the_store() {
        for child in [true, false] {
            assert_eq!(way(Some(Kind::Cloud), Some(7), child), Way::Raise(7), "the question of the game the child started");
            assert_eq!(way(Some(Kind::Admin), None, child), Way::Aside);
        }
        for kind in [None, Some(Kind::Silent)] {
            assert_eq!((way(kind, None, true), way(kind, None, false)), (Way::Closed, Way::Store), "{kind:?}");
        }
    }

    fn eyes(before: Option<Vec<u64>>) -> LaunchEyes {
        LaunchEyes { source: Some(Source::Steam), before, ..LaunchEyes::default() }
    }

    /// GTA V from Steam: Rockstar's launcher asks for the sign-in, and its window may come up under the launch screen without the foreground.
    #[test]
    fn a_client_window_that_came_with_the_launch_and_stays_is_found_whoevers_game_it_is() {
        let t0 = Instant::now();
        let (at, hold) = (|s| t0 + Duration::from_secs(s), Duration::from_secs(20));
        let f = FakeWindows::default();
        let procs = [
            proc(1, 0, r"C:\Steam\steam.exe"),
            proc(2, 1, r"C:\Program Files\Rockstar Games\Launcher\Launcher.exe"),
            proc(3, 0, r"C:\Program Files (x86)\Epic Games\Launcher\Portal\Binaries\Win64\EpicGamesLauncher.exe"),
        ];
        // Epic's window was open before, Steam's box is no question
        f.state().windows = vec![win(30, 3, 0.4)];
        let mut e = eyes(None);
        e.see_clients(at(0), &f, &procs);
        assert_eq!((e.client(2), e.client(9)), (Some(Source::Rockstar), None));
        f.state().windows = vec![win(10, 1, 0.1), win(20, 2, 0.3), win(30, 3, 0.4)];
        e.see_clients(at(5), &f, &procs);
        assert_eq!(e.stays(at(24), hold), None, "it may go by itself");
        // back in the tray for a moment: a new wait
        f.state().windows[1].minimised = true;
        e.see_clients(at(20), &f, &procs);
        f.state().windows[1].minimised = false;
        e.see_clients(at(21), &f, &procs);
        assert_eq!(e.stays(at(26), hold), None);
        assert_eq!(e.stays(at(40), hold), Some((20, Source::Rockstar)));
        f.state().windows.retain(|w| w.id != 20);
        e.see_clients(at(41), &f, &procs);
        assert_eq!(e.stays(at(99), hold), None);
    }

    #[test]
    fn the_launch_screen_makes_way_for_a_real_question_only() {
        let t0 = Instant::now();
        let at = |ms| t0 + Duration::from_millis(ms);
        let task = |kind, ms| Some(steamtasks::Task { kind, hold: Duration::from_millis(ms) });
        let list = [(win(1, 1, 0.8), Role::Client), (win(2, 1, 0.1), Role::Client)];
        let mut e = eyes(None);
        assert_eq!(e.choose(at(0), &list, None), None, "Steam's 'launching' box is no question");
        assert_eq!(e.choose(at(100), &list, task(Kind::Agreement, 400)), None);
        assert_eq!(e.choose(at(600), &list, task(Kind::Agreement, 400)), Some((2, Kind::Agreement)));
        // the next question starts its own clock
        assert_eq!(e.choose(at(700), &list, task(Kind::LaunchChoice, 400)), None);
        assert_eq!(e.choose(at(1200), &list, task(Kind::LaunchChoice, 400)), Some((2, Kind::LaunchChoice)));
        assert_eq!(e.choose(at(1300), &list, None), None);
        // macOS: "minimised" is any window on another Space, so the one that was not there before counts
        let mut hidden = list;
        hidden[1].0.minimised = true;
        for (before, want) in [(vec![1], Some((2, Kind::Cloud))), (vec![1, 2], None)] {
            let mut e = eyes(Some(before));
            e.choose(at(0), &hidden, task(Kind::Cloud, 0));
            assert_eq!(e.choose(at(100), &hidden, task(Kind::Cloud, 0)), want);
        }
    }

    #[test]
    fn an_installer_under_the_launch_screen_shows_when_it_stays() {
        let t0 = Instant::now();
        let list = [(win(5, 2, 0.1), Role::Installer)];
        let mut e = eyes(None);
        assert_eq!(e.choose(t0, &list, None), None);
        assert_eq!(e.choose(t0 + Duration::from_secs(5), &list, None), None);
        assert_eq!(e.choose(t0 + Duration::from_secs(9), &list, None), Some((5, Kind::Installer)));
        assert_eq!(e.choose(t0 + Duration::from_secs(10), &[], None), None);
    }
}
