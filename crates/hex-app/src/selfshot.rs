//! Selftest builds on macOS: the window's own web page writes pictures of itself, so a test sees the running app without any permission
//! and without looking at the screen. `HEX_SHOTS=<folder>:<ms>,<ms>,...` counts from the moment the window is shown;
//! `,quit` at the end then leaves the app the way its own "Exit" does.
//! An off-screen window also makes no sound, and is drawn as if it was seen (WebKit stops the animations of a page nobody sees).
//! On Windows the DevTools port does this (docs/testing.md).
#![allow(unsafe_code, reason = "WKWebView has no safe binding here")]

use std::path::PathBuf;
use std::time::Duration;
use tauri::Manager;

fn parse(v: &str) -> Option<(PathBuf, Vec<u64>, bool)> {
    let (dir, at) = v.rsplit_once(':')?;
    let at: Vec<u64> = at.split(',').filter_map(|x| x.trim().parse().ok()).collect();
    (!dir.is_empty() && !at.is_empty()).then(|| (PathBuf::from(dir), at, v.ends_with(",quit")))
}

pub fn start(win: &tauri::WebviewWindow) {
    if crate::devenv::is_set("HEX_OFFSCREEN") {
        let _ = win.with_webview(|wv| {
            // SAFETY: main thread, live WKWebView; the private setters take a bit set (1 = audio) and a BOOL and are only called where they exist.
            unsafe {
                let view = &*wv.inner().cast::<objc2::runtime::AnyObject>();
                if objc2::msg_send![view, respondsToSelector: objc2::sel!(_setPageMuted:)] {
                    let _: () = objc2::msg_send![view, _setPageMuted: 1usize];
                }
                if objc2::msg_send![view, respondsToSelector: objc2::sel!(_setWindowOcclusionDetectionEnabled:)] {
                    let _: () = objc2::msg_send![view, _setWindowOcclusionDetectionEnabled: false];
                }
            }
        });
    }
    let Some((dir, at, quit)) = crate::devenv::var("HEX_SHOTS").as_deref().and_then(parse) else { return };
    let win = win.clone();
    std::thread::spawn(move || {
        let t0 = std::time::Instant::now();
        for ms in at {
            std::thread::sleep(Duration::from_millis(ms).saturating_sub(t0.elapsed()));
            let file = dir.join(format!("{ms:06}.png"));
            let _ = win.with_webview(move |wv| take(wv.inner(), file));
        }
        if quit {
            std::thread::sleep(Duration::from_secs(1));
            crate::sysmod::quit(win.app_handle());
        }
    });
}

fn take(view: *mut std::ffi::c_void, file: PathBuf) {
    use objc2::runtime::AnyObject;
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImage};
    use objc2_foundation::{NSDictionary, NSError};
    let done = block2::RcBlock::new(move |img: *mut NSImage, _: *mut NSError| {
        // SAFETY: WebKit passes a live image, or null with an error.
        let png = unsafe { img.as_ref() }.and_then(NSImage::TIFFRepresentation).and_then(|t| NSBitmapImageRep::imageRepWithData(&t)).and_then(|r| {
            // SAFETY: no properties are passed, so none has a wrong type.
            unsafe { r.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }
        });
        match png {
            Some(d) => drop(std::fs::write(&file, d.to_vec())),
            None => crate::diag::note("no picture of the window"),
        }
    });
    // SAFETY: `with_webview` runs this on the main thread with the live WKWebView; a null configuration means the whole visible page.
    unsafe {
        let _: () = objc2::msg_send![&*view.cast::<AnyObject>(), takeSnapshotWithConfiguration: std::ptr::null::<AnyObject>(), completionHandler: &*done];
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn folder_and_times() {
        let (d, at, quit) = super::parse("/tmp/a:b:500, 2000").unwrap();
        assert_eq!((d.to_str().unwrap(), at, quit), ("/tmp/a:b", vec![500, 2000], false));
        assert_eq!(super::parse("/tmp/a:500,quit").map(|x| (x.1, x.2)), Some((vec![500], true)));
        assert!(super::parse("/tmp/a").is_none() && super::parse("/tmp/a:x").is_none());
    }
}
