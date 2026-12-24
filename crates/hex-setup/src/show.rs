//! The whole program without a window: which screen, what the keys do, how everything moves. `step` moves time, `scene` says what to
//! draw, `effects` what the window has to do. Pure, so the tests and the picture maker run the same code as the user.

use crate::anim::{clamp01, heavy, lerp, out_cubic, out_quint, smooth, span, Glide};
use crate::host::{Facts, Host, Job, Order, Outcome, Report, Stage, Why};
use crate::scene::{Align, Ink, Mark, Prim, Rect, Room, Scene, H, W};
use crate::text::{fill, t, Lang, T};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Opening,
    Ready,
    Options,
    Running,
    Working,
    Leave,
    Denied,
    NoSpace,
    NoNetwork,
    Damaged,
    Failed,
    Finish,
    Updating,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Id {
    Primary,
    Second,
    Folder,
    Desktop,
    Autostart,
    SoundRow,
    Sound,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Primary,
    Quiet,
    Row,
    Switch(bool),
    Sign,
}

/// Something that can be pressed.
#[derive(Clone, Debug, PartialEq)]
pub struct Widget {
    pub id: Id,
    pub kind: Kind,
    pub at: Rect,
    pub label: String,
    pub note: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Left,
    Right,
    Up,
    Down,
    /// Tab order, backwards when true.
    Tab(bool),
    Accept,
    Back,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Sound {
    Opening,
    Focus,
    Press,
    Milestone(u8),
    Finish,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    Sound(Sound),
    Mute(bool),
    PickFolder,
    StartHex,
    ShowLog,
    /// The page with the setup file, in the browser.
    Download,
    /// The work goes on without a window.
    Hide,
    /// The window goes: what still sounds goes with it.
    Fade,
    /// For a screen reader.
    Say(String),
    Quit(i32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub lang: Lang,
    pub calm: bool,
    pub contrast: bool,
    pub preview: bool,
}

/// The mark stands complete at this moment of the opening, together with the chord of the sound.
pub const LOCK: f32 = 1.55;
/// Pieces that the download of an update has lit before the installer starts (`ui/js/parts/update.js` counts the same way).
const DOWNLOAD: usize = 3;
const OPENING: f32 = 2.05;
const LEAVING: f32 = 0.75;
const X: f32 = 104.0;
/// What a title may take beside the mark.
const TITLE_ROOM: f32 = 660.0;

pub struct Show {
    host: Box<dyn Host>,
    look: Look,
    version: String,
    old: String,
    facts: Facts,
    order: Order,
    job: Option<Box<dyn Job>>,
    report: Report,
    why: Option<Why>,
    webview_ok: bool,
    screen: Screen,
    back_to: Screen,
    age: f32,
    last: Option<(Vec<Prim>, f32)>,
    focus: usize,
    /// The focus is drawn: only after a key or the pad moved it, never by itself.
    ring: bool,
    /// A key is being handled right now.
    by_key: bool,
    /// Where the pointer was last.
    at: (f32, f32),
    hover: Option<Id>,
    held: Option<Id>,
    glow: [Glide; 8],
    time: f32,
    travel: f32,
    rush: bool,
    x: Glide,
    y: Glide,
    r: Glide,
    lit: [Glide; 5],
    lit_goal: [f32; 5],
    flash: [f32; 5],
    since_piece: f32,
    energy: Glide,
    swap: Glide,
    muted: bool,
    leaving: Option<(f32, i32)>,
    effects: Vec<Effect>,
}

fn place(screen: Screen) -> (f32, f32, f32) {
    match screen {
        Screen::Opening => (640.0, 352.0, 150.0),
        Screen::Finish => (640.0, 246.0, 118.0),
        Screen::Updating => (640.0, 272.0, 84.0),
        _ => (930.0, 352.0, 170.0),
    }
}

/// About how wide a text is; exact enough for a button around it.
fn text_width(s: &str, size: f32) -> f32 {
    s.chars()
        .map(|c| {
            if "ilIjtf.,:'r ".contains(c) {
                0.33
            } else if matches!(c, '\u{3040}'..='\u{30FF}') {
                0.76
            } else if c >= '\u{2E80}' {
                1.0
            } else if "mwMWшщжюмыфШЩЖЮМЫФ".contains(c) {
                0.82
            } else if c.is_uppercase() {
                0.68
            } else if c.is_ascii() {
                0.52
            } else {
                0.57
            }
        })
        .sum::<f32>()
        * size
}

/// The size of a title: the usual one, or a smaller one when the words would reach the mark or lose their end.
fn title_size(s: &str, usual: f32) -> f32 {
    [usual, 48.0, 42.0].into_iter().find(|size| text_width(s, *size) <= TITLE_ROOM).unwrap_or(42.0)
}

impl Show {
    pub fn new(mut host: Box<dyn Host>, version: &str, look: Look) -> Self {
        let facts = host.facts(None);
        let (x, y, r) = place(Screen::Opening);
        let first = facts.installed.is_none();
        Show {
            old: facts.installed.clone().unwrap_or_default(),
            facts,
            host,
            look,
            version: version.to_string(),
            // who removed the shortcut of an installed Hex does not get it back
            order: Order { dir: None, desktop: first, autostart: false },
            job: None,
            report: Report::at(Stage::Unpack),
            why: None,
            webview_ok: true,
            screen: Screen::Opening,
            back_to: Screen::Ready,
            age: 0.0,
            last: None,
            focus: 0,
            ring: false,
            by_key: false,
            at: (-1.0, -1.0),
            hover: None,
            held: None,
            glow: [Glide::default(); 8],
            time: 0.0,
            travel: 0.0,
            rush: false,
            x: Glide::new(x),
            y: Glide::new(y),
            r: Glide::new(r),
            lit: [Glide::default(); 5],
            lit_goal: [0.0; 5],
            flash: [0.0; 5],
            since_piece: 9.0,
            energy: Glide::new(0.0),
            swap: Glide::new(1.0),
            muted: false,
            leaving: None,
            effects: vec![Effect::Sound(Sound::Opening)],
        }
    }

    /// The quiet picture of an update that is already running: no opening, no sound, nothing to press.
    pub fn update(host: Box<dyn Host>, job: Box<dyn Job>, version: &str, look: Look) -> Self {
        let mut s = Show::new(host, version, look);
        s.effects.clear();
        s.muted = true;
        s.job = Some(job);
        s.screen = Screen::Updating;
        s.stand();
        // Hex showed the same picture until now, with the words standing and these pieces lit by the download
        s.age = 3.0;
        for i in 0..DOWNLOAD {
            s.lit[i].jump(1.0);
            s.lit_goal[i] = 1.0;
        }
        s.energy.jump(0.55);
        s
    }

    pub fn screen(&self) -> Screen {
        self.screen
    }
    pub fn muted(&self) -> bool {
        self.muted
    }
    /// Windows' own settings changed while the setup is open, or the computer is too slow to move things.
    pub fn restyle(&mut self, calm: bool, contrast: bool) {
        (self.look.calm, self.look.contrast) = (calm, contrast);
        self.age = self.age.min(1.0);
        self.stand();
    }
    pub fn look(&self) -> Look {
        self.look
    }
    /// Where Hex is or goes, for the folder window.
    pub fn dir(&self) -> PathBuf {
        self.facts.dir.clone()
    }
    /// Title and text of the screen, for a screen reader.
    pub fn spoken(&self) -> String {
        let (title, line) = self.words();
        format!("{title}. {}", line.replace('\n', " "))
    }
    pub fn working(&self) -> bool {
        self.job.is_some()
    }
    /// Nothing moves: the window need not be drawn again before something happens.
    pub fn resting(&self) -> bool {
        self.look.calm && self.age > 1.2 && self.leaving.is_none() && self.swap.at > 0.995 && self.since_piece > 1.5
    }
    pub fn effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }
    pub fn focused(&self) -> Option<Widget> {
        self.widgets().get(self.focus).cloned()
    }

    /// Everything where it belongs on this screen, at once.
    fn stand(&mut self) {
        let (x, y, r) = place(self.screen);
        self.x.jump(x);
        self.y.jump(y);
        self.r.jump(r);
    }

    fn say(&mut self) {
        let (title, line) = self.words();
        self.effects.push(Effect::Say(format!("{title}. {}", line.replace('\n', " "))));
    }

    fn go(&mut self, to: Screen) {
        if self.screen != Screen::Opening {
            self.last = Some((self.page(), 0.0));
        }
        if self.look.calm && place(to) != place(self.screen) {
            self.swap.jump(0.0);
        }
        self.screen = to;
        self.age = 0.0;
        self.hover = None;
        self.held = None;
        self.glow = [Glide::default(); 8];
        let main = self.widgets().iter().position(|w| w.id == Id::Primary);
        self.focus = main.unwrap_or(0);
        // who came here with the pad sees where they are; a screen that comes by itself or by mouse shows only what it says
        self.ring = self.by_key && main.is_some();
        match to {
            Screen::Denied | Screen::NoSpace | Screen::NoNetwork | Screen::Damaged | Screen::Failed => {
                self.lit_goal = [0.0; 5];
                self.sound(Sound::Error);
            }
            Screen::Ready | Screen::Running => self.lit_goal = [0.0; 5],
            Screen::Finish => {
                self.lit_goal = [1.0; 5];
                self.sound(Sound::Finish);
            }
            _ => {}
        }
        self.say();
    }

    fn sound(&mut self, s: Sound) {
        if !self.muted {
            self.effects.push(Effect::Sound(s));
        }
    }

    fn begin(&mut self) {
        self.facts = self.host.facts(self.order.dir.as_deref());
        if self.facts.running {
            return self.go(Screen::Running);
        }
        if self.facts.free.is_some_and(|f| f < self.host.needed()) {
            return self.go(Screen::NoSpace);
        }
        self.start_job();
    }

    fn start_job(&mut self) {
        self.job = Some(self.host.begin(&self.order));
        self.report = Report::at(Stage::Unpack);
        self.why = None;
        self.go(Screen::Working);
    }

    pub fn folder(&mut self, dir: PathBuf) {
        self.order.dir = Some(dir);
        self.facts = self.host.facts(self.order.dir.as_deref());
        if self.screen == Screen::NoSpace && self.facts.free.is_none_or(|f| f >= self.host.needed()) {
            self.go(Screen::Ready);
        }
    }

    // ---- input

    pub fn key(&mut self, k: Key) {
        self.by_key = true;
        self.typed(k);
        self.by_key = false;
    }

    fn typed(&mut self, k: Key) {
        if self.leaving.is_some() {
            return;
        }
        if self.screen == Screen::Opening {
            self.rush = true;
            return;
        }
        let w = self.widgets();
        if k == Key::Back {
            return self.back();
        }
        if w.is_empty() {
            return;
        }
        let was = self.focus.min(w.len() - 1);
        if k == Key::Accept {
            // nothing to press here but the small signs, and nobody sees which one: show it first
            if !self.ring && w[was].kind == Kind::Sign {
                self.ring = true;
            } else if self.age > 0.12 {
                self.press(w[was].id);
            }
            return;
        }
        let shown = std::mem::replace(&mut self.ring, true);
        let to = match k {
            // the first press shows where the focus is
            _ if !shown && w[was].kind == Kind::Sign => was,
            Key::Tab(false) => (was + 1) % w.len(),
            Key::Tab(true) => (was + w.len() - 1) % w.len(),
            _ => nearest(&w, was, k),
        };
        self.focus = to;
        if to != was || !shown {
            self.sound(Sound::Focus);
            let w = &w[to];
            self.effects.push(Effect::Say(if w.note.is_empty() { w.label.clone() } else { format!("{}, {}", w.label, w.note) }));
        }
    }

    pub fn pointer(&mut self, x: f32, y: f32) {
        // Windows repeats the place when the picture under a resting pointer changes: that is nobody's wish
        if std::mem::replace(&mut self.at, (x, y)) != (x, y) {
            self.over(x, y);
        }
    }

    fn over(&mut self, x: f32, y: f32) {
        let over = if self.screen == Screen::Opening { None } else { self.widgets().iter().position(|w| w.at.contains(x, y)) };
        let id = over.map(|i| self.widgets()[i].id);
        if id != self.hover {
            self.hover = id;
            if let Some(i) = over {
                self.focus = i;
                self.sound(Sound::Focus);
            }
            self.ring = false;
        }
    }

    pub fn down(&mut self) {
        if self.screen == Screen::Opening {
            self.rush = true;
        }
        self.over(self.at.0, self.at.1);
        self.held = self.hover;
    }

    pub fn up(&mut self) {
        if let Some(id) = self.held.take().filter(|h| self.hover == Some(*h) && self.leaving.is_none()) {
            self.press(id);
        }
    }

    /// For assistive technology: the button itself was pressed.
    pub fn invoke(&mut self, id: Id) {
        if self.leaving.is_none() && self.widgets().iter().any(|w| w.id == id) {
            self.press(id);
        }
    }

    pub fn close(&mut self) {
        match self.screen {
            _ if self.leaving.is_some() => {}
            Screen::Updating => {}
            Screen::Working => self.go(Screen::Leave),
            Screen::Leave => self.hide(),
            _ => self.leave(0),
        }
    }

    fn hide(&mut self) {
        self.effects.push(Effect::Hide);
    }

    fn leave(&mut self, code: i32) {
        self.leaving = Some((0.0, code));
        self.effects.push(Effect::Fade);
    }

    fn back(&mut self) {
        match self.screen {
            Screen::Options | Screen::Running | Screen::Denied | Screen::NoSpace | Screen::NoNetwork | Screen::Failed => {
                self.sound(Sound::Press);
                self.go(Screen::Ready);
            }
            Screen::Leave => self.go(self.back_to_work()),
            Screen::Opening | Screen::Updating => {}
            Screen::Working | Screen::Ready | Screen::Damaged | Screen::Finish => self.close(),
        }
    }

    fn back_to_work(&self) -> Screen {
        if self.job.is_some() {
            Screen::Working
        } else {
            self.back_to
        }
    }

    fn press(&mut self, id: Id) {
        if id == Id::Sound || id == Id::SoundRow {
            // the last sound is still heard, the first one after switching on is this press
            self.sound(Sound::Press);
            self.muted = !self.muted;
            self.effects.push(Effect::Mute(self.muted));
            self.sound(Sound::Press);
            self.effects.push(Effect::Say(t(self.look.lang, if self.muted { T::sound_off } else { T::sound_on }).into()));
            return;
        }
        if id == Id::Close {
            return self.close();
        }
        if !(self.screen == Screen::Ready && id == Id::Primary) {
            self.sound(Sound::Press);
        }
        match (self.screen, id) {
            (Screen::Ready, Id::Primary) => match self.offer() {
                Offer::Same | Offer::Newer => self.start_hex(),
                _ => {
                    self.sound(Sound::Press);
                    self.begin();
                }
            },
            (Screen::Ready, Id::Second) => match self.offer() {
                Offer::Fresh | Offer::Update => self.go(Screen::Options),
                Offer::Same | Offer::Newer => self.begin(),
            },
            (Screen::Options, Id::Folder) | (Screen::NoSpace, Id::Second) => self.effects.push(Effect::PickFolder),
            (Screen::Options, Id::Desktop) => self.order.desktop = !self.order.desktop,
            (Screen::Options, Id::Autostart) => self.order.autostart = !self.order.autostart,
            (Screen::Options, Id::Primary) => self.go(Screen::Ready),
            (Screen::Running, Id::Primary) => {
                self.host.close_hex();
                self.start_job();
            }
            (Screen::Running, Id::Second) => self.go(Screen::Ready),
            (Screen::Denied | Screen::NoSpace | Screen::NoNetwork | Screen::Failed, Id::Primary) => self.begin(),
            (Screen::Denied | Screen::NoNetwork | Screen::Finish | Screen::Damaged, Id::Second) => self.leave(0),
            (Screen::Damaged, Id::Primary) => self.effects.push(Effect::Download),
            (Screen::Failed, Id::Second) => self.effects.push(Effect::ShowLog),
            (Screen::Leave, Id::Primary) => self.go(self.back_to_work()),
            (Screen::Leave, Id::Second) => self.hide(),
            (Screen::Finish, Id::Primary) => self.start_hex(),
            _ => {}
        }
    }

    fn leaving_time(&self) -> f32 {
        if self.screen == Screen::Updating || self.look.calm {
            0.25
        } else {
            LEAVING
        }
    }

    fn start_hex(&mut self) {
        self.effects.push(Effect::StartHex);
        self.leave(0);
    }

    // ---- time

    pub fn step(&mut self, dt: f32) {
        let mut left = dt.clamp(0.0, 0.25);
        while left > 0.0 {
            let d = left.min(1.0 / 60.0);
            self.tick(d);
            left -= d;
        }
    }

    fn tick(&mut self, dt: f32) {
        let calm = self.look.calm;
        self.age += dt * if self.rush && self.screen == Screen::Opening { 5.0 } else { 1.0 };
        if !calm {
            self.time += dt;
        }
        self.since_piece += dt;
        if let Some((_, a)) = &mut self.last {
            *a += dt;
            if *a > 0.3 {
                self.last = None;
            }
        }
        if let Some((a, code)) = self.leaving {
            let end = self.leaving_time();
            if a < end && a + dt >= end {
                self.effects.push(Effect::Quit(code));
            }
            self.leaving = Some(((a + dt).min(end), code));
        }
        if self.screen == Screen::Opening && self.age >= if calm { 0.45 } else { OPENING } {
            self.go(Screen::Ready);
        }
        self.follow_job();

        let (x, y, r) = place(self.screen);
        if calm {
            // no travelling: the mark fades out and in again at the new place
            self.swap.step(1.0, 0.7, dt);
            if self.swap.at > 0.02 || self.screen == Screen::Opening {
                self.stand();
            }
        } else {
            self.x.step(x, 1.15, dt);
            self.y.step(y, 1.15, dt);
            self.r.step(r, 1.15, dt);
        }
        self.light(dt);
        let energy = match self.screen {
            Screen::Opening => smooth(span(self.age, 0.1, LOCK)) * 0.85,
            Screen::Working => 0.95 + 0.25 * self.lit.iter().map(|l| l.at).sum::<f32>() / 5.0,
            Screen::Finish => 1.15,
            Screen::Updating => 0.55,
            Screen::Denied | Screen::NoSpace | Screen::NoNetwork | Screen::Damaged | Screen::Failed | Screen::Leave => 0.5,
            _ => 0.85,
        };
        self.energy.step(energy, 0.9, dt);
        if !calm {
            self.travel += dt
                * match self.screen {
                    Screen::Working => 0.075,
                    Screen::Updating => 0.01,
                    Screen::Opening => 0.05,
                    _ => 0.018,
                };
        }
        for (i, g) in self.glow.iter_mut().enumerate() {
            let goal = if i == self.focus { 1.0 } else { 0.0 };
            g.step(goal, if calm { 0.05 } else { 0.22 }, dt);
        }
    }

    /// Pieces light up one after the other, never faster than the ear can follow, and never before the work they stand for is done.
    fn light(&mut self, dt: f32) {
        let quick = self.screen == Screen::Finish || self.screen == Screen::Updating;
        let gap = if quick { 0.0 } else { 0.30 };
        for i in 0..5 {
            let was = self.lit[i].at;
            let ready = i == 0 || self.lit[i - 1].at > 0.93 || quick || self.lit_goal[i] < was;
            let goal = if ready && (self.lit_goal[i] < was || self.since_piece > gap || self.lit_goal[i] < 1.0) { self.lit_goal[i] } else { was };
            self.lit[i].step(goal, 0.55, dt);
            if was < 0.93 && self.lit[i].at >= 0.93 && self.screen == Screen::Working {
                self.flash[i] = 1.0;
                self.since_piece = 0.0;
                self.sound(Sound::Milestone(i as u8));
            }
            self.flash[i] *= (-dt * 3.2).exp();
        }
    }

    fn follow_job(&mut self) {
        let Some(job) = &mut self.job else { return };
        self.report = job.poll();
        let n = match self.report.stage {
            Stage::Finish | Stage::WebView if self.screen == Screen::Updating => DOWNLOAD + 1,
            s if self.screen == Screen::Updating && s < Stage::Finish => DOWNLOAD,
            Stage::Unpack => 0,
            Stage::Permission => 1,
            Stage::Files => 2,
            Stage::Finish => 3,
            Stage::WebView => 4,
            Stage::Done => 5,
        };
        self.lit_goal = std::array::from_fn(|i| if i < n { 1.0 } else { 0.0 });
        if n < 5 && self.report.total > 0 {
            self.lit_goal[n] = clamp01(self.report.done as f32 / self.report.total as f32) * 0.9;
        }
        let Some(outcome) = self.report.outcome.clone() else { return };
        // the last pieces are allowed to light up before the finish, an update waits for nothing
        if matches!(outcome, Outcome::Done { .. }) && self.screen != Screen::Updating {
            self.lit_goal = [1.0; 5];
            if self.lit[4].at < 0.95 || self.since_piece < 0.45 {
                if self.screen == Screen::Leave {
                    self.go(Screen::Working);
                }
                return;
            }
        }
        self.job = None;
        match outcome {
            _ if self.screen == Screen::Updating => self.leave(0),
            Outcome::Done { webview } => {
                self.webview_ok = webview;
                self.go(Screen::Finish);
            }
            Outcome::Denied => self.go(Screen::Denied),
            Outcome::NoNetwork => self.go(Screen::NoNetwork),
            Outcome::Damaged => self.go(Screen::Damaged),
            Outcome::Failed(w) => {
                self.why = Some(w);
                self.go(Screen::Failed);
            }
        }
    }

    // ---- words and buttons

    fn offer(&self) -> Offer {
        match &self.facts.installed {
            None => Offer::Fresh,
            Some(v) => match compare(v, &self.version) {
                std::cmp::Ordering::Less => Offer::Update,
                std::cmp::Ordering::Equal => Offer::Same,
                std::cmp::Ordering::Greater => Offer::Newer,
            },
        }
    }

    fn t(&self, k: T) -> String {
        let disk = self.facts.dir.to_string_lossy().chars().take(2).collect::<String>();
        let mb = |b: u64| (b >> 20).to_string();
        fill(
            t(self.look.lang, k),
            &[
                ("new", &self.version),
                ("old", &self.old),
                ("disk", &disk),
                ("need", &mb(self.host.needed())),
                ("free", &mb(self.facts.free.unwrap_or(0))),
                ("log", &self.host.log().to_string_lossy()),
                ("a", &mb(self.report.done)),
                ("b", &mb(self.report.total)),
            ],
        )
    }

    fn status(&self) -> String {
        match self.report.stage {
            Stage::Unpack => self.t(T::st_unpack),
            Stage::Permission => self.t(T::st_permission),
            Stage::Files if self.report.total > 0 && self.report.done > 0 => self.t(T::st_files_n),
            Stage::Files => self.t(T::st_files),
            Stage::Finish => self.t(T::st_finish),
            Stage::WebView | Stage::Done if self.facts.webview => self.t(T::st_webview),
            Stage::WebView | Stage::Done => self.t(T::st_webview_get),
        }
    }

    /// Title and text of the screen, the text broken into lines that fit beside the mark.
    fn words(&self) -> (String, String) {
        let (title, line) = self.sentences();
        let room = if place(self.screen).0 < 700.0 { 900.0 } else { 630.0 };
        (title, wrap(&line, 24.0, room))
    }

    fn sentences(&self) -> (String, String) {
        let t = |k| self.t(k);
        match self.screen {
            Screen::Opening => (t(T::name), String::new()),
            Screen::Ready => match self.offer() {
                Offer::Fresh => (t(T::name), t(T::pitch)),
                Offer::Update => (t(T::update_title), t(T::update_line)),
                Offer::Same => (t(T::repair_title), t(T::repair_line)),
                Offer::Newer => (t(T::newer_title), t(T::newer_line)),
            },
            Screen::Options => (t(T::options), String::new()),
            Screen::Running => (t(T::running_title), t(if self.facts.elsewhere { T::running_other } else { T::running_line })),
            Screen::Working => (
                t(match self.offer() {
                    Offer::Fresh => T::working,
                    Offer::Same => T::working_repair,
                    _ => T::working_update,
                }),
                self.status(),
            ),
            Screen::Leave => (t(T::leave_title), t(T::leave_line)),
            Screen::Denied => (t(T::denied_title), t(T::denied_line)),
            Screen::NoSpace => (t(T::space_title), t(T::space_line)),
            Screen::NoNetwork => (t(T::net_title), t(T::net_line)),
            Screen::Damaged => (t(T::damaged_title), t(T::damaged_line)),
            Screen::Failed => {
                let why = match &self.why {
                    Some(Why::Code(c)) => fill(&t(T::why_abort), &[("code", &c.to_string())]),
                    Some(Why::Locked) => t(T::why_locked),
                    Some(Why::Full) => t(T::why_full),
                    Some(Why::Start(e)) => fill(&t(T::why_start), &[("why", e)]),
                    Some(Why::Unpack(e)) => fill(&t(T::why_unpack), &[("why", e)]),
                    Some(Why::WebView) => t(T::why_webview),
                    None => String::new(),
                };
                (t(T::failed_title), why)
            }
            Screen::Finish => match self.offer() {
                _ if !self.webview_ok => (t(T::finish), t(T::finish_webview)),
                Offer::Fresh => (t(T::finish), t(T::finish_line)),
                Offer::Same => (t(T::finish_repair), t(T::finish_update_line)),
                _ => (t(T::finish_update), t(T::finish_update_line)),
            },
            Screen::Updating => (t(T::updating), t(if self.report.stage >= Stage::Done { T::updating_start } else { T::updating_line })),
        }
    }

    pub fn widgets(&self) -> Vec<Widget> {
        let mut out = Vec::new();
        let mut below = Vec::new();
        let mk = |id, kind, at, label: String, note: String| Widget { id, kind, at, label, note };
        let pair = |a: T, b: Option<T>| -> Vec<(Id, Kind, String)> {
            let mut v = vec![(Id::Primary, Kind::Primary, self.t(a))];
            v.extend(b.map(|b| (Id::Second, Kind::Quiet, self.t(b))));
            v
        };
        let row = match self.screen {
            Screen::Opening | Screen::Updating | Screen::Working => vec![],
            Screen::Ready => match self.offer() {
                Offer::Fresh => pair(T::install, Some(T::options)),
                Offer::Update => pair(T::update, Some(T::options)),
                Offer::Same => pair(T::open_hex, Some(T::repair)),
                Offer::Newer => pair(T::open_hex, Some(T::older_anyway)),
            },
            Screen::Options => pair(T::done, None),
            Screen::Running => pair(T::running_go, Some(T::back)),
            Screen::Leave => pair(T::leave_stay, Some(T::leave_go)),
            Screen::Denied | Screen::NoNetwork => pair(T::again, Some(T::close)),
            Screen::NoSpace => pair(T::again, (self.facts.installed.is_none()).then_some(T::space_folder)),
            Screen::Damaged => pair(T::download_again, Some(T::close)),
            Screen::Failed => pair(T::again, Some(T::show_log)),
            Screen::Finish => pair(T::open_hex, Some(T::close)),
        };
        let sizes: Vec<f32> = row
            .iter()
            .map(|(_, k, l)| {
                (text_width(l, 21.0) + if *k == Kind::Primary { 104.0 } else { 72.0 }).max(if *k == Kind::Primary { 236.0 } else { 150.0 }).round()
            })
            .collect();
        let total: f32 = sizes.iter().sum::<f32>() + 14.0 * (sizes.len().max(1) - 1) as f32;
        let mut x = if self.screen == Screen::Finish { (W - total) / 2.0 } else { X };
        let y = self.buttons_y();
        for ((id, kind, label), w) in row.into_iter().zip(sizes) {
            below.push(mk(id, kind, Rect::new(x.round(), y, w, 62.0), label, String::new()));
            x += w + 14.0;
        }
        if self.screen == Screen::Options {
            let on = |b| self.t(if b { T::on } else { T::off });
            let at = |i: usize| Rect::new(X, 208.0 + i as f32 * 78.0, 600.0, 68.0);
            let fixed = self.facts.installed.is_some();
            let dir = self.facts.dir.to_string_lossy().into_owned();
            let mut i = 0;
            if !fixed {
                out.push(mk(Id::Folder, Kind::Row, at(i), self.t(T::opt_folder), dir));
                i += 1;
            }
            out.push(mk(Id::Desktop, Kind::Switch(self.order.desktop), at(i), self.t(T::opt_desktop), on(self.order.desktop)));
            out.push(mk(Id::Autostart, Kind::Switch(self.order.autostart), at(i + 1), self.t(T::opt_autostart), on(self.order.autostart)));
            out.push(mk(Id::SoundRow, Kind::Switch(!self.muted), at(i + 2), self.t(T::opt_sound), on(!self.muted)));
        }
        out.append(&mut below);
        if self.screen != Screen::Options && !matches!(self.screen, Screen::Opening | Screen::Updating) {
            out.push(mk(Id::Sound, Kind::Sign, Rect::new(1160.0, 24.0, 44.0, 44.0), self.t(T::opt_sound), self.t(if self.muted { T::off } else { T::on })));
        }
        if !matches!(self.screen, Screen::Opening | Screen::Updating) {
            out.push(mk(Id::Close, Kind::Sign, Rect::new(1212.0, 24.0, 44.0, 44.0), self.t(T::close), String::new()));
        }
        out
    }

    fn buttons_y(&self) -> f32 {
        match self.screen {
            Screen::Options => 208.0 + 78.0 * if self.facts.installed.is_some() { 3.0 } else { 4.0 } + 26.0,
            Screen::Finish => 556.0,
            _ => 318.0 + 36.0 * self.words().1.split('\n').count().max(1) as f32 + 40.0,
        }
    }

    // ---- picture

    /// The words and buttons of this screen, fully visible.
    fn page(&self) -> Vec<Prim> {
        let mut v = Vec::new();
        let text = |at, size, weight, alpha, align, text: String| Prim::Text { at, size, weight, ink: Ink::Light, alpha, align, text };
        let (title, line) = self.words();
        match self.screen {
            Screen::Opening => {}
            Screen::Options => v.push(text(Rect::new(X, 116.0, 640.0, 70.0), 48.0, 350, 1.0, Align::Left, title)),
            Screen::Finish | Screen::Updating => {
                let small = self.screen == Screen::Updating;
                let y = if small { 404.0 } else { 398.0 };
                v.push(text(Rect::new(0.0, y, W, 80.0), if small { 40.0 } else { 58.0 }, 350, 1.0, Align::Centre, title));
                v.push(text(Rect::new(0.0, y + if small { 60.0 } else { 82.0 }, W, 40.0), if small { 20.0 } else { 23.0 }, 400, 0.76, Align::Centre, line));
            }
            _ => {
                let size = title_size(&title, if self.screen == Screen::Ready && self.offer() == Offer::Fresh { 74.0 } else { 54.0 });
                v.push(text(Rect::new(X - 2.0, 312.0 - size * 1.36, TITLE_ROOM + 8.0, size * 1.36), size, 350, 1.0, Align::Left, title));
                let n = line.split('\n').count() as f32;
                v.push(text(Rect::new(X, 318.0, 660.0, 36.0 * n + 8.0), 24.0, 400, 0.80, Align::Left, line));
            }
        }
        if self.screen == Screen::Ready && matches!(self.offer(), Offer::Fresh | Offer::Update) {
            v.push(text(Rect::new(X, self.buttons_y() + 84.0, 700.0, 26.0), 16.0, 400, 0.62, Align::Left, self.t(T::ask_once)));
        }
        if self.screen == Screen::Ready {
            v.push(text(Rect::new(X, 652.0, 400.0, 24.0), 15.0, 400, 0.50, Align::Left, self.t(T::version)));
        }
        if self.screen == Screen::Failed {
            v.push(text(Rect::new(X, self.buttons_y() + 84.0, 1000.0, 26.0), 15.0, 400, 0.62, Align::Left, self.t(T::failed_log)));
        }
        v
    }

    fn draw_widget(&self, w: &Widget, i: usize, v: &mut Vec<Prim>) {
        let f = self.glow.get(i).map_or(0.0, |g| g.at) * if self.focus == i { 1.0 } else { 0.6 };
        let ring = if self.ring { f } else { 0.0 };
        let held = self.held == Some(w.id);
        let up = if held {
            -1.5
        } else if self.look.calm {
            0.0
        } else {
            f * 1.5
        };
        let hot = if self.hover == Some(w.id) || (self.ring && self.focus == i) { f } else { 0.0 };
        let at = w.at.grow(up);
        let plate = |at: Rect, radius, alpha| Prim::Plate { at, radius, ink: Ink::Light, alpha, line: 0.0 };
        let text = |at, size, weight, ink, alpha, align, text: String| Prim::Text { at, size, weight, ink, alpha, align, text };
        match w.kind {
            Kind::Primary | Kind::Quiet => {
                let main = w.kind == Kind::Primary;
                v.push(plate(at, at.h / 2.0, if main { 0.94 + 0.06 * hot } else { 0.10 + 0.08 * hot }));
                v.push(text(
                    Rect::new(at.x, at.y, at.w, at.h),
                    21.0,
                    600,
                    if main { Ink::Dark } else { Ink::Light },
                    if main { 1.0 } else { 0.92 },
                    Align::Centre,
                    w.label.clone(),
                ));
                if ring > 0.01 {
                    v.push(Prim::Plate { at: at.grow(6.0), radius: at.h / 2.0 + 6.0, ink: Ink::Light, alpha: 0.95 * ring, line: 2.5 });
                }
            }
            Kind::Row | Kind::Switch(_) => {
                v.push(plate(at, 18.0, 0.06 + 0.06 * hot));
                if let Kind::Switch(on) = w.kind {
                    v.push(text(Rect::new(at.x + 26.0, at.y, at.w - 130.0, at.h), 21.0, 400, Ink::Light, 0.96, Align::Left, w.label.clone()));
                    let s = Rect::new(at.x + at.w - 80.0, at.y + at.h / 2.0 - 15.0, 54.0, 30.0);
                    v.push(plate(s, 15.0, if on { 0.96 } else { 0.22 }));
                    v.push(Prim::Plate {
                        at: Rect::new(if on { s.x + 28.0 } else { s.x + 4.0 }, s.y + 4.0, 22.0, 22.0),
                        radius: 11.0,
                        ink: if on { Ink::Dark } else { Ink::Light },
                        alpha: 1.0,
                        line: 0.0,
                    });
                } else {
                    v.push(text(Rect::new(at.x + 26.0, at.y + 7.0, at.w - 170.0, 32.0), 21.0, 400, Ink::Light, 0.96, Align::Left, w.label.clone()));
                    v.push(text(Rect::new(at.x + 26.0, at.y + 36.0, at.w - 170.0, 24.0), 15.0, 400, Ink::Light, 0.66, Align::Left, w.note.clone()));
                    v.push(text(Rect::new(at.x + at.w - 146.0, at.y, 120.0, at.h), 18.0, 600, Ink::Light, 0.90, Align::Centre, self.t(T::opt_change)));
                }
                if ring > 0.01 {
                    v.push(Prim::Plate { at: at.grow(5.0), radius: 23.0, ink: Ink::Light, alpha: 0.95 * ring, line: 2.5 });
                }
            }
            Kind::Sign => {
                v.push(plate(at, at.h / 2.0, 0.10 * hot));
                let code = match (w.id, self.muted) {
                    (Id::Close, _) => '\u{E8BB}',
                    (_, false) => '\u{E767}',
                    _ => '\u{E74F}',
                };
                v.push(Prim::Sign { at, size: if w.id == Id::Close { 13.0 } else { 18.0 }, ink: Ink::Light, alpha: 0.62 + 0.38 * hot, code });
                if ring > 0.01 {
                    v.push(Prim::Plate { at: at.grow(3.0), radius: at.h / 2.0 + 3.0, ink: Ink::Light, alpha: 0.95 * ring, line: 2.5 });
                }
            }
        }
    }

    pub fn scene(&self) -> Scene {
        let mut prims = Vec::new();
        let calm = self.look.calm;
        if let Some((old, age)) = &self.last {
            let k = 1.0 - smooth(span(*age, 0.0, 0.18));
            prims.extend(old.iter().cloned().map(|p| veil(p, k, 0.0)));
        }
        // the words come after the mark has begun to move
        let wait = if self.screen == Screen::Ready && self.last.is_none() {
            0.28
        } else if self.screen == Screen::Finish {
            0.75
        } else {
            0.10
        };
        let come = |i: usize| {
            let k = out_cubic(span(self.age, wait + i as f32 * 0.075, wait + 0.55 + i as f32 * 0.075));
            (k, if calm { 0.0 } else { (1.0 - out_quint(span(self.age, wait + i as f32 * 0.075, wait + 0.9 + i as f32 * 0.075))) * 14.0 })
        };
        let mut n = 0;
        for p in self.page() {
            let (k, dy) = come(n);
            prims.push(veil(p, k, dy));
            n += 1;
        }
        if self.screen == Screen::Working {
            self.draw_working(&mut prims);
        }
        if self.screen == Screen::Updating {
            self.draw_line(&mut prims);
        }
        for (i, w) in self.widgets().iter().enumerate() {
            let mut own = Vec::new();
            self.draw_widget(w, i, &mut own);
            let (k, dy) = if w.kind == Kind::Sign {
                (smooth(span(self.age + if self.last.is_some() || self.screen != Screen::Ready { 1.0 } else { 0.0 }, 0.6, 1.2)), 0.0)
            } else {
                come(n)
            };
            prims.extend(own.into_iter().map(|p| veil(p, k, dy)));
            if w.kind != Kind::Sign {
                n += 1;
            }
        }
        if self.look.preview {
            prims.push(Prim::Text {
                at: Rect::new(0.0, 688.0, W, 20.0),
                size: 14.0,
                weight: 400,
                ink: Ink::Light,
                alpha: 0.55,
                align: Align::Centre,
                text: self.t(T::preview),
            });
        }
        let gone = self.leaving.map_or(0.0, |l| clamp01(l.0 / self.leaving_time()));
        if gone > 0.0 {
            let k = 1.0 - smooth(span(gone, 0.0, 0.4));
            prims = prims.into_iter().map(|p| veil(p, k, 0.0)).collect();
        }
        Scene { mark: self.mark(gone), room: self.room(gone), prims, contrast: self.look.contrast, locale: self.look.lang.code() }
    }

    fn under_status(&self) -> f32 {
        318.0 + 36.0 * self.words().1.split('\n').count() as f32 + 26.0
    }

    fn draw_working(&self, v: &mut Vec<Prim>) {
        // one line about Hex at a time, slow enough to be read twice
        const EACH: f32 = 7.0;
        let lines = [T::tell_1, T::tell_2, T::tell_3];
        let at = (self.age - 1.0).max(0.0);
        let k = (at / EACH) as usize % lines.len();
        let inside = at % EACH;
        let a = smooth(span(inside, 0.0, 0.7)) * (1.0 - smooth(span(inside, EACH - 0.6, EACH))) * if self.age < 1.0 { 0.0 } else { 1.0 };
        v.push(Prim::Text {
            at: Rect::new(X, self.under_status() + 50.0, 640.0, 64.0),
            size: 19.0,
            weight: 400,
            ink: Ink::Light,
            alpha: 0.62 * a,
            align: Align::Left,
            text: self.t(lines[k]),
        });
        self.draw_line(v);
    }

    /// A thin line that says how much of the work is done; it breathes while the work cannot be counted.
    fn draw_line(&self, v: &mut Vec<Prim>) {
        let k = smooth(span(self.age, 0.25, 0.8));
        let at = if self.screen == Screen::Updating { Rect::new(W / 2.0 - 150.0, 520.0, 300.0, 4.0) } else { Rect::new(X, self.under_status(), 420.0, 4.0) };
        let done = self.lit.iter().map(|l| l.at).sum::<f32>() / 5.0;
        v.push(Prim::Plate { at, radius: 2.0, ink: Ink::Light, alpha: 0.16 * k, line: 0.0 });
        let wait = self.report.total == 0 && self.report.stage < Stage::Done && !self.look.calm;
        let breath = if wait { 0.80 + 0.20 * (self.time * 2.4).sin() } else { 1.0 };
        v.push(Prim::Plate { at: Rect::new(at.x, at.y, (at.w * done).max(4.0), at.h), radius: 2.0, ink: Ink::Light, alpha: 0.95 * k * breath, line: 0.0 });
    }

    fn mark(&self, gone: f32) -> Mark {
        let calm = self.look.calm;
        let sway = if calm { 0.0 } else { 1.0 };
        let front = matches!(self.screen, Screen::Updating);
        let (mut yaw, mut pitch, mut roll) = (-0.34 + 0.13 * (self.time * 0.42).sin() * sway, 0.10 + 0.06 * (self.time * 0.31 + 1.0).sin() * sway, 0.0);
        // it faces the user when it stands in the middle
        let mid = clamp01((self.x.at - 640.0) / 290.0);
        yaw = lerp(0.10 * (self.time * 0.42).sin() * sway, yaw, mid);
        if front {
            (yaw, pitch) = (0.0, 0.0);
        }
        let mut home = [1.0; 5];
        let mut flash = self.flash;
        let mut alpha = if calm { smooth(self.swap.at) } else { 1.0 };
        let mut open = 0.0;
        if self.screen == Screen::Opening {
            if calm {
                alpha = smooth(span(self.age, 0.0, 0.45));
            } else {
                for (i, h) in home.iter_mut().enumerate() {
                    let from = 0.42 + [0.0, 0.10, 0.04, 0.14, 0.07][i];
                    *h = heavy_in(span(self.age, from, LOCK));
                }
                roll = -0.5 * (1.0 - out_cubic(span(self.age, 0.3, LOCK + 0.1)));
                pitch += 0.35 * (1.0 - out_cubic(span(self.age, 0.3, LOCK + 0.2)));
                let l = lock_flash(self.age - LOCK);
                flash = [l; 5];
            }
        } else if self.screen == Screen::Ready && self.last.is_none() && !calm && self.time < 6.0 {
            flash = [lock_flash(self.age + OPENING - LOCK); 5];
        }
        if self.screen == Screen::Finish && !calm {
            let a = self.age;
            open = smooth(span(a, 0.10, 0.62)) * (1.0 - heavy(span(a, 0.72, 1.55))) * 0.42;
            let back = lock_flash(a - 1.42) * 0.7;
            for f in &mut flash {
                *f = f.max(back);
            }
        }
        if self.screen == Screen::Working && self.report.total == 0 && !calm {
            // the piece that is being worked on glows, so waiting does not look like standing still
            if let Some(i) = self.lit.iter().position(|l| l.at < 0.93) {
                flash[i] = flash[i].max(0.10 + 0.09 * (self.time * 2.4).sin());
            }
        }
        let mut r = self.r.at;
        if gone > 0.0 {
            if calm || self.screen == Screen::Updating {
                alpha *= 1.0 - gone;
            } else {
                let g = gone * gone * gone;
                open += g * 1.6;
                r *= 1.0 + g * 2.2;
                alpha *= 1.0 - smooth(span(gone, 0.55, 1.0));
            }
        }
        let mut lit = [0.0; 5];
        for (l, g) in lit.iter_mut().zip(&self.lit) {
            *l = clamp01(g.at);
        }
        Mark { x: self.x.at, y: self.y.at, r, yaw, pitch, roll, open, home, lit, flash, alpha }
    }

    fn room(&self, gone: f32) -> Room {
        let calm = self.look.calm;
        let opening = self.screen == Screen::Opening;
        let since_lock = if self.screen == Screen::Updating {
            -1.0
        } else if opening {
            self.age - LOCK
        } else if self.time < 8.0 && !calm {
            self.time - LOCK
        } else {
            99.0
        };
        let mut pulse = (0.0, 1.0);
        let wave = |a: f32, power: f32| if a > 0.0 { (power * (-a * 2.0).exp() * span(a, 0.0, 0.05), 1.0 + 6.5 * out_cubic(a / 2.4)) } else { (0.0, 1.0) };
        if !calm {
            pulse = wave(since_lock, 1.0);
            if self.screen == Screen::Finish {
                pulse = wave(self.age - 0.35, 1.25);
            } else if self.screen == Screen::Working && self.since_piece < 2.0 {
                pulse = wave(self.since_piece, 0.34);
            }
        }
        let mut flood = 0.0;
        if self.screen == Screen::Finish && !calm {
            flood = 0.30 * smooth(span(self.age, 0.12, 0.55)) * (1.0 - smooth(span(self.age, 0.6, 1.9)));
        }
        if !calm && self.screen != Screen::Updating {
            flood += 0.55 * smooth(span(gone, 0.1, 0.7));
        }
        let every = 11.0;
        let s = if calm { 9.0 } else { (self.time - LOCK + 0.15).rem_euclid(every) };
        Room {
            energy: self.energy.at,
            pulse: pulse.0,
            pulse_r: pulse.1,
            flood,
            spark: if opening && !calm {
                smooth(span(self.age, 0.02, 0.75))
                    * (1.0 - smooth(span(self.age, LOCK - 0.12, LOCK + 0.25)))
                    * (0.55 + 0.45 * smooth(span(self.age, 0.5, LOCK)))
            } else {
                0.0
            },
            travel: self.travel,
            gather: if opening && !calm { clamp01(self.age / LOCK * 1.02 + 0.10) } else { 0.0 },
            dust: if calm { 0.0 } else { smooth(span(self.time, LOCK, LOCK + 1.5)) * if self.screen == Screen::Updating { 0.35 } else { 0.8 } },
            sweep: lerp(-1.6, 1.9, clamp01(s / 1.9)),
            words: [clamp01((self.x.at - 640.0) / 200.0), clamp01((340.0 - self.y.at) / 50.0) * clamp01(1.0 - (self.x.at - 640.0) / 200.0)],
            fade: if opening { smooth(span(self.age, 0.0, 0.3)) } else { 1.0 } * (1.0 - smooth(span(gone, 0.55, 1.0))),
            time: self.time,
        }
    }

    // ---- preview only

    /// Shows a screen at once (keys of the preview, pictures).
    pub fn jump(&mut self, to: Screen, why: Option<Why>) {
        self.job = None;
        self.leaving = None;
        self.rush = false;
        self.why = why;
        if to == Screen::NoSpace {
            self.facts.free = Some(31 << 20);
        }
        if to == Screen::Opening {
            let (host, look, version, muted) =
                (std::mem::replace(&mut self.host, Box::new(crate::preview::Nothing)), self.look, self.version.clone(), self.muted);
            *self = Show::new(host, &version, look);
            self.muted = muted;
            if muted {
                self.effects.clear();
            }
            return;
        }
        self.go(to);
        if to == Screen::Working {
            self.start_job();
        }
    }

    pub fn host(&mut self) -> &mut dyn Host {
        self.host.as_mut()
    }

    pub fn again(&mut self) {
        self.facts = self.host.facts(None);
        self.old = self.facts.installed.clone().unwrap_or_default();
    }
}

/// Slow in the dark, then drawn in, and a firm stop.
fn heavy_in(t: f32) -> f32 {
    let t = clamp01(t);
    lerp(out_cubic(t) * 0.55, 1.0, t.powi(4)).min(1.0) * smooth(t * 3.0).max(t)
}

fn lock_flash(a: f32) -> f32 {
    if a < -0.04 {
        0.0
    } else {
        smooth(span(a, -0.04, 0.03)) * (-(a.max(0.0)) * 2.6).exp()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Offer {
    Fresh,
    Update,
    Same,
    Newer,
}

fn veil(mut p: Prim, k: f32, dy: f32) -> Prim {
    let (Prim::Plate { at, alpha, .. } | Prim::Text { at, alpha, .. } | Prim::Sign { at, alpha, .. }) = &mut p;
    *alpha *= k;
    at.y += dy;
    p
}

fn wrap(text: &str, size: f32, room: f32) -> String {
    let mut out: Vec<String> = Vec::new();
    for part in text.split('\n') {
        let mut line = String::new();
        for word in part.split(' ') {
            if !line.is_empty() && text_width(&line, size) + text_width(word, size) + 0.3 * size > room {
                out.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        out.push(line);
    }
    out.join("\n")
}

/// The next widget in a direction; the nearest one, sideways distance counts double.
fn nearest(w: &[Widget], from: usize, k: Key) -> usize {
    let (x, y) = w[from].at.centre();
    let mut best = (f32::MAX, from);
    for (i, o) in w.iter().enumerate().filter(|(i, _)| *i != from) {
        let (dx, dy) = (o.at.centre().0 - x, o.at.centre().1 - y);
        let (along, across) = match k {
            Key::Left => (-dx, dy.abs()),
            Key::Right => (dx, dy.abs()),
            Key::Up => (-dy, dx.abs()),
            _ => (dy, dx.abs()),
        };
        if along > 8.0 && along + across * 2.0 < best.0 {
            best = (along + across * 2.0, i);
        }
    }
    best.1
}

/// Versions like 0.4.10 and 0.5.0-beta: numbers by value, a pre-release before its release.
pub fn compare(a: &str, b: &str) -> std::cmp::Ordering {
    let parts = |s: &str| -> (Vec<u64>, bool) {
        let (n, pre) = s.trim().trim_start_matches('v').split_once('-').map_or((s.trim(), false), |(n, _)| (n, true));
        let mut v: Vec<u64> = n.split('.').map(|p| p.parse().unwrap_or(0)).collect();
        v.resize(4, 0);
        (v, !pre)
    };
    parts(a).cmp(&parts(b))
}

/// The scene is drawn into this many units, whatever the window is.
pub const SIZE: (f32, f32) = (W, H);

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::path::Path;
    use std::rc::Rc;

    #[derive(Default)]
    struct Pc {
        installed: Option<String>,
        running: bool,
        free: Option<u64>,
        orders: Vec<Order>,
        closed: usize,
        now: Option<Report>,
    }
    struct Fake(Rc<RefCell<Pc>>);
    struct FakeJob(Rc<RefCell<Pc>>);
    impl Job for FakeJob {
        fn poll(&mut self) -> Report {
            self.0.borrow().now.clone().unwrap_or(Report::at(Stage::Unpack))
        }
    }
    impl Host for Fake {
        fn facts(&mut self, dir: Option<&Path>) -> Facts {
            let p = self.0.borrow();
            Facts {
                installed: p.installed.clone(),
                dir: dir.map_or(r"C:\Program Files\Hex Launcher".into(), Path::to_path_buf),
                running: p.running,
                elsewhere: false,
                webview: true,
                free: p.free,
            }
        }
        fn close_hex(&mut self) {
            self.0.borrow_mut().closed += 1;
        }
        fn begin(&mut self, o: &Order) -> Box<dyn Job> {
            let mut p = self.0.borrow_mut();
            p.orders.push(o.clone());
            p.now = None;
            Box::new(FakeJob(self.0.clone()))
        }
        fn log(&self) -> PathBuf {
            "setup.log".into()
        }
    }

    fn show(pc: Pc) -> (Show, Rc<RefCell<Pc>>) {
        let pc = Rc::new(RefCell::new(pc));
        let mut s = Show::new(Box::new(Fake(pc.clone())), "0.5.0", Look { lang: Lang::En, calm: false, contrast: false, preview: false });
        run(&mut s, OPENING + 0.3);
        assert_eq!(s.screen(), Screen::Ready);
        (s, pc)
    }
    fn run(s: &mut Show, secs: f32) {
        for _ in 0..(secs * 60.0).ceil() as usize {
            s.step(1.0 / 60.0);
        }
    }
    fn at(pc: &Rc<RefCell<Pc>>, stage: Stage, outcome: Option<Outcome>) {
        pc.borrow_mut().now = Some(Report { outcome, ..Report::at(stage) });
    }

    #[test]
    fn any_key_skips_the_opening() {
        let pc = Rc::new(RefCell::new(Pc::default()));
        let mut s = Show::new(Box::new(Fake(pc)), "0.5.0", Look { lang: Lang::En, calm: false, contrast: false, preview: false });
        run(&mut s, 0.1);
        s.key(Key::Accept);
        run(&mut s, 0.5);
        assert_eq!(s.screen(), Screen::Ready);
    }

    #[test]
    fn a_whole_installation() {
        let (mut s, pc) = show(Pc::default());
        s.effects();
        s.key(Key::Accept);
        assert_eq!(s.screen(), Screen::Working);
        for st in [Stage::Permission, Stage::Files, Stage::Finish, Stage::WebView, Stage::Done] {
            at(&pc, st, (st == Stage::Done).then_some(Outcome::Done { webview: true }));
            run(&mut s, 1.5);
        }
        run(&mut s, 2.0);
        assert_eq!(s.screen(), Screen::Finish);
        let sounds: Vec<Sound> = s.effects().into_iter().filter_map(|e| if let Effect::Sound(s) = e { Some(s) } else { None }).collect();
        assert_eq!(
            sounds,
            [Sound::Press, Sound::Milestone(0), Sound::Milestone(1), Sound::Milestone(2), Sound::Milestone(3), Sound::Milestone(4), Sound::Finish]
        );
        s.key(Key::Accept);
        run(&mut s, 1.0);
        let e = s.effects();
        assert!(e.contains(&Effect::StartHex) && e.contains(&Effect::Quit(0)));
    }

    #[test]
    fn a_piece_never_shines_before_its_work_is_done() {
        let (mut s, pc) = show(Pc::default());
        s.key(Key::Accept);
        pc.borrow_mut().now = Some(Report { done: 1 << 30, total: 1 << 20, ..Report::at(Stage::Files) });
        run(&mut s, 6.0);
        assert!(s.lit[1].at > 0.95 && s.lit[2].at < 0.93 && s.lit[3].at < 0.01);
    }

    #[test]
    fn a_no_leads_to_a_calm_screen_and_a_second_try() {
        let (mut s, pc) = show(Pc::default());
        s.key(Key::Accept);
        at(&pc, Stage::Permission, Some(Outcome::Denied));
        run(&mut s, 0.5);
        assert_eq!(s.screen(), Screen::Denied);
        assert!(s.effects().contains(&Effect::Sound(Sound::Error)));
        s.key(Key::Accept);
        assert_eq!(s.screen(), Screen::Working);
        assert_eq!(pc.borrow().orders.len(), 2);
    }

    #[test]
    fn reasons_are_told() {
        for (o, to) in [(Outcome::NoNetwork, Screen::NoNetwork), (Outcome::Damaged, Screen::Damaged), (Outcome::Failed(Why::Code(2)), Screen::Failed)] {
            let (mut s, pc) = show(Pc::default());
            s.key(Key::Accept);
            at(&pc, Stage::Files, Some(o));
            run(&mut s, 0.5);
            assert_eq!(s.screen(), to);
        }
        let (mut s, pc) = show(Pc { free: Some(1 << 20), ..Default::default() });
        s.key(Key::Accept);
        assert_eq!(s.screen(), Screen::NoSpace);
        assert!(pc.borrow().orders.is_empty());
    }

    #[test]
    fn a_hex_that_is_there_is_opened_first() {
        for (installed, sets_up) in [("0.5.0", false), ("0.6.0", false), ("0.4.9", true)] {
            let (mut s, pc) = show(Pc { installed: Some(installed.into()), ..Default::default() });
            let ask = s.t(T::ask_once);
            assert_eq!(s.page().iter().any(|p| matches!(p, Prim::Text { text, .. } if *text == ask)), sets_up, "{installed}");
            s.effects();
            s.key(Key::Accept);
            let opened = s.effects().contains(&Effect::StartHex);
            assert_eq!((opened, pc.borrow().orders.len()), (!sets_up, usize::from(sets_up)), "{installed}");
        }
        let (mut s, pc) = show(Pc { installed: Some("0.5.0".into()), ..Default::default() });
        s.invoke(Id::Second);
        assert_eq!((s.screen(), pc.borrow().orders.len()), (Screen::Working, 1));
    }

    #[test]
    fn a_damaged_file_leads_to_a_new_one() {
        let (mut s, _) = show(Pc::default());
        s.jump(Screen::Damaged, None);
        run(&mut s, 0.3);
        s.effects();
        s.key(Key::Accept);
        let e = s.effects();
        assert!(e.contains(&Effect::Download) && !e.contains(&Effect::Fade), "the window stays: the browser may not have opened");
        s.invoke(Id::Second);
        assert!(s.effects().contains(&Effect::Fade));
    }

    #[test]
    fn an_open_hex_is_asked_about_first() {
        let (mut s, pc) = show(Pc { running: true, installed: Some("0.4.9".into()), ..Default::default() });
        s.key(Key::Accept);
        assert_eq!((s.screen(), pc.borrow().orders.len()), (Screen::Running, 0));
        run(&mut s, 0.3);
        s.key(Key::Accept);
        assert_eq!((s.screen(), pc.borrow().orders.len(), pc.borrow().closed), (Screen::Working, 1, 1));
    }

    #[test]
    fn closing_in_the_middle_only_closes_the_window() {
        let (mut s, pc) = show(Pc::default());
        s.key(Key::Accept);
        at(&pc, Stage::Files, None);
        run(&mut s, 0.5);
        s.close();
        assert_eq!(s.screen(), Screen::Leave);
        s.close();
        let e = s.effects();
        assert!(e.contains(&Effect::Hide) && !e.iter().any(|e| matches!(e, Effect::Quit(_))));
        assert!(s.working());
    }

    #[test]
    fn options_are_reached_with_arrows_and_kept() {
        let (mut s, pc) = show(Pc::default());
        s.key(Key::Right);
        s.key(Key::Accept);
        assert_eq!(s.screen(), Screen::Options);
        run(&mut s, 0.3);
        while s.focused().unwrap().id != Id::Desktop {
            s.key(Key::Up);
        }
        s.key(Key::Accept);
        s.key(Key::Back);
        assert_eq!(s.screen(), Screen::Ready);
        run(&mut s, 0.3);
        s.key(Key::Accept);
        assert!(!pc.borrow().orders[0].desktop);
    }

    #[test]
    fn no_focus_is_drawn_until_somebody_asks_for_it() {
        let ring = |s: &Show| s.scene().prims.iter().any(|p| matches!(p, Prim::Plate { line, alpha, .. } if *line > 0.0 && *alpha > 0.02));
        let (mut s, pc) = show(Pc::default());
        assert!(!ring(&s));
        s.key(Key::Right);
        run(&mut s, 0.5);
        assert!(ring(&s));
        s.key(Key::Left);
        s.key(Key::Accept);
        run(&mut s, 1.0);
        assert_eq!(s.screen(), Screen::Working);
        assert!(!ring(&s), "nothing to choose here, so nothing is marked");
        // a press that nobody can see the target of only shows it
        s.effects();
        s.key(Key::Accept);
        run(&mut s, 0.5);
        assert!(ring(&s) && !s.muted());
        s.key(Key::Accept);
        assert!(s.muted());
        at(&pc, Stage::Done, Some(Outcome::Done { webview: true }));
        run(&mut s, 6.0);
        assert_eq!(s.screen(), Screen::Finish);
        assert!(!ring(&s));
        // by mouse; the pointer rests where it was when the screen changed
        let b = s.widgets()[0].at.centre();
        s.pointer(b.0, b.1);
        s.jump(Screen::Ready, None);
        s.pointer(b.0, b.1);
        assert!(s.hover.is_none() && !ring(&s));
    }

    #[test]
    fn an_update_goes_on_where_the_download_ended() {
        let pc = Rc::new(RefCell::new(Pc::default()));
        let look = Look { lang: Lang::En, calm: false, contrast: false, preview: false };
        let mut s = Show::update(Box::new(Fake(pc.clone())), Box::new(FakeJob(pc.clone())), "0.5.1", look);
        let lit = |s: &Show| s.scene().mark.lit.map(|l| (l * 10.0).round() as i32);
        assert_eq!(lit(&s), [10, 10, 10, 0, 0]);
        assert!(s.scene().prims.iter().any(|p| matches!(p, Prim::Text { alpha, .. } if *alpha > 0.7)), "the words stand already");
        run(&mut s, 1.0);
        assert_eq!(lit(&s), [10, 10, 10, 0, 0]);
        pc.borrow_mut().now = Some(Report { done: 1, total: 2, ..Report::at(Stage::Files) });
        run(&mut s, 3.0);
        assert!((4..=5).contains(&lit(&s)[3]) && lit(&s)[4] == 0);
        at(&pc, Stage::Done, None);
        run(&mut s, 3.0);
        assert_eq!(lit(&s), [10; 5]);
    }

    #[test]
    fn an_update_is_silent_and_waits_for_nothing() {
        let pc = Rc::new(RefCell::new(Pc::default()));
        let mut s = Show::update(
            Box::new(Fake(pc.clone())),
            Box::new(FakeJob(pc.clone())),
            "0.5.1",
            Look { lang: Lang::En, calm: false, contrast: false, preview: false },
        );
        at(&pc, Stage::Files, None);
        run(&mut s, 1.0);
        at(&pc, Stage::Done, Some(Outcome::Done { webview: true }));
        run(&mut s, 0.3);
        let e = s.effects();
        assert!(e.contains(&Effect::Quit(0)));
        assert!(!e.iter().any(|e| matches!(e, Effect::Sound(_) | Effect::StartHex)), "starting Hex is the part of the installer");
    }

    #[test]
    fn versions_compare_by_number() {
        use std::cmp::Ordering::*;
        assert_eq!(compare("0.4.10", "0.4.9"), Greater);
        assert_eq!(compare("0.5.0-beta", "0.5.0"), Less);
        assert_eq!(compare("v0.5", "0.5.0"), Equal);
    }

    #[test]
    fn every_button_is_on_the_picture_and_none_cover_each_other() {
        for lang in Lang::ALL {
            for installed in [None, Some("0.4.9"), Some("0.5.0"), Some("0.6.0")] {
                for sc in [
                    Screen::Ready,
                    Screen::Options,
                    Screen::Running,
                    Screen::Leave,
                    Screen::Denied,
                    Screen::NoSpace,
                    Screen::NoNetwork,
                    Screen::Damaged,
                    Screen::Failed,
                    Screen::Finish,
                ] {
                    let pc = Rc::new(RefCell::new(Pc { installed: installed.map(Into::into), ..Default::default() }));
                    let mut s = Show::new(Box::new(Fake(pc)), "0.5.0", Look { lang, calm: true, contrast: false, preview: false });
                    s.jump(sc, Some(Why::Start("A long reason in the words of Windows, which can take more than one line on this screen".into())));
                    let w = s.widgets();
                    for (i, a) in w.iter().enumerate() {
                        assert!(a.at.x >= 0.0 && a.at.y >= 0.0 && a.at.x + a.at.w <= W && a.at.y + a.at.h <= H, "{sc:?} {a:?}");
                        for b in &w[i + 1..] {
                            let apart = a.at.x + a.at.w <= b.at.x || b.at.x + b.at.w <= a.at.x || a.at.y + a.at.h <= b.at.y || b.at.y + b.at.h <= a.at.y;
                            assert!(apart, "{sc:?}: {} and {}", a.label, b.label);
                        }
                    }
                }
            }
        }
    }
}
