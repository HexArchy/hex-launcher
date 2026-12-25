//! GOG games and GOG Galaxy: a start through Galaxy, for those who switched it on (`gogGalaxy`, off by default), and the look after an
//! install Galaxy was asked for. Both calls are those of Galaxy's own desktop icons and of Playnite's GOG plugin; GOG documents neither
//! and Hex has never been tried with a real Galaxy, so each of them has a way out.
//!
//! **Start.** Without the switch the game's own program is started. With it Galaxy starts the game and syncs its saves before and after.
//! Galaxy may still be fetching them when no game is there yet, and a game started next to it would play on the old ones: Hex therefore
//! never starts the game by itself then. It says that Galaxy has not started the game and the user chooses (`play_direct`, or waiting on).
//! The game is found by its folder either way (`hex_store::launch`). One with launch options of its own (arguments, another program,
//! mods) is always started directly: Galaxy takes none.
//!
//! **Install.** Shows Galaxy nothing after the call, its page of the game is opened, the documented link.
//! A Galaxy that has to start drops a command that comes too early. It is therefore started without one and gets it once its lock files
//! say that it listens (`hex_sources::galaxylocks`); the page follows in any case.

use crate::commands::CmdResult;
use crate::state::AppState;
use hex_core::{Game, LaunchCmd, Source};
use hex_sources::galaxylocks::{self, Locks};
use hex_store::launch::LaunchService;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, State};

const LOOK: Duration = Duration::from_secs(2);
/// A Galaxy that was up answers fast, but may fetch the cloud save first.
const PATIENCE: Duration = Duration::from_secs(40);
/// The same with a Galaxy that has to start.
const PATIENCE_COLD: Duration = Duration::from_secs(60);
/// A window of Galaxy came up: the user is busy there.
const PATIENCE_WINDOW: Duration = Duration::from_secs(120);
/// The client is gone or never came up.
const GONE: Duration = Duration::from_secs(15);

/// The game the user is asked about, and its own start.
static ASKED: Mutex<Option<(String, LaunchCmd)>> = Mutex::new(None);

/// Which start is watched: the watch of an older one of the same game would ask too early.
static STARTS: AtomicU64 = AtomicU64::new(0);

/// `mine`: the number of this watch, `active`: Hex waits for a game with its id.
fn still(mine: u64, active: bool) -> bool {
    active && STARTS.load(Ordering::SeqCst) == mine
}

fn asked() -> std::sync::MutexGuard<'static, Option<(String, LaunchCmd)>> {
    ASKED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The start through Galaxy, `None`: start the game's own program.
pub fn through_galaxy(game: &Game, wanted: bool, own_options: bool) -> Option<LaunchCmd> {
    if game.source != Source::Gog || !wanted || own_options {
        return None;
    }
    can(game)
}

/// Galaxy is here and could start this game.
pub fn can(game: &Game) -> Option<LaunchCmd> {
    let dir = game.install_dir.as_deref().filter(|_| game.source == Source::Gog)?;
    hex_sources::gog::GogSource::galaxy_start(game.native_id(), dir)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    Wait,
    /// The game is there: nothing more to do.
    Up,
    /// The user stopped waiting, or the launch is over.
    Over,
    /// The user decides.
    Ask,
}

#[derive(Debug, Clone, Copy)]
struct Look {
    waited: Duration,
    cold: bool,
    /// Hex still waits for the game.
    active: bool,
    /// Something of the game runs, its pre-launcher counts.
    game: bool,
    /// A window of Galaxy that was not there before the start: a sign-in, a question, an update.
    window: bool,
    client: bool,
}

fn next(l: Look) -> Next {
    let patience = match l {
        Look { client: false, .. } => GONE,
        Look { window: true, .. } => PATIENCE_WINDOW,
        Look { cold: true, .. } => PATIENCE_COLD,
        _ => PATIENCE,
    };
    if l.game {
        Next::Up
    } else if !l.active {
        Next::Over
    } else if l.waited < patience {
        Next::Wait
    } else {
        Next::Ask
    }
}

pub fn galaxy_up(launch: &LaunchService) -> bool {
    launch.program_running(hex_sources::gog::GALAXY)
}

fn game_there(launch: &LaunchService, id: &str) -> bool {
    !launch.game_pids(id).is_empty() || !launch.prelauncher_pids(id).is_empty()
}

/// Watches a start through Galaxy. `before`: Galaxy's windows from before it, `cold`: Galaxy was not running.
pub fn watch(app: AppHandle, launch: Arc<LaunchService>, id: String, direct: LaunchCmd, before: Vec<u64>, cold: bool) {
    *asked() = None;
    let mine = STARTS.fetch_add(1, Ordering::SeqCst) + 1;
    let _ = std::thread::Builder::new().name("hex-gog-start".into()).spawn(move || {
        let from = Instant::now();
        loop {
            std::thread::sleep(LOOK);
            let active = still(mine, launch.waited_for(&id).is_some());
            let l = Look {
                waited: from.elapsed(),
                cold,
                active,
                game: active && game_there(&launch, &id),
                window: crate::prompts::open_windows(Source::Gog).iter().any(|w| !before.contains(w)),
                client: galaxy_up(&launch),
            };
            match next(l) {
                Next::Wait => continue,
                Next::Up | Next::Over => return,
                Next::Ask => {
                    crate::diag::note(&format!("play {id}: GOG Galaxy has not started it in {} s, the user is asked", l.waited.as_secs()));
                    *asked() = Some((id.clone(), direct));
                    crate::stage::emit(&app, &id, "late", "");
                    return;
                }
            }
        }
    });
}

/// "Start without Galaxy": the game's own program, once, for the launch the user was asked about.
#[tauri::command(async)]
pub fn play_direct(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    crate::family::may_start(&id)?;
    crate::saves::blocks_play()?;
    let direct = {
        let mut a = asked();
        a.take_if(|(of, _)| *of == id).ok_or("nobody was asked about this game")?.1
    };
    if game_there(&state.launch, &id) {
        return Err("the game is already running".into());
    }
    if !state.launch.is_active(&id) {
        return Err("the launch is over".into());
    }
    let r = state.launch.run_untracked(&direct).map_err(|e| e.to_string());
    crate::diag::note(&format!("play {id}: without GOG Galaxy -> {}", r.as_ref().err().map_or("started", String::as_str)));
    r
}

/// How long nothing may be seen of an install before the game's page is opened; a Galaxy that has to start needs longer for its window.
const INSTALL: Duration = Duration::from_secs(10);
const INSTALL_COLD: Duration = Duration::from_secs(25);
/// How often the lock files of a starting Galaxy are looked at.
const LOCK_LOOK: Duration = Duration::from_millis(500);
/// A window of Galaxy that has been there this long belongs to a Galaxy that is up, whatever its lock files are called.
const SETTLED: Duration = Duration::from_secs(5);
/// Between the install command and the page.
const THEN_PAGE: Duration = Duration::from_millis(2500);
/// The newest install asked for: an older one opens nothing any more.
static INSTALLS: AtomicU64 = AtomicU64::new(0);
/// When a Galaxy that does not listen yet was started, and its lock files from before: a second install within that time (nothing seems to
/// happen, one presses again) is as early as the first, although Galaxy's process is there by now.
static STARTING: Mutex<Option<(Instant, Locks)>> = Mutex::new(None);

fn starting() -> std::sync::MutexGuard<'static, Option<(Instant, Locks)>> {
    STARTING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The lock files to compare with; `None`: Galaxy can take a command now. `since`: a start that is still going on.
fn compare_with(up: bool, since: Option<(Duration, Locks)>, now: impl FnOnce() -> Locks) -> Option<Locks> {
    match since {
        Some((ago, before)) if up && ago < INSTALL_COLD => Some(before),
        _ if up => None,
        _ => Some(now()),
    }
}

/// Open the game's page now? `None`: not needed any more.
fn page_now(waited: Duration, cold: bool, answered: bool) -> Option<bool> {
    (!answered).then_some(waited >= if cold { INSTALL_COLD } else { INSTALL })
}

/// Has Galaxy taken the install? The window a cold start opens is its own and says nothing about the game.
fn answered(cold: bool, window: bool, there: bool) -> bool {
    there || window && !cold
}

/// An install for a Galaxy that is starting.
#[derive(Debug, Clone, Copy)]
struct Cold {
    waited: Duration,
    /// Galaxy listens.
    ready: bool,
    /// How long ago the install command went out.
    sent: Option<Duration>,
    /// Galaxy runs now.
    up: bool,
    /// Another install was asked for, a game runs, or this one is there already.
    over: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NextInstall {
    Wait,
    SendInstall,
    SendPage,
    Stop,
}

fn next_install(s: Cold) -> NextInstall {
    let late = s.waited >= INSTALL_COLD;
    match s.sent {
        _ if s.over => NextInstall::Stop,
        // not up yet, or the user closed it: nothing is sent that would start it again
        _ if !s.up => {
            if late {
                NextInstall::Stop
            } else {
                NextInstall::Wait
            }
        }
        Some(ago) if ago >= THEN_PAGE => NextInstall::SendPage,
        Some(_) => NextInstall::Wait,
        None if s.ready => NextInstall::SendInstall,
        None if late => NextInstall::SendPage,
        None => NextInstall::Wait,
    }
}

/// An install Galaxy is about to be asked for: made before the command goes out, `follow` after it.
pub struct Install {
    id: String,
    install: LaunchCmd,
    page: LaunchCmd,
    before: Vec<u64>,
    cold: bool,
    /// Galaxy has to start and has lock files to go by: their folder, and how they were before.
    locks: Option<(PathBuf, Locks)>,
}

impl Install {
    /// `None`: another store, or the command is the page already.
    pub fn new(app: &AppHandle, game: &Game, cmd: &LaunchCmd) -> Option<Install> {
        if game.source != Source::Gog || !matches!(cmd, LaunchCmd::Exe { .. }) || !crate::prompts::sees_windows() {
            return None;
        }
        let page = hex_sources::gog::GogSource::page_cmd(game.native_id())?;
        let st = app.state::<AppState>();
        let up = galaxy_up(&st.launch);
        // beside a running game nothing is sent later, so the command goes out now
        let locks = galaxylocks::folder().filter(|_| !st.launch.any_active()).and_then(|d| {
            let mut s = starting();
            let before = compare_with(up, s.as_ref().map(|(at, l)| (at.elapsed(), l.clone())), || Locks::read(&d))?;
            if !up {
                *s = Some((Instant::now(), before.clone()));
            }
            Some((d, before))
        });
        let cold = !up || locks.is_some();
        Some(Install { id: game.id.clone(), install: cmd.clone(), page, before: crate::prompts::open_windows(Source::Gog), cold, locks })
    }

    /// What to send now in the place of `cmd`: a Galaxy that has to start gets the install later, by `follow`.
    pub fn command(&self, cmd: &LaunchCmd) -> LaunchCmd {
        match cmd {
            LaunchCmd::Exe { exe, .. } if self.locks.is_some() => LaunchCmd::exe(exe.clone(), vec![]),
            _ => cmd.clone(),
        }
    }

    fn there(&self, st: &AppState) -> bool {
        crate::prompts::is_working(&self.id) || st.store.lock().is_ok_and(|s| s.game(&self.id).is_some_and(|g| g.installed))
    }

    fn new_window(&self) -> bool {
        crate::prompts::open_windows(Source::Gog).iter().any(|w| !self.before.contains(w))
    }

    fn cold_start(&self, app: &AppHandle, mine: u64, folder: &std::path::Path, before: &Locks) {
        let (st, from) = (app.state::<AppState>(), Instant::now());
        let (mut ready, mut window, mut sent) = (false, None::<Instant>, None::<Instant>);
        let note = |what: &str| crate::diag::note(&format!("install {}: GOG Galaxy had to start, {what} after {} s", self.id, from.elapsed().as_secs()));
        loop {
            std::thread::sleep(LOCK_LOOK);
            if !ready {
                let locks = Locks::read(folder);
                window = if self.new_window() { window.or(Some(Instant::now())) } else { None };
                ready = locks.listens(before) || locks.stirred(before) && window.is_some_and(|w| w.elapsed() >= SETTLED);
            }
            let over = INSTALLS.load(Ordering::SeqCst) != mine || st.launch.any_active() || self.there(&st);
            let up = galaxy_up(&st.launch);
            match next_install(Cold { waited: from.elapsed(), ready, sent: sent.map(|s| s.elapsed()), up, over }) {
                NextInstall::Wait => {}
                NextInstall::SendInstall => {
                    *starting() = None;
                    let r = st.launch.run_untracked(&self.install);
                    note(if r.is_ok() { "the install was sent" } else { "the install could not be sent" });
                    sent = Some(Instant::now());
                }
                NextInstall::SendPage => {
                    let r = st.launch.run_untracked(&self.page);
                    note(if r.is_ok() { "its page was sent" } else { "its page could not be sent" });
                    return;
                }
                NextInstall::Stop => {
                    note("nothing more to do");
                    return;
                }
            }
        }
    }

    pub fn follow(self, app: &AppHandle) {
        let (app, mine) = (app.clone(), INSTALLS.fetch_add(1, Ordering::SeqCst) + 1);
        let _ = std::thread::Builder::new().name("hex-gog-install".into()).spawn(move || {
            if let Some((folder, before)) = &self.locks {
                return self.cold_start(&app, mine, folder, before);
            }
            let from = Instant::now();
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let st = app.state::<AppState>();
                // in front counts too: the dialog may be part of a window that was open already
                let window = crate::prompts::in_front(Source::Gog) || self.new_window();
                let answered = answered(self.cold, window, self.there(&st)) || st.launch.any_active() || INSTALLS.load(Ordering::SeqCst) != mine;
                match page_now(from.elapsed(), self.cold, answered) {
                    None => return,
                    Some(false) => continue,
                    Some(true) => {
                        let r = st.launch.run_untracked(&self.page);
                        crate::diag::note(&format!(
                            "install {}: nothing seen of GOG Galaxy, its page instead -> {}",
                            self.id,
                            if r.is_ok() { "sent" } else { "failed" }
                        ));
                        return;
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(secs: u64) -> Look {
        Look { waited: Duration::from_secs(secs), cold: false, active: true, game: false, window: false, client: true }
    }

    #[test]
    fn nobody_is_asked_when_the_game_is_there_or_the_launch_is_over() {
        for secs in [2, 30, 39, 41, 61, 290] {
            assert_eq!(next(Look { game: true, ..look(secs) }), Next::Up, "{secs}: the game or its pre-launcher runs");
            assert_eq!(next(Look { game: true, client: false, ..look(secs) }), Next::Up);
            assert_eq!(next(Look { active: false, ..look(secs) }), Next::Over, "{secs}: the user stopped waiting");
        }
    }

    #[test]
    fn a_game_left_and_started_again_ends_the_first_watch() {
        let first = STARTS.fetch_add(1, Ordering::SeqCst) + 1;
        assert!(still(first, true) && !still(first, false));
        let second = STARTS.fetch_add(1, Ordering::SeqCst) + 1;
        assert!(!still(first, true), "the same id is active again, for the second start");
        assert!(still(second, true));
    }

    #[test]
    fn the_user_decides_after_the_wait() {
        assert_eq!(next(look(38)), Next::Wait);
        assert_eq!(next(look(42)), Next::Ask);
        assert_eq!(next(Look { cold: true, ..look(42) }), Next::Wait, "Galaxy is still starting");
        assert_eq!(next(Look { cold: true, ..look(62) }), Next::Ask);
        assert_eq!(next(Look { window: true, ..look(62) }), Next::Wait, "the user is busy in Galaxy");
        assert_eq!(next(Look { window: true, ..look(122) }), Next::Ask, "a main window that stays says nothing");
        assert_eq!(next(Look { client: false, ..look(6) }), Next::Wait, "it may still come up");
        assert_eq!(next(Look { client: false, cold: true, ..look(16) }), Next::Ask, "no Galaxy: nothing else could start the game");
    }

    #[test]
    fn only_with_the_switch_and_only_without_own_options() {
        let game = |s| {
            let mut g = hex_core::ScannedGame::new(s, "1207658924", "G", true);
            g.install_dir = Some(std::env::temp_dir());
            Game::merge(g, &hex_core::UserState::default())
        };
        assert!(!hex_core::Settings::default().gog_galaxy, "off until the user wants it");
        assert_eq!(through_galaxy(&game(Source::Gog), false, false), None);
        assert_eq!(through_galaxy(&game(Source::Gog), true, true), None);
        assert_eq!(through_galaxy(&game(Source::Steam), true, false), None);
        assert_eq!(can(&game(Source::Steam)), None);
    }

    #[test]
    fn a_starting_galaxy_gets_the_install_when_it_listens() {
        use NextInstall::*;
        let s = Duration::from_millis;
        let at = |ms: u64| Cold { waited: s(ms), ready: false, sent: None, up: true, over: false };
        assert_eq!(next_install(at(7500)), Wait);
        assert_eq!(next_install(Cold { ready: true, ..at(8000) }), SendInstall);
        let after = |ago: u64| next_install(Cold { ready: true, sent: Some(s(ago)), ..at(8000 + ago) });
        assert_eq!((after(500), after(2000), after(2500)), (Wait, Wait, SendPage));
        assert_eq!(next_install(at(25_000)), SendPage, "it never said so: only the page");
        for sent in [None, Some(s(3000))] {
            assert_eq!(next_install(Cold { ready: true, sent, over: true, ..at(8000) }), Stop, "a newer install, a game, or it is there");
            assert_eq!(next_install(Cold { ready: true, sent, up: false, ..at(8000) }), Wait, "a closed Galaxy gets nothing");
            assert_eq!(next_install(Cold { ready: true, sent, up: false, ..at(25_000) }), Stop);
        }
    }

    #[test]
    fn a_second_install_waits_for_the_same_start() {
        let d = std::env::temp_dir().join(format!("hex-gogstart-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.lock"), "").unwrap();
        let (old, now) = (Locks::read(&d), Locks::default);
        std::fs::remove_dir_all(&d).unwrap();
        let s = Duration::from_secs;
        assert_ne!(old, now());
        assert_eq!(compare_with(true, None, now), None, "Galaxy was up all along");
        assert_eq!(compare_with(true, Some((s(4), old.clone())), now), Some(old.clone()), "still starting: the locks from before the start");
        assert_eq!(compare_with(true, Some((s(25), old.clone())), now), None);
        assert_eq!(compare_with(false, Some((s(4), old)), now), Some(now()), "closed again: a start of its own");
    }

    #[test]
    fn a_window_answers_only_when_galaxy_was_up() {
        assert!(answered(false, true, false) && !answered(true, true, false));
        assert!(answered(true, false, true));
    }

    #[test]
    fn the_page_opens_only_when_nothing_was_seen() {
        let s = Duration::from_secs;
        assert_eq!(page_now(s(9), false, false), Some(false));
        assert_eq!(page_now(s(10), false, false), Some(true));
        assert_eq!(page_now(s(10), true, false), Some(false), "Galaxy is still starting");
        assert_eq!(page_now(s(25), true, false), Some(true));
        for waited in [1, 10, 60] {
            assert_eq!(page_now(s(waited), false, true), None, "a window or a download was seen");
        }
    }
}
