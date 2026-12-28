//! Remembers window size/position/maximized between runs (`window.json` next to library.json).
//! Stored in physical pixels; a position that is no longer on any monitor is ignored.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{PhysicalPosition, PhysicalSize, WebviewWindow, WindowEvent};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
struct Saved {
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    maximized: bool,
}

fn file() -> PathBuf {
    hex_store::Paths::default_root().join("window.json")
}

fn load() -> Option<Saved> {
    serde_json::from_slice(&std::fs::read(file()).ok()?).ok()
}

fn capture(win: &WebviewWindow, prev: Option<Saved>) -> Option<Saved> {
    if win.is_minimized().unwrap_or(false) || crate::fullscreen::is_full(win) {
        return None;
    }
    let maximized = win.is_maximized().unwrap_or(false);
    if maximized {
        // keep the previous normal geometry, only remember the flag
        let mut s = prev.unwrap_or_default();
        s.maximized = true;
        return Some(s);
    }
    let p = win.outer_position().ok()?;
    // the size `set_size` takes: with the outer one, which has the invisible border, the window grew at every start
    let s = win.inner_size().ok()?;
    Some(Saved { x: p.x, y: p.y, w: s.width, h: s.height, maximized: false })
}

fn save(win: &WebviewWindow) {
    if let Some(s) = capture(win, load()) {
        let path = file();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = path.with_extension("json.tmp");
        if let Ok(bytes) = serde_json::to_vec(&s) {
            if std::fs::write(&tmp, bytes).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    }
}

/// Applies the saved geometry (window is still hidden) and starts watching for changes.
pub fn restore_and_track(win: &WebviewWindow) {
    let saved = load();
    // Steam Deck, MacBooks and other small laptops: the first window would be larger than the screen. Windows fits it in by itself.
    if saved.is_none() && crate::platform::get().os() != hex_platform::Os::Windows {
        let small = |m: &tauri::window::Monitor| {
            let s = m.size().to_logical::<f64>(m.scale_factor());
            s.width < 1500.0 || s.height < 1000.0
        };
        if win.primary_monitor().ok().flatten().or_else(|| win.available_monitors().ok()?.into_iter().next()).is_some_and(|m| small(&m)) {
            let _ = win.maximize();
        }
    }
    if let Some(s) = saved {
        // without positions every saved one is 0,0 and says nothing
        let on_screen = !crate::platform::get().system().window_positions()
            || win.available_monitors().unwrap_or_default().iter().any(|m| {
                let (mp, ms) = (m.position(), m.size());
                // the title area (top-left + 80px) must be visible on some monitor
                let (px, py) = (s.x + 80, s.y + 20);
                px >= mp.x && px < mp.x + ms.width as i32 && py >= mp.y && py < mp.y + ms.height as i32
            });
        if s.w >= 600 && s.h >= 400 && s.w < 20000 && s.h < 20000 && on_screen {
            // first to its display: on the way to one with another scale the system changes the size
            let _ = win.set_position(PhysicalPosition::new(s.x, s.y));
            let _ = win.set_size(PhysicalSize::new(s.w, s.h));
            if s.maximized {
                let _ = win.maximize();
            }
        }
    }
    let gen = Arc::new(AtomicU64::new(0));
    let w = win.clone();
    win.on_window_event(move |ev| match ev {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            // debounce: only the last event of a burst writes
            let n = gen.fetch_add(1, Ordering::SeqCst) + 1;
            let (gen, w) = (gen.clone(), w.clone());
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(700));
                if gen.load(Ordering::SeqCst) == n {
                    save(&w);
                }
            });
        }
        WindowEvent::CloseRequested { .. } => save(&w),
        _ => {}
    });
}
