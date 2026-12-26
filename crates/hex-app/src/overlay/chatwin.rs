//! A window of another program beside a running game, a launcher's chat or Discord, and back to the game when it is closed. Hex draws no
//! chat and never sees a message; it opens the program's own link and moves the program's own window.
//!
//! Which window it is, is told by the program ([`who::roles`]) and by what has changed since the press: the one that came to the front, or
//! a new one, or one that was minimised. A window of the game is never moved. What the window measured before is kept in memory only: ends
//! Hex in the meantime, the chat stays where it is.

use crate::prompts::who::{self, Role};
use crate::state::AppState;
use hex_core::{LaunchCmd, Source};
use hex_platform::clientwin::{ClientWindows, Placed};
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

/// A client that has to start first takes its time.
const COMES: Duration = Duration::from_secs(20);
const SEARCH: Duration = Duration::from_millis(300);
/// The chat is there: only the window in front and the windows of one process are looked at.
const STAYS: Duration = Duration::from_millis(700);

/// Only the last press counts.
static PRESS: AtomicU64 = AtomicU64::new(0);
/// The chat that stands beside a game: a second press finds it there, and it still has to go back to its first place.
static BESIDE: Mutex<Option<Placed>> = Mutex::new(None);
/// The window that stands beside a game now: which press opened it, the window, the game's.
static NOW: Mutex<Option<(u64, u64, u64)>> = Mutex::new(None);

#[derive(Debug, PartialEq)]
enum Next {
    Look(Duration),
    /// Nothing is left to do.
    Over,
    /// The chat is closed and something else than the game would have the keyboard.
    Game,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Chat {
    id: u64,
    pid: u32,
    /// It was in front, so the game in front means that the person went back.
    read: bool,
}

/// The program whose window it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whose {
    Store(Source),
    Discord,
    /// Hex's own browser ([`super::web`]), by its number where the system tells one.
    Web(Option<u64>),
}

struct Follow {
    source: Whose,
    game: u64,
    /// Windows of the store that could be seen before the press.
    known: HashSet<u64>,
    until: Instant,
    chat: Option<Chat>,
    was: Option<Placed>,
}

impl Follow {
    fn new(w: &dyn ClientWindows, source: Whose, game: u64, now: Instant) -> Follow {
        Follow { source, game, known: before(w, source), until: now + COMES, chat: None, was: None }
    }

    fn step(&mut self, w: &dyn ClientWindows, now: Instant) -> Next {
        match self.chat {
            None => self.search(w, now),
            Some(c) => self.stay(w, c),
        }
    }

    fn search(&mut self, w: &dyn ClientWindows, now: Instant) -> Next {
        let all = seen(w, self.source);
        let front = w.foreground().map(|f| f.id);
        // Hex's first window may be in front of nothing and is not its browser
        let ours = |id: &u64| matches!(self.source, Whose::Web(_)) && self.known.contains(id);
        let found = all.iter().find(|c| Some(c.id) == front && !ours(&c.id)).or_else(|| all.iter().find(|c| !self.known.contains(&c.id)));
        if let Some(c) = found.filter(|c| c.id != self.game) {
            let web = matches!(self.source, Whose::Web(_));
            // the browser is Hex's own: there is no first place to give back
            self.was = w.place_beside(c.id, self.game, web).filter(|_| !web);
            // refused, it blinks in the taskbar: nothing more is done to get it over the game
            let read = front == Some(c.id) || w.raise(c.id) == hex_platform::clientwin::Raised::Front;
            self.chat = Some(Chat { id: c.id, pid: c.pid, read });
            return Next::Look(STAYS);
        }
        if now >= self.until {
            return Next::Over;
        }
        Next::Look(SEARCH)
    }

    fn stay(&mut self, w: &dyn ClientWindows, c: Chat) -> Next {
        let front = w.foreground().map(|f| f.id);
        let open = w.windows(&[c.pid]).iter().any(|x| x.id == c.id && !x.minimised);
        if !open {
            // somebody who has gone on to another program is left there; Windows gives the keyboard to the store's next window, or to nobody
            let lost = c.read && front.is_none_or(|f| f == 0 || f != self.game && seen(w, self.source).iter().any(|x| x.id == f));
            return if lost { Next::Game } else { Next::Over };
        }
        if front == Some(self.game) && c.read {
            return Next::Over;
        }
        self.chat = Some(Chat { read: c.read || front == Some(c.id), ..c });
        Next::Look(STAYS)
    }
}

/// The program's own windows that can be seen. An installer it has started is none, and a game never is.
fn seen(w: &dyn ClientWindows, source: Whose) -> Vec<hex_platform::clientwin::ClientWindow> {
    let all = w.procs();
    let pids: Vec<u32> = match source {
        Whose::Store(s) => who::roles(s, &all).into_iter().filter(|(_, r)| *r == Role::Client).map(|(p, _)| p).collect(),
        Whose::Discord => all.iter().filter(|p| who::is_discord(p)).map(|p| p.info.pid).collect(),
        Whose::Web(_) => vec![std::process::id()],
    };
    let mut all = w.windows(&pids);
    all.retain(|c| !c.minimised);
    all
}

/// The windows a press does not mean. The browser that is open already is the one that is meant.
fn before(w: &dyn ClientWindows, source: Whose) -> HashSet<u64> {
    let web = if let Whose::Web(n) = source { n } else { None };
    seen(w, source).into_iter().map(|c| c.id).filter(|id| Some(*id) != web).collect()
}

/// Opens this link of the program, and its window beside the game. The link is one of Hex's own, never one that came from outside.
/// `paste`: an invitation is on the clipboard for this very chat, and goes into its line; sending it stays with the person.
pub fn open(app: &AppHandle, id: &str, source: Whose, link: String, paste: bool) -> Result<(), String> {
    beside(app, id, source, paste, |st| match source {
        Whose::Store(_) => st.launch.run_untracked(&LaunchCmd::uri(link)).map(|_| ()).map_err(|e| e.to_string()),
        _ => crate::platform::get().launcher().open_uri(&link).map_err(|e| e.to_string()),
    })
}

/// Whatever window of `source` comes after `start` stands beside the game until it is closed.
pub fn beside(app: &AppHandle, id: &str, source: Whose, paste: bool, start: impl FnOnce(&AppState) -> Result<(), String>) -> Result<(), String> {
    let st = app.state::<AppState>();
    let w = crate::platform::get().client_windows();
    let game = crate::gamereturn::window_of(&st.launch, id).filter(|_| crate::stage::window_ops_allowed());
    let follow = game.map(|g| Follow::new(w, source, g, Instant::now()));
    start(&st)?;
    let Some(mut f) = follow else { return Ok(()) };
    let mine = PRESS.fetch_add(1, Ordering::SeqCst) + 1;
    let (app, id) = (app.clone(), id.to_string());
    std::thread::spawn(move || {
        let st = app.state::<AppState>();
        let w = crate::platform::get().client_windows();
        // the chat needs a moment before its line takes keys
        let mut paste = if paste { 3 } else { 0 };
        let end = loop {
            if paste > 0 && f.chat.is_some() {
                paste -= 1;
                if paste == 0 && f.chat.map(|c| c.id) == w.foreground().map(|x| x.id) {
                    crate::platform::get().overlay().press_paste();
                }
            }
            match f.step(w, Instant::now()) {
                Next::Look(t) => std::thread::sleep(t),
                end => break end,
            }
            if let Some(old) = f.was.take().and_then(remember) {
                w.put_back(&old);
            }
            if PRESS.load(Ordering::SeqCst) != mine {
                return; // the next press goes on with the same window
            }
            *now() = f.chat.map(|c| (mine, c.id, f.game));
            if !st.launch.is_active(&id) {
                break Next::Over;
            }
        };
        now().take_if(|n| n.0 == mine);
        if let Some(p) = BESIDE.lock().unwrap_or_else(PoisonError::into_inner).take() {
            w.put_back(&p);
        }
        if end == Next::Game && st.launch.is_active(&id) {
            let there = crate::gamereturn::switch(w, f.game, crate::gamereturn::ACCEPT);
            crate::diag::note(&format!("the chat over {id} is closed, the game is in front again: {there}"));
        }
    });
    Ok(())
}

fn now() -> std::sync::MutexGuard<'static, Option<(u64, u64, u64)>> {
    NOW.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The buttons that open the overlay were pressed and the game is not in front: from a window Hex has put beside it they lead back.
/// From any other program they do nothing.
pub fn home(app: &AppHandle, id: &str) {
    let w = crate::platform::get().client_windows();
    let front = w.foreground().map(|f| f.id);
    let Some((_, _, game)) = now().filter(|n| Some(n.1) == front) else { return };
    if super::web::is_in_front(app) {
        super::web::close(app);
    }
    let there = crate::gamereturn::switch(w, game, crate::gamereturn::ACCEPT);
    crate::diag::note(&format!("called beside {id}: the game is in front again: {there}"));
}

/// The first place counts: a second press finds the chat where the first one has put it. Another window that stood there is given back.
fn remember(p: Placed) -> Option<Placed> {
    let mut b = BESIDE.lock().unwrap_or_else(PoisonError::into_inner);
    if b.as_ref().is_some_and(|old| old.id == p.id) {
        return None;
    }
    b.replace(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_platform::clientwin::{ClientProc, ClientWindow, FakeWindows, Front};
    use hex_platform::ProcInfo;

    const GAME: u64 = 1;
    const STEAM: Whose = Whose::Store(Source::Steam);
    fn win(id: u64, pid: u32) -> ClientWindow {
        ClientWindow { id, pid, width: 800, height: 600, cover: 0.3, minimised: false }
    }
    fn desk() -> FakeWindows {
        let d = FakeWindows::default();
        let proc =
            |pid, image: &str| ClientProc { info: ProcInfo { pid, name: image.rsplit('/').next().unwrap().into(), image: Some(image.into()) }, parent: 0 };
        {
            let mut s = d.state();
            s.procs = vec![proc(10, "C:/Games/thing.exe"), proc(20, "C:/Program Files (x86)/Steam/bin/cef/cef.win7x64/steamwebhelper.exe")];
            s.procs.push(proc(21, "C:/Program Files (x86)/Steam/steam.exe"));
            s.windows = vec![win(GAME, 10), win(2, 20)];
            s.front = Some(Front { id: GAME, pid: 10 });
        }
        d
    }
    fn moved(d: &FakeWindows) -> (Vec<u64>, Vec<u64>) {
        let s = d.state();
        (s.placed.clone(), s.raised.clone())
    }
    fn front(d: &FakeWindows, id: u64, pid: u32) {
        d.state().front = Some(Front { id, pid });
    }

    #[test]
    fn a_new_chat_stands_beside_the_game_until_it_is_closed() {
        let (d, t) = (desk(), Instant::now());
        let mut f = Follow::new(&d, STEAM, GAME, t);
        assert_eq!(f.step(&d, t), Next::Look(SEARCH), "Steam's window that was there before is not the chat");
        d.state().windows.insert(0, win(3, 20));
        assert_eq!(f.step(&d, t), Next::Look(STAYS));
        assert_eq!(moved(&d), (vec![3], vec![3]));
        assert_eq!(f.step(&d, t), Next::Look(STAYS));
        d.state().windows.retain(|w| w.id != 3);
        front(&d, 2, 20);
        assert_eq!(f.step(&d, t), Next::Game, "Windows gave the keyboard to Steam's next window");
        assert_eq!(moved(&d), (vec![3], vec![3]), "the game's window is never moved");
    }

    #[test]
    fn discord_comes_beside_the_game_as_well() {
        let (d, t) = (desk(), Instant::now());
        let image = "C:/Users/x/AppData/Local/Discord/app-1.0.9/Discord.exe";
        let discord = ClientProc { info: ProcInfo { pid: 30, name: "Discord.exe".into(), image: Some(image.into()) }, parent: 0 };
        d.state().procs.push(discord);
        let mut f = Follow::new(&d, Whose::Discord, GAME, t);
        d.state().windows.push(win(5, 30));
        assert_eq!(f.step(&d, t), Next::Look(STAYS));
        assert_eq!(moved(&d), (vec![5], vec![5]), "and Steam's window stays where it is");
    }

    #[test]
    fn the_browser_is_neither_the_first_window_of_hex_nor_moved_back() {
        let (d, t, me) = (desk(), Instant::now(), std::process::id());
        d.state().windows.push(win(6, me));
        let mut f = Follow::new(&d, Whose::Web(None), GAME, t);
        front(&d, 6, me);
        assert_eq!(f.step(&d, t), Next::Look(SEARCH), "the first window of Hex");
        d.state().windows.push(win(7, me));
        assert_eq!(f.step(&d, t), Next::Look(STAYS));
        assert_eq!((moved(&d), f.was), ((vec![7], vec![7]), None));
        f.step(&d, t);
        d.state().windows.retain(|w| w.id != 7);
        front(&d, 6, me);
        assert_eq!(f.step(&d, t), Next::Game, "the system went on to Hex, and the person wants the game");
        // open already: the same press finds it
        d.state().windows.push(win(7, me));
        let mut f = Follow::new(&d, Whose::Web(Some(7)), GAME, t);
        assert_eq!(f.step(&d, t), Next::Look(STAYS));
    }

    #[test]
    fn a_chat_that_was_open_comes_to_the_front() {
        let (d, t) = (desk(), Instant::now());
        let mut f = Follow::new(&d, STEAM, GAME, t);
        front(&d, 2, 20);
        assert_eq!(f.step(&d, t), Next::Look(STAYS));
        assert_eq!(moved(&d), (vec![2], vec![]), "it is in front already");
        front(&d, GAME, 10);
        assert_eq!(f.step(&d, t), Next::Over, "the person has gone back to the game");
    }

    #[test]
    fn somebody_who_went_on_to_another_program_is_left_there() {
        let (d, t) = (desk(), Instant::now());
        let mut f = Follow::new(&d, STEAM, GAME, t);
        front(&d, 2, 20);
        f.step(&d, t);
        front(&d, 9, 90);
        assert_eq!(f.step(&d, t), Next::Look(STAYS));
        d.state().windows.retain(|w| w.id != 2);
        assert_eq!(f.step(&d, t), Next::Over);
    }

    #[test]
    fn a_refused_chat_is_no_chat_that_was_read_and_nothing_is_waited_for_too_long() {
        let (d, t) = (desk(), Instant::now());
        let mut f = Follow::new(&d, STEAM, GAME, t);
        d.state().refuse = true;
        d.state().windows.push(win(3, 20));
        assert_eq!(f.step(&d, t), Next::Look(STAYS));
        assert_eq!(f.step(&d, t), Next::Look(STAYS), "the game is still in front: it blinks and waits for a click");
        d.state().windows.retain(|w| w.id != 3);
        assert_eq!(f.step(&d, t), Next::Over);
        let mut f = Follow::new(&d, STEAM, GAME, t);
        assert_eq!(f.step(&d, t + COMES), Next::Over, "Steam has shown nothing");
    }

    #[test]
    fn a_second_press_does_not_forget_the_first_place() {
        let at = |id, x| Placed { id, was: [x, 0, 5, 5] };
        assert_eq!((remember(at(3, 1)), remember(at(3, 99))), (None, None));
        assert_eq!(remember(at(4, 7)), Some(at(3, 1)));
        assert_eq!(BESIDE.lock().unwrap().take(), Some(at(4, 7)));
    }
}
