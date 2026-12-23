//! What the desktop does for a program: the system's own "choose a folder / a file" dialogs and the clipboard.

use crate::caps::Support;
use crate::error::Result;
use std::path::{Path, PathBuf};

pub type Job = Box<dyn FnOnce() + Send>;

/// The app's window, as far as a dialog needs it. The platform layer does not know Tauri.
pub struct Window<'a> {
    /// `HWND` on Windows, 0 elsewhere or without a window.
    pub handle: isize,
    /// Runs the job on the thread of the user interface and returns at once. `false`: that thread is gone.
    pub on_main: &'a dyn Fn(Job) -> bool,
}

/// What a file dialog offers first. What is in the chosen file is always checked afterwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Files {
    /// A program, shortcut or link: whatever starts a game on this OS.
    Games,
    Pictures,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Error,
    Warning,
}

/// Dialogs block the calling thread until the user answers, so they are never asked for on the main thread.
pub trait Dialogs: Send + Sync {
    fn support(&self) -> Support;
    /// A plain box with a text, before there is a window or a page; works from any thread and whatever `support` says. `ask`: with Yes and
    /// No instead of OK, `Some(true)` = yes. `None`: nothing here can show a box, so the caller has to say it elsewhere.
    fn message(&self, _tone: Tone, _ask: bool, _text: &str) -> Option<bool> {
        None
    }
    /// `Ok(None)`: cancelled.
    fn pick_folder(&self, window: &Window, title: &str) -> Result<Option<PathBuf>>;
    /// `filter`: the name of that kind of files, already translated.
    fn pick_file(&self, window: &Window, title: &str, filter: &str, files: Files) -> Result<Option<PathBuf>>;
}

/// A decoded picture, 3 bytes per point.
pub struct Picture {
    pub rgb: Vec<u8>,
    pub width: usize,
    pub height: usize,
}

pub trait Clipboard: Send + Sync {
    fn support(&self) -> Support;
    /// Puts the file (for chats and the file manager) and, for a picture, its content (for editors) on the clipboard. `picture` is
    /// called only by systems that need the decoded points.
    fn copy_file(&self, window: &Window, path: &Path, picture: &dyn Fn() -> Option<Picture>) -> Result<()>;
}

/// The same answer to every question (tests).
pub struct FixedAnswer(pub Option<PathBuf>);

impl Dialogs for FixedAnswer {
    fn support(&self) -> Support {
        Support::Full
    }
    fn pick_folder(&self, _: &Window, _: &str) -> Result<Option<PathBuf>> {
        Ok(self.0.clone())
    }
    fn pick_file(&self, _: &Window, _: &str, _: &str, _: Files) -> Result<Option<PathBuf>> {
        Ok(self.0.clone())
    }
}
