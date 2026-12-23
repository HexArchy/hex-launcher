//! macOS bodies for the desktop: the system's open panel and the clipboard, through AppKit in Hex's own process. A panel of
//! `osascript` belongs to another program: it can open behind the window, and the user's permission for the chosen folder
//! would not be Hex's.

use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSModalResponseOK, NSOpenPanel, NSPasteboard};
use objc2_foundation::{MainThreadMarker, NSArray, NSData, NSString, NSURL};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Folder,
    /// An application or any other file, starting in /Applications.
    Game,
    /// Any file: what is in it is checked after the choice.
    Picture,
}

/// Shows the panel and waits for the answer. AppKit allows it on the main thread only; elsewhere, and when the user cancels: `None`.
pub fn open_panel(title: &str, what: Pick) -> Option<PathBuf> {
    let p = NSOpenPanel::openPanel(MainThreadMarker::new()?);
    p.setCanChooseFiles(what != Pick::Folder);
    p.setCanChooseDirectories(what == Pick::Folder);
    p.setAllowsMultipleSelection(false);
    p.setCanCreateDirectories(what == Pick::Folder);
    // the panel has no title bar text on current systems
    p.setMessage(Some(&NSString::from_str(&title.replace('\0', " "))));
    if what == Pick::Game {
        p.setDirectoryURL(Some(&NSURL::fileURLWithPath(&NSString::from_str("/Applications"))));
    }
    if p.runModal() != NSModalResponseOK {
        return None;
    }
    p.URLs().firstObject()?.path().map(|s| PathBuf::from(s.to_string()))
}

/// Puts the file (for chats and the Finder) and, for a picture, its content (for editors) on the clipboard.
pub fn copy_file(path: &Path) -> Result<(), String> {
    let p = path.to_str().ok_or("not a text path")?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(p));
    let board = NSPasteboard::generalPasteboard();
    board.clearContents();
    if !board.writeObjects(&NSArray::from_retained_slice(&[ProtocolObject::from_retained(url)])) {
        return Err("the clipboard refused the file".into());
    }
    let ty = match path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("png") => "public.png",
        Some("jpg" | "jpeg") => "public.jpeg",
        _ => return Ok(()),
    };
    if let Ok(bytes) = std::fs::read(path) {
        board.setData_forType(Some(&NSData::with_bytes(&bytes)), &NSString::from_str(ty));
    }
    Ok(())
}
