//! Folder and file dialogs of the shell, and the clipboard.

use crate::caps::Support;
use crate::desk::{Clipboard, Dialogs, Files, Picture, Tone, Window};
use crate::error::{PlatformError, Result};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::GlobalFree;
use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

/// Longest path the shell gives back.
const LONG: usize = 32768;

fn text(s: &str) -> Vec<u16> {
    s.replace('\0', " ").encode_utf16().chain([0]).collect()
}

fn path_in(buf: &[u16]) -> Option<PathBuf> {
    let n = buf.iter().position(|c| *c == 0).unwrap_or(0);
    (n > 0).then(|| PathBuf::from(std::ffi::OsString::from_wide(&buf[..n])))
}

pub struct WinDialogs;

impl Dialogs for WinDialogs {
    fn support(&self) -> Support {
        Support::Full
    }

    fn message(&self, tone: Tone, ask: bool, body: &str) -> Option<bool> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, IDYES, MB_ICONERROR, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO};
        let icon = if tone == Tone::Error { MB_ICONERROR } else { MB_ICONWARNING };
        let buttons = if ask { MB_YESNO } else { MB_OK };
        // SAFETY: both strings are NUL-terminated and live until the call returns; a null owner window is allowed.
        let r =
            unsafe { MessageBoxW(std::ptr::null_mut(), text(body).as_ptr(), text("Hex Launcher").as_ptr(), icon | buttons | MB_SETFOREGROUND | MB_TOPMOST) };
        (r != 0).then_some(!ask || r == IDYES)
    }

    fn pick_folder(&self, window: &Window, title: &str) -> Result<Option<PathBuf>> {
        use windows_sys::Win32::System::Com::CoTaskMemFree;
        use windows_sys::Win32::System::Ole::{OleInitialize, OleUninitialize};
        use windows_sys::Win32::UI::Shell::{SHBrowseForFolderW, SHGetPathFromIDListEx, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW};
        let t = text(title);
        let mut name = [0u16; 260];
        let mut path = vec![0u16; LONG];
        // SAFETY: BROWSEINFOW is plain data (all-zero is valid); `t`, `name` (MAX_PATH, as the API asks) and `path` (its length is
        // passed) outlive the calls; the returned list is freed once; OLE is released only when its start succeeded on this thread.
        let ok = unsafe {
            let ole = OleInitialize(std::ptr::null()) >= 0;
            let mut b: BROWSEINFOW = std::mem::zeroed();
            b.hwndOwner = window.handle as _;
            b.pszDisplayName = name.as_mut_ptr();
            b.lpszTitle = t.as_ptr();
            b.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE;
            let list = SHBrowseForFolderW(&b);
            let ok = !list.is_null() && SHGetPathFromIDListEx(list, path.as_mut_ptr(), LONG as u32, 0) != 0;
            CoTaskMemFree(list.cast());
            if ole {
                OleUninitialize();
            }
            ok
        };
        Ok(path_in(&path).filter(|_| ok))
    }

    fn pick_file(&self, window: &Window, title: &str, filter: &str, files: Files) -> Result<Option<PathBuf>> {
        use windows_sys::Win32::UI::Controls::Dialogs::{
            GetOpenFileNameW, OFN_DONTADDTORECENT, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NODEREFERENCELINKS, OFN_PATHMUSTEXIST, OPENFILENAMEW,
        };
        let kinds = match files {
            Files::Games => "*.exe;*.lnk;*.url",
            Files::Pictures => "*.png;*.jpg;*.jpeg;*.ico;*.icns",
            Files::Addons => "*.hexaddon",
        };
        // "label\0*.exe;*.lnk;*.url\0All files\0*.*\0\0"
        let mut f: Vec<u16> = [filter, kinds, "All files (*.*)", "*.*"].iter().flat_map(|p| text(p)).collect();
        f.push(0);
        let t = text(title);
        let mut file = vec![0u16; LONG];
        // SAFETY: OPENFILENAMEW is plain data; all-zero is a valid initial value.
        let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = window.handle as _;
        ofn.lpstrFilter = f.as_ptr();
        ofn.nFilterIndex = 1;
        ofn.lpstrFile = file.as_mut_ptr();
        ofn.nMaxFile = file.len() as u32;
        ofn.lpstrTitle = t.as_ptr();
        // NODEREFERENCELINKS: a picked shortcut stays the shortcut (its target, arguments and folder are read by the app)
        ofn.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY | OFN_DONTADDTORECENT | OFN_NODEREFERENCELINKS;
        // SAFETY: every pointer in `ofn` (filter, file buffer, title) points into a Vec that outlives the call; lStructSize is set.
        let ok = unsafe { GetOpenFileNameW(&mut ofn) } != 0;
        Ok(path_in(&file).filter(|_| ok))
    }
}

const CF_DIB: u32 = 8;
const CF_HDROP: u32 = 15;
const CF_UNICODETEXT: u32 = 13;

/// UTF-16 with a zero at the end; a zero inside would cut it off.
fn utf16_text(t: &str) -> Vec<u8> {
    t.replace('\0', "").replace("\r\n", "\n").replace('\n', "\r\n").encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// A 24-bit bottom-up device independent bitmap of an RGB picture.
fn dib(p: &Picture) -> Vec<u8> {
    let (w, h) = (p.width, p.height);
    let row = (w * 3).div_ceil(4) * 4;
    let mut out = Vec::with_capacity(40 + row * h);
    out.extend(40u32.to_le_bytes());
    out.extend((w as i32).to_le_bytes());
    out.extend((h as i32).to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(24u16.to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend(((row * h) as u32).to_le_bytes());
    out.extend([0u8; 16]);
    for y in (0..h).rev() {
        let line = &p.rgb[y * w * 3..(y + 1) * w * 3];
        out.extend(line.as_chunks::<3>().0.iter().flat_map(|p| [p[2], p[1], p[0]]));
        out.resize(out.len() + row - w * 3, 0);
    }
    out
}

/// DROPFILES header plus a double-null-terminated list with the one path.
fn hdrop(path: &Path) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend(20u32.to_le_bytes());
    out.extend([0u8; 12]);
    out.extend(1u32.to_le_bytes()); // fWide
    out.extend(path.as_os_str().encode_wide().chain([0, 0]).flat_map(u16::to_le_bytes));
    out
}

pub struct WinClipboard;

impl Clipboard for WinClipboard {
    fn support(&self) -> Support {
        Support::Full
    }

    fn copy_file(&self, window: &Window, path: &Path, picture: &dyn Fn() -> Option<Picture>) -> Result<()> {
        let mut formats = vec![(CF_HDROP, hdrop(path))];
        formats.extend(picture().map(|p| (CF_DIB, dib(&p))));
        copy(window, formats)
    }

    fn copy_text(&self, window: &Window, t: &str) -> Result<()> {
        copy(window, vec![(CF_UNICODETEXT, utf16_text(t))])
    }
}

fn copy(window: &Window, formats: Vec<(u32, Vec<u8>)>) -> Result<()> {
    // SAFETY: the clipboard is opened and closed here; every block is allocated with the length that is copied into it, and
    // Windows owns a block once SetClipboardData took it (it is freed only when that call failed).
    unsafe {
        // another program may hold the clipboard for a moment
        if !(0..10).any(|i| {
            if i > 0 {
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
            OpenClipboard(window.handle as _) != 0
        }) {
            return Err(PlatformError::Other("the clipboard is busy".into()));
        }
        EmptyClipboard();
        let mut ok = false;
        for (id, bytes) in formats {
            let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
            if mem.is_null() {
                continue;
            }
            let p = GlobalLock(mem);
            if p.is_null() {
                GlobalFree(mem);
                continue;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), p.cast(), bytes.len());
            GlobalUnlock(mem);
            if SetClipboardData(id, mem).is_null() {
                GlobalFree(mem);
            } else {
                ok = true;
            }
        }
        CloseClipboard();
        ok.then_some(()).ok_or_else(|| PlatformError::Other("the clipboard refused the data".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_for_the_clipboard() {
        assert_eq!(utf16_text("я\nb\0"), [0x4f, 0x04, 13, 0, 10, 0, b'b', 0, 0, 0]);
    }

    #[test]
    fn dib_rows_are_bottom_up_bgr_and_padded() {
        let d = dib(&Picture { rgb: vec![1, 2, 3, 4, 5, 6], width: 1, height: 2 });
        assert_eq!(&d[40..], [6, 5, 4, 0, 3, 2, 1, 0]);
    }
}
