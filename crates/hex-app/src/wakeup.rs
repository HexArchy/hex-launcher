//! The first start of the day: Steam and the Riot Client open their big window when a start link has to start them. So a client that is
//! not running is started in its own tray mode first, and the game is asked for when it is up, or after twenty seconds in any case.
//! None of the client's settings is changed. Epic is left out: its program says "deep link needs the window; ending the hidden start",
//! so a start link brings the window up again.

use crate::state::AppState;
use hex_core::{Game, LaunchCmd, Source};
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

const MOST: Duration = Duration::from_secs(20);
/// A client that is up but does not say that it is signed in.
const LONG_UP: Duration = Duration::from_secs(8);
/// It takes links a moment after its process is there.
const SETTLE: Duration = Duration::from_millis(1500);
const LOOK: Duration = Duration::from_millis(200);
/// So long Steam may take to see that a game has ended. The page gives up a little later.
const STEAM_NOTICES: Duration = Duration::from_secs(6);
/// What `play` answers when the user left the launch screen meanwhile.
pub const CANCELLED: &str = "cancelled";

struct Now {
    id: String,
    source: Source,
    cancelled: bool,
}
static NOW: Mutex<Option<Now>> = Mutex::new(None);

fn now<T>(f: impl FnOnce(&mut Option<Now>) -> T) -> T {
    f(&mut NOW.lock().unwrap_or_else(PoisonError::into_inner))
}

/// The client that is being woken for this game.
pub fn waking(id: &str) -> Option<Source> {
    now(|n| n.as_ref().filter(|n| n.id == id).map(|n| n.source))
}

/// The user does not wait for it any more: the game is not started. The client stays in the tray.
pub fn cancel() {
    now(|n| {
        if let Some(n) = n {
            n.cancelled = true;
        }
    });
}

/// The user does not wait for this start any more: the client is not asked for the game again. If it still comes, it is followed as ever.
#[tauri::command]
pub fn launch_give_up(state: tauri::State<'_, AppState>, id: String) {
    state.launch.give_up(&id);
    crate::diag::note(&format!("play {id}: the user stopped waiting"));
}

/// Play was pressed while Hex still waits whether the last run of this game is really over. True: it is, and that run has been ended now.
/// False: nothing was ended (the way it always was). `waiting`: that last run never came and the user gave it up, so it ends as well when
/// nothing of the game runs, and the store is asked once more.
#[tauri::command(async)]
pub fn game_end_now(app: AppHandle, id: String, waiting: Option<bool>) -> bool {
    let launch = app.state::<AppState>().launch.clone();
    if waiting == Some(true) {
        launch.give_up(&id);
    }
    let steam = id.strip_prefix("steam:").and_then(|n| n.parse::<u32>().ok()).filter(|_| !launch.is_away(&id));
    if let Some(appid) = steam.filter(|_| launch.is_active(&id)) {
        // Steam takes a moment to notice it too, and refuses a start as long as it says that the game runs
        let gone = || launch.game_pids(&id).is_empty();
        if !steam_let_go(STEAM_NOTICES, || crate::steamswitch::steam_running_app(&app) == appid, gone) {
            return false;
        }
    }
    let kept = crate::sysmod::keep_display_for_next(&id);
    let ended = launch.end_now(&id);
    if kept && !ended {
        crate::sysmod::keep_display_no_more(&id);
    }
    crate::diag::note(&format!("play {id} again: the last run {}", if ended { "is over" } else { "goes on" }));
    ended
}

/// Waits until Steam does not say any more that the game runs. False: it still does, or the game is there again.
fn steam_let_go(most: Duration, says: impl Fn() -> bool, gone: impl Fn() -> bool) -> bool {
    let t0 = Instant::now();
    while says() {
        if t0.elapsed() >= most || !gone() {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Up {
    No,
    Running,
    SignedIn,
}

#[derive(Debug, PartialEq)]
enum Step {
    Wait,
    Start,
    Leave,
}

struct Wait {
    t0: Instant,
    up_since: Option<Instant>,
}

impl Wait {
    fn step(&mut self, at: Instant, up: Up, cancelled: bool) -> Step {
        if cancelled {
            return Step::Leave;
        }
        let here = match up {
            Up::No => {
                self.up_since = None;
                None
            }
            _ => Some(at.duration_since(*self.up_since.get_or_insert(at))),
        };
        let ready = here.is_some_and(|d| d >= if up == Up::SignedIn { SETTLE } else { LONG_UP });
        if ready || at.duration_since(self.t0) >= MOST {
            Step::Start
        } else {
            Step::Wait
        }
    }
}

/// Which client this command would have to start. A game's own exe starts without one.
fn client_of(cmd: &LaunchCmd) -> Option<Source> {
    match cmd {
        LaunchCmd::Uri { uri } => uri.to_ascii_lowercase().starts_with("steam://").then_some(Source::Steam),
        LaunchCmd::Exe { exe, .. } => {
            let name = exe.rsplit(['\\', '/']).next().unwrap_or("").to_ascii_lowercase();
            match name.as_str() {
                "steam.exe" => Some(Source::Steam),
                "riotclientservices.exe" | "riotclientservices" => Some(Source::Riot),
                _ => None,
            }
        }
    }
}

/// Starts the client in the tray and says how to see that it is up. `None`: it runs already, or would show its window anyway.
fn start(state: &AppState, s: Source, cmd: &LaunchCmd) -> Option<Box<dyn Fn() -> Up>> {
    match (s, cmd) {
        (Source::Steam, _) => {
            let c = crate::steamswitch::client();
            let root = hex_store::steamart::steam_root_from(&state.sources)?;
            // without a remembered account Steam asks for the sign-in, which nobody should wait for unseen
            if c.running(&root) || c.is_our_host() || c.auto_login(&root).is_none_or(|a| a.is_empty()) {
                return None;
            }
            // not while Hex itself closes and starts it for something else
            let _only = crate::steamswitch::only_one().ok()?;
            c.start(&root, true).ok()?;
            Some(Box::new(move || steam_up(c, &root)))
        }
        (Source::Riot, LaunchCmd::Exe { exe, .. }) if !hex_sources::riot::client_running() => {
            state.launch.run_untracked(&LaunchCmd::exe(exe.clone(), vec!["--launch-background-mode".into()])).ok()?;
            Some(Box::new(|| if hex_sources::riot::client_running() { Up::SignedIn } else { Up::No }))
        }
        _ => None,
    }
}

fn steam_up(c: &dyn hex_platform::SteamClient, root: &Path) -> Up {
    match (c.running(root), c.active_user(root)) {
        (false, _) => Up::No,
        (true, 0) => Up::Running,
        _ => Up::SignedIn,
    }
}

/// Ends the entry whatever happens.
struct Entry;
impl Drop for Entry {
    fn drop(&mut self) {
        now(|n| *n = None);
    }
}

/// Before a game is started. `Err`: the user left meanwhile.
pub fn before(state: &AppState, game: &Game, cmd: &LaunchCmd) -> Result<(), String> {
    if cfg!(test) || crate::devenv::is_set("HEX_DRY_RUN") {
        return Ok(());
    }
    let Some(source) = client_of(cmd) else { return Ok(()) };
    let mine = now(|n| {
        let free = n.is_none();
        if free {
            *n = Some(Now { id: game.id.clone(), source, cancelled: false });
        }
        free
    });
    if !mine {
        return Ok(());
    }
    let _entry = Entry;
    let Some(up) = start(state, source, cmd) else { return Ok(()) };
    let mut w = Wait { t0: Instant::now(), up_since: None };
    let left = loop {
        std::thread::sleep(LOOK);
        match w.step(Instant::now(), up(), now(|n| n.as_ref().is_none_or(|n| n.cancelled))) {
            Step::Wait => {}
            Step::Start => break false,
            Step::Leave => break true,
        }
    };
    let what = if left { "the user left" } else { "goes on" };
    crate::diag::note(&format!("play {}: {} woken in the tray, {what} after {} ms", game.id, source.as_str(), w.t0.elapsed().as_millis()));
    after(left, || crate::family::may_start(&game.id), crate::saves::blocks_play)
}

/// What `play` asked before the wait is asked again: in twenty seconds a child's time can end, the profile change or a restore of saves begin.
fn after(left: bool, may: impl FnOnce() -> Result<(), String>, saves: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    if left {
        return Err(CANCELLED.into());
    }
    may()?;
    saves()
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_platform::steam::{FakeState, FakeSteam};

    #[test]
    fn a_new_start_waits_until_steam_let_the_game_go() {
        use std::cell::Cell;
        let looks = Cell::new(0);
        let says = |until: i32| {
            looks.set(looks.get() + 1);
            looks.get() < until
        };
        assert!(steam_let_go(Duration::from_secs(5), || says(3), || true) && looks.get() == 3);
        assert!(!steam_let_go(Duration::from_millis(150), || true, || true), "it never does");
        assert!(!steam_let_go(Duration::from_secs(5), || true, || false), "the game started itself again");
        assert!(steam_let_go(Duration::ZERO, || false, || true));
    }

    #[test]
    fn it_waits_for_the_client_and_never_longer_than_twenty_seconds() {
        let t0 = Instant::now();
        let at = |ms| t0 + Duration::from_millis(ms);
        let wait = || Wait { t0, up_since: None };
        let mut w = wait();
        assert_eq!(w.step(at(200), Up::No, false), Step::Wait);
        assert_eq!(w.step(at(3000), Up::SignedIn, false), Step::Wait, "its window for links is not there yet");
        assert_eq!(w.step(at(4500), Up::SignedIn, false), Step::Start);
        let mut w = wait();
        assert_eq!(w.step(at(2000), Up::Running, false), Step::Wait, "still signing in");
        assert_eq!(w.step(at(9000), Up::Running, false), Step::Wait);
        assert_eq!(w.step(at(10_000), Up::Running, false), Step::Start, "it does not say");
        // it closes and starts again for its update
        let mut w = wait();
        w.step(at(2000), Up::SignedIn, false);
        w.step(at(2500), Up::No, false);
        assert_eq!(w.step(at(9000), Up::SignedIn, false), Step::Wait);
        assert_eq!(w.step(at(20_000), Up::No, false), Step::Start, "then as it was before");
        assert_eq!(wait().step(at(1000), Up::SignedIn, true), Step::Leave);
    }

    #[test]
    fn what_changed_during_the_wait_counts() {
        let no = |s: &'static str| move || Err::<(), String>(s.into());
        let yes = || Ok(());
        assert_eq!(after(true, yes, yes), Err(CANCELLED.into()));
        assert_eq!(after(false, no("time is over"), yes), Err("time is over".into()));
        assert_eq!(after(false, yes, no("saves are being restored")), Err("saves are being restored".into()));
        assert_eq!(after(false, yes, yes), Ok(()));
    }

    #[test]
    fn only_steam_and_riot_are_woken() {
        let exe = |p: &str| client_of(&LaunchCmd::exe(p, vec![]));
        assert_eq!(client_of(&LaunchCmd::uri("steam://rungameid/570")), Some(Source::Steam));
        assert_eq!(exe(r"C:\Riot Games\Riot Client\RiotClientServices.exe"), Some(Source::Riot));
        assert_eq!(client_of(&LaunchCmd::uri("com.epicgames.launcher://apps/x?action=launch&silent=true")), None);
        assert_eq!(exe(r"D:\Games\Hades\Hades.exe"), None, "the game's own file");
    }

    #[test]
    fn leaving_the_launch_screen_ends_the_wait() {
        let root = Path::new("x");
        let s = FakeSteam::new(FakeState { up: true, user: 0, ..Default::default() });
        assert_eq!(steam_up(&s, root), Up::Running);
        assert_eq!(steam_up(&FakeSteam::new(FakeState { up: true, user: 7, ..Default::default() }), root), Up::SignedIn);
        assert_eq!(steam_up(&FakeSteam::default(), root), Up::No);
        now(|n| *n = Some(Now { id: "steam:1".into(), source: Source::Steam, cancelled: false }));
        assert_eq!((waking("steam:1"), waking("steam:2")), (Some(Source::Steam), None));
        cancel();
        assert!(now(|n| n.as_ref().is_some_and(|n| n.cancelled)));
        drop(Entry);
        assert_eq!(waking("steam:1"), None);
        cancel();
    }
}
