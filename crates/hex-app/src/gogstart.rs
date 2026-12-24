//! A GOG game starts through GOG Galaxy when Galaxy is on this PC, so that its cloud saves, achievements and play time work like after
//! Play in Galaxy. The call is the one of Galaxy's own desktop icons and of Playnite's GOG plugin; GOG does not document it and Hex has
//! never been tried with a real Galaxy. The game's own program is therefore the second try, started once and only when nothing of the
//! game runs and Galaxy does not ask the user anything. When Galaxy did not bring a game up, the rest of this run starts GOG games directly.
//!
//! The game is found by its folder either way (`hex_store::launch`), so play time and "Back to game" do not care who started it.
//! A game with launch options of its own (arguments, another program, mods) is always started directly: Galaxy takes none.

use hex_core::{Game, LaunchCmd, Source};
use hex_store::launch::LaunchService;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Galaxy did not start a game in this run of Hex.
static NO_ANSWER: AtomicBool = AtomicBool::new(false);

const LOOK: Duration = Duration::from_secs(2);
/// A Galaxy that was up answers fast, but may fetch the cloud save first.
const PATIENCE: Duration = Duration::from_secs(40);
/// The same with a Galaxy that has to start.
const PATIENCE_COLD: Duration = Duration::from_secs(60);
/// The client is gone or never came up: nothing is left that could start the game as well.
const GONE: Duration = Duration::from_secs(15);

/// The start through Galaxy, `None`: start the game's own program as before.
pub fn through_galaxy(game: &Game, own_options: bool) -> Option<LaunchCmd> {
    if game.source != Source::Gog || own_options || NO_ANSWER.load(Ordering::Relaxed) {
        return None;
    }
    hex_sources::gog::GogSource::galaxy_start(game.native_id(), game.install_dir.as_deref()?)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    Wait,
    /// The game is there: nothing more to do.
    Up,
    /// The user stopped waiting, or the launch is over.
    Over,
    Direct,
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
    asks: bool,
    client: bool,
}

fn next(l: Look) -> Next {
    if l.game {
        Next::Up
    } else if !l.active {
        Next::Over
    } else if l.client && (l.asks || l.waited < if l.cold { PATIENCE_COLD } else { PATIENCE }) || l.waited < GONE {
        Next::Wait
    } else {
        Next::Direct
    }
}

pub fn galaxy_up(launch: &LaunchService) -> bool {
    launch.program_running(hex_sources::gog::GALAXY)
}

/// Watches a start through Galaxy. `before`: Galaxy's windows from before it, `cold`: Galaxy was not running.
pub fn second_try(launch: Arc<LaunchService>, id: String, direct: LaunchCmd, before: Vec<u64>, cold: bool) {
    let _ = std::thread::Builder::new().name("hex-gog-start".into()).spawn(move || {
        let from = Instant::now();
        loop {
            std::thread::sleep(LOOK);
            let active = launch.is_active(&id);
            let l = Look {
                waited: from.elapsed(),
                cold,
                active,
                game: active && (!launch.game_pids(&id).is_empty() || !launch.prelauncher_pids(&id).is_empty()),
                asks: crate::prompts::open_windows(Source::Gog).iter().any(|w| !before.contains(w)),
                client: galaxy_up(&launch),
            };
            match next(l) {
                Next::Wait => continue,
                Next::Up => return,
                Next::Over => {
                    // given up while Galaxy had its time: the next press does not go the same way
                    NO_ANSWER.fetch_or(l.waited >= GONE, Ordering::Relaxed);
                    return;
                }
                Next::Direct => {
                    NO_ANSWER.store(true, Ordering::Relaxed);
                    let r = launch.run_untracked(&direct);
                    crate::diag::note(&format!(
                        "play {id}: GOG Galaxy did not start it in {} s, its own program instead -> {}",
                        l.waited.as_secs(),
                        r.map(|()| "started".to_string()).unwrap_or_else(|e| format!("failed: {e}"))
                    ));
                    return;
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(secs: u64) -> Look {
        Look { waited: Duration::from_secs(secs), cold: false, active: true, game: false, asks: false, client: true }
    }

    #[test]
    fn never_both_starts() {
        for secs in [2, 30, 39, 41, 61, 290] {
            assert_eq!(next(Look { game: true, ..look(secs) }), Next::Up, "{secs}: the game or its pre-launcher runs");
            assert_eq!(next(Look { game: true, client: false, ..look(secs) }), Next::Up);
            assert_eq!(next(Look { active: false, ..look(secs) }), Next::Over, "{secs}: the user stopped waiting");
            assert_eq!(next(Look { asks: true, ..look(secs) }), Next::Wait, "{secs}: Galaxy asks the user");
        }
    }

    #[test]
    fn the_games_own_program_is_the_second_try() {
        assert_eq!(next(look(38)), Next::Wait);
        assert_eq!(next(look(42)), Next::Direct);
        assert_eq!(next(Look { cold: true, ..look(42) }), Next::Wait, "Galaxy is still starting");
        assert_eq!(next(Look { cold: true, ..look(62) }), Next::Direct);
        assert_eq!(next(Look { client: false, ..look(6) }), Next::Wait, "it may still come up");
        assert_eq!(next(Look { client: false, cold: true, ..look(16) }), Next::Direct, "no Galaxy: nothing else could start the game");
        assert_eq!(next(Look { client: false, asks: true, ..look(16) }), Next::Direct);
    }

    #[test]
    fn own_options_and_other_stores_start_as_before() {
        let game = |s| {
            let mut g = hex_core::ScannedGame::new(s, "1207658924", "G", true);
            g.install_dir = Some(std::env::temp_dir());
            Game::merge(g, &hex_core::UserState::default())
        };
        assert_eq!(through_galaxy(&game(Source::Gog), true), None);
        assert_eq!(through_galaxy(&game(Source::Steam), false), None);
    }
}
