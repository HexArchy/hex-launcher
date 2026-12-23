//! May the pad act as a mouse right now? The whole answer, without the system in it, so that every case is a test.
//!
//! A click in the wrong window is the worst thing this feature could do. Hence two independent checks:
//! [`Gate`] follows one window Hex has brought forward and ends for good when the user is anywhere else, and [`may`] looks at the desktop
//! once more in front of every single event.

use hex_platform::clientwin::Front;
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// What was seen on the desktop, a few times a second. Which processes belong to the store is decided by `prompts::who`.
#[derive(Debug, Clone)]
pub struct Seen {
    pub at: Instant,
    /// The store's client and installers it started. Never a game, never an anti-cheat program.
    pub ours: HashSet<u32>,
    /// The system's on-screen keyboard.
    pub keyboards: HashSet<u32>,
    pub game: bool,
    /// The system asks for administrator rights.
    pub permission: bool,
}

/// An older picture of the desktop is no picture. A Mac needs up to a second for its process list.
pub const STALE: Duration = Duration::from_millis(1500);
/// The switch to the store's window is still on its way.
const ARRIVES: Duration = Duration::from_secs(2);
/// Between two windows of a store the desktop is in front for a moment.
const PASSING: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// Hex is in front again.
    Hex,
    Game,
    /// The user went to another program.
    Elsewhere,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Now {
    /// This window of the store is in front.
    Go(u64),
    Hold,
    Over(End),
}

pub struct Gate {
    since: Instant,
    reached: bool,
    away: Option<Instant>,
}

impl Gate {
    pub fn new(now: Instant) -> Gate {
        Gate { since: now, reached: false, away: None }
    }

    pub fn judge(&mut self, now: Instant, me: u32, front: Option<Front>, seen: &Seen) -> Now {
        if seen.game {
            return Now::Over(End::Game);
        }
        if let Some(f) = front.filter(|f| f.pid == me) {
            debug_assert!(f.pid == me);
            // coming back to Hex ends it, also for the next window of this store: Hex has to bring that one forward again
            return if self.reached || now.duration_since(self.since) > ARRIVES { Now::Over(End::Hex) } else { Now::Hold };
        }
        if seen.permission || now.duration_since(seen.at) > STALE {
            return Now::Hold;
        }
        // nothing in front: the system's secure screen, or one window closes and the next is not there yet
        let Some(f) = front else { return Now::Hold };
        if seen.ours.contains(&f.pid) {
            self.reached = true;
            self.away = None;
            return if f.id == 0 { Now::Hold } else { Now::Go(f.id) };
        }
        // a dialog may come from a process that the last look at the desktop did not know yet, so not at once
        if now.duration_since(*self.away.get_or_insert(now)) > PASSING {
            return Now::Over(End::Elsewhere);
        }
        Now::Hold
    }
}

/// What an event hits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hits {
    /// The window in front (Escape), or nothing (a move).
    Front,
    /// Whatever lies under the pointer.
    Under(Option<Front>),
}

/// The last look before an event goes out. `front` and the window under the pointer are read right before the call.
pub fn may(now: Instant, me: u32, front: Option<Front>, seen: &Seen, hits: Hits, keyboard: bool) -> bool {
    let store = |f: Front| f.id != 0 && f.pid != me && seen.ours.contains(&f.pid);
    let awake = !seen.game && !seen.permission && now.duration_since(seen.at) <= STALE;
    awake
        && front.is_some_and(store)
        && match hits {
            Hits::Front => true,
            Hits::Under(u) => u.is_some_and(|f| store(f) || (keyboard && f.pid != me && seen.keyboards.contains(&f.pid))),
        }
}

/// Lower case, `/` between the parts, and one at the end.
fn flat(p: &std::path::Path) -> String {
    let mut s = p.to_string_lossy().to_lowercase().replace('\\', "/");
    if !s.ends_with('/') {
        s.push('/');
    }
    s
}

/// Folders of installed games. One that is a whole drive or lies right below it says nothing about what runs there.
pub fn game_folders(dirs: impl IntoIterator<Item = std::path::PathBuf>) -> Vec<String> {
    dirs.into_iter().filter(|d| d.components().filter(|c| matches!(c, std::path::Component::Normal(_))).count() >= 2).map(|d| flat(&d)).collect()
}

pub fn in_a_game(folders: &[String], image: &std::path::Path) -> bool {
    let i = flat(image);
    folders.iter().any(|d| i.starts_with(d.as_str()))
}

/// Does the page of Hex get the pad's buttons although Hex has lost the focus? Yes, unless another program really covers the screen: a pad
/// that went dead because of a notification would leave the user on the sofa with no way to go on.
pub fn page_has_pad(me: u32, front: Option<Front>, cover: f32, steering: bool) -> bool {
    !steering && front.is_none_or(|f| f.pid == me || f.id == 0 || cover < 0.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEX: u32 = 1;
    const STEAM: u32 = 10;
    const DIALOG: u32 = 11;
    const KEYS: u32 = 20;
    const GAME: u32 = 30;

    fn seen(at: Instant) -> Seen {
        Seen { at, ours: [STEAM, DIALOG].into(), keyboards: [KEYS].into(), game: false, permission: false }
    }
    fn f(pid: u32) -> Option<Front> {
        Some(Front { id: u64::from(pid) * 100, pid })
    }
    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn it_works_in_the_stores_windows_and_ends_everywhere_else() {
        let t = Instant::now();
        let mut g = Gate::new(t);
        assert_eq!(g.judge(t, HEX, f(HEX), &seen(t)), Now::Hold, "the switch is on its way");
        assert_eq!(g.judge(t + ms(100), HEX, f(STEAM), &seen(t)), Now::Go(1000));
        assert_eq!(g.judge(t + ms(200), HEX, f(DIALOG), &seen(t)), Now::Go(1100), "a second dialog of the same store");
        assert_eq!(g.judge(t + ms(300), HEX, None, &seen(t)), Now::Hold);
        assert_eq!(g.judge(t + ms(400), HEX, f(99), &seen(t)), Now::Hold, "another program for a blink");
        assert_eq!(g.judge(t + ms(500), HEX, f(STEAM), &seen(t)), Now::Go(1000));
        assert_eq!(g.judge(t + ms(600), HEX, f(99), &seen(t)), Now::Hold);
        assert_eq!(g.judge(t + ms(2200), HEX, f(99), &seen(t + ms(2200))), Now::Over(End::Elsewhere));

        let mut g = Gate::new(t);
        g.judge(t, HEX, f(STEAM), &seen(t));
        assert_eq!(g.judge(t + ms(10), HEX, f(HEX), &seen(t)), Now::Over(End::Hex), "at once");
        let mut never = Gate::new(t);
        assert_eq!(never.judge(t + ms(2100), HEX, f(HEX), &seen(t + ms(2100))), Now::Over(End::Hex), "the window never came");
    }

    #[test]
    fn a_game_ends_it_and_the_permission_prompt_stops_it() {
        let t = Instant::now();
        let mut g = Gate::new(t);
        let ask = Seen { permission: true, ..seen(t) };
        assert_eq!(g.judge(t, HEX, f(STEAM), &ask), Now::Hold);
        let play = Seen { game: true, ..seen(t) };
        for front in [f(STEAM), f(GAME), f(HEX), None] {
            assert_eq!(Gate::new(t).judge(t, HEX, front, &play), Now::Over(End::Game));
        }
        assert_eq!(g.judge(t + STALE + ms(1), HEX, f(STEAM), &seen(t)), Now::Hold, "an old picture of the desktop");
    }

    /// Every combination of what can be in front, under the pointer and going on.
    #[test]
    fn an_event_goes_out_only_into_the_stores_own_window() {
        let t = Instant::now();
        let any = [None, f(HEX), f(STEAM), f(DIALOG), f(KEYS), f(GAME), f(99), Some(Front { id: 0, pid: STEAM })];
        let store = |x: Option<Front>| x == f(STEAM) || x == f(DIALOG);
        let mut yes = 0;
        for front in any {
            for under in any {
                for (game, permission, late, keyboard) in (0..16).map(|b| (b & 1 != 0, b & 2 != 0, b & 4 != 0, b & 8 != 0)) {
                    let s = Seen { game, permission, ..seen(t) };
                    let now = if late { t + STALE + ms(1) } else { t };
                    let calm = !game && !permission && !late && store(front);
                    assert_eq!(may(now, HEX, front, &s, Hits::Front, keyboard), calm);
                    let click = may(now, HEX, front, &s, Hits::Under(under), keyboard);
                    assert_eq!(click, calm && (store(under) || (keyboard && under == f(KEYS))), "{front:?} {under:?}");
                    yes += u32::from(click);
                }
            }
        }
        assert_eq!(yes, 2 * (2 + 3), "two windows in front, two to click, and the keyboard when it is up");
    }

    /// Hex's own number among the store's by mistake would still not let it click itself.
    #[test]
    fn hex_is_never_a_target() {
        let t = Instant::now();
        let mut s = seen(t);
        s.ours.insert(HEX);
        s.keyboards.insert(HEX);
        assert!(!may(t, HEX, f(HEX), &s, Hits::Front, true));
        assert!(!may(t, HEX, f(STEAM), &s, Hits::Under(f(HEX)), true));
    }

    #[test]
    fn games_are_known_by_their_folder() {
        let dirs = game_folders([r"D:\Steam\steamapps\common\Hades".into(), "/home/x/Games/Doom".into(), "/games".into()]);
        assert_eq!(dirs.len(), if cfg!(windows) { 2 } else { 1 });
        assert!(in_a_game(&dirs, std::path::Path::new("/home/x/games/doom/bin/doom")));
        assert!(!in_a_game(&dirs, std::path::Path::new("/home/x/Games/Doom2/doom")));
        assert!(!in_a_game(&dirs, std::path::Path::new("/games/other")));
    }

    #[test]
    fn a_small_window_does_not_take_the_pad_from_the_page() {
        assert!(page_has_pad(HEX, f(HEX), 1.0, false));
        assert!(page_has_pad(HEX, None, 0.0, false));
        assert!(page_has_pad(HEX, f(99), 0.1, false), "a notification");
        assert!(!page_has_pad(HEX, f(GAME), 1.0, false), "a game somebody started outside of Hex");
        assert!(!page_has_pad(HEX, f(STEAM), 0.1, true), "a small question of the store, and the pad steers it");
    }
}
