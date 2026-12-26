//! "How games run": after playing, one calm line on the game's page. Off from the start, and never for a child.
//!
//! While a game runs that Hex started or noticed, and only with the switch on, the helper `hex-launcher --frames` (`crates/hex-play`)
//! reads its frames from the system. This file starts it, tells it the process numbers of the game, ends it with the game and keeps the
//! one summary it gives back: the last one of every game, in `<profile>/frames.json`, on this PC only. The game itself is never touched. The same
//! helper shows Hex's own overlay (`overlay/ingame.rs`) and is started for that alone as well.
//!
//! Beside a protection against cheating nothing is measured at all: whether they mind a listener is not known, and the risk is the person's account.

use crate::state::AppState;
use hex_core::{GameRunState, Source};
use hex_frames::{Summary, Why};
use hex_platform::frames::FrameSource;
use hex_platform::{FrameAccess, ProcInfo};
use hex_play::wire::{Said, Setup, Tell};
use hex_store::persist;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

pub const EVENT_CHANGED: &str = "frames-changed";
/// How often Hex looks which processes the game has, and whether a protection runs: while the game starts, and once it plays.
const LOOK: Duration = Duration::from_secs(5);
const LOOK_LATER: Duration = Duration::from_secs(15);
const STARTING: Duration = Duration::from_secs(120);
/// How long the helper may take to sum up; it needs a second or two.
const LAST_WORD: Duration = Duration::from_secs(8);
/// The helper takes no more numbers in a line.
const PIDS: usize = 64;
const GAMES: usize = 5000;

/// What is known of the last time a game was played.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Last {
    /// When it ended, seconds since 1970.
    pub at: i64,
    #[serde(flatten)]
    pub summary: Summary,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct File {
    on: bool,
    games: BTreeMap<String, Last>,
}

struct Book {
    path: PathBuf,
    inner: Mutex<File>,
}

impl Book {
    fn open(root: &Path) -> Book {
        let path = root.join("frames.json");
        let f = persist::read_json_lenient::<File>(&path).ok().and_then(|(v, _)| v).unwrap_or_default();
        Book { path, inner: Mutex::new(f) }
    }
    fn lock(&self) -> MutexGuard<'_, File> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn is_on(&self) -> bool {
        self.lock().on
    }
    /// Off forgets the numbers as well: nothing stays behind that no screen shows.
    fn set(&self, on: bool) -> Result<(), String> {
        let mut f = self.lock();
        let games = if on { std::mem::take(&mut f.games) } else { BTreeMap::new() };
        *f = File { on, games };
        persist::write_json_atomic(&self.path, &*f).map_err(|e| e.to_string())
    }
    /// False: the switch went off in the meantime.
    fn keep(&self, id: &str, last: Last) -> Result<bool, String> {
        let mut f = self.lock();
        if !f.on {
            return Ok(false);
        }
        f.games.insert(id.to_string(), last);
        while f.games.len() > GAMES {
            let Some(old) = f.games.iter().min_by_key(|(_, l)| l.at).map(|(k, _)| k.clone()) else { break };
            f.games.remove(&old);
        }
        persist::write_json_atomic(&self.path, &*f).map_err(|e| e.to_string())?;
        Ok(true)
    }
    /// The latest one of these copies of a game.
    fn last<'a>(&self, ids: impl Iterator<Item = &'a str>) -> Option<Last> {
        let f = self.lock();
        ids.filter(|_| f.on).filter_map(|id| f.games.get(id)).max_by_key(|l| l.at).cloned()
    }
}

static BOOK: OnceLock<Book> = OnceLock::new();
/// To the thread beside a game. The end of the channel is the end of the measuring as well, without a summary.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Word {
    /// The game is over: the summary is wanted.
    Over,
    /// Look now and not at the next turn: a setting is another one, the profile was locked, or the overlay is about to open.
    Look,
    /// The call of Discord is another one: only its card is told.
    Call,
}

/// The game that is measured.
static RUN: Mutex<Option<(String, Sender<Word>)>> = Mutex::new(None);

/// Held as long as a helper lives: the next one waits until the last one has said its word.
static HELPER: Mutex<()> = Mutex::new(());

fn run() -> MutexGuard<'static, Option<(String, Sender<Word>)>> {
    RUN.lock().unwrap_or_else(|e| e.into_inner())
}

/// False: nothing runs beside this game.
fn look_now(id: &str) -> bool {
    run().as_ref().is_some_and(|(of, tx)| of == id && tx.send(Word::Look).is_ok())
}

/// Discord has said something. Beside no game nobody has to know.
pub fn call_changed(_: &AppHandle) {
    if let Some((_, tx)) = run().as_ref() {
        let _ = tx.send(Word::Call);
    }
}

/// Whether it ended meanwhile, and if so whether the summary is wanted.
fn ended(stop: &Receiver<Word>) -> Option<bool> {
    loop {
        match stop.try_recv() {
            Ok(Word::Over) => return Some(true),
            Ok(Word::Look | Word::Call) => {}
            Err(TryRecvError::Disconnected) => return Some(false),
            Err(TryRecvError::Empty) => return None,
        }
    }
}

fn book(state: &AppState) -> Result<&'static Book, String> {
    if let Some(b) = BOOK.get() {
        return Ok(b);
    }
    let root = state.store.lock().map_err(|e| e.to_string())?.paths().root.clone();
    Ok(BOOK.get_or_init(|| Book::open(&root)))
}

fn is_usable() -> bool {
    crate::platform::get().frames().support().is_usable() && !crate::family::is_child()
}

/// Whether frames are read right now, when a game runs: the switch is on and the system allows it.
pub fn is_reading(app: &AppHandle) -> bool {
    app.try_state::<AppState>().is_some_and(|s| is_usable() && book(&s).is_ok_and(Book::is_on))
        && crate::platform::get().frames().access() == FrameAccess::Given
}

/// At the start of Hex: ends what a crash of everything at once left behind. Looks at nothing while the switch is off.
pub fn tidy(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let on = app.try_state::<AppState>().is_some_and(|s| is_usable() && book(&s).is_ok_and(Book::is_on));
        if on && run().is_none() {
            let _ = crate::platform::get().frames().clear();
        }
    });
}

pub fn on_game_state(app: &AppHandle, id: &str, state: GameRunState) {
    match state {
        GameRunState::Launching => {}
        GameRunState::Running => begin(app, id),
        GameRunState::Stopped => {
            let mut r = run();
            if r.as_ref().is_some_and(|(of, _)| of == id) {
                if let Some((_, tx)) = r.take() {
                    let _ = tx.send(Word::Over);
                }
            }
        }
    }
}

/// A switch was changed: a game that runs already follows now and not at its next start.
pub fn again(app: &AppHandle) {
    crate::phone::playing().into_iter().filter(|(id, runs)| *runs && !look_now(id)).for_each(|(id, _)| begin(app, &id));
}

fn begin(app: &AppHandle, id: &str) {
    let Some(state) = app.try_state::<AppState>() else { return };
    let stats = is_usable() && book(&state).is_ok_and(Book::is_on);
    if state.launch.is_away(id) || !stats && !crate::overlay::ingame::setup(app, id, false).open {
        return;
    }
    let mut r = run();
    if r.is_some() {
        return; // one game at a time: the system knows one reading of ours
    }
    let (tx, rx) = channel();
    *r = Some((id.to_string(), tx));
    drop(r);
    let (app, id) = (app.clone(), id.to_string());
    std::thread::spawn(move || {
        let summary = measure(&app, &id, stats, &rx);
        let mut r = run();
        if r.as_ref().is_some_and(|(of, _)| *of == id) && ended(&rx).is_none() {
            *r = None; // over before the game was
        }
        drop(r);
        let Some(summary) = summary else { return };
        let Some(state) = app.try_state::<AppState>() else { return };
        crate::diag::note(&format!("frames of {id}: {:?} {:?}, {} s counted", summary.word, summary.why, summary.secs));
        match book(&state).and_then(|b| b.keep(&id, Last { at: crate::details::now(), summary })) {
            Ok(true) => {
                let _ = app.emit(EVENT_CHANGED, &id);
            }
            Ok(false) => {}
            Err(e) => crate::diag::step(&format!("frames of {id} not saved: {e}")),
        }
    });
}

/// None: nothing is to be kept. `stats`: the switch is on; the overlay does without numbers.
fn measure(app: &AppHandle, id: &str, stats: bool, stop: &Receiver<Word>) -> Option<Summary> {
    let since = hex_store::now_unix() - crate::phone::played(id).as_secs() as i64;
    beside(app, id, stats, since, stop).filter(|_| stats)
}

fn beside(app: &AppHandle, id: &str, stats: bool, since: i64, stop: &Receiver<Word>) -> Option<Summary> {
    let state = app.try_state::<AppState>()?;
    let game = state.store.lock().ok()?.game(id)?;
    let given = stats && crate::platform::get().frames().access() == FrameAccess::Given;
    // only where no numbers would be lost with it
    let light = !crate::platform::get().frames().support().is_usable();
    let ask = || crate::overlay::ingame::setup(app, id, given);
    if !given && !ask().open {
        return Some(Summary::unknown(Why::NoRight, 0));
    }
    let end = std::cell::Cell::new(None);
    let over = || {
        if end.get().is_none() {
            end.set(ended(stop));
        }
        end.get().is_some()
    };
    let list = programs();
    if game.source == Source::Riot || list.iter().any(|p| is_guard(&p.name)) {
        return Some(Summary::unknown(Why::Guarded, 0));
    }
    let found = game.install_dir.as_deref().and_then(|d| hex_store::mods::is_guarded(d, &over));
    if found == Some(true) {
        return Some(Summary::unknown(Why::Guarded, 0));
    }
    if over() {
        return end.get()?.then(|| Summary::unknown(Why::Short, 0));
    }
    let vac = crate::overlay::ingame::may_have_vac(crate::accounts::steam_root(app).as_deref(), &game);
    let ask = |list: &[ProcInfo]| if_free(ask(), found.filter(|_| !vac && !may_be_beside_one(list)));
    let mut setup = ask(&list);
    if !given && !setup.open {
        crate::diag::note(&format!("no overlay over {id}: a protection against cheating cannot be ruled out"));
        return Some(Summary::unknown(Why::NoRight, 0));
    }
    // Discord is told with the game that it is over, however this ends
    struct Rest;
    impl Drop for Rest {
        fn drop(&mut self) {
            crate::overlay::discord::rest();
        }
    }
    let _rest = Rest;
    if setup.open {
        crate::overlay::discord::begin(app);
    }
    let _alone = HELPER.lock().unwrap_or_else(|e| e.into_inner());
    let mut helper = match Helper::start(app, id, since) {
        Ok(h) => h,
        Err(e) => {
            crate::diag::step(&format!("the frames helper did not start: {e}"));
            return Some(Summary::unknown(Why::Failed, 0));
        }
    };
    helper.say(&Tell::Setup(Box::new(setup.clone())));
    helper.page(&setup);
    let (mut told, from) = (Vec::new(), std::time::Instant::now());
    loop {
        // one look for all: with the paths of a few hundred programs it is the dearest thing here
        let list = programs();
        if list.iter().any(|p| is_guard(&p.name)) {
            helper.kill();
            return Some(Summary::unknown(Why::Guarded, 0));
        }
        let new = ask(&list);
        if new != setup {
            if !given && !new.open {
                helper.kill();
                return Some(Summary::unknown(Why::NoRight, 0));
            }
            helper.say(&Tell::Setup(Box::new(new.clone())));
            helper.page(&new);
            setup = new;
        }
        let mut pids = state.launch.pids_in(id, &list).0;
        pids.sort_unstable();
        pids.truncate(PIDS);
        if pids != told && !pids.is_empty() {
            helper.tell(&pids);
            told = pids;
        }
        // what AppKit has loaded for the first picture stays until the process ends (34 MB, a new one has 8): so it ends, and the next one waits
        if light && helper.is_used() {
            helper.finish();
            helper = match Helper::start(app, id, since) {
                Ok(h) => h,
                Err(e) => {
                    crate::diag::step(&format!("the overlay helper did not start again: {e}"));
                    return Some(Summary::unknown(Why::Failed, 0));
                }
            };
            helper.say(&Tell::Setup(Box::new(setup.clone())));
            helper.page(&setup);
            if !told.is_empty() {
                helper.tell(&told);
            }
        }
        let next = std::time::Instant::now() + if from.elapsed() < STARTING { LOOK } else { LOOK_LATER };
        let word = loop {
            // who speaks changes many times a second, and is no reason to look at every program of the PC
            match stop.recv_timeout(next.saturating_duration_since(std::time::Instant::now())) {
                Ok(Word::Call) if setup.open => helper.say(&Tell::Call(crate::overlay::discord::card(app))),
                Ok(Word::Call) => {}
                w => break w,
            }
        };
        match word {
            Ok(Word::Look | Word::Call) | Err(RecvTimeoutError::Timeout) => {}
            Ok(Word::Over) => {
                let s = helper.finish();
                return Some(if given { s } else { Summary::unknown(Why::NoRight, 0) });
            }
            Err(RecvTimeoutError::Disconnected) => {
                helper.kill();
                return None;
            }
        }
    }
}

/// The overlay opens only where a protection against cheating is ruled out; frames are read as before.
fn if_free(s: Setup, guarded: Option<bool>) -> Setup {
    if s.open && guarded != Some(false) {
        return Setup { stats: s.stats, ..Setup::default() };
    }
    s
}

/// Nobody can tell whether it watches this game: the overlay stays closed, but frames are read, or a PC with FACEIT would never have any.
/// A list that failed is empty.
fn may_be_beside_one(list: &[ProcInfo]) -> bool {
    list.is_empty() || list.iter().any(|p| is_always_there(&p.name))
}

/// FACEIT and the service of PunkBuster, once installed, run from the start of Windows on, whatever is played.
fn is_always_there(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with("faceit") || n == "pnkbstra.exe"
}

pub(crate) fn programs() -> Vec<ProcInfo> {
    crate::platform::get().launcher().processes().unwrap_or_default()
}

/// Riot's Vanguard is always there as well: it counts for Riot's own games only.
fn is_guard(name: &str) -> bool {
    crate::prompts::who::is_anticheat(name) && !is_always_there(name) && !matches!(name.to_ascii_lowercase().as_str(), "vgc.exe" | "vgtray.exe")
}

/// Lines for the helper; `None` ends its input. Only the thread that writes ever waits for a helper that does not read.
type Input = Sender<Option<String>>;

fn feed(mut to: impl Write + Send + 'static) -> Input {
    let (tx, rx) = channel::<Option<String>>();
    std::thread::spawn(move || {
        while let Ok(Some(line)) = rx.recv() {
            // a helper that is gone has said why, or `finish` says that it failed
            if to.write_all(line.as_bytes()).is_err() {
                return;
            }
        }
    });
    tx
}

fn write(input: &Input, line: String) {
    let _ = input.send(Some(line));
}

fn write_told(input: &Input, t: &Tell) {
    if let Ok(s) = serde_json::to_string(t) {
        write(input, s + "\n");
    }
}

fn write_page(input: &Input, app: &AppHandle, id: &str, since: i64) {
    if let Some(p) = crate::overlay::ingame::page_now(app, id, since) {
        write_told(input, &Tell::Page(p));
    }
}

/// Whoever looks something up and goes back to the game often opens it once more within this time.
const UNUSED: std::time::Duration = std::time::Duration::from_secs(10);

/// A page as old as this is as good as a new one.
const FRESH: std::time::Duration = std::time::Duration::from_secs(1);

/// The other process. Whatever happens to this one, the end of its input ends it.
struct Helper {
    child: Child,
    input: Input,
    app: AppHandle,
    id: String,
    since: i64,
    answer: Receiver<Option<Summary>>,
    /// Since when its overlay is closed again; `None`: it is open, or was never opened.
    closed: Arc<Mutex<Option<std::time::Instant>>>,
}

impl Helper {
    fn start(app: &AppHandle, id: &str, since: i64) -> std::io::Result<Helper> {
        let exe = std::env::current_exe()?;
        let mut child = Command::new(exe).arg(hex_play::FLAG).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let to = child.stdin.take().ok_or(std::io::ErrorKind::BrokenPipe)?;
        let (input, out) = (feed(to), child.stdout.take());
        let (tx, answer) = channel();
        let (app, id) = (app.clone(), id.to_string());
        let closed = Arc::new(Mutex::new(None));
        let h = Helper { child, input: input.clone(), app: app.clone(), id: id.clone(), since, answer, closed: closed.clone() };
        std::thread::spawn(move || {
            let mut fresh: Option<std::time::Instant> = None;
            let last = out.and_then(|o| {
                listen(BufReader::new(o), |s| {
                    match s {
                        Said::Closed => *closed.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::time::Instant::now()),
                        Said::Soon | Said::Opened => *closed.lock().unwrap_or_else(|e| e.into_inner()) = None,
                        _ => {}
                    }
                    // most openings announce themselves: then the page is there already
                    let had = fresh.take().is_some_and(|t| t.elapsed() < FRESH);
                    if s == Said::Soon || s == Said::Opened && !had {
                        fresh = (s == Said::Soon).then(std::time::Instant::now);
                        look_now(&id); // is a protection there, or the profile locked, since the last turn
                        write_page(&input, &app, &id, since);
                    }
                    if s == Said::Opened {
                        let (app, id, input) = (app.clone(), id.clone(), input.clone());
                        std::thread::spawn(move || {
                            if crate::overlay::ingame::ask_friends(&app) {
                                write_page(&input, &app, &id, since);
                            }
                        });
                    }
                    let input = input.clone();
                    crate::overlay::ingame::act(&app, &id, s, move |a| write_told(&input, &Tell::Answer(a)));
                })
            });
            let _ = tx.send(last);
        });
        Ok(h)
    }
    fn tell(&mut self, pids: &[u32]) {
        write(&self.input, pids.iter().map(u32::to_string).collect::<Vec<_>>().join(" ") + "\n");
    }
    fn say(&self, t: &Tell) {
        write_told(&self.input, t);
    }
    /// Nothing is looked up while the overlay is off.
    fn page(&self, s: &Setup) {
        if s.open {
            write_page(&self.input, &self.app, &self.id, self.since);
        }
    }
    /// Its overlay was open and nobody has called it for a while.
    fn is_used(&self) -> bool {
        self.closed.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|t| t.elapsed() >= UNUSED)
    }
    fn finish(mut self) -> Summary {
        let _ = self.input.send(None);
        let said = self.answer.recv_timeout(LAST_WORD).ok().flatten();
        if said.is_none() {
            self.kill();
        }
        ends(&mut self.child, ASKED);
        said.unwrap_or_else(|| Summary::unknown(Why::Failed, 0))
    }
    /// Our own process; a session it could not end is ended for it.
    fn kill(&mut self) {
        // asked first, which takes it a few milliseconds: ended from outside it could not put away its window and its keys itself
        let _ = self.input.send(None);
        if !ends(&mut self.child, ASKED) {
            let _ = self.child.kill();
            ends(&mut self.child, ASKED);
        }
        let _ = crate::platform::get().frames().clear();
    }
}

/// How long a helper that was asked to end, or was ended, is waited for.
const ASKED: std::time::Duration = std::time::Duration::from_millis(1500);

/// Whether it is gone within this time. Nobody waits longer: a program Windows cannot put away must not hold the next game's helper.
fn ends(child: &mut std::process::Child, within: std::time::Duration) -> bool {
    let from = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(None) if from.elapsed() < within => std::thread::sleep(std::time::Duration::from_millis(10)),
            r => return !matches!(r, Ok(None)),
        }
    }
}

/// Hands on what was chosen, and gives back the last word.
fn listen(mut out: impl BufRead, mut chosen: impl FnMut(Said)) -> Option<Summary> {
    loop {
        let mut line = String::new();
        let n = out.by_ref().take(4096).read_line(&mut line).ok()?;
        match serde_json::from_str::<Said>(&line) {
            Ok(s) => chosen(s),
            Err(_) if n == 0 => return None,
            Err(_) => return said(&line),
        }
    }
}

fn said(text: &str) -> Option<Summary> {
    let s: Summary = serde_json::from_str(text.trim()).ok()?;
    (s.word.is_some() != s.why.is_some()).then_some(s)
}

// ---- commands -----------------------------------------------------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// False: this system cannot tell, and there is no switch.
    pub available: bool,
    pub on: bool,
    /// Whether Windows lets this account read frames: `given`, `afterSignIn` or `missing`.
    pub access: &'static str,
    /// The right was given through Hex, so Hex can take it back.
    pub given: bool,
}

fn view(state: &AppState) -> Result<View, String> {
    let available = is_usable();
    let access = match available.then(|| crate::platform::get().frames().access()) {
        Some(FrameAccess::Given) => "given",
        Some(FrameAccess::AfterSignIn) => "afterSignIn",
        Some(FrameAccess::Missing) | None => "missing",
    };
    Ok(View { available, on: available && book(state)?.is_on(), access, given: available && given_by_hex() })
}

#[tauri::command(async)]
pub fn frames_view(state: State<'_, AppState>) -> Result<View, String> {
    view(&state)
}

/// Off ends a measuring at once and forgets every number.
#[tauri::command(async)]
pub fn frames_set(app: AppHandle, state: State<'_, AppState>, on: bool) -> Result<View, String> {
    if on && !is_usable() {
        return Err("not here".into());
    }
    book(&state)?.set(on)?;
    if !on {
        *run() = None;
        again(&app); // the overlay goes on without numbers
    }
    view(&state)
}

/// How the game ran the last time, whichever copy was played. Null: switched off, or not played since.
#[tauri::command(async)]
pub fn frames_last(state: State<'_, AppState>, id: String) -> Result<Option<Last>, String> {
    if !is_usable() {
        return Ok(None);
    }
    let ids: Vec<String> = state.store.lock().map_err(|e| e.to_string())?.copies(&id).into_iter().map(|g| g.id).collect();
    Ok(book(&state)?.last(ids.iter().map(String::as_str)))
}

// ---- the right to see frames ---------------------------------------------------------------------------------------------------
//
// Windows shows these events to administrators and to the group "Performance Log Users". Hex never puts an account there by itself: only
// after a yes to a question that names what it means, with the question of Windows behind it. What Hex gave it can take back; a right
// that was there before is not Hex's to take.

pub const FLAG_ACCESS: &str = "--frames-access";

/// `<data root>/frames-access.json`: the account Hex has put into the group. It belongs to the account, not to a profile.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Given {
    account: Option<String>,
}

fn given_file() -> PathBuf {
    hex_store::Paths::default_root().join("frames-access.json")
}

fn given_by_hex() -> bool {
    was_given(crate::platform::get().frames(), &given_file())
}

fn was_given(frames: &dyn FrameSource, file: &Path) -> bool {
    let f = persist::read_json_lenient::<Given>(file).ok().and_then(|(v, _)| v).unwrap_or_default();
    f.account.is_some() && f.account == frames.account()
}

/// Gives the right, or takes back what Hex gave; asks for nothing that is there already. `elevate` runs this program with those arguments
/// as an administrator. Err: nothing has changed, and `declined` (Windows got no yes), `cannot` (this PC does not let it be changed) or
/// `failed` says why.
fn change_right(frames: &dyn FrameSource, file: &Path, on: bool, elevate: impl FnOnce(&str) -> hex_platform::Result<i32>) -> Result<(), &'static str> {
    if if on { frames.access() != FrameAccess::Missing } else { !was_given(frames, file) } {
        return Ok(());
    }
    let me = frames.account().ok_or("cannot")?;
    let note = |account: Option<String>| persist::write_json_atomic(file, &Given { account }).map_err(|_| "failed");
    if on {
        // before, not after: a right nobody remembers giving could not be taken back
        note(Some(me.clone()))?;
    }
    let done = match elevate(&format!("{FLAG_ACCESS} {} {me}", if on { "add" } else { "remove" })) {
        Ok(0) => Ok(()),
        Ok(code) => {
            crate::diag::step(&format!("the right to see frames was not changed ({code})"));
            Err("cannot")
        }
        Err(e) if hex_platform::setups::was_refused(&e) => Err("declined"),
        Err(e) => {
            crate::diag::step(&format!("no question about the right to see frames: {e}"));
            Err("cannot")
        }
    };
    if done.is_ok() != on {
        let _ = note(None);
    }
    done
}

/// The elevated run: `add` or `remove`, and whose account. The account is told, because the yes to Windows may come from another one.
pub fn run_access(action: Option<&str>, account: Option<&str>) -> i32 {
    let on = match action {
        Some("add") => true,
        Some("remove") => false,
        _ => return 1,
    };
    if !crate::vibepollo::helper_may_run() {
        return 1;
    }
    i32::from(account.is_none_or(|a| crate::platform::get().frames().allow(a, on).is_err()))
}

/// Gives this account the right to see frames and switches the watching on, or takes back what Hex gave and switches it off. Err: as in
/// [`change_right`], and the switch stands where it stood.
#[tauri::command(async)]
pub fn frames_allow(app: AppHandle, state: State<'_, AppState>, on: bool) -> Result<View, String> {
    if !is_usable() {
        return Err("not here".into());
    }
    change_right(crate::platform::get().frames(), &given_file(), on, crate::vibepollo::elevate)?;
    frames_set(app, state, on)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_platform::frames::FakeFrames;

    fn last(at: i64) -> Last {
        Last { at, summary: Summary::unknown(Why::Short, 60) }
    }

    struct Folder(PathBuf);
    impl Folder {
        fn new(name: &str) -> Folder {
            let d = std::env::temp_dir().join(format!("hex-frames-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Folder(d)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_child_is_waited_for_and_not_for_ever() {
        use std::process::{Command, Stdio};
        // ends with its input, as the helper does
        let mut c = if cfg!(windows) { Command::new("sort.exe") } else { Command::new("cat") };
        let mut child = c.stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
        assert!(!ends(&mut child, std::time::Duration::from_millis(50)));
        drop(child.stdin.take());
        assert!(ends(&mut child, std::time::Duration::from_secs(20)));
    }

    #[test]
    fn off_from_the_start_and_off_forgets() {
        let d = Folder::new("book");
        let b = Book::open(d.path());
        assert!(!b.is_on());
        assert_eq!(b.keep("steam:1", last(1)), Ok(false), "nothing is written while it is off");
        assert!(!d.path().join("frames.json").exists());
        b.set(true).unwrap();
        assert_eq!((b.keep("steam:1", last(1)), b.keep("epic:x", last(5))), (Ok(true), Ok(true)));
        let again = Book::open(d.path());
        assert_eq!(again.last(["steam:1", "epic:x"].into_iter()), Some(last(5)), "the copy played last");
        assert_eq!(again.last(["gog:1"].into_iter()), None);
        again.set(false).unwrap();
        let text = std::fs::read_to_string(d.path().join("frames.json")).unwrap();
        assert!(!text.contains("steam:1"), "{text}");
    }

    #[test]
    fn a_broken_file_is_an_empty_one() {
        let d = Folder::new("broken");
        std::fs::write(d.path().join("frames.json"), "{\"on\":").unwrap();
        assert!(!Book::open(d.path()).is_on());
    }

    #[test]
    fn the_answer_of_the_helper() {
        assert_eq!(said("{\"secs\":9,\"why\":\"short\"}\n").and_then(|s| s.why), Some(Why::Short));
        for bad in ["", "{}", "[1]", "{\"secs\":1,\"why\":\"short\",\"word\":\"smooth\"}", "{\"why\":\"made up\"}"] {
            assert_eq!(said(bad), None, "{bad}");
        }
    }

    /// What the elevated run would do, on a made-up Windows.
    fn as_administrator(f: &FakeFrames, words: &str) -> hex_platform::Result<i32> {
        let w: Vec<&str> = words.split(' ').collect();
        assert_eq!((w[0], w[2], w.len()), (FLAG_ACCESS, "me", 3), "{words}");
        f.allow(w[2], w[1] == "add")?;
        Ok(0)
    }

    #[test]
    fn a_yes_gives_the_right_and_switching_off_can_give_it_back() {
        let (d, f) = (Folder::new("right"), FakeFrames::default());
        let file = d.path().join("frames-access.json");
        f.state().refuse = true;
        change_right(&f, &file, true, |w| as_administrator(&f, w)).unwrap();
        assert!(f.access() == FrameAccess::Given && was_given(&f, &file));
        change_right(&f, &file, true, |_| panic!("nothing is asked twice")).unwrap();
        change_right(&f, &file, false, |w| as_administrator(&f, w)).unwrap();
        assert!(f.access() == FrameAccess::Missing && !was_given(&f, &file));
    }

    #[test]
    fn a_no_leaves_everything_as_it_was() {
        let refused = || Err(std::io::Error::from_raw_os_error(1223).into());
        let forbidden = || Err(std::io::Error::from_raw_os_error(1260).into());
        for (answer, says) in [(refused as fn() -> hex_platform::Result<i32>, "declined"), (forbidden, "cannot"), (|| Ok(1), "cannot")] {
            let (d, f) = (Folder::new(says), FakeFrames::default());
            let file = d.path().join("frames-access.json");
            f.state().refuse = true;
            assert_eq!(change_right(&f, &file, true, |_| answer()), Err(says));
            assert!(f.access() == FrameAccess::Missing && !was_given(&f, &file));
            // and what was given stays given, and known
            change_right(&f, &file, true, |w| as_administrator(&f, w)).unwrap();
            assert_eq!(change_right(&f, &file, false, |_| answer()), Err(says));
            assert!(f.access() == FrameAccess::Given && was_given(&f, &file));
        }
    }

    #[test]
    fn a_right_that_was_there_before_is_not_ours_to_take() {
        let (d, f) = (Folder::new("before"), FakeFrames::default());
        let file = d.path().join("frames-access.json");
        for on in [true, false] {
            change_right(&f, &file, on, |_| panic!("nothing to ask for")).unwrap();
        }
        assert!(f.access() == FrameAccess::Given && !file.exists());
        // nor one that was given to somebody else of this PC
        persist::write_json_atomic(&file, &Given { account: Some("other".into()) }).unwrap();
        change_right(&f, &file, false, |_| panic!("not this account")).unwrap();
    }

    #[test]
    fn a_right_that_cannot_be_remembered_is_not_asked_for() {
        let f = FakeFrames::default();
        f.state().refuse = true;
        let d = Folder::new("nofile");
        std::fs::write(d.path().join("file"), "").unwrap();
        let file = d.path().join("file").join("frames-access.json");
        assert_eq!(change_right(&f, &file, true, |_| panic!("asked")), Err("failed"));
    }

    #[test]
    fn the_elevated_step_does_nothing_without_clear_words() {
        assert_eq!([run_access(None, None), run_access(Some("drop"), Some("S-1-5-21-1-2-3-4")), run_access(Some(""), None)], [1, 1, 1]);
    }

    #[test]
    fn a_look_is_no_end() {
        let (tx, rx) = channel();
        assert_eq!(ended(&rx), None);
        (0..3).for_each(|_| tx.send(Word::Look).unwrap());
        assert_eq!(ended(&rx), None, "asked to look, the game goes on");
        [Word::Look, Word::Over].into_iter().for_each(|w| tx.send(w).unwrap());
        assert_eq!(ended(&rx), Some(true));
        drop(tx);
        assert_eq!(ended(&rx), Some(false), "switched off: nothing is kept");
    }

    #[test]
    fn choices_come_before_the_last_word() {
        let mut got = Vec::new();
        let text = "{\"say\":\"opened\"}\n{\"say\":\"volume\",\"percent\":40}\n{\"secs\":9,\"why\":\"short\"}\n";
        assert_eq!(listen(text.as_bytes(), |s| got.push(s)).and_then(|s| s.why), Some(Why::Short));
        assert_eq!(got, [Said::Opened, Said::Volume { percent: 40 }]);
        for bad in ["", "{\"say\":\"format\"}\n", "x", &"x".repeat(9000)] {
            assert_eq!(listen(bad.as_bytes(), |_| panic!("nothing was chosen")), None);
        }
    }

    /// A helper that stands still and reads nothing any more: only the thread that writes to it waits.
    #[test]
    fn a_helper_that_does_not_read_holds_nobody_up() {
        struct Full(Receiver<()>, Sender<&'static str>);
        impl Write for Full {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                self.0.recv().map(|()| b.len()).map_err(|_| std::io::ErrorKind::BrokenPipe.into())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        impl Drop for Full {
            fn drop(&mut self) {
                let _ = self.1.send("closed");
            }
        }
        let ((reads, rx), (tx, closed)) = (channel(), channel());
        let input = feed(Full(rx, tx));
        (0..1000).for_each(|_| write(&input, "7\n".into()));
        input.send(None).unwrap();
        assert!(closed.try_recv().is_err());
        drop(reads); // killed
        assert_eq!(closed.recv_timeout(Duration::from_secs(20)), Ok("closed"));

        let ((reads, rx), (tx, closed)) = (channel(), channel());
        let input = feed(Full(rx, tx));
        write(&input, "7\n".into());
        input.send(None).unwrap();
        reads.send(()).unwrap();
        assert_eq!(closed.recv_timeout(Duration::from_secs(20)), Ok("closed"), "the end of the input, though somebody still holds the sender");
        drop(input);
    }

    #[test]
    fn a_guard_of_the_game_counts_one_that_is_always_there_does_not() {
        let names = ["EasyAntiCheat_EOS.exe", "BEService.exe", "EAAntiCheat.GameService.exe", "vgc.exe", "game.exe"];
        assert_eq!(names.map(is_guard), [true, true, true, false, false]);
        let names = ["PnkBstrB.exe", "GameMon.des", "xigncode.exe", "nProtect.exe"];
        assert_eq!(names.map(is_guard), [true; 4]);
        for name in ["FACEITService.exe", "PnkBstrA.exe"] {
            assert!(is_always_there(name) && !is_guard(name) && crate::prompts::who::is_anticheat(name), "{name}: its frames are read");
        }
        assert!(may_be_beside_one(&[]) && !is_always_there("vgc.exe") && !is_always_there("game.exe"));
    }

    #[test]
    fn a_look_that_did_not_finish_opens_nothing() {
        let s = Setup { stats: true, open: true, counter: Some(Default::default()), ..Setup::default() };
        assert_eq!(if_free(s.clone(), Some(false)), s);
        for found in [None, Some(true)] {
            let got = if_free(s.clone(), found);
            assert!(got.stats && !got.open && got.counter.is_none(), "the frames are read all the same");
        }
    }
}
