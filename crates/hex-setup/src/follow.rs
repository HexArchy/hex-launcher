//! An update that the NSIS installer is doing, seen from the picture beside it. The installer's own window is invisible meanwhile, so
//! this also notices when it has stopped or gone, and never stays behind. It never starts Hex: that is the installer's part, once
//! (installer/hooks.nsh), whether the update worked or not.

use crate::cli::Update;
use crate::host::{Job, Outcome, Report, Stage, Why};
use crate::work::stage_of;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Installer {
    Works,
    /// It could not go on and waits, unseen, for somebody to press its only button.
    Stopped,
    Gone,
    /// Started by something that did not say which window it has.
    Unknown,
}

pub trait Eyes {
    /// Seconds since the picture stands.
    fn now(&self) -> f32;
    /// `<token> <word>`, what the installer said last.
    fn word(&self) -> String;
    /// Bytes of the new program on the disk; 0 while the old one is there.
    fn written(&self) -> u64;
    fn installer(&self) -> Installer;
    /// Presses that button: the installer puts the old Hex back, starts it and ends.
    fn go_on(&mut self);
    /// A window of Hex is on the screen again.
    fn hex_is_back(&self) -> bool;
}

/// Hex may take this long to show its window.
const START: f32 = 6.0;
/// A slow disk is no reason to leave, an installer nobody hears of is.
const LONGEST: f32 = 180.0;
/// So long a state has to last before it is believed: the installer's pages change in between.
const SURE: f32 = 0.6;
/// Longer than the picture needs to press the button itself.
const ALONE: f32 = 2.0;

pub struct Follow<E> {
    about: Update,
    eyes: E,
    last: Stage,
    done: Option<f32>,
    odd: Option<(Installer, f32)>,
    pressed: bool,
}

impl<E: Eyes> Follow<E> {
    pub fn new(about: Update, eyes: E) -> Self {
        Follow { about, eyes, last: Stage::Permission, done: None, odd: None, pressed: false }
    }

    fn judge(&mut self, now: f32) -> Option<Outcome> {
        let failed = Some(Outcome::Failed(Why::Code(0)));
        if self.eyes.word() == format!("{} failed", self.about.token) {
            return failed;
        }
        if self.last == Stage::Done {
            let since = now - *self.done.get_or_insert(now);
            return (!self.about.restart || self.eyes.hex_is_back() || since > START).then_some(Outcome::Done { webview: true });
        }
        let state = self.eyes.installer();
        if state == Installer::Works {
            self.odd = None;
            return None;
        }
        let since = match self.odd {
            Some((s, at)) if s == state => now - at,
            _ => {
                self.odd = Some((state, now));
                0.0
            }
        };
        match state {
            Installer::Gone if since >= SURE => return failed,
            // before the first word its button means "cancel", and that is not ours to press
            Installer::Stopped if since >= SURE && !self.pressed && self.last >= Stage::Files => {
                self.pressed = true;
                self.eyes.go_on();
            }
            _ => {}
        }
        if now > LONGEST {
            return failed;
        }
        None
    }
}

impl<E: Eyes> Job for Follow<E> {
    fn poll(&mut self) -> Report {
        if let Some((s, _)) = stage_of(&self.eyes.word(), &self.about.token) {
            self.last = s;
        }
        let mut r = Report::at(self.last.max(Stage::Files));
        if r.stage == Stage::Files {
            r.total = self.about.kb * 1024;
            r.done = self.eyes.written().min(r.total);
        }
        let now = self.eyes.now();
        r.outcome = self.judge(now);
        r
    }
}

/// A second copy of this program without a window. The picture can be ended by force while the installer is copying; when the installer
/// then has to stop, nobody would see it and nobody would press its button. This one waits for just that and is gone with the installer.
pub struct Keep<E> {
    token: String,
    eyes: E,
    begun: bool,
    alone_since: Option<f32>,
    pressed: bool,
}

impl<E: Eyes> Keep<E> {
    pub fn new(token: &str, eyes: E) -> Self {
        Keep { token: token.into(), eyes, begun: false, alone_since: None, pressed: false }
    }

    /// `alone`: there is no picture and the installer's own window is still unseen. False: nothing is left to do.
    pub fn look(&mut self, alone: bool) -> bool {
        let state = self.eyes.installer();
        if matches!(state, Installer::Gone | Installer::Unknown) {
            return false;
        }
        self.begun |= stage_of(&self.eyes.word(), &self.token).is_some();
        if !(alone && self.begun && state == Installer::Stopped) {
            self.alone_since = None;
            return true;
        }
        let now = self.eyes.now();
        if now - *self.alone_since.get_or_insert(now) >= ALONE && !self.pressed {
            self.pressed = true;
            self.eyes.go_on();
        }
        true
    }
}

/// The frame clock of the picture has stopped: the program ends itself, so that no dead picture stays on the screen.
/// `beat`: seconds since the last frame; none yet while the window is still being made.
pub fn hangs(beat: Option<f32>, age: f32) -> bool {
    beat.map_or(age > 15.0, |b| b > 5.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    struct Pc {
        now: f32,
        word: &'static str,
        written: u64,
        installer: Installer,
        pressed: usize,
        back: bool,
    }
    struct Fake(Rc<RefCell<Pc>>);
    impl Eyes for Fake {
        fn now(&self) -> f32 {
            self.0.borrow().now
        }
        fn word(&self) -> String {
            self.0.borrow().word.into()
        }
        fn written(&self) -> u64 {
            self.0.borrow().written
        }
        fn installer(&self) -> Installer {
            self.0.borrow().installer
        }
        fn go_on(&mut self) {
            self.0.borrow_mut().pressed += 1;
        }
        fn hex_is_back(&self) -> bool {
            self.0.borrow().back
        }
    }

    fn begin() -> (Follow<Fake>, Rc<RefCell<Pc>>) {
        let pc = Rc::new(RefCell::new(Pc { now: 0.0, word: "", written: 0, installer: Installer::Works, pressed: 0, back: false }));
        (Follow::new(Update { kb: 10, token: "u7".into(), restart: true, ..Default::default() }, Fake(pc.clone())), pc)
    }
    fn wait(f: &mut Follow<Fake>, pc: &Rc<RefCell<Pc>>, secs: f32) -> Option<Outcome> {
        let end = pc.borrow().now + secs;
        while pc.borrow().now < end {
            pc.borrow_mut().now += 0.1;
            let o = f.poll().outcome;
            if o.is_some() {
                return o;
            }
        }
        None
    }
    const FAILED: Option<Outcome> = Some(Outcome::Failed(Why::Code(0)));

    #[test]
    fn the_picture_stays_until_hex_is_back() {
        let (mut f, pc) = begin();
        (pc.borrow_mut().word, pc.borrow_mut().written) = ("u7 files", 5 * 1024);
        assert_eq!((f.poll().done, f.poll().total), (5 * 1024, 10 * 1024));
        pc.borrow_mut().word = "u7 done";
        assert_eq!(wait(&mut f, &pc, 3.0), None);
        // the installer has ended and Hex is still starting
        pc.borrow_mut().installer = Installer::Gone;
        assert_eq!(wait(&mut f, &pc, 1.0), None);
        pc.borrow_mut().back = true;
        assert_eq!(wait(&mut f, &pc, 0.2), Some(Outcome::Done { webview: true }));
        assert_eq!(pc.borrow().pressed, 0);
    }

    #[test]
    fn a_hex_that_does_not_come_is_not_waited_for_for_ever() {
        let (mut f, pc) = begin();
        pc.borrow_mut().word = "u7 done";
        assert_eq!(wait(&mut f, &pc, 5.5), None);
        assert!(wait(&mut f, &pc, 1.5).is_some());
    }

    #[test]
    fn a_full_disk_in_the_middle_lets_the_installer_put_the_old_one_back() {
        let (mut f, pc) = begin();
        pc.borrow_mut().word = "u7 files";
        assert_eq!(wait(&mut f, &pc, 1.0), None);
        pc.borrow_mut().installer = Installer::Stopped;
        assert_eq!(wait(&mut f, &pc, 3.0), None);
        assert_eq!(pc.borrow().pressed, 1, "once, and only once");
        pc.borrow_mut().word = "u7 failed";
        assert_eq!(wait(&mut f, &pc, 0.2), FAILED);
    }

    #[test]
    fn the_button_is_not_pressed_before_the_work_begins_or_for_a_blink() {
        let (mut f, pc) = begin();
        pc.borrow_mut().installer = Installer::Stopped;
        assert_eq!(wait(&mut f, &pc, 3.0), None);
        pc.borrow_mut().installer = Installer::Works;
        pc.borrow_mut().word = "u7 files";
        wait(&mut f, &pc, 0.5);
        pc.borrow_mut().installer = Installer::Stopped;
        wait(&mut f, &pc, 0.3);
        pc.borrow_mut().installer = Installer::Works;
        wait(&mut f, &pc, 1.0);
        assert_eq!(pc.borrow().pressed, 0);
    }

    #[test]
    fn an_installer_that_is_gone_takes_the_picture_with_it() {
        let (mut f, pc) = begin();
        // killed, or a second user's installer writes its own words over ours
        (pc.borrow_mut().word, pc.borrow_mut().installer) = ("u9 finish", Installer::Gone);
        assert_eq!(wait(&mut f, &pc, 2.0), FAILED);
    }

    #[test]
    fn a_slow_disk_is_waited_for_and_silence_is_not() {
        let (mut f, pc) = begin();
        pc.borrow_mut().word = "u7 files";
        assert_eq!(wait(&mut f, &pc, 600.0), None);
        let (mut f, pc) = begin();
        pc.borrow_mut().installer = Installer::Unknown;
        assert_eq!(wait(&mut f, &pc, 179.0), None);
        assert_eq!(wait(&mut f, &pc, 3.0), FAILED);
    }

    #[test]
    fn an_installer_nobody_sees_is_not_left_behind() {
        let (_, pc) = begin();
        let mut k = Keep::new("u7", Fake(pc.clone()));
        let mut wait = |secs: f32, alone: bool| {
            let end = pc.borrow().now + secs;
            let mut stay = true;
            while pc.borrow().now < end {
                pc.borrow_mut().now += 0.1;
                stay &= k.look(alone);
            }
            stay
        };
        // before the work begins the button means "cancel"
        pc.borrow_mut().installer = Installer::Stopped;
        assert!(wait(5.0, true));
        (pc.borrow_mut().word, pc.borrow_mut().installer) = ("u7 files", Installer::Works);
        assert!(wait(60.0, true));
        // with a picture, or with its own window on the screen, this is not our business
        pc.borrow_mut().installer = Installer::Stopped;
        assert!(wait(30.0, false));
        assert_eq!(pc.borrow().pressed, 0);
        // another user's update may have written over the word meanwhile
        pc.borrow_mut().word = "u9 done";
        assert!(wait(1.5, true));
        assert_eq!(pc.borrow().pressed, 0);
        assert!(wait(5.0, true));
        assert_eq!(pc.borrow().pressed, 1, "once, and only once");
        pc.borrow_mut().installer = Installer::Gone;
        assert!(!wait(0.1, true));
    }

    #[test]
    fn a_picture_that_stands_still_ends() {
        assert!(!hangs(Some(0.3), 60.0) && hangs(Some(5.1), 60.0));
        assert!(!hangs(None, 9.0) && hangs(None, 16.0));
    }

    /// The other half of the promise, in the installer's own script: Hex starts once after success (Tauri's template) and once after a
    /// failure (ours), and the old program is put back before that.
    #[test]
    fn the_installer_starts_the_old_hex_once_after_a_failure() {
        let s = include_str!("../../hex-app/installer/hooks.nsh");
        assert_eq!(s.matches("RunAsUser").count(), 1);
        let failed = s.split("Function .onInstFailed").nth(1).unwrap().split("FunctionEnd").next().unwrap();
        let back = failed.find("Rename \"$HexOld\"").unwrap();
        assert!(back < failed.find("RunAsUser").unwrap());
    }

    /// The installer has administrator rights, and NSIS's own `RMDir /r` goes through junctions a user made in their folders.
    /// Its download plugin knows plain HTTP only.
    #[test]
    fn the_installer_trusts_no_folder_of_a_user_and_no_plain_download() {
        let s = include_str!("../../hex-app/installer/hooks.nsh");
        let code: Vec<&str> = s.lines().map(str::trim).filter(|l| !l.starts_with(';')).collect();
        for bad in ["RMDir /r", "NSISdl::", "$TEMP"] {
            assert!(!code.iter().any(|l| l.contains(bad)), "{bad}");
        }
        let get = code.iter().position(|l| l.contains("Get-AuthenticodeSignature")).unwrap();
        let run = code.iter().position(|l| l.starts_with("ExecWait") && l.contains("WebView2Setup.exe")).unwrap();
        assert!(get < run);
        // NSIS cuts longer text off
        assert!(code.iter().all(|l| l.len() < 1000));
        // Tauri's own section would fetch it the old way
        assert!(include_str!("../../hex-app/tauri.conf.json").contains(r#""webviewInstallMode": { "type": "skip" }"#));
    }
}
