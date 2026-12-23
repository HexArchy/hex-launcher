//! What the setup needs from the computer, behind traits: `win::system` does it, `preview` pretends, the tests put a fake here.

use std::path::{Path, PathBuf};

/// Room for the program itself, its uninstaller and a little air, when the build did not say how big the files are.
const FALLBACK_BYTES: u64 = 60 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
    /// Version of the Hex that is installed now.
    pub installed: Option<String>,
    /// Where Hex is, or where it will go.
    pub dir: PathBuf,
    pub running: bool,
    /// It runs only for another user who is signed in too.
    pub elsewhere: bool,
    pub webview: bool,
    /// Free bytes on the drive of `dir`; `None` when Windows did not say, and then nobody is stopped.
    pub free: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Order {
    /// Only when the user picked a folder of their own.
    pub dir: Option<PathBuf>,
    pub desktop: bool,
    pub autostart: bool,
}

/// The five things that happen, in this order: one piece of the mark each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Unpack,
    Permission,
    Files,
    Finish,
    WebView,
    Done,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// `webview`: its installer reported no trouble.
    Done {
        webview: bool,
    },
    Denied,
    NoNetwork,
    Damaged,
    Failed(Why),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    Code(u32),
    Locked,
    Start(String),
    Unpack(String),
    WebView,
    /// The disk filled up on the way.
    Full,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub stage: Stage,
    /// Bytes of the current stage, when they can be counted. `total` 0 = they cannot.
    pub done: u64,
    pub total: u64,
    pub outcome: Option<Outcome>,
}

impl Report {
    pub fn at(stage: Stage) -> Self {
        Report { stage, done: 0, total: 0, outcome: None }
    }
}

/// Work that is going on elsewhere (a thread, another process). `poll` never waits.
pub trait Job {
    fn poll(&mut self) -> Report;
}

pub trait Host {
    /// `dir`: a folder the user picked.
    fn facts(&mut self, dir: Option<&Path>) -> Facts;
    /// Asks Hex to close. Never ends it by force: the NSIS installer does what is left.
    fn close_hex(&mut self);
    fn begin(&mut self, order: &Order) -> Box<dyn Job>;
    /// Where the setup writes what it did.
    fn log(&self) -> PathBuf;
    fn needed(&self) -> u64 {
        FALLBACK_BYTES
    }
}
