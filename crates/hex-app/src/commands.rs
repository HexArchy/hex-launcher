//! Thin Tauri commands. Contract: docs/ARCHITECTURE.md. All errors are returned as strings.

use crate::scanturn::SCANS;
use crate::state::AppState;
use hex_core::{
    ComponentInfo, Environment, LauncherDetection, PlayniteImportReport, PlayniteInfo, PrepareState, Settings, Source, EVENT_COMPONENT_PROGRESS,
    EVENT_LIBRARY_CHANGED,
};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

pub(crate) type CmdResult<T> = Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    let s = e.to_string();
    eprintln!("[hex] command error: {s}");
    s
}

/// What the page knows of the library. Held while a library is read and sent, so an older one never arrives after a newer one.
static PAGE: std::sync::Mutex<Page> = std::sync::Mutex::new(Page { sent: None, read: None, events: 0, heard: false });

/// The page subscribes to events only after it has the library and has built its screens. An event sent in between is lost, so the page
/// says when it listens ([`library_heard`]), and only then, and only if something was lost, the library is sent once more.
#[derive(Default)]
struct Page {
    /// Checksum of the library it got last.
    sent: Option<u64>,
    /// Checksum of the one it asked for itself.
    read: Option<u64>,
    /// Events sent since then.
    events: u32,
    /// A page has said that it listens.
    heard: bool,
}

impl Page {
    fn asked(&mut self, sum: u64) {
        (self.sent, self.read, self.events) = (Some(sum), Some(sum), 0);
    }

    fn event(&mut self, sum: u64) {
        self.sent = Some(sum);
        self.events += 1;
    }

    /// It listens from now on. True: what was sent before is lost, and it was not what the page has.
    fn listens(&mut self, now: impl FnOnce() -> Option<u64>) -> bool {
        self.heard = true;
        self.events > 0 && now() != self.read
    }
}

fn page() -> std::sync::MutexGuard<'static, Page> {
    PAGE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn checksum(json: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    json.hash(&mut h);
    h.finish()
}

fn library_json(app: &AppHandle) -> CmdResult<String> {
    let lib = app.state::<AppState>().store.lock().map_err(err)?.library();
    serde_json::to_string(&lib).map_err(err)
}

/// As a JSON string in JSON: the web view takes the event as a script, and reads a string of megabytes three times as fast as an object.
fn emit_library(app: &AppHandle, json: &str) -> CmdResult<()> {
    app.emit_str(EVENT_LIBRARY_CHANGED, serde_json::to_string(json).map_err(err)?).map_err(err)
}

/// Whether it was sent.
fn send_library(app: &AppHandle, always: bool) -> CmdResult<bool> {
    let mut page = page();
    let json = library_json(app)?;
    let sum = checksum(&json);
    if !always && page.sent == Some(sum) {
        return Ok(false);
    }
    emit_library(app, &json)?;
    page.event(sum);
    drop(page);
    crate::phone::on_library();
    Ok(true)
}

/// Sends the library to the page after something the user did.
pub fn emit_library_changed(app: &AppHandle) -> CmdResult<()> {
    let r = send_library(app, true);
    spawn_cover_checks(app);
    r.map(|_| ())
}

/// For background work (art passes, checks): sends the library only when it differs from what the page already has. The page parses
/// and draws a few megabytes for every event of a big library.
pub fn emit_library_if_changed(app: &AppHandle) {
    let _ = send_library(app, false);
    spawn_cover_checks(app);
}

static COVER_CHECK_RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Counts the requests for a check, so one that comes in while the worker is finishing is not lost.
static COVER_CHECK_ASKED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Resets [`COVER_CHECK_RUNNING`] when dropped, also while unwinding from a panic in the worker.
struct CoverCheckGuard;
impl Drop for CoverCheckGuard {
    fn drop(&mut self) {
        COVER_CHECK_RUNNING.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

/// Steam stand-in cover verdicts are computed here, off the store lock and the UI thread; until a verdict is in, a cover
/// counts as real. Sends the library again when a verdict changed what is shown. Costs the caller nothing: even looking for work
/// (a `stat` per picture) is done by the worker.
pub fn spawn_cover_checks(app: &AppHandle) {
    use std::sync::atomic::Ordering;
    COVER_CHECK_ASKED.fetch_add(1, Ordering::SeqCst);
    if COVER_CHECK_RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let store = app.state::<AppState>().store.clone();
        let mut changed = false;
        loop {
            let seen = COVER_CHECK_ASKED.load(Ordering::SeqCst);
            {
                let _guard = CoverCheckGuard;
                changed |= std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| hex_store::run_pending_cover_checks(&store))).unwrap_or(false);
            }
            if COVER_CHECK_ASKED.load(Ordering::SeqCst) == seen || COVER_CHECK_RUNNING.swap(true, Ordering::SeqCst) {
                break;
            }
        }
        if changed {
            let _ = send_library(&app, false);
        }
    });
}

#[tauri::command]
pub async fn get_library(app: AppHandle) -> CmdResult<tauri::ipc::Response> {
    // the answer is a `LibraryPayload`, serialised here once
    tauri::async_runtime::spawn_blocking(move || {
        let json = {
            let mut page = page();
            let json = library_json(&app)?;
            page.asked(checksum(&json));
            json
        };
        spawn_cover_checks(&app);
        Ok::<_, String>(tauri::ipc::Response::new(json))
    })
    .await
    .map_err(err)?
}

/// The page listens to `library-changed` now (called once per load of the page, after `listen` has resolved).
#[tauri::command(async)]
pub fn library_heard(app: AppHandle) {
    let mut page = page();
    let mut json = None;
    let lost = page.listens(|| {
        json = library_json(&app).ok();
        json.as_deref().map(checksum)
    });
    if let Some(json) = json.filter(|_| lost) {
        if emit_library(&app, &json).is_ok() {
            page.event(checksum(&json));
        }
    }
}

/// What a look at the launchers brought.
#[derive(Debug, Default, PartialEq)]
struct Found {
    /// Titles to tell the user about.
    news: Vec<String>,
    /// There is a game without pictures yet: it gets them now, not at the next start.
    fresh: bool,
}

fn keep_scan(st: &mut hex_store::Store, reports: Vec<hex_sources::ScanReport>) -> CmdResult<Found> {
    let before: std::collections::HashSet<String> = st.copy_ids().into_iter().collect();
    st.apply_scan(reports).map_err(err)?;
    if !st.settings().setup_done {
        return Ok(Found::default()); // the first setup: everything is new, and it fetches the pictures itself
    }
    if st.copy_ids().iter().all(|id| before.contains(id)) {
        return Ok(Found::default()); // nearly every scan; the tiles of a big library are not put together to say so
    }
    let games: Vec<_> = st.shown_games().into_iter().map(|g| (g.id, g.title, g.added_at.is_some())).collect();
    Ok(Found { news: crate::notify::new_games(&before, &games), fresh: true })
}

/// The one way on after every look at the launchers, whoever asked for it. True: the page was sent another library.
fn after_scan(app: &AppHandle, found: &Found) -> bool {
    if found.fresh {
        crate::state::rerun_art_passes(app);
    }
    let sent = send_library(app, false).unwrap_or(true);
    if sent {
        spawn_cover_checks(app);
    }
    crate::storage::measure_quietly(app);
    if let Some(first) = found.news.first() {
        let more = found.news.len() - 1;
        crate::sysmod::announce(app, "found", &found.news.join("|"), first, &if more > 0 { more.to_string() } else { String::new() });
    }
    sent
}

/// Rescan all launchers (off the UI thread) and persist. `null`: nothing is new. `true`: the library went out as `library-changed`, to a page
/// that listens. The library itself only for a page that does not listen yet: a big one is megabytes to write, parse and draw.
#[tauri::command]
pub async fn refresh(app: AppHandle) -> CmdResult<tauri::ipc::Response> {
    let asked = SCANS.ask();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let found = match SCANS.wait(asked) {
            None => Found::default(), // somebody else has just looked, and told what was new
            Some(turn) => {
                let disabled = state.store.lock().map_err(err)?.settings().disabled_sources;
                let enabled: Vec<_> = state.scan_sources().iter().map(|s| s.as_ref()).filter(|s| !disabled.contains(&s.id())).collect();
                let reports = hex_sources::scan_each(&enabled, |_| {});
                crate::diag::log_detection();
                let (found, save) = state.store.lock().map_err(err)?.save_later(|st| keep_scan(st, reports));
                save.map_or(Ok(()), |s| s.write()).map_err(err)?;
                let found = found?;
                turn.stored();
                found
            }
        };
        let answer = match (after_scan(&app, &found), page().heard) {
            (false, _) => "null".to_string(),
            (true, true) => "true".to_string(),
            (true, false) => library_json(&app)?,
        };
        Ok(tauri::ipc::Response::new(answer))
    })
    .await
    .map_err(err)?
}

pub(crate) fn source_of(state: &AppState, s: Source) -> CmdResult<&dyn hex_core::LibrarySource> {
    state.sources.iter().find(|x| x.id() == s).map(|b| b.as_ref()).ok_or_else(|| format!("no adapter for {}", s.as_str()))
}

#[tauri::command(async)]
pub fn play(app: AppHandle, id: String) -> CmdResult<()> {
    play_impl(&app, &id)
}

/// How the store of a game starts it, before the user's own options.
pub(crate) fn plain_cmd(state: &AppState, game: &hex_core::Game) -> CmdResult<hex_core::LaunchCmd> {
    if game.source == Source::Custom {
        // a game added by hand: the store knows how it starts (an .exe with the shortcut's arguments, or a protocol link)
        return state.store.lock().map_err(err)?.custom_def(&game.id).map(|d| d.launch_cmd()).ok_or_else(|| "this custom game has no file".to_string());
    }
    source_of(state, game.source).and_then(|s| s.launch_cmd(game).map_err(err))
}

/// Looks again: the drive can be back, or gone, since the library was read. The store's client would offer to install such a game anew.
fn out_of_reach(game: &hex_core::Game) -> bool {
    game.away && game.install_dir.as_deref().is_none_or(hex_platform::drives::is_away)
}

pub(crate) fn play_impl(app: &AppHandle, id: &str) -> CmdResult<()> {
    let state = &*app.state::<AppState>();
    crate::family::may_start(id)?;
    crate::saves::blocks_play()?;
    let game = state.store.lock().map_err(err)?.game(id).ok_or("unknown game")?;
    if out_of_reach(&game) {
        crate::diag::note(&format!("play {}: its drive is not connected", game.id));
        return Err("the drive of this game is not connected".into());
    }
    let mut cmd = match plain_cmd(state, &game) {
        Ok(c) => c,
        Err(e) => {
            crate::diag::note(&format!("play {}: no launch command: {e}", game.id));
            return Err(e);
        }
    };
    if client_missing(state, game.source, &cmd) {
        crate::diag::note(&format!("play {}: its launcher is not installed", game.id));
        return Err(err(hex_core::SourceError::NotInstalled));
    }
    let opts = state.launch_opts.get(&game.id);
    if game.source == Source::Itch {
        cmd = crate::itch::prepare_launch(state, &game, cmd, opts.as_ref().is_some_and(|o| !o.args.trim().is_empty()))?;
    }
    // GOG: through Galaxy only when the user switched that on, the game's own program stays at hand
    let gog_wanted = game.source == Source::Gog && state.store.lock().map_err(err)?.settings().gog_galaxy;
    let mut gog_direct = crate::gogstart::through_galaxy(&game, gog_wanted, opts.is_some()).map(|galaxy| std::mem::replace(&mut cmd, galaxy));
    let gog_before = gog_direct.is_some().then(|| (crate::prompts::open_windows(Source::Gog), !crate::gogstart::galaxy_up(&state.launch)));
    let described = describe_launch(game.source, &cmd);
    let with_opts = opts.is_some();
    if let Some(o) = opts {
        cmd = match crate::mods::start(state, &game, cmd, o)? {
            crate::mods::Started::As(c) => c,
            crate::mods::Started::With(c, o) => crate::launchopts::apply(c, &game, &o),
        };
    }
    // A Riot game: Riot's own copy, or one another store lists (Epic's VALORANT), which is now started by the Riot Client too.
    let riot_native = match game.source {
        Source::Riot => Some(game.native_id().to_string()),
        Source::Epic => {
            hex_sources::riot::product_for_title(&game.title).filter(|_| matches!(cmd, hex_core::LaunchCmd::Exe { .. })).map(|p| format!("{p}.live"))
        }
        _ => None,
    };
    let bnet_cold = game.source == Source::BattleNet
        && matches!(cmd, hex_core::LaunchCmd::Exe { .. })
        && !state.launch.program_running(hex_sources::battlenet::client_process());
    // a client that is not up yet starts in the tray first
    crate::wakeup::before(state, &game, &cmd)?;
    let riot_was_running = riot_native.is_some() && hex_sources::riot::client_running();
    // a game that "did not open" on a friend's PC can then be explained from the log (no user-typed options are written)
    // a store may start the game through another client, which runs the copy it has installed itself (EA games on Epic and Steam)
    let also: Vec<std::path::PathBuf> =
        state.store.lock().map_err(err)?.copies(&game.id).into_iter().filter(|c| c.id != game.id && c.is_ready()).filter_map(|c| c.install_dir).collect();
    let mut out = state.launch.play_with(&game, &cmd, &also);
    // Galaxy itself could not be started and does not run: nothing of it can be at the saves
    if let (Err(hex_store::launch::LaunchError::Start(e)), Some(direct)) =
        (&out, gog_direct.take_if(|_| out.is_err() && !crate::gogstart::galaxy_up(&state.launch)))
    {
        crate::diag::note(&format!("play {}: GOG Galaxy: {e}", game.id));
        cmd = direct;
        out = state.launch.play_with(&game, &cmd, &also);
    }
    let out = out.map_err(err);
    crate::diag::note(&format!(
        "play {}: {described}{}{} -> {}",
        game.id,
        if with_opts { " (+ own launch options)" } else { "" },
        if game.install_dir.is_none() { " (no install folder: the game cannot be followed)" } else { "" },
        out.as_ref().map(|_| "started".to_string()).unwrap_or_else(|e| format!("failed: {e}"))
    ));
    // a dry run starts nothing: not through the Riot Client's local API either (that call bypasses the launch service)
    if let (true, Some(native), false) = (out.is_ok(), riot_native, crate::devenv::is_set("HEX_DRY_RUN")) {
        riot_nudge(state.launch.clone(), game.id, native, cmd, riot_was_running);
    } else if out.is_ok() && bnet_cold && !crate::devenv::is_set("HEX_DRY_RUN") {
        // "asking again" is only opening the page again: once for a client that dropped the first, more would disturb the user who reads there
        let tries = if hex_sources::battlenet::page_only(game.native_id()) { 1 } else { 4 };
        bnet_nudge(state.launch.clone(), game.id, cmd, tries);
    } else if let (true, Some(direct), Some((before, cold)), false) = (out.is_ok(), gog_direct, gog_before, crate::devenv::is_set("HEX_DRY_RUN")) {
        crate::gogstart::watch(app.clone(), state.launch.clone(), game.id, direct, before, cold);
    }
    out
}

/// A link to a client that is not there while its games are: the system would only offer to look for an app in its own store.
pub(crate) fn client_missing(state: &AppState, s: Source, cmd: &hex_core::LaunchCmd) -> bool {
    matches!(s, Source::Ea | Source::Ubisoft | Source::Steam | Source::Epic)
        && matches!(cmd, hex_core::LaunchCmd::Uri { .. })
        && !crate::devenv::is_set("HEX_DRY_RUN")
        && source_of(state, s).is_ok_and(|x| !x.detect().installed)
}

/// Nobody waits for this start any more (it is over, given up, or the next one has begun), or something of the game runs.
fn asked_enough(launch: &hex_store::launch::LaunchService, id: &str, mine: Option<u64>) -> bool {
    mine.is_none() || launch.waited_for(id) != mine || !launch.game_pids(id).is_empty()
}

/// A Battle.net client that is still starting (or waits for its update or the sign-in) drops the start it was given, so it is asked
/// again a few times. Stops once a process of the game runs or the user stopped waiting. A client that was already up needs none.
fn bnet_nudge(launch: std::sync::Arc<hex_store::launch::LaunchService>, id: String, cmd: hex_core::LaunchCmd, tries: usize) {
    let mine = launch.waited_for(&id);
    let _ = std::thread::Builder::new().name("hex-bnet-nudge".into()).spawn(move || {
        for (n, wait) in [15u64, 15, 20, 30].into_iter().take(tries).enumerate() {
            std::thread::sleep(std::time::Duration::from_secs(wait));
            if asked_enough(&launch, &id, mine) {
                return;
            }
            // the user closed the client: do not bring it back
            if !launch.program_running(hex_sources::battlenet::client_process()) {
                return;
            }
            let r = launch.run_untracked(&cmd);
            crate::diag::note(&format!("play {id}: game not up yet, Battle.net asked again ({}) -> {}", n + 1, if r.is_ok() { "sent" } else { "failed" }));
        }
    });
}

/// Gets a Riot game to really start. The command line starts the game only when it also starts the client, a client that
/// is already running just shows the game's page. So the running client is asked through its local API, like its Play
/// button does, and again a few times because it drops the request while starting, updating or waiting for sign-in.
/// Without the API the command is repeated. Stops once a process of the game folder runs or the user stopped waiting.
fn riot_nudge(launch: std::sync::Arc<hex_store::launch::LaunchService>, id: String, native: String, cmd: hex_core::LaunchCmd, was_running: bool) {
    let mine = launch.waited_for(&id);
    let _ = std::thread::Builder::new().name("hex-riot-nudge".into()).spawn(move || {
        for (n, wait) in [2u64, 15, 20, 25, 35].into_iter().enumerate() {
            std::thread::sleep(std::time::Duration::from_secs(wait));
            if asked_enough(&launch, &id, mine) {
                return;
            }
            // A client started by the command launches the game itself, so the quick first ask is only for one already running.
            if n == 0 && !was_running {
                continue;
            }
            match hex_sources::riot::launch_via_client(&native) {
                Ok(()) => crate::diag::note(&format!("play {id}: asked the running Riot Client to start it ({}) -> sent", n + 1)),
                Err(e) if n == 0 => crate::diag::note(&format!("play {id}: Riot Client API not usable yet ({e})")),
                Err(e) => {
                    let r = launch.run_untracked(&cmd);
                    crate::diag::note(&format!(
                        "play {id}: game not up yet, Riot Client API: {e}; asked by command again ({}) -> {}",
                        n + 1,
                        if r.is_ok() { "sent" } else { "failed" }
                    ));
                }
            }
        }
    });
}

/// One log line for a launch: the program (and whether it exists) with the store's own arguments, or the link's scheme.
fn describe_launch(source: Source, cmd: &hex_core::LaunchCmd) -> String {
    match cmd {
        // the files of emulated games are personal: only how many arguments there were is written
        hex_core::LaunchCmd::Exe { exe, args, .. } if source == Source::Emulators => {
            format!("{exe} [{}] {} args", if std::path::Path::new(exe).is_file() { "found" } else { "by name" }, args.len())
        }
        // a custom game's link may carry anything: only the scheme is written
        hex_core::LaunchCmd::Uri { uri } if source == Source::Custom => format!("link {}:", uri.split(':').next().unwrap_or("?")),
        hex_core::LaunchCmd::Uri { uri } => format!("link {uri}"),
        hex_core::LaunchCmd::Exe { exe, args, .. } => {
            let found = std::path::Path::new(exe).is_file();
            let args = if source == Source::Custom { format!("{} args", args.len()) } else { args.join(" ") };
            format!("{exe} [{}] {args}", if found { "found" } else { "MISSING" })
        }
    }
}

#[tauri::command(async)]
pub fn install(app: AppHandle, id: String) -> CmdResult<String> {
    crate::accounts::install_game_impl(&app, &id).map(String::from).map_err(err)
}

pub fn open_client(state: &AppState, source: Source) -> CmdResult<()> {
    let cmd = source_of(state, source)?.open_launcher_cmd().map_err(err)?;
    state.launch.run_untracked(&cmd).map_err(err)
}

#[tauri::command(async)]
pub fn open_launcher(app: AppHandle, state: State<'_, AppState>, source: Source) -> CmdResult<()> {
    crate::prompts::expect(&app, source, None, crate::prompts::watch::Why::Open);
    open_client(&state, source)
}

/// Opens the install folder in Explorer.
#[tauri::command(async)]
pub fn open_folder(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let (game, files) = {
        let st = state.store.lock().map_err(err)?;
        (st.game(&id).ok_or("unknown game")?, st.files_of(&id))
    };
    // a game of an emulator is a file among others: its folder opens with the file selected
    if let Some(f) = files.first() {
        if hex_store::is_unc(f) || !f.exists() {
            return Err("the file does not exist".into());
        }
        return if f.is_dir() { crate::platform::get().launcher().open_path(f) } else { crate::platform::get().launcher().reveal(f) }.map_err(err);
    }
    let dir = game.install_dir.ok_or("game has no install folder")?;
    if hex_platform::drives::is_away(&dir) || !dir.is_dir() {
        return Err("install folder does not exist".into());
    }
    // The dir comes from the store, not the UI.
    crate::platform::get().launcher().open_path(&dir).map_err(err)
}

#[tauri::command(async)]
pub fn set_favorite(app: AppHandle, state: State<'_, AppState>, id: String, favorite: bool) -> CmdResult<()> {
    state.store.lock().map_err(err)?.set_favorite(&id, favorite).map_err(err)?;
    emit_library_changed(&app)
}

#[tauri::command(async)]
pub fn set_hidden(app: AppHandle, state: State<'_, AppState>, id: String, hidden: bool) -> CmdResult<()> {
    {
        let mut st = state.store.lock().map_err(err)?;
        if !hidden && st.is_veiled(&id) {
            return Err("family:hidden".into());
        }
        st.set_hidden(&id, hidden).map_err(err)?;
    }
    if !hidden {
        crate::state::rerun_art_passes(&app); // its pictures were not fetched while it was hidden
    }
    emit_library_changed(&app)
}

#[tauri::command(async)]
pub fn set_status(app: AppHandle, state: State<'_, AppState>, id: String, status: Option<String>) -> CmdResult<()> {
    state.store.lock().map_err(err)?.set_status(&id, status.as_deref()).map_err(err)?;
    emit_library_changed(&app)
}

/// Puts a game into the "Play next" list (before the game `before`, or last) or takes it out. A game that is there already moves.
/// Rejects with `full` when the list has its ten games.
#[tauri::command(async)]
pub fn set_play_next(app: AppHandle, state: State<'_, AppState>, id: String, on: bool, before: Option<String>) -> CmdResult<()> {
    state.store.lock().map_err(err)?.set_play_next(&id, on, before.as_deref()).map_err(err)?;
    emit_library_changed(&app)
}

/// The user's own rating of a game, 1 to 5; null clears it.
#[tauri::command(async)]
pub fn set_rating(app: AppHandle, state: State<'_, AppState>, id: String, rating: Option<u8>) -> CmdResult<()> {
    state.store.lock().map_err(err)?.set_rating(&id, rating).map_err(err)?;
    emit_library_changed(&app)
}

/// The user's private note, for the Manage game screen only: it is not in the library record that assistants and add-ons are answered from.
#[tauri::command(async)]
pub fn game_note(state: State<'_, AppState>, id: String) -> CmdResult<Option<String>> {
    state.store.lock().map_err(err)?.note(&id).map_err(err)
}

#[tauri::command(async)]
pub fn set_game_note(state: State<'_, AppState>, id: String, note: String) -> CmdResult<()> {
    let save = {
        let mut st = state.store.lock().map_err(err)?;
        st.set_note(&id, &note).map_err(err)?;
        st.flush_later()
    };
    save.map_or(Ok(()), |s| s.write()).map_err(err)?;
    crate::phone::poke();
    Ok(())
}

/// Create a collection (or find the one with that name); returns its canonical name.
#[tauri::command(async)]
pub fn create_collection(app: AppHandle, state: State<'_, AppState>, name: String) -> CmdResult<String> {
    let n = state.store.lock().map_err(err)?.create_collection(&name).map_err(err)?;
    emit_library_changed(&app)?;
    Ok(n)
}

#[tauri::command(async)]
pub fn delete_collection(app: AppHandle, state: State<'_, AppState>, name: String) -> CmdResult<()> {
    state.store.lock().map_err(err)?.delete_collection(&name).map_err(err)?;
    emit_library_changed(&app)
}

/// Create (`id` null) or change a smart collection; the rules are kept as they are, unknown ones too.
#[tauri::command(async)]
pub fn save_smart_collection(
    app: AppHandle,
    state: State<'_, AppState>,
    id: Option<String>,
    name: String,
    rules: serde_json::Map<String, serde_json::Value>,
) -> CmdResult<hex_core::SmartCollection> {
    let s = state.store.lock().map_err(err)?.save_smart_collection(id.as_deref(), &name, rules).map_err(err)?;
    emit_library_changed(&app)?;
    Ok(s)
}

#[tauri::command(async)]
pub fn delete_smart_collection(app: AppHandle, state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.store.lock().map_err(err)?.delete_smart_collection(&id).map_err(err)?;
    emit_library_changed(&app)
}

#[tauri::command(async)]
pub fn set_in_collection(app: AppHandle, state: State<'_, AppState>, id: String, name: String, on: bool) -> CmdResult<()> {
    state.store.lock().map_err(err)?.set_in_collection(&id, &name, on).map_err(err)?;
    emit_library_changed(&app)
}

/// One change for many games (multi-select): one save and one `library-changed`, however many games.
#[tauri::command(async)]
pub fn update_games(app: AppHandle, state: State<'_, AppState>, ids: Vec<String>, change: hex_store::BatchChange) -> CmdResult<hex_store::BatchResult> {
    let r = state.store.lock().map_err(err)?.apply_batch(&ids, &change).map_err(err)?;
    emit_library_changed(&app)?;
    Ok(r)
}

/// Undoes the newest `update_games`; returns how many games it was.
#[tauri::command(async)]
pub fn undo_update_games(app: AppHandle, state: State<'_, AppState>, token: u64) -> CmdResult<usize> {
    let n = state.store.lock().map_err(err)?.undo_batch(token).map_err(err)?;
    emit_library_changed(&app)?;
    Ok(n)
}

#[tauri::command(async)]
pub fn get_settings(state: State<'_, AppState>) -> CmdResult<Settings> {
    let mut s = state.store.lock().map_err(err)?.settings();
    s.autostart = crate::setup::autostart_enabled();
    Ok(s)
}

/// Applies a patch (camelCase JSON with only the changed fields of `Settings`) on top of the current settings.
/// Fields not mentioned keep their stored value, so a stale window can never undo another change.
/// A full settings object is a valid patch too, and `null` clears an optional field.
pub fn merge_settings(cur: &Settings, patch: serde_json::Value) -> Result<Settings, String> {
    let serde_json::Value::Object(mut patch) = patch else { return Err("settings patch must be an object".into()) };
    // Fold alias spellings into the canonical key so the two never collide.
    if let Some(v) = patch.remove("disabledSources") {
        patch.entry("disabledLaunchers").or_insert(v);
    }
    if let Some(v) = patch.remove("onboarded") {
        patch.entry("setupDone").or_insert(v);
    }
    let mut merged = serde_json::to_value(cur).map_err(|e| e.to_string())?;
    let obj = merged.as_object_mut().ok_or("settings are not an object")?;
    for (k, v) in patch {
        // Unknown fields are dropped so a typo in the UI never becomes a stored setting.
        if obj.contains_key(&k) {
            obj.insert(k, v);
        }
    }
    serde_json::from_value::<Settings>(merged).map_err(|e| format!("bad settings: {e}"))
}

/// The settings after a change, and what the system had to say.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsAnswer {
    #[serde(flatten)]
    pub settings: Settings,
    /// Starting with the system was asked for, and the person has refused it in the settings of the system (macOS).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub autostart_blocked: bool,
}

/// Settings are saved as a patch: the UI sends only what it changed (see `patchSettings` / `persistView`).
#[tauri::command(async)]
pub fn set_settings(app: AppHandle, state: State<'_, AppState>, settings: serde_json::Value) -> CmdResult<SettingsAnswer> {
    let mut autostart_blocked = false;
    let (before, mut after) = {
        let mut st = state.store.lock().map_err(err)?;
        let before = st.settings();
        let touches_wallpaper = settings.get("wallpaper").is_some();
        let touches_autostart = settings.get("autostart").is_some();
        let mut settings = merge_settings(&before, settings)?;
        // A wallpaper is only ever a file inside this profile's wallpapers folder.
        if touches_wallpaper {
            settings.wallpaper = crate::sysmod::sanitize_wallpaper(&st.paths().wallpapers(), settings.wallpaper.take());
        }
        let mut after = st.set_settings(settings).map_err(err)?;
        // The registry is the truth for autostart: apply the request, report what really happened.
        let real = if touches_autostart { crate::setup::set_autostart(after.autostart) } else { after.autostart };
        if real != after.autostart {
            autostart_blocked = !real && crate::setup::autostart_blocked();
            after.autostart = real;
            after = st.set_settings(after).map_err(err)?;
        }
        (before, after)
    };
    after.autostart = crate::setup::autostart_enabled();
    settings_changed(&app, &before, &after);
    Ok(SettingsAnswer { settings: after, autostart_blocked })
}

/// What follows from new settings, whether the user or sync changed them.
pub(crate) fn settings_changed(app: &AppHandle, before: &Settings, after: &Settings) {
    let state = app.state::<AppState>();
    crate::haptics::configure(after);
    state.shop.set_ui_lang(crate::texts::lang(app));
    if before.tray != after.tray || before.language != after.language {
        crate::sysmod::sync_tray(app, after.tray);
        crate::menubar::sync(app);
    }
    if before.full_screen_on != after.full_screen_on {
        crate::fullscreen::chosen(app, after.full_screen_on.as_ref());
    }
    if before.notice_outside != after.notice_outside {
        crate::outside::switched();
    }
    if (before.notice_outside, before.big_screen_on_pad) != (after.notice_outside, after.big_screen_on_pad) {
        crate::pulse::ring();
    }
    if before.ai_upscale != after.ai_upscale {
        state.art.kick(); // the enhancer re-reads the setting before every job
    }
    if !before.setup_done && after.setup_done {
        // the wizard finished: scan and fetch art now (idempotent with `start_preparation`)
        crate::prepare::start(app);
    } else if !before.download_art && after.download_art && after.setup_done {
        crate::state::start_art_pass(app); // switched on later in settings: fetch now
    } else if !before.art_by_title && after.art_by_title && after.setup_done {
        crate::state::rerun_art_passes(app);
    }
}

#[tauri::command]
pub fn window_minimize(window: WebviewWindow) -> CmdResult<()> {
    window.minimize().map_err(err)
}

#[tauri::command]
pub fn window_toggle_maximize(window: WebviewWindow) -> CmdResult<bool> {
    if window.is_maximized().map_err(err)? {
        window.unmaximize().map_err(err)?;
    } else {
        window.maximize().map_err(err)?;
    }
    window.is_maximized().map_err(err)
}

#[tauri::command]
pub fn window_close(window: WebviewWindow) -> CmdResult<()> {
    window.close().map_err(err)
}

#[tauri::command]
pub fn window_is_maximized(window: WebviewWindow) -> CmdResult<bool> {
    window.is_maximized().map_err(err)
}

#[tauri::command(async)]
pub fn window_set_fullscreen(window: WebviewWindow, state: State<'_, AppState>, fullscreen: bool) -> CmdResult<()> {
    let on = state.store.lock().map_err(err)?.settings().full_screen_on;
    if fullscreen { crate::fullscreen::enter(&window, on.as_ref()) } else { crate::fullscreen::leave(&window) }.map_err(err)?;
    // Remembered so the window starts the way it was left.
    let mut st = state.store.lock().map_err(err)?;
    let mut s = st.settings();
    if s.start_fullscreen != fullscreen {
        s.start_fullscreen = fullscreen;
        st.set_settings(s).map_err(err)?;
    }
    Ok(())
}

fn check_component(id: &str) -> CmdResult<()> {
    if id == hex_store::components::REALESRGAN_ID {
        Ok(())
    } else {
        Err(format!("unknown component {id}"))
    }
}

#[tauri::command(async)]
pub fn get_components(state: State<'_, AppState>) -> CmdResult<Vec<ComponentInfo>> {
    Ok(vec![state.components.info()])
}

/// Opt-in download of an optional component (checksum-verified). Returns at once; progress arrives as `component-progress`.
#[tauri::command(async)]
pub fn install_component(app: AppHandle, state: State<'_, AppState>, id: String) -> CmdResult<ComponentInfo> {
    check_component(&id)?;
    let art = state.art.clone();
    state.components.start_install(move |info| {
        let done = info.state == hex_core::ComponentState::Ready;
        let _ = app.emit(EVENT_COMPONENT_PROGRESS, info);
        if done {
            art.kick();
        }
    })
}

#[tauri::command]
pub async fn remove_component(app: AppHandle, id: String) -> CmdResult<ComponentInfo> {
    check_component(&id)?;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        // a running upscaler holds the folder open: stop the pass first, then let it continue without the engine
        state.art.stop_and_wait(std::time::Duration::from_secs(10));
        let info = state.components.remove();
        state.art.resume();
        let info = info?;
        let _ = app.emit(EVENT_COMPONENT_PROGRESS, info.clone());
        Ok::<_, String>(info)
    })
    .await
    .map_err(err)?
}

#[tauri::command(async)]
pub fn get_environment(state: State<'_, AppState>) -> CmdResult<Environment> {
    let (root, installed) = {
        let st = state.store.lock().map_err(err)?;
        (st.paths().root.clone(), st.installed_count())
    };
    // asks the system for this and that: the library is free meanwhile
    Ok(crate::setup::environment(&root, installed))
}

/// Real scan of every launcher (stored), reported per launcher, for the wizard and "Look for games again" in the settings. Seconds on a big library.
#[tauri::command]
pub async fn detect_launchers(app: AppHandle) -> CmdResult<Vec<LauncherDetection>> {
    let handle = app;
    tauri::async_runtime::spawn_blocking(move || {
        let state = handle.state::<AppState>();
        let turn = SCANS.next();
        let reports = hex_sources::scan_all(state.scan_sources());
        crate::diag::log_detection();
        let mut st = state.store.lock().map_err(err)?;
        let facts: Vec<(Source, bool, Option<String>)> = reports
            .iter()
            .map(|r| {
                let e = match &r.result {
                    Err(hex_core::SourceError::NotInstalled) | Ok(_) => None,
                    Err(e) => Some(e.to_string()),
                };
                (r.source, r.info.installed, e)
            })
            .collect();
        let (found, save) = st.save_later(|st| keep_scan(st, reports));
        let counts = st.source_counts();
        let disabled = st.settings().disabled_sources;
        drop(st);
        save.map_or(Ok(()), |s| s.write()).map_err(err)?;
        let found = found?;
        turn.stored();
        after_scan(&handle, &found);
        Ok::<_, String>(
            facts
                .into_iter()
                .map(|(source, installed, error)| {
                    let (game_count, installed_count) = counts.get(&source).copied().unwrap_or((0, 0));
                    LauncherDetection {
                        source,
                        name: source.display_name().to_string(),
                        installed,
                        game_count,
                        installed_count,
                        enabled: !disabled.contains(&source),
                        error,
                    }
                })
                .collect::<Vec<_>>(),
        )
    })
    .await
    .map_err(err)?
}

/// The detection report of the last library scan, as text for the clipboard (Settings > Лаунчеры, the wizard's "no games"
/// rows). Nothing scanned yet in this run: every adapter is probed now (read only, the library is not changed).
#[tauri::command]
pub async fn detection_report(app: AppHandle) -> CmdResult<String> {
    tauri::async_runtime::spawn_blocking(move || {
        if hex_sources::report::is_empty() {
            let state = app.state::<AppState>();
            let _ = hex_sources::scan_all(state.scan_sources());
        }
        crate::diag::detection_report()
    })
    .await
    .map_err(err)
}

#[tauri::command(async)]
pub fn detect_playnite() -> PlayniteInfo {
    let (found, dir, reason) = hex_store::playnite::detect();
    PlayniteInfo { found, data_dir: dir.map(|d| d.to_string_lossy().into_owned()), reason: reason.to_string() }
}

/// Import games, playtime and covers from Playnite (read-only; works on copies of its files).
#[tauri::command]
pub async fn import_playnite(app: AppHandle) -> CmdResult<PlayniteImportReport> {
    let handle = app.clone();
    let rep = tauri::async_runtime::spawn_blocking(move || {
        let (loc, reason) = hex_store::playnite::detect_location();
        let loc = loc.filter(|_| reason == "ok").ok_or_else(|| format!("playnite not importable: {reason}"))?;
        // the slow PowerShell export runs WITHOUT the store lock
        let state = handle.state::<AppState>();
        let scratch = state.store.lock().map_err(err)?.paths().root.join("tmp");
        let export = hex_store::playnite::run_export(&loc, &scratch).map_err(err)?;
        let r = {
            let mut st = state.store.lock().map_err(err)?;
            hex_store::playnite::import_export_file(&mut st, &export, &hex_store::playnite::ImportOptions::default())
        };
        let _ = std::fs::remove_file(&export);
        let r = r.map_err(err)?;
        Ok::<_, String>(PlayniteImportReport {
            imported: r.imported,
            matched: r.matched,
            unmatched: r.unmatched,
            duplicates: r.duplicates,
            images_copied: r.images_copied + r.images_resized + r.images_cached,
            images_failed: r.images_failed,
        })
    })
    .await
    .map_err(err)??;
    let _ = emit_library_changed(&app);
    Ok(rep)
}

#[tauri::command(async)]
pub fn cancel_component(app: AppHandle, state: State<'_, AppState>, id: String) -> CmdResult<ComponentInfo> {
    check_component(&id)?;
    state.components.cancel();
    // the worker thread publishes the final `absent` state itself; answer with the current one right away
    let info = state.components.info();
    let _ = app.emit(EVENT_COMPONENT_PROGRESS, info.clone());
    Ok(info)
}

#[tauri::command]
pub fn start_preparation(app: AppHandle) -> PrepareState {
    crate::prepare::start(&app)
}

/// Problems found while the data files were opened (a damaged file that was restored from its backup, or reset).
/// `kind` is `restored`, `mended` (what could not be read was left out) or `reset`; `file` is the file name only, so the UI can show a plain sentence. After a cut-off restore of a
/// backup: `undone` or `undoLost`, and `file` is the folder with the files that were taken out of use, below the data folder.
#[derive(serde::Serialize)]
pub struct DataNotice {
    pub kind: String,
    pub file: String,
}

#[tauri::command(async)]
pub fn get_data_notices(state: State<'_, AppState>) -> CmdResult<Vec<DataNotice>> {
    Ok(data_notices(&*state.store.lock().map_err(err)?))
}

pub(crate) fn data_notices(st: &hex_store::Store) -> Vec<DataNotice> {
    let recovered = crate::backup::recovery_notice(&st.paths().root).map(|(kind, file)| DataNotice { kind: kind.into(), file });
    st.open_warnings()
        .iter()
        .map(|w| {
            let kind = ["restored-from-backup", "mended"].iter().position(|k| w.starts_with(k)).map_or("reset", |i| ["restored", "mended"][i]);
            // "<kind>: <path> was unreadable ..."
            let file = w
                .split_once(": ")
                .map(|(_, rest)| rest.split(" was unreadable").next().unwrap_or(rest))
                .and_then(|p| std::path::Path::new(p).file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            DataNotice { kind: kind.into(), file }
        })
        .chain(recovered)
        .collect()
}

/// "Quit game": `force == false` asks the game's windows to close (WM_CLOSE); `force == true` ends the game's own
/// processes (only those inside its install folder; never launchers or anti-cheat). Returns how many were reached.
#[tauri::command]
pub async fn quit_game(state: State<'_, AppState>, id: String, force: bool) -> CmdResult<usize> {
    let launch = state.launch.clone();
    tauri::async_runtime::spawn_blocking(move || launch.quit_game(&id, force)).await.map_err(err)
}

/// How many processes `quit_game` would reach right now (0: the game's processes are gone).
#[tauri::command]
pub async fn game_process_count(state: State<'_, AppState>, id: String) -> CmdResult<usize> {
    let launch = state.launch.clone();
    tauri::async_runtime::spawn_blocking(move || launch.game_pids(&id).len()).await.map_err(err)
}

// ---- third-party launchers (Minecraft and other families): one library tile, many launchers

/// The groups of third-party launchers found on this PC (empty: the entry is hidden), with the remembered choice of each.
#[tauri::command(async)]
pub fn third_party_groups(state: State<'_, AppState>) -> CmdResult<Vec<hex_core::LauncherGroup>> {
    let mut groups = hex_sources::thirdparty::groups(&state.thirdparty);
    if crate::family::is_child() {
        let st = state.store.lock().map_err(err)?;
        groups.retain(|g| st.game(&Source::Thirdparty.make_id(&g.id)).is_some());
    }
    Ok(groups)
}

fn third_party_pick(state: &AppState, group: &str, launcher: &str) -> CmdResult<hex_core::LaunchCmd> {
    let found = hex_sources::thirdparty::detect();
    hex_sources::thirdparty::launch_cmd_for(&found, group, Some(launcher), &state.thirdparty).map_err(err)
}

/// Starts one launcher of a group (the list in Settings): no game session, nothing remembered.
#[tauri::command(async)]
pub fn third_party_open(state: State<'_, AppState>, group: String, launcher: String) -> CmdResult<()> {
    let cmd = third_party_pick(&state, &group, &launcher)?;
    state.launch.run_untracked(&cmd).map_err(err)
}

/// Remembers the launcher of a group and starts the group's library game with it.
#[tauri::command(async)]
pub fn third_party_play(app: AppHandle, state: State<'_, AppState>, group: String, launcher: String) -> CmdResult<()> {
    third_party_pick(&state, &group, &launcher)?;
    state.thirdparty.set(&group, &launcher).map_err(err)?;
    play_impl(&app, &Source::Thirdparty.make_id(&group))
}

/// The emulators the last look at the libraries found, and how many of their games wait for a core.
#[tauri::command(async)]
pub fn emulators_info() -> hex_sources::emulators::Info {
    hex_sources::emulators::info()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn what_was_sent_before_the_page_listened_is_sent_once_more() {
        let mut p = Page::default();
        p.asked(1);
        assert!(!p.listens(|| panic!("nothing was sent: the library is not even read")));
        // two events before it listened: one repeat, however many
        p.asked(1);
        p.event(2);
        p.event(3);
        assert!(p.listens(|| Some(3)));
        // the page was loaded again, twice; the second one lost nothing
        p.asked(3);
        p.event(4);
        assert!(p.listens(|| Some(4)));
        p.asked(4);
        assert!(!p.listens(|| Some(4)));
        // sent, but the page has just that
        p.asked(5);
        p.event(5);
        assert!(!p.listens(|| Some(5)));
        assert!(p.heard);
    }

    struct Shop(std::sync::Mutex<Vec<&'static str>>);
    impl hex_core::LibrarySource for Shop {
        fn id(&self) -> Source {
            Source::Steam
        }
        fn detect(&self) -> hex_core::LauncherInfo {
            hex_core::LauncherInfo { installed: true, ..Default::default() }
        }
        fn scan(&self) -> Result<Vec<hex_core::ScannedGame>, hex_core::SourceError> {
            Ok(self.0.lock().unwrap().iter().map(|t| hex_core::ScannedGame::new(Source::Steam, t.to_lowercase(), *t, true)).collect())
        }
        fn launch_cmd(&self, _: &hex_core::Game) -> Result<hex_core::LaunchCmd, hex_core::SourceError> {
            Err(hex_core::SourceError::NotInstalled)
        }
        fn install_cmd(&self, _: &hex_core::Game) -> Result<hex_core::LaunchCmd, hex_core::SourceError> {
            Err(hex_core::SourceError::NotInstalled)
        }
        fn open_launcher_cmd(&self) -> Result<hex_core::LaunchCmd, hex_core::SourceError> {
            Err(hex_core::SourceError::NotInstalled)
        }
    }

    #[test]
    fn a_game_found_by_any_scan_is_news_once_and_gets_pictures() {
        let dir = std::env::temp_dir().join(format!("hex-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut st = hex_store::Store::open(hex_store::Paths::new(&dir)).unwrap();
        let shop = Shop(std::sync::Mutex::new(vec!["One"]));
        let look = |st: &mut hex_store::Store| keep_scan(st, hex_sources::scan_each(&[&shop], |_| {})).unwrap();
        assert_eq!(look(&mut st), Found::default(), "the setup tells nothing");
        st.set_settings(Settings { setup_done: true, ..st.settings() }).unwrap();
        assert_eq!(look(&mut st), Found::default());
        shop.0.lock().unwrap().push("Two");
        assert_eq!(look(&mut st), Found { news: vec!["Two".into()], fresh: true });
        assert_eq!(look(&mut st), Found::default(), "once");
        assert_eq!(st.installed_count(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_game_on_a_missing_drive_is_not_started_until_the_drive_answers() {
        let game = |away: bool, dir: Option<std::path::PathBuf>| {
            let mut g: hex_core::Game =
                serde_json::from_value(json!({ "id": "steam:1", "source": "steam", "title": "One", "installed": true, "playtimeSecs": 0,
                "sizeBytes": null, "installDir": null, "lastPlayed": null, "cover": null, "hero": null, "logo": null, "icon": null, "exeHint": null, "favorite": false, "hidden": false }))
                .unwrap();
            (g.away, g.install_dir) = (away, dir);
            g
        };
        let here = std::env::temp_dir();
        assert!(!out_of_reach(&game(false, Some(here.clone()))));
        assert!(!out_of_reach(&game(true, Some(here))), "the drive came back after the last look");
        assert!(out_of_reach(&game(true, None)));
        if let Some(root) = hex_platform::drives::unused_root() {
            assert!(out_of_reach(&game(true, Some(root.join("Games")))));
        }
    }

    #[test]
    fn patch_changes_only_what_it_names() {
        let cur = Settings {
            start_fullscreen: true,
            theme: "graphite".into(),
            wallpaper: Some("C:\\w\\a.png".into()),
            disabled_sources: vec![hex_core::Source::Epic],
            ..Settings::default()
        };
        let s = merge_settings(&cur, json!({ "sort": "name" })).unwrap();
        assert_eq!(s.sort, hex_core::SortKey::Name);
        assert!(s.start_fullscreen, "a field the patch does not mention is never reset");
        assert_eq!(s.theme, "graphite");
        assert_eq!(s.wallpaper.as_deref(), Some("C:\\w\\a.png"));
        assert_eq!(s.disabled_sources, vec![hex_core::Source::Epic]);
        // null clears optional fields, aliases are accepted
        let s = merge_settings(&cur, json!({ "wallpaper": null, "disabledSources": [], "onboarded": true })).unwrap();
        assert_eq!(s.wallpaper, None);
        assert!(s.disabled_sources.is_empty() && s.setup_done);
        let s = merge_settings(&cur, json!({ "disabledLaunchers": ["steam"], "launcher": "steam" })).unwrap();
        assert_eq!(s.launcher, Some(hex_core::Source::Steam));
        assert_eq!(s.disabled_sources, vec![hex_core::Source::Steam]);
        // a full old-style object still works, junk is refused
        let full = serde_json::to_value(&cur).unwrap();
        assert_eq!(merge_settings(&Settings::default(), full).unwrap(), cur);
        assert!(merge_settings(&cur, json!({ "sort": "sideways" })).is_err());
        assert!(merge_settings(&cur, json!([1])).is_err());
    }
}
