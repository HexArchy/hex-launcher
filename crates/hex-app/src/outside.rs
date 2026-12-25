//! Games that were started elsewhere while Hex runs, also from the tray (`hex_store::outside` says what counts as one).
//!
//! There is no event for "a program started" that is free: Windows tells it to drivers and administrators, Linux to root, and what the
//! rest gets is somebody else polling. So Hex looks at the list it reads for launches anyway, on a thread that is awake anyway, about
//! twice a minute (less often where a look costs more). It does not look at all while no game has a folder or the switch is off.

use crate::state::AppState;
use hex_core::{Game, GameRunState, GameStateEvent, LaunchCmd};
use hex_store::outside::{rest, Look, Watcher};
use hex_store::Store;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, State};

/// The start of Hex has other work.
const FIRST: Duration = Duration::from_secs(20);
const SOON: Duration = Duration::from_secs(2);
/// While nothing is to be looked for, or the switch is off.
const IDLE: Duration = Duration::from_secs(60);

/// The switch was turned: do not wait for the next look.
static NOW: AtomicBool = AtomicBool::new(false);

pub struct Ticker {
    next: Instant,
    watcher: Watcher,
    commands: Commands,
}

/// How each Microsoft Store game starts, by id and folder (whose name has the version). To find one out, every package and the game folders
/// of every drive are read, so it is done once per game and never while the library is locked.
#[derive(Default)]
struct Commands(HashMap<(String, Option<PathBuf>), Option<LaunchCmd>>);

impl Commands {
    fn learn(&mut self, watcher: &mut Watcher, store: &Mutex<Store>, ask: &dyn Fn(&Game) -> Option<LaunchCmd>) {
        // a game that has just come is asked for in the next round; one that comes every time waits for the next change of the library
        for _ in 0..3 {
            let new = RefCell::new(Vec::new());
            {
                let Ok(store) = store.lock() else { return };
                watcher.learn(&store, &|g| {
                    let known = self.0.get(&(g.id.clone(), g.install_dir.clone()));
                    if known.is_none() {
                        new.borrow_mut().push(g.clone());
                    }
                    known.cloned().flatten()
                });
            }
            let new = new.into_inner();
            if new.is_empty() {
                break;
            }
            self.0.extend(new.into_iter().map(|g| {
                let cmd = ask(&g);
                ((g.id, g.install_dir), cmd)
            }));
        }
        self.0.retain(|_, c| c.is_some());
    }
}

impl Ticker {
    pub fn new() -> Ticker {
        Ticker { next: Instant::now() + FIRST, watcher: Watcher::default(), commands: Commands::default() }
    }

    /// Until the next look.
    pub fn left(&self) -> Duration {
        self.next.saturating_duration_since(Instant::now())
    }

    /// Called every two seconds, or twice a minute while Hex is hidden; nearly always it only compares two times.
    pub fn tick(&mut self, app: &AppHandle) {
        // a look that is due in a moment is taken now, instead of waking the computer once more for it
        if !NOW.swap(false, Ordering::Relaxed) && self.left() > SOON {
            return;
        }
        self.next = Instant::now() + self.look(app);
    }

    fn look(&mut self, app: &AppHandle) -> Duration {
        let Some(state) = app.try_state::<AppState>() else { return FIRST };
        let old = {
            let Ok(store) = state.store.lock() else { return IDLE };
            if !wanted(store.settings().notice_outside, crate::family::is_child()) {
                drop(store);
                state.launch.release_outside();
                self.watcher = Watcher::default();
                return IDLE;
            }
            self.watcher.is_old(&store)
        };
        if old {
            self.commands.learn(&mut self.watcher, &state.store, &|g| crate::commands::plain_cmd(&state, g).ok());
        }
        let at = Instant::now();
        match self.watcher.look(&state.launch) {
            Look::Rested => IDLE,
            seen => rest(at.elapsed(), seen),
        }
    }
}

/// A child's time counts whatever the switch says: it is a parent's rule, not a taste.
fn wanted(switch: bool, child: bool) -> bool {
    switch || child
}

pub fn switched() {
    NOW.store(true, Ordering::Relaxed);
}

/// What runs now, for a page that was not there when it started.
#[tauri::command(async)]
pub fn games_running(state: State<'_, AppState>) -> Vec<GameStateEvent> {
    let mut out = Vec::new();
    for (id, runs) in crate::phone::playing() {
        let outside = state.launch.is_outside(&id);
        if !outside || told(&state, &id) {
            out.push(GameStateEvent { id, state: if runs { GameRunState::Running } else { GameRunState::Launching }, outside });
        }
    }
    out
}

/// May the page hear of this game? Not of one behind the PIN, nor of one a child was not given: it can run all the same when somebody
/// starts it elsewhere.
pub fn told(state: &AppState, id: &str) -> bool {
    state.store.lock().is_ok_and(|s| !s.is_veiled(id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_core::{LauncherInfo, ScannedGame, Source};
    use std::cell::Cell;

    #[test]
    fn a_store_game_is_asked_how_it_starts_once_and_with_the_library_free() {
        let dir = std::env::temp_dir().join(format!("hex-outside-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Mutex::new(Store::open(hex_store::Paths::new(&dir)).unwrap());
        let scan = |ids: &[&str]| {
            let game = |id: &&str| ScannedGame { install_dir: Some(dir.join(id)), ..ScannedGame::new(Source::Xbox, *id, *id, true) };
            let games = Ok(ids.iter().map(game).collect());
            let r = hex_sources::ScanReport { source: Source::Xbox, info: LauncherInfo { installed: true, exe: None }, result: games };
            store.lock().unwrap().apply_scan(vec![r]).unwrap();
        };
        let asked = Cell::new(0);
        let ask = |g: &Game| {
            assert!(store.try_lock().is_ok(), "nobody waits for this");
            asked.set(asked.get() + 1);
            (g.title != "Broken").then(|| LaunchCmd::Uri { uri: format!("shell:AppsFolder\\{}!Game", g.title) })
        };
        let (mut w, mut c) = (Watcher::default(), Commands::default());
        let mut look = |ids: &[&str]| {
            scan(ids);
            asked.set(0);
            assert!(w.is_old(&store.lock().unwrap()));
            c.learn(&mut w, &store, &ask);
            assert!(!w.is_old(&store.lock().unwrap()));
            asked.get()
        };
        assert_eq!(look(&["One", "Two"]), 2);
        assert_eq!(look(&["One", "Two", "Three"]), 1, "only the new one");
        assert_eq!(look(&["One", "Two"]), 0);
        assert_eq!((look(&["One", "Broken"]), look(&["Broken"])), (1, 1), "one without an answer: again with the next change");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_child_cannot_switch_the_counting_off() {
        assert_eq!([(true, false), (false, false), (true, true), (false, true)].map(|(s, c)| super::wanted(s, c)), [true, false, true, true]);
    }
}
