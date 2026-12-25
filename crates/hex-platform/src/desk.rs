//! What the desktop does for a program: the system's own "choose a folder / a file" dialogs and the clipboard.

use crate::caps::Support;
use crate::error::{Capability, PlatformError, Reason, Result};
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
    /// A packed add-on, `.hexaddon`.
    Addons,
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

/// The picture as an uncompressed PNG: for a pipe to a program next door, where size does not matter and speed does.
pub fn png_of(p: &Picture) -> Option<Vec<u8>> {
    let row = p.width.checked_mul(3)?;
    let (w, h) = (u32::try_from(p.width).ok()?, u32::try_from(p.height).ok()?);
    if w == 0 || h == 0 || p.rgb.len() != row.checked_mul(p.height)? {
        return None;
    }
    // every row starts with its filter byte, 0: none
    let mut raw = Vec::with_capacity(p.rgb.len() + p.height);
    for r in p.rgb.chunks_exact(row) {
        raw.push(0);
        raw.extend_from_slice(r);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for part in raw.chunks(5552) {
        for &x in part {
            a += u32::from(x);
            b += a;
        }
        (a, b) = (a % 65521, b % 65521);
    }
    let mut z = Vec::with_capacity(raw.len() + raw.len() / 65535 * 5 + 16);
    z.extend([0x78, 0x01]);
    let blocks = raw.chunks(65535);
    let last = blocks.len() - 1;
    for (i, c) in blocks.enumerate() {
        let n = c.len() as u16;
        z.push(u8::from(i == last));
        z.extend(n.to_le_bytes());
        z.extend((!n).to_le_bytes());
        z.extend_from_slice(c);
    }
    z.extend(((b << 16) | a).to_be_bytes());

    let table: [u32; 256] = std::array::from_fn(|n| (0..8).fold(n as u32, |c, _| if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 }));
    let mut head = Vec::with_capacity(13);
    head.extend(w.to_be_bytes());
    head.extend(h.to_be_bytes());
    head.extend([8, 2, 0, 0, 0]);
    let mut out = Vec::with_capacity(z.len() + 64);
    out.extend(b"\x89PNG\r\n\x1a\n");
    for (name, data) in [(b"IHDR", &head), (b"IDAT", &z), (b"IEND", &Vec::new())] {
        let crc = name.iter().chain(data).fold(!0u32, |c, &x| table[((c ^ u32::from(x)) & 0xFF) as usize] ^ (c >> 8));
        out.extend(u32::try_from(data.len()).ok()?.to_be_bytes());
        out.extend(name);
        out.extend_from_slice(data);
        out.extend((!crc).to_be_bytes());
    }
    Some(out)
}

pub trait Clipboard: Send + Sync {
    fn support(&self) -> Support;
    /// Puts the file (for chats and the file manager) and, for a picture, its content (for editors) on the clipboard. `picture` is
    /// called only by systems that need the decoded points.
    fn copy_file(&self, window: &Window, path: &Path, picture: &dyn Fn() -> Option<Picture>) -> Result<()>;
    /// Plain text. The page copies its own; this is for what is asked for while Hex is not in front.
    fn copy_text(&self, _: &Window, _: &str) -> Result<()> {
        Err(PlatformError::unsupported(Capability::Clipboard, Reason::NotImplemented))
    }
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
