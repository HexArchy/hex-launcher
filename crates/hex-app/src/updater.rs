//! Updates from GitHub Releases (tauri-plugin-updater): `latest.json` of the newest release, installer signed with the
//! project's update key (public key in tauri.conf.json). Checked 10 s after start and every 6 hours; the user is asked
//! first, then the installer runs in passive mode and Hex Launcher restarts.
//!
//! The question is only shown while the launcher is the thing in front: never during a game, never while the window is
//! hidden in the tray or minimised. It comes as soon as the window does ([`window_here`]), else the check is repeated every 10 minutes. A new version is always put in the
//! notification centre first. Before the installer replaces the program, the shared exit hook runs (game session recorded,
//! display given back, pad released).
//!
//! The page draws all of it (`ui/js/parts/update.js`): the question, the download, "Updating Hex". It follows [`State`] through the event
//! `update-changed` and answers with `update_answer`. A page that does not take the question within [`PAGE`] gets the system's own box
//! instead, so an update can also repair a broken page. While the Windows installer works, `hex-setup-view.exe` shows the same picture in
//! the same place (`/HEXRECT`, see installer/hooks.nsh), read from a file that is written when the window closes. What was installed and where the user was waits in `update.json` for the next start.

use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::utils::config::BundleType;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::UpdaterExt;

/// Result of one check round.
enum Round {
    /// Nothing more to do now: next check in 6 hours. Holds the version the user declined, if any.
    Done(Option<String>),
    /// An update exists but now is a bad moment: look again soon.
    Later,
}

const LATER: Duration = Duration::from_secs(10 * 60);
const EVERY: Duration = Duration::from_secs(6 * 3600);
/// How long the page may take to say that it has the question on the screen.
const PAGE: Duration = Duration::from_secs(8);
const EVENT: &str = "update-changed";
const CHECKED: &str = "update-checked";
const RECORD: &str = "update.json";
/// Beside it: where the window was when it closed for the installer.
const PLACE: &str = "update.at";
/// Beside them for good: the first version that started with this data and keeps records. Hex 0.4.9 and older did not.
const SEEN: &str = "version.txt";

/// What the page shows. `phase`: `ask`, `download`, `wait` (a game or a copy runs, the installer waits for its end), `install`,
/// `refused` (no permission), `failed`.
#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    phase: &'static str,
    version: String,
    current: String,
    notes: String,
    /// 0..1, `None` while the size is not known.
    progress: Option<f64>,
    error: Option<String>,
}

/// What the last look for a new version found; the row at the end of the menu says it. `phase`: `none` (this program cannot update itself:
/// a development build, or a system the releases have nothing for), `idle` (not looked yet), `checking`, `newest`, `offline`, `failed`,
/// `found`, `later` (found, but a game runs).
#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct Check {
    phase: &'static str,
    version: String,
}

impl Default for Check {
    fn default() -> Self {
        Check { phase: "none", version: String::new() }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Answer {
    Yes,
    No,
}

#[derive(Default)]
struct Desk {
    state: Option<State>,
    check: Check,
    /// The page has the question.
    taken: bool,
    answer: Option<Answer>,
    /// Screen, page and focus to come back to; the page's own words, never read here.
    place: serde_json::Value,
    /// The window came to the front while a question was put off.
    here: bool,
    /// "Look again now": the user asked for a check, or opened the notification of an update put off earlier.
    again: bool,
}

impl Desk {
    /// True: a question waits for this window and can be put now.
    fn arrive(&mut self, playing: bool) -> bool {
        self.here |= !playing && self.check.phase == "later";
        self.here
    }

    /// Whether to look now, and whether the user asked for it.
    fn next(&mut self, due: bool) -> Option<bool> {
        let here = std::mem::take(&mut self.here);
        if std::mem::take(&mut self.again) {
            return Some(true);
        }
        (here || due).then_some(false)
    }
}

static DESK: Mutex<Option<Desk>> = Mutex::new(None);
static BELL: Condvar = Condvar::new();

fn desk() -> MutexGuard<'static, Option<Desk>> {
    let mut g = DESK.lock().unwrap_or_else(|e| e.into_inner());
    g.get_or_insert_with(Desk::default);
    g
}

/// The new version is being put in the place of this one.
pub fn installing() -> bool {
    desk().as_ref().and_then(|d| d.state.as_ref()).is_some_and(|s| s.phase == "install")
}

/// Waits until `ready` finds something at the desk, or the time is over.
fn wait_for<T>(limit: Option<Duration>, mut ready: impl FnMut(&mut Desk) -> Option<T>) -> Option<T> {
    let end = limit.map(|l| Instant::now() + l);
    let mut g = desk();
    loop {
        if let Some(v) = g.as_mut().and_then(&mut ready) {
            return Some(v);
        }
        let left = match end {
            Some(e) => e.checked_duration_since(Instant::now())?,
            None => Duration::from_secs(3600),
        };
        g = BELL.wait_timeout(g, left).unwrap_or_else(|e| e.into_inner()).0;
    }
}

fn show(app: &AppHandle, state: Option<State>) {
    if let Some(d) = desk().as_mut() {
        d.state = state.clone();
    }
    let _ = app.emit(EVENT, state);
}

fn checked(app: &AppHandle, phase: &'static str, version: &str) {
    let c = Check { phase, version: version.into() };
    if let Some(d) = desk().as_mut() {
        d.check = c.clone();
    }
    let _ = app.emit(CHECKED, c);
}

/// What a check that failed means for the user.
fn trouble(e: &tauri_plugin_updater::Error, offline: bool) -> &'static str {
    use tauri_plugin_updater::Error as E;
    match e {
        E::TargetNotFound(_) | E::TargetsNotFound(_) | E::UnsupportedOs | E::UnsupportedArch | E::EmptyEndpoints => "none",
        _ if offline => "offline",
        E::Reqwest(e) if e.is_connect() || e.is_timeout() => "offline",
        _ => "failed",
    }
}

/// Kept from just before the installer starts until the next start of the program has told the user.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
struct Record {
    from: String,
    to: String,
    notes: String,
    #[serde(default)]
    place: serde_json::Value,
}

/// How the last update ended, told once.
#[derive(Serialize, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    /// False: the installer was started, but this is still the old version.
    ok: bool,
    version: String,
    notes: String,
    place: serde_json::Value,
    /// It was a Hex with another menu: the card says once where the keys lead now.
    moved: bool,
}

fn record_path(app: &AppHandle) -> Option<PathBuf> {
    let st = app.try_state::<crate::state::AppState>()?;
    let root = st.store.lock().ok()?.paths().root.clone();
    Some(root.join(RECORD))
}

fn write_record(path: &Path, r: &Record) {
    let done = serde_json::to_vec(r).map_err(std::io::Error::other).and_then(|b| hex_store::sealed::write_atomic(path, &b));
    if let Err(e) = done {
        crate::diag::step(&format!("update record not written: {e}"));
    }
}

fn take_record(path: &Path, running: &str) -> Option<Outcome> {
    let r: Record = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let _ = std::fs::remove_file(path);
    let _ = std::fs::remove_file(path.with_file_name(PLACE));
    // neither the old nor the new one: somebody installed another version by hand, nothing to tell
    let ok = r.to == running;
    (ok || r.from == running).then_some(Outcome { ok, version: r.to, notes: r.notes, place: r.place, moved: false })
}

/// The first start after a Hex that left no record: a program that was set up, and no version beside it. Told only when the version could be
/// noted, or every start would tell it again.
fn came_from_old(seen: &Path, running: &str, set_up: bool) -> Option<Outcome> {
    let noted = !seen.exists() && hex_store::sealed::write_atomic(seen, running.as_bytes()).is_ok();
    (noted && set_up).then(|| Outcome { ok: true, version: running.into(), notes: own_notes(running), place: serde_json::Value::Null, moved: true })
}

/// What CHANGELOG.md says about this version; of one that is not released yet the section that is being written.
fn own_notes(version: &str) -> String {
    const ALL: &str = include_str!("../../../CHANGELOG.md");
    let of = |name: &str| ALL.split("\n## [").find_map(|s| s.strip_prefix(name)?.strip_prefix(']'));
    let section = of(version).filter(|s| s.contains("### In short")).or_else(|| of("Unreleased")).unwrap_or_default();
    section.split_once('\n').map(|(_, rest)| rest.trim().to_string()).unwrap_or_default()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    state: Option<State>,
    outcome: Option<Outcome>,
    check: Check,
}

/// Asked once when the page starts: a question that is already open, and how the last update ended.
#[tauri::command(async)]
pub fn update_view(app: AppHandle) -> View {
    let running = app.package_info().version.to_string();
    let test = ["HEX_DRY_RUN", "HEX_NO_UPDATE", "HEX_ROUTE"].into_iter().any(crate::devenv::is_set);
    let set_up = app.try_state::<crate::state::AppState>().is_some_and(|s| s.store.lock().is_ok_and(|st| st.settings().setup_done));
    let outcome = record_path(&app).and_then(|p| {
        let old = if test { None } else { came_from_old(&p.with_file_name(SEEN), &running, set_up) };
        take_record(&p, &running).or(old)
    });
    let (state, check) = desk().as_ref().map(|d| (d.state.clone(), d.check.clone())).unwrap_or_default();
    View { state, outcome, check }
}

/// `taken`: the question is on the screen. `yes` (with the `place` to come back to) and `no` answer it. `place`: the user moved on
/// during the download. `seen`: a failure was read.
/// `page`: open the page of this release in the browser.
/// `again`: look for a new version now, and ask even about one that was put off. Returns false when there is nothing to answer.
#[tauri::command]
pub fn update_answer(answer: String, place: Option<serde_json::Value>) -> bool {
    if answer == "page" {
        // the version asked about, or after an update the one that runs
        let version = desk().as_ref().and_then(|d| d.state.as_ref().map(|s| s.version.clone())).unwrap_or_else(|| env!("CARGO_PKG_VERSION").into());
        return page_url(&version).is_some_and(|u| crate::platform::get().launcher().open_uri(&u).is_ok());
    }
    let mut g = desk();
    let Some(d) = g.as_mut() else { return false };
    let phase = d.state.as_ref().map(|s| s.phase);
    // a few ids; anything bigger is not a place
    let small = |p: &serde_json::Value| p.to_string().len() < 4096;
    let ok = match answer.as_str() {
        "taken" => {
            d.taken = true;
            phase.is_some()
        }
        "yes" | "no" if phase == Some("ask") => {
            d.answer = Some(if answer == "yes" { Answer::Yes } else { Answer::No });
            d.place = place.filter(small).unwrap_or_default();
            true
        }
        // the picture was put away and the user went on: come back to there
        "place" if phase.is_some() => {
            d.place = place.filter(small).unwrap_or_default();
            true
        }
        "seen" if matches!(phase, Some("refused" | "failed")) => {
            d.state = None;
            true
        }
        "again" => {
            d.again = phase.is_none();
            d.again
        }
        _ => false,
    };
    drop(g);
    BELL.notify_all();
    ok
}

/// The computer slept, or the network is back: is the next check due by now?
pub fn look_again() {
    BELL.notify_all();
}

/// The user is at the window. A question that was put off because it was hidden, or because of a game that is over, comes now: without this
/// somebody who opens Hex after the notification sees nothing for up to ten minutes.
pub fn window_here(app: &AppHandle) {
    let playing = app.try_state::<crate::state::AppState>().is_none_or(|s| s.launch.any_active());
    if desk().as_mut().is_some_and(|d| d.arrive(playing)) {
        BELL.notify_all();
    }
}

pub fn start(app: &AppHandle) {
    if crate::devenv::is_set("HEX_DRY_RUN") || crate::devenv::is_set("HEX_NO_UPDATE") || crate::devenv::is_set("HEX_ROUTE") {
        return;
    }
    let app = app.clone();
    checked(&app, "idle", "");
    std::thread::spawn(move || {
        wait_for(Some(Duration::from_secs(10)), |d| std::mem::take(&mut d.again).then_some(()));
        let mut declined: Option<String> = None;
        loop {
            let wait = match tauri::async_runtime::block_on(check_once(&app, declined.as_deref())) {
                Ok(Round::Done(v)) => {
                    if v.is_some() {
                        declined = v;
                    }
                    EVERY
                }
                Ok(Round::Later) => LATER,
                Err(e) => {
                    crate::diag::step(&format!("update check failed: {e}"));
                    EVERY
                }
            };
            // a computer that sleeps every night would hardly ever get to the end of six hours: those are counted by the clock
            let from = std::time::SystemTime::now();
            // and a check without a network is made up for as soon as there is one
            let missed = crate::online::offline();
            let due = || from.elapsed().is_ok_and(|e| e >= wait) || missed && !crate::online::offline();
            if wait_for(Some(wait), |d| d.next(due())) == Some(true) {
                declined = None;
            }
        }
    });
}

/// The question may be shown now: no game is running or starting, and the main window is visible and not minimised.
fn good_moment(app: &AppHandle) -> bool {
    let idle = app.try_state::<crate::state::AppState>().map(|s| !s.launch.any_active()).unwrap_or(false);
    let visible = app.get_webview_window("main").map(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(true)).unwrap_or(false);
    idle && visible
}

fn busy(app: &AppHandle) -> bool {
    app.try_state::<crate::state::AppState>().is_some_and(|s| s.launch.any_active()) || crate::downloads::working()
}

/// The page of a version, for the release notes in full. `None` for a version that is not one.
fn page_url(version: &str) -> Option<String> {
    let ok = !version.is_empty() && version.len() < 40 && version.chars().all(|c| c.is_ascii_alphanumeric() || ".-+".contains(c));
    ok.then(|| format!("https://github.com/HexArchy/hex-launcher/releases/tag/v{version}"))
}

/// The block of the release notes in this language (`ui/js/notes.js` reads the same for the card). Russian without a block has nothing:
/// foreign words are not shown. The rest of the notes is English, and so are the news for every other language.
fn news(notes: &str, russian: bool) -> Option<String> {
    let title = if russian { "Коротко" } else { "In short" };
    let mut lines = notes.lines().skip_while(|l| l.strip_prefix("###").map(str::trim) != Some(title)).skip(1).take_while(|l| !l.starts_with('#')).peekable();
    let text = if lines.peek().is_some() || russian { lines.collect::<Vec<_>>().join("\n") } else { notes.to_string() };
    let text = text.trim();
    let short: String = text.chars().take(600).collect();
    (!short.is_empty()).then(|| if short.len() < text.len() { format!("{short}…") } else { short })
}

/// Asks in the page, or with the system's own box when the page does not take the question. True: update now.
fn ask(app: &AppHandle, ask: &State) -> bool {
    if let Some(d) = desk().as_mut() {
        d.taken = false;
        d.answer = None;
        d.place = serde_json::Value::Null;
    }
    show(app, Some(ask.clone()));
    if wait_for(Some(PAGE), |d| (d.taken || d.answer.is_some()).then_some(())).is_some() {
        return wait_for(None, |d| d.answer.take()) == Some(Answer::Yes);
    }
    crate::diag::step("the page did not take the update question: asking with a system box");
    show(app, None);
    let State { version, current, notes, .. } = ask;
    let russian = crate::texts::system() == hex_core::Lang::Ru;
    // without news in this language: only the version and where to read about it
    let notes = news(notes, russian).or_else(|| page_url(version)).unwrap_or_default();
    crate::setup::ask_yes_no(&crate::texts::say_early(crate::texts::T::update_ask, &[("new", version), ("old", current), ("notes", &notes)]))
}

/// Where the window is, in the pixels of the screen: the installer's picture takes its place.
fn window_place(app: &AppHandle) -> Option<String> {
    let w = app.get_webview_window("main")?;
    if !w.is_visible().ok()? || w.is_minimized().ok()? {
        return None;
    }
    let (p, s) = (w.outer_position().ok()?, w.outer_size().ok()?);
    Some(format!("{},{},{},{}", p.x, p.y, s.width, s.height))
}

/// The installer's arguments are fixed when the check begins, and the window can be moved until the program closes. So the argument only names
/// the file, and the place goes into it at the very end. Written so that NSIS reads it as one value: no spaces, slashes or quotes.
fn place_arg(file: &Path) -> Option<String> {
    let mut s = String::from("/HEXRECT=@");
    for c in file.to_str()?.chars() {
        if " /%\"'`".contains(c) {
            s.push_str(&format!("%{:02X}", c as u32));
        } else {
            s.push(c);
        }
    }
    Some(s)
}

/// A hidden window has no place: the file is emptied, never left with an old one.
fn note_place(file: &Path, place: Option<String>) {
    let _ = std::fs::write(file, place.unwrap_or_default());
}

/// Windows answers "access denied" when the user says no to the permission question.
fn refused(e: &tauri_plugin_updater::Error) -> bool {
    matches!(e, tauri_plugin_updater::Error::Io(e) if e.kind() == std::io::ErrorKind::PermissionDenied)
}

/// What of a release fits this copy of Hex.
#[derive(Debug, PartialEq)]
enum Fits {
    /// What the plugin takes by itself.
    Usual,
    /// Exactly this entry of `latest.json`, and no other in its place.
    Only(String),
    /// Nothing: this copy cannot replace itself.
    Nothing,
}

/// The plugin falls back to the AppImage when a release has no entry for the kind of package, and would find out that it cannot install
/// it only after the whole download. `appimage`: this process runs out of an AppImage file.
fn fits(os: hex_platform::Os, arch: &str, package: Option<BundleType>, appimage: bool, in_passing: bool) -> Fits {
    match (os, package) {
        _ if in_passing => Fits::Nothing,
        (hex_platform::Os::Linux, Some(BundleType::Deb)) => Fits::Only(format!("linux-{arch}-deb")),
        (hex_platform::Os::Linux, Some(BundleType::Rpm)) => Fits::Only(format!("linux-{arch}-rpm")),
        (hex_platform::Os::Linux, _) if !appimage => Fits::Nothing,
        _ => Fits::Usual,
    }
}

async fn check_once(app: &AppHandle, declined: Option<&str>) -> Result<Round, String> {
    let hook_app = app.clone();
    let place_file = record_path(app).map(|p| p.with_file_name(PLACE));
    let hook_file = place_file.clone();
    let fits = fits(
        crate::platform::get().os(),
        std::env::consts::ARCH,
        tauri::utils::platform::bundle_type(),
        std::env::var_os("APPIMAGE").is_some(),
        hex_platform::host::in_passing(),
    );
    if fits == Fits::Nothing {
        checked(app, "none", "");
        return Ok(Round::Done(None));
    }
    let mut builder = app.updater_builder().on_before_exit(move || {
        if let Some(f) = &hook_file {
            note_place(f, window_place(&hook_app));
        }
        // runs right before the installer is started and the process ends (the plugin's own default cleanup is repeated here)
        crate::sysmod::shutdown_cleanup(&hook_app);
        hook_app.cleanup_before_exit();
    });
    // directly behind `/ARGS` and what this process was started with, so it goes to the new version
    builder = builder.installer_arg(crate::stream::host::FLAG_AGAIN);
    // goes behind the plugin's own arguments; an installer that does not know it ignores it
    if let Some(arg) = place_file.as_deref().and_then(place_arg) {
        builder = builder.installer_arg(arg);
    }
    if let Fits::Only(entry) = fits {
        builder = builder.target(entry);
    }
    checked(app, "checking", "");
    let found = match builder.build() {
        Ok(u) => u.check().await,
        Err(e) => Err(e),
    };
    let found = found.map_err(|e| {
        checked(app, trouble(&e, crate::online::offline()), "");
        e.to_string()
    })?;
    let Some(update) = found else {
        checked(app, "newest", "");
        crate::diag::step("update check: up to date");
        return Ok(Round::Done(None));
    };
    let (new, cur) = (update.version.clone(), update.current_version.clone());
    checked(app, "found", &new);
    if declined == Some(new.as_str()) {
        return Ok(Round::Done(Some(new)));
    }
    crate::diag::step(&format!("update available: {cur} -> {new}"));
    crate::sysmod::announce(app, "update", &new, &new, "");
    if !good_moment(app) {
        checked(app, "later", &new);
        crate::diag::step("update question postponed (game running or window not in front)");
        return Ok(Round::Later);
    }
    let notes: String = update.body.clone().unwrap_or_default().chars().take(20_000).collect();
    let state = State { phase: "ask", version: new.clone(), current: cur.clone(), notes: notes.clone(), ..State::default() };
    if !ask(app, &state) {
        crate::diag::step("update declined");
        show(app, None);
        return Ok(Round::Done(Some(new)));
    }
    // a game may have been started while the question was open
    if !good_moment(app) {
        show(app, None);
        return Ok(Round::Later);
    }
    crate::diag::set_busy(true);
    let phase = |phase: &'static str, progress: Option<f64>| show(app, Some(State { phase, progress, ..state.clone() }));
    phase("download", None);
    let (mut got, mut told) = (0u64, Instant::now());
    let bytes = update
        .download(
            |n, total| {
                got += n as u64;
                if told.elapsed() >= Duration::from_millis(100) {
                    told = Instant::now();
                    phase("download", total.filter(|t| *t > 0).map(|t| (got as f64 / t as f64).min(1.0)));
                }
            },
            || {},
        )
        .await;
    let r = match bytes {
        Ok(bytes) => {
            // a game started during the download is not interrupted: the installer waits for its end. So does a game on its way to
            // another drive: hours of copying would be lost, or the store's client left closed.
            if busy(app) {
                phase("wait", None);
                while busy(app) {
                    std::thread::sleep(Duration::from_secs(5)); // this loop owns its thread (see `start`)
                }
            }
            phase("install", Some(1.0));
            // a restore or a sync run ends first
            drop(crate::backup::exclusive());
            let place = desk().as_ref().map(|d| d.place.clone()).unwrap_or_default();
            let record = record_path(app);
            if let Some(p) = &record {
                write_record(p, &Record { from: cur, to: new.clone(), notes, place });
            }
            // on Windows this ends the process once the installer runs
            let r = update.install(bytes);
            if let (Err(_), Some(p)) = (&r, &record) {
                let _ = std::fs::remove_file(p);
            }
            r
        }
        Err(e) => Err(e),
    };
    crate::diag::set_busy(false);
    if let Err(e) = r {
        crate::diag::step(&format!("update install failed: {e}"));
        crate::sysmod::undo_shutdown(app);
        let phase = if refused(&e) { "refused" } else { "failed" };
        // stays until the user has read it; the old version works on
        show(app, Some(State { phase, error: Some(e.to_string()), ..state }));
        return Ok(Round::Done(Some(new)));
    }
    crate::diag::step("update installed, restarting");
    // restart() ends the process without the Exit event, so the exit hook runs here
    crate::sysmod::shutdown_cleanup(app);
    crate::stream::host::before_restart();
    app.restart();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_put_off_comes_with_the_window() {
        let mut d = Desk::default();
        assert!(!d.arrive(false), "nothing waits");
        d.check.phase = "later";
        assert!(!d.arrive(true), "a game runs");
        assert_eq!(d.next(false), None);
        assert!(d.arrive(false));
        assert_eq!(d.next(false), Some(false), "a version that was declined stays declined");
        assert_eq!(d.next(false), None, "once");
        d.again = true;
        assert_eq!(d.next(true), Some(true));
    }

    #[test]
    fn a_package_is_never_replaced_by_one_of_another_kind() {
        use hex_platform::Os::{Linux, Macos, Windows};
        let only = |s: &str| Fits::Only(s.into());
        assert_eq!(fits(Linux, "x86_64", Some(BundleType::Deb), false, false), only("linux-x86_64-deb"));
        assert_eq!(fits(Linux, "x86_64", Some(BundleType::Rpm), false, false), only("linux-x86_64-rpm"));
        assert_eq!(fits(Linux, "x86_64", Some(BundleType::AppImage), true, false), Fits::Usual);
        assert_eq!(fits(Linux, "x86_64", Some(BundleType::AppImage), false, false), Fits::Nothing, "unpacked: there is no file to replace");
        assert_eq!(fits(Linux, "x86_64", None, false, false), Fits::Nothing, "built by a distribution");
        assert_eq!(fits(Windows, "x86_64", Some(BundleType::Nsis), false, false), Fits::Usual);
        assert_eq!(fits(Windows, "x86_64", None, false, false), Fits::Usual);
        assert_eq!(fits(Macos, "aarch64", Some(BundleType::App), false, false), Fits::Usual);
        assert_eq!(fits(Macos, "aarch64", Some(BundleType::App), false, true), Fits::Nothing, "from the disk image");
    }

    fn record() -> Record {
        Record { from: "0.5.0".into(), to: "0.5.1".into(), notes: "### Fixed\n- **One thing.**".into(), place: serde_json::json!({ "screen": "library" }) }
    }

    #[test]
    fn the_outcome_is_told_once_and_only_when_it_is_about_this_program() {
        let dir = std::env::temp_dir().join(format!("hex-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(RECORD);
        assert_eq!(take_record(&p, "0.5.1"), None);
        write_record(&p, &record());
        let o = take_record(&p, "0.5.1").unwrap();
        assert!(o.ok && o.version == "0.5.1" && o.place["screen"] == "library");
        assert_eq!(take_record(&p, "0.5.1"), None);
        write_record(&p, &record());
        assert!(!take_record(&p, "0.5.0").unwrap().ok, "still the old version: the installer did not finish");
        write_record(&p, &record());
        assert_eq!(take_record(&p, "0.6.0"), None);
        std::fs::write(&p, b"{").unwrap();
        assert_eq!(take_record(&p, "0.5.1"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn whoever_comes_from_a_hex_without_records_is_told_once() {
        let dir = std::env::temp_dir().join(format!("hex-seen-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(SEEN);
        assert_eq!(came_from_old(&p, "0.5.0", false), None, "a new user has nothing to compare with");
        assert_eq!(came_from_old(&p, "0.5.0", true), None, "and hears nothing after the setup either");
        assert_eq!(came_from_old(&p, "0.5.1", true), None, "later updates have their record");
        std::fs::remove_file(&p).unwrap();
        let o = came_from_old(&p, env!("CARGO_PKG_VERSION"), true).unwrap();
        assert!(o.ok && o.moved && o.version == env!("CARGO_PKG_VERSION") && o.notes.contains("### Коротко") && o.notes.contains("### In short"));
        assert_eq!(came_from_old(&p, "0.5.0", true), None, "once");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_place_is_the_one_at_the_end() {
        let dir = std::env::temp_dir().join(format!("hex-place-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join(PLACE);
        note_place(&f, Some("0,0,1600,900".into()));
        note_place(&f, Some("-1920,40,1600,900".into()));
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "-1920,40,1600,900");
        note_place(&f, None);
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "");
        write_record(&dir.join(RECORD), &record());
        assert!(take_record(&dir.join(RECORD), "0.5.1").is_some() && !f.exists());
        let _ = std::fs::remove_dir_all(&dir);
        let a = place_arg(Path::new(r"C:\Users\Анна O'Neil\.hex-launcher\update.at")).unwrap();
        assert_eq!(a, r"/HEXRECT=@C:\Users\Анна%20O%27Neil\.hex-launcher\update.at");
    }

    #[test]
    fn the_system_box_speaks_one_language() {
        let n = "### In short\n- Calm\n\n### Коротко\n- Спокойно\n\n### Added\n- **Long.** Story";
        assert_eq!(news(n, false).as_deref(), Some("- Calm"));
        assert_eq!(news(n, true).as_deref(), Some("- Спокойно"));
        assert_eq!(news("### Added\n- Words", true), None);
        assert_eq!(news("### Added\n- Words", false).as_deref(), Some("### Added\n- Words"));
        assert!(news(&"я".repeat(900), false).unwrap().ends_with('…'));
        assert_eq!(page_url("0.5.0").as_deref(), Some("https://github.com/HexArchy/hex-launcher/releases/tag/v0.5.0"));
        assert_eq!(page_url("0.5.0/../../x"), None);
    }

    #[test]
    fn a_failed_check_says_why() {
        use tauri_plugin_updater::Error as E;
        assert_eq!(Check::default().phase, "none", "nobody looks: a development build");
        assert_eq!(trouble(&E::UnsupportedOs, true), "none");
        assert_eq!(trouble(&E::TargetNotFound("darwin-aarch64".into()), false), "none");
        assert_eq!(trouble(&E::ReleaseNotFound, true), "offline");
        assert_eq!(trouble(&E::ReleaseNotFound, false), "failed");
    }

    /// One test, because there is one desk.
    #[test]
    fn answers_count_only_for_what_is_asked() {
        assert!(!update_answer("yes".into(), None), "nothing was asked");
        desk().as_mut().unwrap().state = Some(State { phase: "ask", ..State::default() });
        assert!(update_answer("taken".into(), None));
        assert!(!update_answer("again".into(), None), "it is already being asked");
        assert!(update_answer("yes".into(), Some(serde_json::json!({ "screen": "page" }))));
        assert_eq!(wait_for(Some(Duration::ZERO), |d| d.answer.take()), Some(Answer::Yes));
        assert_eq!(desk().as_ref().unwrap().place["screen"], "page");
        desk().as_mut().unwrap().state = Some(State { phase: "download", ..State::default() });
        assert!(!update_answer("no".into(), None) && !update_answer("seen".into(), None));
        desk().as_mut().unwrap().state = Some(State { phase: "refused", ..State::default() });
        assert!(update_answer("seen".into(), None));
        assert!(update_answer("again".into(), None));
        assert_eq!(wait_for(Some(Duration::ZERO), |d| std::mem::take(&mut d.again).then_some(())), Some(()));
        assert_eq!(wait_for(Some(Duration::from_millis(5)), |d| d.answer), None);
    }
}
