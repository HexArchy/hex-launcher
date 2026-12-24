//! macOS bodies for the desktop: the system's open panel and the clipboard, through AppKit in Hex's own process. A panel of
//! `osascript` belongs to another program: it can open behind the window, and the user's permission for the chosen folder
//! would not be Hex's.

use crate::desk::Tone;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSModalResponseOK, NSOpenPanel, NSPasteboard};
use objc2_foundation::{MainThreadMarker, NSArray, NSData, NSFileManager, NSString, NSURL};
use std::ffi::c_void;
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

#[allow(unsafe_code, reason = "CoreFoundation call")]
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFUserNotificationDisplayAlert(
        timeout: f64,
        flags: usize,
        icon: *const c_void,
        sound: *const c_void,
        localization: *const c_void,
        header: *const c_void,
        message: *const c_void,
        default: *const c_void,
        alternate: *const c_void,
        other: *const c_void,
        response: *mut usize,
    ) -> i32;
}

/// A system alert. Not `NSAlert`: that needs the main thread and a running application, and this must work before both.
#[allow(unsafe_code, reason = "CoreFoundation call")]
pub fn message(tone: Tone, text: &str, (yes, no): (&str, Option<&str>)) -> Option<bool> {
    let ns = |s: &str| NSString::from_str(&s.replace('\0', " "));
    let (title, text, yes, no) = (ns("Hex Launcher"), ns(text), ns(yes), no.map(ns));
    let cf = |s: &NSString| std::ptr::from_ref(s).cast::<c_void>();
    let null = std::ptr::null();
    // kCFUserNotificationStopAlertLevel, kCFUserNotificationCautionAlertLevel
    let level = if tone == Tone::Error { 0 } else { 2 };
    let mut answer = usize::MAX;
    // SAFETY: NSString is toll-free bridged to CFString; all strings and `answer` outlive the call, which keeps none of them; the
    // other pointers may be null.
    let r = unsafe {
        CFUserNotificationDisplayAlert(0.0, level, null, null, null, cf(&title), cf(&text), cf(&yes), no.as_deref().map_or(null, cf), null, &mut answer)
    };
    // the low two bits name the button: 0 = the default one
    (r == 0).then_some(answer & 3 == 0)
}

/// Moves the file to the Trash; an error where the volume has none.
pub fn trash(path: &Path) -> Result<(), String> {
    let p = path.to_str().ok_or("not a text path")?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(p));
    NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&url, None).map_err(|e| e.localizedDescription().to_string())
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
