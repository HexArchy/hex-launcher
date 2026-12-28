//! With several displays everything Hex starts opens where Hex is (setting `sameScreen`), and the other displays stay as they are.
//!
//! Two means. While a game runs, the display with Hex on it is the main one (`display.rs`, which also puts it back): games open there, also
//! those in exclusive full screen. And a window that came up elsewhere all the same (a game that remembers its place, a store's window) is
//! moved over, a few times at most and only while it is new, so that nobody fights with somebody who drags it away.
//! Nothing of it for a game with a display of its own choice, while somebody plays from this PC on another device, or where a program
//! has no say about windows.

use crate::state::AppState;
use hex_platform::clientwin::ClientWindow;
use std::collections::HashSet;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, Runtime, WebviewWindow, WebviewWindowBuilder};

/// Whether this system lets a program move the windows of others.
pub fn possible() -> bool {
    crate::fullscreen::free() && crate::platform::get().client_windows().moves()
}

/// Our window, if this is wanted now and there is more than one display.
fn ours(app: &AppHandle) -> Option<WebviewWindow> {
    let on = app.state::<AppState>().store.lock().is_ok_and(|s| s.settings().same_screen);
    if !on || !possible() || !crate::stage::window_ops_allowed() || crate::platform::get().streaming().session_active() {
        return None;
    }
    let w = app.get_webview_window("main")?;
    // in the tray it is nowhere
    (w.is_visible().unwrap_or(false) && w.available_monitors().is_ok_and(|m| m.len() > 1)).then_some(w)
}

/// The display Hex is on, to be the main one for a game. Not where the system would keep that for good.
pub fn main_for_game(app: &AppHandle) -> Option<crate::display::Named> {
    let d = crate::platform::get().display();
    if d.lasting() {
        return None;
    }
    let m = ours(app)?.current_monitor().ok()??;
    let at = (m.position().x, m.position().y);
    d.places().ok()?.into_iter().find(|p| (p.x, p.y) == at).map(|p| crate::display::Named { id: p.id, name: p.name })
}

/// The user chose a display for this game: its windows are none of our business.
pub fn has_its_own(app: &AppHandle, id: &str) -> bool {
    app.state::<AppState>().display_prefs.get(id).is_some_and(|p| p.screen.is_some())
}

/// This window to the display Hex is on. True: it was elsewhere.
pub fn bring(app: &AppHandle, id: u64) -> bool {
    let Some(m) = ours(app).and_then(|w| w.current_monitor().ok().flatten()) else { return false };
    let middle = (m.position().x + m.size().width as i32 / 2, m.position().y + m.size().height as i32 / 2);
    let moved = crate::platform::get().client_windows().bring_to(id, middle);
    if moved {
        crate::diag::note("a window opened on another display: moved to the one Hex is on");
    }
    moved
}

/// A window of our own in the middle of the display Hex is on. The window system would take the main one.
pub fn middle<'a, R: Runtime, M: Manager<R>>(app: &AppHandle, b: WebviewWindowBuilder<'a, R, M>) -> WebviewWindowBuilder<'a, R, M> {
    let at = app.get_webview_window("main").and_then(|w| w.current_monitor().ok().flatten()).map(|m| m.position().to_logical::<f64>(m.scale_factor()));
    // the place only says on which display it is centred
    match at {
        Some(p) => b.position(p.x + 1.0, p.y + 1.0).center(),
        None => b.center(),
    }
}

/// The windows of a store that came up since the first look, each told once.
#[derive(Debug, Default)]
pub struct Newcomers(Option<HashSet<u64>>);

impl Newcomers {
    pub fn step<'a>(&mut self, windows: impl Iterator<Item = &'a ClientWindow>) -> Vec<u64> {
        // one that was minimised and comes up is new to the user
        let seen: Vec<u64> = windows.filter(|w| !w.minimised).map(|w| w.id).collect();
        match &mut self.0 {
            None => {
                self.0 = Some(seen.into_iter().collect());
                Vec::new()
            }
            Some(known) => seen.into_iter().filter(|id| known.insert(*id)).collect(),
        }
    }
}

/// When to look where the game's window is: at once, and again while a game may still put itself somewhere.
const LOOKS: [Duration; 4] = [Duration::ZERO, Duration::from_millis(1200), Duration::from_secs(4), Duration::from_secs(10)];
/// A splash and the window after it, and one of them that went back.
const MOVES: u8 = 3;

#[derive(Debug, Default)]
pub struct Follow {
    seen: Option<(isize, Instant)>,
    looks: usize,
    moves: u8,
}

impl Follow {
    /// `bring` moves the window and says whether it was elsewhere.
    pub fn step(&mut self, now: Instant, window: isize, bring: impl FnOnce() -> bool) -> bool {
        let since = match self.seen {
            Some((w, t)) if w == window => t,
            _ => {
                self.looks = 0;
                self.seen = Some((window, now));
                now
            }
        };
        if self.moves >= MOVES || LOOKS.get(self.looks).is_none_or(|t| now.duration_since(since) < *t) {
            return false;
        }
        self.looks += 1;
        let moved = bring();
        self.moves += u8::from(moved);
        moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(id: u64, minimised: bool) -> ClientWindow {
        ClientWindow { id, pid: 1, width: 800, height: 600, cover: 0.3, minimised }
    }

    #[test]
    fn only_windows_that_came_later_are_new_and_only_once() {
        let mut n = Newcomers::default();
        assert!(n.step([win(1, false), win(2, true)].iter()).is_empty(), "the library the user keeps on the other display stays there");
        assert_eq!(n.step([win(1, false), win(2, false), win(3, false)].iter()), [2, 3]);
        assert!(n.step([win(3, false)].iter()).is_empty());
    }

    #[test]
    fn a_game_window_is_looked_at_a_few_times() {
        let (t, ms) = (Instant::now(), Duration::from_millis);
        let mut f = Follow::default();
        assert!(f.step(t, 7, || true));
        assert!(!f.step(t + ms(300), 7, || panic!("too early")));
        assert!(!f.step(t + ms(1300), 7, || false), "it stayed");
        assert!(f.step(t + ms(4100), 7, || true), "it went back once");
        assert!(f.step(t + ms(4200), 8, || true), "the window after the splash");
        assert!(!f.step(t + ms(9000), 9, || panic!("enough")));
    }

    #[test]
    fn the_user_may_drag_it_away_later() {
        let (t, s) = (Instant::now(), Duration::from_secs);
        let mut f = Follow::default();
        for n in [0, 2, 5, 11] {
            f.step(t + s(n), 7, || false);
        }
        assert!(!f.step(t + s(60), 7, || panic!("not ours any more")));
    }
}
