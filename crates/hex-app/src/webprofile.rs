//! The web session a sign-in window leaves behind (cookies, local storage), one per store.
//!
//! On Windows and Linux it is the folder the window is given. WebKit on macOS takes no folder: it keeps the session in a data store of
//! its own, named by 16 bytes (macOS 14), or in the one store all windows share (before). There the folder says only that a session was
//! made, and signing out has to clear WebKit's store too, or the next sign-in would open signed in to the old account.

use std::path::Path;
use tauri::{AppHandle, WebviewWindowBuilder, Wry};

pub type Builder<'a> = WebviewWindowBuilder<'a, Wry, AppHandle>;

/// The window keeps its session apart, under `dir`.
pub fn keep_in<'a>(b: Builder<'a>, dir: &Path) -> Builder<'a> {
    let b = b.data_directory(dir.to_path_buf());
    #[cfg(target_os = "macos")]
    let b = b.profile_identifier(store_id(dir));
    b
}

/// A stable name for the data store of `dir`: its last part (FNV-1a, two lanes).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn store_id(dir: &Path) -> [u8; 16] {
    let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (mut a, mut b) = (0xcbf2_9ce4_8422_2325_u64, 0x8422_2325_cbf2_9ce4_u64);
    for byte in format!("hex-launcher/{name}").bytes() {
        a = (a ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        b = (b ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3).rotate_left(5);
    }
    let mut id = [0u8; 16];
    id[..8].copy_from_slice(&a.to_le_bytes());
    id[8..].copy_from_slice(&b.to_le_bytes());
    id
}

/// Clears what the web engine keeps outside of `dir`; the folder itself is the caller's, and it stays when this fails (`false`), so that
/// the next start or sign-in tries again. `owns`: the hosts whose cookies go where all windows share one store.
/// The windows of the session have to be closed. Not on the main thread.
#[cfg(target_os = "macos")]
pub fn forget(app: &AppHandle, dir: &Path, owns: &dyn Fn(&str) -> bool) -> bool {
    if hex_platform::macos::version().0 < 14 {
        return forget_shared(app, owns);
    }
    // WebKit lets go of the store a moment after its window
    let gone = (0..8).any(|i| {
        std::thread::sleep(std::time::Duration::from_millis(150 * i));
        tauri::async_runtime::block_on(app.remove_profile(store_id(dir))).is_ok()
    });
    if !gone {
        crate::diag::step("the web session of a sign-in is still in use");
    }
    gone
}

#[cfg(not(target_os = "macos"))]
pub fn forget(_: &AppHandle, _: &Path, _: &dyn Fn(&str) -> bool) -> bool {
    true
}

#[cfg(target_os = "macos")]
fn forget_shared(app: &AppHandle, owns: &dyn Fn(&str) -> bool) -> bool {
    use tauri::Manager;
    let Some(w) = app.get_webview_window("main") else { return false };
    let Ok(all) = w.cookies() else { return false };
    all.into_iter().filter(|c| c.domain().is_some_and(|d| owns(d.trim_start_matches('.')))).all(|c| w.delete_cookie(c).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_store_has_a_data_store_of_its_own_and_keeps_its_name() {
        let id = |s: &str| store_id(&Path::new("/x/webview/accounts").join(s));
        assert_eq!(id("steam"), store_id(Path::new("/other/steam")), "the folder of the data may move");
        let all = ["steam", "epic", "gog", "ea", "friends-xbox"].map(id);
        for (i, a) in all.iter().enumerate() {
            assert!(all[i + 1..].iter().all(|b| a != b));
        }
        // a new name would sign everybody out on macOS
        let text: String = id("steam").iter().map(|x| format!("{x:02x}")).collect();
        assert_eq!(text, "228e8eb6a90933557178c7d1edb767d7");
    }
}
