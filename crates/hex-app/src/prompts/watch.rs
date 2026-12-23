//! One store that may ask the user something: from what is on the desktop to what Hex does. Pure, so every case is a test; the
//! thread in `mod.rs` looks and acts.
//!
//! - A window of the client (or of an installer it started) that was not there before is a question. When the client only shows its
//!   main window (Epic, GOG and others ask inside it), that window is.
//! - It is brought forward once, and only while Hex is in front and no game runs. Otherwise the user is only told.
//! - When it closes, Hex waits a moment for a second question and comes back to the front.
//! - The system's permission prompt is only noticed: nothing is raised over it.

use super::who::Role;
use hex_core::Source;
use hex_platform::clientwin::ClientWindow;
use serde::Serialize;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// What Hex asked the store for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Install,
    /// A download runs and may bring up something. Only a new window counts.
    Download,
    Uninstall,
    Verify,
    /// The user wants to see the client: it is brought up, there is nothing to wait for.
    Open,
    /// The user writes to a friend in the client's own window: it is brought up and Hex comes back afterwards. No question.
    Chat,
    /// A game was started and the launch screen gave up.
    Play,
    /// Hex closed the client and started it again in the tray.
    Restart,
}

/// What is asked, as far as Hex can tell without looking into the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Agreement,
    Install,
    Uninstall,
    SignIn,
    Cloud,
    LaunchChoice,
    Arguments,
    Installer,
    /// Windows' own permission prompt.
    Admin,
    Window,
    /// The store has shown nothing at all; its client can be opened.
    Silent,
}

impl Kind {
    /// The name on the wire.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Agreement => "agreement",
            Kind::Install => "install",
            Kind::Uninstall => "uninstall",
            Kind::SignIn => "signIn",
            Kind::Cloud => "cloud",
            Kind::LaunchChoice => "launchChoice",
            Kind::Arguments => "arguments",
            Kind::Installer => "installer",
            Kind::Admin => "admin",
            Kind::Window => "window",
            Kind::Silent => "silent",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Ask {
    pub source: Source,
    pub game: Option<String>,
    pub title: Option<String>,
    pub why: Why,
    /// Known beforehand (Steam's own list says the game has an agreement).
    pub kind: Option<Kind>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Before {
    Hex,
    /// A window of the store.
    Store(u64),
    /// The user is somewhere else.
    Other,
    Nothing,
}

pub struct Look<'a> {
    pub now: Instant,
    /// Front to back.
    pub windows: &'a [(ClientWindow, Role)],
    pub front: Before,
    /// A game runs, or the launch screen is up.
    pub game: bool,
    pub permission: bool,
    /// The client's process is there.
    pub client: bool,
    /// The store downloads or installs this game: the question about it has been answered.
    pub working: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Do {
    Raise(u64),
    /// Hex to the front again.
    Return,
    /// The user is elsewhere: tell, take nothing.
    Tell,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Done,
    /// The client ended with the question open.
    Died,
}

/// A splash or a "one moment" box is gone sooner.
const HOLD: Duration = Duration::from_millis(600);
/// Installers show a progress box for a few seconds and close it themselves.
const HOLD_INSTALLER: Duration = Duration::from_secs(3);
/// While nothing was asked for, the window has to stay under Hex this long.
const HOLD_UNASKED: Duration = Duration::from_millis(1500);
/// No new window by then: the client asks inside its main window.
const MAIN_AFTER: Duration = Duration::from_millis(2500);
/// A second question comes right after the first.
const SETTLE: Duration = Duration::from_millis(700);
const QUIET: Duration = Duration::from_secs(15);
/// The client has to start (and perhaps update itself) first.
const COLD: Duration = Duration::from_secs(75);
const SILENT_AFTER: Duration = Duration::from_secs(20);
const SILENT_FOR: Duration = Duration::from_secs(300);

struct Current {
    id: u64,
    role: Role,
    /// The client's main window: it stays when the question is answered.
    main: bool,
    raised: bool,
    visited: bool,
    /// Off the screen since then, though the user is still with the store (only where that tells nothing by itself).
    away: Option<Instant>,
}

impl Current {
    fn new(id: u64, role: Role, main: bool) -> Current {
        Current { id, role, main, raised: false, visited: false, away: None }
    }

    /// Where a closed window the client keeps looks like one on another Space: it was seen, it is off the screen, and the user has not
    /// gone anywhere else.
    fn put_away(&mut self, l: &Look) -> bool {
        let off = l.windows.iter().any(|(w, _)| w.id == self.id && w.minimised);
        self.visited |= !off && matches!(l.front, Before::Store(_));
        if !(self.visited && off && matches!(l.front, Before::Store(_) | Before::Nothing)) {
            self.away = None;
            return false;
        }
        l.now.duration_since(*self.away.get_or_insert(l.now)) >= HOLD
    }
}

pub struct Watch {
    pub ask: Ask,
    t0: Instant,
    /// Windows from before, and whether they were minimised.
    before: HashMap<u64, bool>,
    was_up: bool,
    first_seen: HashMap<u64, Instant>,
    current: Option<Current>,
    closed: Option<Instant>,
    back: bool,
    told: bool,
    permission: bool,
    working: bool,
    /// The system tells a minimised window from one that is only elsewhere. Without that only windows with a new id are questions:
    /// on macOS a window on another Space, or one the client closed and kept, looks the same.
    pub exact: bool,
    end: Option<End>,
}

impl Watch {
    /// `now_open`: the store's windows before Hex asked it for anything.
    pub fn new(ask: Ask, now_open: &[(ClientWindow, Role)], client_up: bool, now: Instant) -> Watch {
        Watch {
            ask,
            t0: now,
            before: now_open.iter().map(|(w, _)| (w.id, w.minimised)).collect(),
            was_up: client_up,
            first_seen: HashMap::new(),
            current: None,
            closed: None,
            back: false,
            told: false,
            permission: false,
            working: false,
            exact: true,
            end: None,
        }
    }

    pub fn end(&self) -> Option<End> {
        self.end
    }

    /// The window the user has to answer in.
    pub fn window(&self) -> Option<u64> {
        self.current.as_ref().map(|c| c.id)
    }

    /// `None`: nothing is asked.
    pub fn kind(&self, now: Instant, signed_out: bool) -> Option<Kind> {
        if self.end.is_some() {
            return None;
        }
        if self.permission {
            return Some(Kind::Admin);
        }
        if matches!(self.ask.why, Why::Open | Why::Chat) {
            return None;
        }
        match &self.current {
            Some(c) if c.role == Role::Installer => Some(Kind::Installer),
            Some(_) if signed_out => Some(Kind::SignIn),
            Some(_) => Some(self.ask.kind.unwrap_or(match self.ask.why {
                Why::Install => Kind::Install,
                Why::Uninstall => Kind::Uninstall,
                _ => Kind::Window,
            })),
            None => (self.silent(now)).then_some(Kind::Silent),
        }
    }

    fn silent(&self, now: Instant) -> bool {
        let wait = if self.was_up { SILENT_AFTER } else { COLD };
        self.ask.why == Why::Install && self.closed.is_none() && !self.working && now.duration_since(self.t0) >= wait
    }

    fn pick(&mut self, l: &Look) -> Option<Current> {
        for (w, role) in l.windows {
            let known = self.before.get(&w.id);
            // minimised before and shown now: the client brought it up
            let new = known.is_none_or(|was_minimised| self.exact && *was_minimised && !w.minimised);
            if !new {
                continue;
            }
            let since = *self.first_seen.entry(w.id).or_insert(l.now);
            let unasked = self.ask.why == Why::Download && *role == Role::Client;
            if unasked && l.front != Before::Hex {
                // the user opened the client: it is no question. One that comes up under Hex is
                self.first_seen.remove(&w.id);
                if l.front == Before::Store(w.id) {
                    self.before.insert(w.id, false);
                }
                continue;
            }
            let hold = match role {
                Role::Installer => HOLD_INSTALLER,
                Role::Client if unasked => HOLD_UNASKED,
                Role::Client => HOLD,
            };
            if l.now.duration_since(since) >= hold {
                return Some(Current::new(w.id, *role, false));
            }
        }
        let asks_inside = matches!(self.ask.why, Why::Install | Why::Uninstall | Why::Verify | Why::Open | Why::Chat | Why::Play);
        if asks_inside && !l.working && self.closed.is_none() && l.now.duration_since(self.t0) >= MAIN_AFTER {
            let area = |w: &ClientWindow| i64::from(w.width) * i64::from(w.height);
            let mut clients = l.windows.iter().filter(|(_, r)| *r == Role::Client);
            // the client puts an open chat before its other windows by itself
            let main = match self.ask.why {
                Why::Chat => clients.clone().find(|(w, _)| !w.minimised).or_else(|| clients.next()),
                _ => clients.filter(|(w, _)| self.before.contains_key(&w.id)).max_by_key(|(w, _)| area(w)),
            };
            return main.map(|(w, _)| Current::new(w.id, Role::Client, true));
        }
        None
    }

    pub fn step(&mut self, l: &Look) -> Vec<Do> {
        let mut out = Vec::new();
        if self.end.is_some() {
            return out;
        }
        if matches!(self.ask.why, Why::Play | Why::Chat) && l.game {
            self.end = Some(End::Done);
            return out;
        }
        self.working = l.working;
        if l.permission {
            if !std::mem::replace(&mut self.permission, true) && l.front == Before::Other {
                out.push(Do::Tell);
            }
            return out;
        }
        if std::mem::take(&mut self.permission) {
            self.closed = Some(l.now);
            self.back = true;
        }
        if let Some(c) = &mut self.current {
            let chat = self.ask.why == Why::Chat;
            // a chat put away is over as well
            let there = l.windows.iter().any(|(w, _)| w.id == c.id && !(chat && self.exact && c.visited && w.minimised)) && (self.exact || !c.put_away(l));
            if !there && c.role == Role::Client && !l.client {
                self.end = Some(End::Died);
                if !l.game && l.front != Before::Other {
                    out.push(Do::Return);
                }
                return out;
            }
            c.visited |= l.front == Before::Store(c.id);
            if chat && c.visited && l.front == Before::Hex {
                self.end = Some(End::Done);
                return out;
            }
            let begun = l.working && matches!(self.ask.why, Why::Install) && c.role == Role::Client && (c.main || !there);
            // in the main window only the user knows when they are done: coming back to Hex says so. An install is known by its download
            let left = c.main && c.visited && l.front == Before::Hex && self.ask.why != Why::Install;
            if !there || begun || left {
                // an answered window that stays open is no new question
                self.before.insert(c.id, false);
                self.current = None;
                self.closed = Some(l.now);
                self.back = !left;
                self.told = false;
            }
        }
        if self.current.is_none() {
            self.current = self.pick(l);
        }
        if let Some(c) = &mut self.current {
            self.back = false;
            if l.front == Before::Store(c.id) {
                c.raised = true;
            } else if l.game || l.front == Before::Other {
                if !c.raised && self.ask.why != Why::Chat && !std::mem::replace(&mut self.told, true) {
                    out.push(Do::Tell);
                }
            } else if !c.raised {
                c.raised = true;
                out.push(Do::Raise(c.id));
            }
            if self.ask.why == Why::Open && c.raised {
                self.end = Some(End::Done);
            }
            return out;
        }
        if self.back && self.closed.is_some_and(|t| l.now.duration_since(t) >= SETTLE) {
            self.back = false;
            if !l.game && l.front != Before::Hex && l.front != Before::Other {
                out.push(Do::Return);
            }
            if self.ask.why == Why::Chat {
                self.end = Some(End::Done);
                return out;
            }
        }
        let since = l.now.duration_since(self.closed.unwrap_or(self.t0));
        let wait = match (self.silent(l.now), self.was_up || self.closed.is_some()) {
            (true, _) => SILENT_FOR,
            (_, true) if self.ask.why == Why::Install && self.closed.is_none() && !l.working => SILENT_AFTER + QUIET,
            // it closes and starts again first
            (_, true) if self.ask.why == Why::Restart && self.closed.is_none() => COLD,
            (_, true) => QUIET,
            _ => COLD + QUIET,
        };
        // a download that goes on may still ask (an agreement, a missing component)
        if since >= wait && !(l.working && matches!(self.ask.why, Why::Install | Why::Download)) {
            self.end = Some(End::Done);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Desk {
        t: Instant,
        windows: Vec<(ClientWindow, Role)>,
        front: Before,
        game: bool,
        permission: bool,
        client: bool,
        working: bool,
        w: Watch,
    }

    fn win(id: u64, big: bool) -> ClientWindow {
        let (width, height, cover) = if big { (1400, 900, 0.6) } else { (520, 420, 0.1) };
        ClientWindow { id, pid: 1, width, height, cover, minimised: false }
    }

    impl Desk {
        fn new(why: Why, open: &[u64]) -> Desk {
            let windows: Vec<_> = open.iter().map(|i| (win(*i, true), Role::Client)).collect();
            let ask = Ask { source: Source::Steam, game: Some("steam:1".into()), title: None, why, kind: None };
            let t = Instant::now();
            let w = Watch::new(ask, &windows, true, t);
            Desk { t, windows, front: Before::Hex, game: false, permission: false, client: true, working: false, w }
        }
        /// Runs for a while, as the thread does; a raised window gets the front.
        fn run(&mut self, ms: u64) -> Vec<Do> {
            let mut all = Vec::new();
            for _ in 0..ms / 100 {
                self.t += Duration::from_millis(100);
                let l = Look {
                    now: self.t,
                    windows: &self.windows,
                    front: self.front,
                    game: self.game,
                    permission: self.permission,
                    client: self.client,
                    working: self.working,
                };
                for d in self.w.step(&l) {
                    match d {
                        Do::Raise(id) => self.front = Before::Store(id),
                        Do::Return => self.front = Before::Hex,
                        Do::Tell => {}
                    }
                    all.push(d);
                }
            }
            all
        }
        fn open(&mut self, id: u64, role: Role) {
            self.windows.insert(0, (win(id, false), role));
        }
        fn close(&mut self, id: u64) {
            self.windows.retain(|(w, _)| w.id != id);
            if self.front == Before::Store(id) {
                self.front = Before::Nothing;
            }
        }
        fn kind(&self) -> Option<Kind> {
            self.w.kind(self.t, false)
        }
    }

    #[test]
    fn an_agreement_during_an_install_comes_forward_and_hex_returns() {
        let mut d = Desk::new(Why::Install, &[1]);
        d.w.ask.kind = Some(Kind::Agreement);
        assert_eq!(d.run(300), []);
        d.open(2, Role::Client);
        assert_eq!(d.run(1000), [Do::Raise(2)]);
        assert_eq!((d.kind(), d.w.window()), (Some(Kind::Agreement), Some(2)));
        // it waits as long as the user reads
        assert_eq!(d.run(600_000), []);
        d.close(2);
        assert_eq!(d.run(500), [], "a second question may follow");
        assert_eq!(d.run(500), [Do::Return]);
        assert_eq!(d.kind(), None);
        d.working = true;
        d.run(20_000);
        assert_eq!(d.w.end(), None, "the download may still ask");
        d.working = false;
        d.run(20_000);
        assert_eq!(d.w.end(), Some(End::Done));
    }

    #[test]
    fn two_questions_in_a_row_do_not_flicker() {
        let mut d = Desk::new(Why::Install, &[]);
        d.open(2, Role::Client);
        d.run(1000);
        d.close(2);
        d.open(3, Role::Client);
        assert_eq!(d.run(2000), [Do::Raise(3)]);
        d.close(3);
        assert_eq!(d.run(1000), [Do::Return]);
    }

    #[test]
    fn a_splash_is_no_question() {
        let mut d = Desk::new(Why::Install, &[]);
        d.open(2, Role::Client);
        d.run(400);
        d.close(2);
        assert_eq!(d.run(1000), []);
        assert_eq!(d.kind(), None);
        // the same for an installer's progress box
        d.open(3, Role::Installer);
        assert_eq!(d.run(2500), []);
        d.close(3);
        d.open(4, Role::Installer);
        assert_eq!(d.run(4000), [Do::Raise(4)]);
        assert_eq!(d.kind(), Some(Kind::Installer));
    }

    #[test]
    fn a_client_that_asks_in_its_main_window() {
        let mut d = Desk::new(Why::Install, &[1]);
        assert_eq!(d.run(2000), []);
        assert_eq!(d.run(1000), [Do::Raise(1)]);
        // back in Hex without an answer: it stays asked, and the window is not pushed again
        d.front = Before::Hex;
        assert_eq!(d.run(60_000), []);
        assert_eq!(d.kind(), Some(Kind::Install));
        d.front = Before::Store(1);
        d.working = true;
        assert_eq!(d.run(1000), [Do::Return]);
        assert_eq!(d.kind(), None);
        assert_eq!(d.run(5000), [], "the open main window is not a new question");
        // verifying: coming back is the answer
        let mut d = Desk::new(Why::Verify, &[1]);
        d.run(3000);
        d.front = Before::Hex;
        assert_eq!(d.run(1000), []);
        assert_eq!(d.kind(), None);
    }

    #[test]
    fn nothing_is_raised_over_a_game_or_another_program() {
        for game in [true, false] {
            let mut d = Desk::new(Why::Install, &[]);
            d.game = game;
            d.front = Before::Other;
            d.open(2, Role::Client);
            assert_eq!(d.run(10_000), [Do::Tell], "told once");
            assert_eq!(d.kind(), Some(Kind::Install));
            // the user is back in Hex
            (d.game, d.front) = (false, Before::Hex);
            assert_eq!(d.run(500), [Do::Raise(2)]);
            // elsewhere again when it closes: Hex stays where it is
            d.front = Before::Other;
            d.close(2);
            assert_eq!(d.run(3000), []);
        }
    }

    #[test]
    fn the_permission_prompt_is_only_noticed() {
        let mut d = Desk::new(Why::Install, &[]);
        d.open(2, Role::Client);
        d.permission = true;
        assert_eq!(d.run(5000), []);
        assert_eq!(d.kind(), Some(Kind::Admin));
        d.close(2);
        d.permission = false;
        d.front = Before::Nothing;
        assert_eq!(d.run(1000), [Do::Return]);
        assert_eq!(d.kind(), None);
    }

    #[test]
    fn a_client_that_dies_while_it_asks() {
        let mut d = Desk::new(Why::Install, &[]);
        d.open(2, Role::Client);
        d.run(1000);
        d.close(2);
        d.client = false;
        assert_eq!(d.run(200), [Do::Return]);
        assert_eq!((d.w.end(), d.kind()), (Some(End::Died), None));
    }

    #[test]
    fn an_unasked_window_counts_only_under_hex() {
        // the user opens Steam during a download
        let mut d = Desk::new(Why::Download, &[]);
        d.working = true;
        d.open(2, Role::Client);
        d.front = Before::Store(2);
        assert_eq!(d.run(5000), []);
        d.front = Before::Hex;
        assert_eq!(d.run(5000), []);
        assert_eq!(d.kind(), None);
        // a dialog that opens behind Hex
        d.open(3, Role::Client);
        assert_eq!(d.run(3000), [Do::Raise(3)]);
        assert_eq!(d.kind(), Some(Kind::Window));
    }

    #[test]
    fn silence_is_said_and_ends() {
        let mut d = Desk::new(Why::Install, &[]);
        d.run(19_000);
        assert_eq!(d.kind(), None);
        d.run(2_000);
        assert_eq!(d.kind(), Some(Kind::Silent));
        // a download that begins answers it
        d.run(300_000);
        assert_eq!(d.w.end(), Some(End::Done));
        let mut d = Desk::new(Why::Restart, &[]);
        d.run(76_000);
        assert_eq!(d.w.end(), Some(End::Done));
        let mut d = Desk::new(Why::Open, &[1]);
        assert_eq!(d.run(3000), [Do::Raise(1)]);
        assert_eq!((d.w.end(), d.kind()), (Some(End::Done), None));
    }

    #[test]
    fn a_minimised_window_the_client_brings_back_is_a_question() {
        let mut d = Desk::new(Why::Uninstall, &[1]);
        d.w.before.insert(1, true);
        d.windows[0].0.minimised = true;
        assert_eq!(d.run(1000), []);
        d.windows[0].0.minimised = false;
        assert_eq!(d.run(1000), [Do::Raise(1)]);
        assert_eq!(d.kind(), Some(Kind::Uninstall));
    }

    /// macOS: Hex in full screen has a Space of its own, so every other window is "not on the screen".
    #[test]
    fn where_minimised_says_little_only_a_new_window_counts() {
        let mut d = Desk::new(Why::Restart, &[1]);
        d.w.exact = false;
        d.w.before.insert(1, true);
        assert_eq!(d.run(2000), []);
        d.open(2, Role::Client);
        d.windows[0].0.minimised = true;
        assert_eq!(d.run(1000), [Do::Raise(2)]);
    }

    /// macOS again: the client closes its window and keeps it, so it never leaves the list.
    #[test]
    fn a_window_that_is_closed_but_kept_ends_the_wait() {
        let mut d = Desk::new(Why::Install, &[]);
        d.w.exact = false;
        d.open(2, Role::Client);
        d.windows[0].0.minimised = true;
        assert_eq!(d.run(1000), [Do::Raise(2)]);
        // the change of Space takes a moment
        assert_eq!(d.run(400), []);
        d.windows[0].0.minimised = false;
        assert_eq!(d.run(5000), []);
        // a look at Hex, whose Space hides the window: still asked
        d.front = Before::Hex;
        d.windows[0].0.minimised = true;
        assert_eq!(d.run(60_000), []);
        assert_eq!(d.kind(), Some(Kind::Install));
        d.front = Before::Store(2);
        d.windows[0].0.minimised = false;
        d.run(1000);
        // answered: the client stays the active program without a window
        d.front = Before::Store(0);
        d.windows[0].0.minimised = true;
        assert_eq!(d.run(3000), [Do::Return]);
        assert_eq!(d.kind(), None);
    }

    #[test]
    fn a_chat_comes_forward_and_hex_returns_without_a_question() {
        let mut d = Desk::new(Why::Chat, &[1]);
        d.open(2, Role::Client);
        assert_eq!(d.run(1000), [Do::Raise(2)]);
        assert_eq!(d.kind(), None);
        assert_eq!(d.run(60_000), []);
        d.close(2);
        assert_eq!(d.run(1000), [Do::Return]);
        assert_eq!(d.w.end(), Some(End::Done));
        // an open window is used again; putting it away is the end too
        let mut d = Desk::new(Why::Chat, &[1]);
        assert_eq!(d.run(3000), [Do::Raise(1)]);
        d.windows[0].0.minimised = true;
        d.front = Before::Nothing;
        assert_eq!(d.run(1000), [Do::Return]);
        // back to Hex by hand
        let mut d = Desk::new(Why::Chat, &[1]);
        d.run(3000);
        d.front = Before::Hex;
        assert_eq!(d.run(1000), []);
        assert_eq!(d.w.end(), Some(End::Done));
        // nothing over a game or another program
        for (game, front) in [(true, Before::Hex), (false, Before::Other)] {
            let mut d = Desk::new(Why::Chat, &[1]);
            (d.game, d.front) = (game, front);
            assert_eq!(d.run(5000), []);
        }
    }

    #[test]
    fn names_are_the_ones_on_the_wire() {
        use Kind::*;
        for k in [Agreement, Install, Uninstall, SignIn, Cloud, LaunchChoice, Arguments, Installer, Admin, Window, Silent] {
            assert_eq!(serde_json::to_value(k).unwrap(), k.name());
        }
    }

    #[test]
    fn a_started_game_ends_the_wait() {
        let mut d = Desk::new(Why::Play, &[1]);
        d.run(3000);
        assert_eq!(d.kind(), Some(Kind::Window));
        d.game = true;
        assert_eq!(d.run(100), []);
        assert_eq!(d.w.end(), Some(End::Done));
    }
}
