use super::table::{client, Client, Download};
use hex_core::Source;
use hex_platform::setups::{was_refused, Setup, Signer};
use hex_platform::Os;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// Room for the unpacked parts next to the setup itself.
const SPARE: u64 = 300 << 20;
/// How often Hex looks whether the launcher is there. Only while a setup it opened is open.
const LOOK: Duration = Duration::from_secs(3);
/// In looks: files of a launcher appear before its setup is through.
const SETTLED: u32 = 2;
/// The same when the system does not say whether the setup is still open.
const SETTLED_BLIND: u32 = 7;
/// The launcher is there but its setup stays open: some stay in the background, some at a "Finish" button.
const SETTLED_OPEN: u32 = 40;
/// The setup has gone and nothing came of it. Small ones hand over to a second program, so this takes a while.
const GONE: u32 = 15;
/// After [`GONE`] Hex says so, and keeps an eye on it a little longer.
const GONE_FOR_GOOD: u32 = 200;
/// Two hours: a setup nobody answers.
const LOOKS: u32 = 2400;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Downloading,
    Checking,
    /// Downloaded and checked: waits for a press.
    Ready,
    /// The company's window is open.
    Open,
    Done,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Issue {
    Network,
    /// The address gives something else today: gone, moved to another host, far too large.
    Address,
    /// Not signed by the company. The file is deleted.
    Signature,
    Space,
    /// The person said no to the system's question; the setup can be opened again.
    Denied,
    /// The setup was closed and the launcher is not there; it can be opened again.
    NotFinished,
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub source: Source,
    pub app: &'static str,
    pub phase: Phase,
    pub bytes_done: u64,
    pub bytes_total: Option<u64>,
    pub issue: Option<Issue>,
    pub started_at: i64,
    pub finished_at: Option<i64>,
}

/// Everything outside: network, system, library, page.
pub trait Hands: Send + Sync {
    fn fetch(&self, d: &Download, dest: &Path, progress: &mut dyn FnMut(u64, Option<u64>) -> bool) -> Result<(), String>;
    fn check(&self, file: &Path, signer: Signer) -> hex_platform::Result<Box<dyn Setup>>;
    fn tidy(&self, dir: &Path);
    fn free_bytes(&self, dir: &Path) -> Option<u64>;
    fn installed(&self, s: Source) -> bool;
    fn wait(&self, d: Duration);
    /// Unix seconds.
    fn now(&self) -> i64;
    fn changed(&self, view: Option<&View>);
    /// The launcher has come: its games can be read now.
    fn arrived(&self, s: Source);
}

#[derive(Default)]
struct Inner {
    /// Which job, or which look after a setup, may still write here.
    turn: u64,
    view: Option<View>,
    setup: Option<Box<dyn Setup>>,
    dir: PathBuf,
    /// Cancelled while the company's window was open: it still reads its file, so the hold on it stays until that window is gone.
    open_still: Vec<(Box<dyn Setup>, PathBuf)>,
}

pub struct Clients {
    root: PathBuf,
    os: Os,
    hands: Arc<dyn Hands>,
    inner: Mutex<Inner>,
}

impl Clients {
    /// `root` is a folder of its own: everything in it is removed.
    pub fn new(root: PathBuf, os: Os, hands: Arc<dyn Hands>) -> Arc<Clients> {
        Arc::new(Clients { root, os, hands, inner: Mutex::default() })
    }

    pub fn client(&self, s: Source) -> Option<Client> {
        client(self.os, s)
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn view(&self) -> Option<View> {
        self.lock().view.clone()
    }

    /// What a Hex that was closed in the middle left behind. Off the UI thread, before the first [`Self::start`].
    pub fn tidy_leftovers(&self) {
        // not the folder of a download that has begun meanwhile
        self.tidy_others();
        let _ = std::fs::remove_dir(&self.root);
    }

    /// Starts the download. A second press on the same launcher changes nothing, one on another has to wait.
    pub fn start(self: &Arc<Self>, s: Source) -> Result<View, &'static str> {
        let c = self.client(s).ok_or("nothing to get for this source")?;
        let d = c.download.ok_or("only a page for this source")?;
        let mut i = self.lock();
        if let Some(v) = &i.view {
            let working = matches!(v.phase, Phase::Downloading | Phase::Checking | Phase::Open);
            if v.source == s && (working || v.phase == Phase::Ready) {
                return Ok(v.clone());
            }
            if working {
                return Err("busy");
            }
        }
        self.clear(&mut i);
        let now = self.hands.now();
        // a name of its own: a folder of an earlier try may still be in use
        i.dir = self.root.join(format!("{now}-{}", i.turn));
        let view = View {
            source: s,
            app: c.app,
            phase: Phase::Downloading,
            bytes_done: 0,
            bytes_total: Some(d.bytes),
            issue: None,
            started_at: now,
            finished_at: None,
        };
        i.view = Some(view.clone());
        let (turn, dir) = (i.turn, i.dir.clone());
        drop(i);
        self.hands.changed(Some(&view));
        let me = self.clone();
        std::thread::spawn(move || {
            me.tidy_others();
            let end = me.get(turn, &d, &dir);
            me.settle(turn, end);
        });
        Ok(view)
    }

    /// Ends whatever is going on and forgets it. A setup that is open stays open: it is the person's.
    pub fn cancel(&self) {
        let mut i = self.lock();
        self.clear(&mut i);
        drop(i);
        self.hands.changed(None);
    }

    fn clear(&self, i: &mut Inner) {
        i.turn += 1;
        i.view = None;
        let dir = std::mem::take(&mut i.dir);
        if let Some(mut setup) = i.setup.take() {
            if setup.running() == Some(true) {
                i.open_still.push((setup, dir));
                return;
            }
            // first the hold on the file, then the file
        }
        if dir != PathBuf::new() {
            self.hands.tidy(&dir);
        }
    }

    /// Changes the view of this turn and tells the page; `false` when the turn is over.
    fn update(&self, turn: u64, f: impl FnOnce(&mut Inner)) -> bool {
        let mut i = self.lock();
        if i.turn != turn {
            return false;
        }
        f(&mut i);
        let v = i.view.clone();
        drop(i);
        self.hands.changed(v.as_ref());
        true
    }

    fn say(&self, turn: u64, phase: Phase, issue: Option<Issue>) -> bool {
        self.update(turn, |i| set(i, phase, issue))
    }

    fn get(&self, turn: u64, d: &Download, dir: &Path) -> Result<Box<dyn Setup>, Issue> {
        std::fs::create_dir_all(dir).map_err(|_| Issue::Other)?;
        let short = |need: u64| self.hands.free_bytes(dir).is_some_and(|free| free < need);
        if short(d.bytes + SPARE) {
            return Err(Issue::Space);
        }
        let file = dir.join(d.file);
        let mut told = 0;
        let got = self.hands.fetch(d, &file, &mut |done, total| {
            // about a hundred steps, however large it is
            if done < told + (total.unwrap_or(d.bytes) / 100).max(64 << 10) && Some(done) != total {
                return self.lock().turn == turn;
            }
            told = done;
            self.update(turn, |i| {
                if let Some(v) = &mut i.view {
                    v.bytes_done = done;
                    v.bytes_total = total.or(Some(d.bytes.max(done)));
                }
            })
        });
        if let Err(e) = got {
            let moved = ["larger", "hosts", "redirects", "status code 4"].iter().any(|w| e.contains(w));
            return Err(match () {
                () if short(SPARE / 10) => Issue::Space,
                () if moved => Issue::Address,
                () => Issue::Network,
            });
        }
        if !self.say(turn, Phase::Checking, None) {
            return Err(Issue::Other);
        }
        self.hands.check(&file, d.signer).map_err(|e| match e {
            hex_platform::PlatformError::Invalid(_) => Issue::Signature,
            // the system could not check it or mark it: not opened either, and no word against its maker
            _ => Issue::Other,
        })
    }

    /// The end of the download. A turn that is over cleans up after itself: its folder could not go while the file was being written.
    fn settle(&self, turn: u64, end: Result<Box<dyn Setup>, Issue>) {
        let mut end = Some(end);
        let ours = self.update(turn, |i| match end.take() {
            Some(Ok(setup)) => {
                i.setup = Some(setup);
                set(i, Phase::Ready, None);
            }
            Some(Err(issue)) => {
                set(i, Phase::Failed, Some(issue));
                let dir = std::mem::take(&mut i.dir);
                self.hands.tidy(&dir);
                self.stamp(i);
            }
            None => {}
        });
        if !ours {
            drop(end);
            self.tidy_others();
        }
    }

    /// Every folder but the current one.
    fn tidy_others(&self) {
        let mut i = self.lock();
        i.open_still.retain_mut(|(setup, _)| setup.running() == Some(true));
        for d in std::fs::read_dir(&self.root).into_iter().flatten().flatten().map(|d| d.path()) {
            if d != i.dir && !i.open_still.iter().any(|(_, used)| *used == d) {
                self.hands.tidy(&d);
            }
        }
    }

    fn stamp(&self, i: &mut Inner) {
        if let Some(v) = &mut i.view {
            v.finished_at = Some(self.hands.now());
        }
    }

    /// Opens the setup that is ready. Blocks while the system asks for permission.
    pub fn open(self: &Arc<Self>) -> Result<View, &'static str> {
        let mut i = self.lock();
        let ready = i.view.as_ref().is_some_and(|v| v.phase == Phase::Ready);
        let Some(mut setup) = i.setup.take_if(|_| ready) else {
            return i.view.clone().filter(|v| v.phase == Phase::Open).ok_or("nothing to open");
        };
        // a look that still goes on after an earlier opening ends here
        i.turn += 1;
        let turn = i.turn;
        set(&mut i, Phase::Open, None);
        let v = i.view.clone();
        drop(i);
        self.hands.changed(v.as_ref());
        let opened = setup.open();
        let kept = self.update(turn, |i| {
            i.setup = Some(setup);
            match &opened {
                Ok(()) => {}
                Err(e) => set(i, Phase::Ready, Some(if was_refused(e) { Issue::Denied } else { Issue::Other })),
            }
        });
        if !kept {
            self.tidy_others();
        } else if opened.is_ok() {
            let me = self.clone();
            std::thread::spawn(move || me.watch(turn));
        }
        self.view().ok_or("cancelled")
    }

    fn watch(&self, turn: u64) {
        let (mut there, mut gone) = (0, 0);
        for _ in 0..LOOKS {
            self.hands.wait(LOOK);
            let mut i = self.lock();
            if i.turn != turn {
                return;
            }
            let Some(s) = i.view.as_ref().map(|v| v.source) else { return };
            let running = i.setup.as_mut().and_then(|x| x.running());
            drop(i);
            there = if self.hands.installed(s) { there + 1 } else { 0 };
            gone = if running == Some(false) { gone + 1 } else { 0 };
            let enough = match running {
                Some(false) => SETTLED,
                None => SETTLED_BLIND,
                Some(true) => SETTLED_OPEN,
            };
            if there >= enough {
                let ours = self.update(turn, |i| {
                    i.setup = None;
                    let dir = std::mem::take(&mut i.dir);
                    self.hands.tidy(&dir);
                    set(i, Phase::Done, None);
                    self.stamp(i);
                });
                if ours {
                    self.hands.arrived(s);
                }
                return;
            }
            if there == 0 && gone == GONE {
                self.say(turn, Phase::Ready, Some(Issue::NotFinished));
            }
            if gone >= GONE_FOR_GOOD {
                return;
            }
        }
        self.say(turn, Phase::Ready, Some(Issue::NotFinished));
    }
}

fn set(i: &mut Inner, phase: Phase, issue: Option<Issue>) {
    if let Some(v) = &mut i.view {
        v.phase = phase;
        v.issue = issue;
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
