//! Copying a capture to the clipboard. Linux answers "unsupported" and the page copies pictures itself.

use std::path::Path;

pub const CAN_COPY: bool = cfg!(any(windows, target_os = "macos"));

#[cfg(target_os = "macos")]
pub fn copy(_: isize, path: &Path, _: Option<(Vec<u8>, usize, usize)>) -> Result<(), String> {
    hex_platform::macos_desk::copy_file(path)
}

#[cfg(windows)]
pub use win::copy;

#[cfg(windows)]
mod win {
    #![allow(unsafe_code, reason = "Win32 clipboard")]
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

    fn wide(p: &Path) -> Vec<u16> {
        p.as_os_str().encode_wide().chain([0]).collect()
    }

    const CF_DIB: u32 = 8;
    const CF_HDROP: u32 = 15;

    /// A 24-bit bottom-up device independent bitmap of an RGB picture.
    pub(super) fn dib(rgb: &[u8], w: usize, h: usize) -> Vec<u8> {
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
            let line = &rgb[y * w * 3..(y + 1) * w * 3];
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
        out.extend(wide(path).into_iter().chain([0]).flat_map(u16::to_le_bytes));
        out
    }

    /// Puts the file (for chats and Explorer) and, for a picture, its pixels (for editors) on the clipboard.
    pub fn copy(hwnd: isize, path: &Path, rgb: Option<(Vec<u8>, usize, usize)>) -> Result<(), String> {
        let mut formats = vec![(CF_HDROP, hdrop(path))];
        if let Some((px, w, h)) = rgb {
            formats.push((CF_DIB, dib(&px, w, h)));
        }
        // SAFETY: the clipboard is opened and closed here; every block is allocated with the length that is copied into it, and
        // Windows owns a block once SetClipboardData took it (it is freed only when that call failed).
        unsafe {
            // another program may hold the clipboard for a moment
            if !(0..10).any(|i| {
                if i > 0 {
                    std::thread::sleep(std::time::Duration::from_millis(30));
                }
                OpenClipboard(hwnd as _) != 0
            }) {
                return Err("the clipboard is busy".into());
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
            ok.then_some(()).ok_or_else(|| "the clipboard refused the data".into())
        }
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn dib_rows_are_bottom_up_bgr_and_padded() {
            let d = super::dib(&[1, 2, 3, 4, 5, 6], 1, 2);
            assert_eq!(&d[40..], [6, 5, 4, 0, 3, 2, 1, 0]);
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn copy(_: isize, _: &Path, _: Option<(Vec<u8>, usize, usize)>) -> Result<(), String> {
    Err("unsupported".into())
}
