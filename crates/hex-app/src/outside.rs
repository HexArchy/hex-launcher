//! Games that were started elsewhere while Hex runs, also from the tray (`hex_store::outside` says what counts as one).
//!
//! There is no event for "a program started" that is free: Windows tells it to drivers and administrators, Linux to root, and what the
//! rest gets is somebody else polling. So Hex looks at the list it reads for launches anyway, on a thread that is awake anyway, about
//! twice a minute (less often where a look costs more). It does not look at all while no game has a folder or the switch is off.

use crate::state::AppState;
use hex_core::{GameRunState, GameStateEvent};
use hex_store::outside::{rest, Look, Watcher};
use std::sync::atomic::{AtomicBool, Ordering};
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
}

impl Ticker {
    pub fn new() -> Ticker {
        Ticker { next: Instant::now() + FIRST, watcher: Watcher::default() }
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
        {
            let Ok(store) = state.store.lock() else { return IDLE };
            if !wanted(store.settings().notice_outside, crate::family::is_child()) {
                drop(store);
                state.launch.release_outside();
                self.watcher = Watcher::default();
                return IDLE;
            }
            if self.watcher.is_old(&store) {
                // only for Microsoft Store games, whose command does not ask the library
                self.watcher.learn(&store, &|g| crate::commands::plain_cmd(&state, g).ok());
            }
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
    #[test]
    fn a_child_cannot_switch_the_counting_off() {
        assert_eq!([(true, false), (false, false), (true, true), (false, true)].map(|(s, c)| super::wanted(s, c)), [true, false, true, true]);
    }
}
