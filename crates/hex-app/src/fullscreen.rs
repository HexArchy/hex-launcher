//! The display Hex goes full screen on (Settings, "Screen and text"). Hex moves its own window and nothing else: no display is switched
//! on or made the main one. When the chosen display is away, Hex opens where its window is and says nothing.
//!
//! Not offered where a program has no say: in Steam's Game Mode, and under Wayland, where a window does not learn where it is and the
//! desktop may put it on another display than the one asked for.

//!
//! On a Mac the system's own full screen is a Space apart, on which no window of another program can ever show: a question of Steam would
//! take the user away from Hex instead of standing over it. So there Hex fills the display as an ordinary window on the desktop, without
//! menu bar and Dock while it is in front, and the green button only zooms.

use crate::commands::CmdResult;
use hex_core::DisplayName;
use hex_platform::ScreenPlace;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager, PhysicalPosition, WebviewWindow};

/// A display as the window system lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Monitor {
    name: String,
    at: (i32, i32),
    size: (u32, u32),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Spot {
    /// The same after a restart.
    id: String,
    /// Empty when the display does not say it.
    name: String,
    w: u32,
    h: u32,
    #[serde(skip)]
    at: (i32, i32),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Choice {
    /// Whether there is anything to choose.
    offered: bool,
    screens: Vec<Spot>,
    /// Whether Hex can keep everything it starts on its own display (`samescreen.rs`).
    together: bool,
}

/// Both lists are of the same moment, so the place says which name belongs to which display. A system without names of its own (macOS)
/// leaves what the window system calls them, which tells two of the same model apart only by their order.
fn spots(monitors: &[Monitor], places: &[ScreenPlace]) -> Vec<Spot> {
    let mut out: Vec<Spot> = Vec::new();
    for m in monitors {
        let known = places.iter().find(|p| (p.x, p.y) == m.at);
        let mut id = known.map_or(&m.name, |p| &p.id).clone();
        if id.is_empty() {
            id = "display".into();
        }
        let same = out.iter().filter(|s| s.id == id || s.id.starts_with(&format!("{id}#"))).count();
        if same > 0 {
            id = format!("{id}#{}", same + 1);
        }
        out.push(Spot { id, name: known.map(|p| p.name.clone()).unwrap_or_default(), w: m.size.0, h: m.size.1, at: m.at });
    }
    out
}

/// `free`: a program may choose the display here.
fn choice(free: bool, spots: Vec<Spot>, wanted: Option<&DisplayName>) -> Choice {
    // one display and nothing chosen: no question to ask
    let offered = free && (spots.len() > 1 || wanted.is_some());
    Choice { offered, screens: if offered { spots } else { Vec::new() }, together: false }
}

#[derive(Debug, PartialEq, Eq)]
enum Plan {
    /// Full screen already, or nothing to do.
    Stay,
    /// Where the window is.
    Here,
    On((i32, i32)),
}

/// Going full screen. A window that fills a display already does not jump to another one, unless the user has just chosen it (`moved`).
fn plan(free: bool, full: bool, moved: bool, wanted: Option<&DisplayName>, spots: &[Spot]) -> Plan {
    let there = wanted.filter(|_| free).and_then(|w| spots.iter().find(|s| s.id == w.id));
    match there {
        _ if full && !moved => Plan::Stay,
        Some(s) => Plan::On(s.at),
        None if full => Plan::Stay,
        None => Plan::Here,
    }
}

pub fn free() -> bool {
    !hex_platform::host::game_mode() && crate::platform::get().system().window_positions()
}

fn look(win: &WebviewWindow) -> Vec<Spot> {
    let monitors: Vec<Monitor> = win
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| Monitor { name: m.name().cloned().unwrap_or_default(), at: (m.position().x, m.position().y), size: (m.size().width, m.size().height) })
        .collect();
    spots(&monitors, &crate::platform::get().display().places().unwrap_or_default())
}

fn go(win: &WebviewWindow, wanted: Option<&DisplayName>, moved: bool) -> tauri::Result<()> {
    let free = free();
    let full = is_full(win);
    // the displays are only asked when one was chosen
    let spots = if free && wanted.is_some() { look(win) } else { Vec::new() };
    match plan(free, full, moved, wanted, &spots) {
        Plan::Stay => Ok(()),
        Plan::Here => fill(win, true),
        Plan::On((x, y)) => {
            if full {
                fill(win, false)?; // back to its own size first, so that this is what it returns to later
            }
            if on_the_desktop() {
                // it fills the display it stands on
                win.set_position(PhysicalPosition::new(x + 40, y + 40))?;
                return fill(win, true);
            }
            win.set_fullscreen_on_monitor(PhysicalPosition::new(f64::from(x), f64::from(y)))
        }
    }
}

/// Hex fills its display as a window of the desktop now; the window system does not call that full screen.
static FILLS: AtomicBool = AtomicBool::new(false);

fn on_the_desktop() -> bool {
    crate::platform::get().os() == hex_platform::Os::Macos
}

pub fn is_full(win: &WebviewWindow) -> bool {
    FILLS.load(Ordering::SeqCst) || win.is_fullscreen().unwrap_or(false)
}

fn fill(win: &WebviewWindow, on: bool) -> tauri::Result<()> {
    if !on_the_desktop() {
        return win.set_fullscreen(on);
    }
    // first: the change of size it brings asks for it
    FILLS.store(on, Ordering::SeqCst);
    win.set_simple_fullscreen(on)
}

/// Where the window is, for a launch screen.
pub fn cover(win: &WebviewWindow) {
    let _ = fill(win, true);
}

pub fn leave(win: &WebviewWindow) -> tauri::Result<()> {
    fill(win, false)
}

/// Full screen, on the display the user chose for it.
pub fn enter(win: &WebviewWindow, wanted: Option<&DisplayName>) -> tauri::Result<()> {
    go(win, wanted, false)
}

/// Another display was chosen: a window that is full screen goes there at once.
pub fn chosen(app: &AppHandle, wanted: Option<&DisplayName>) {
    let Some(win) = app.get_webview_window("main") else { return };
    if is_full(&win) {
        if let Err(e) = go(&win, wanted, true) {
            crate::diag::step(&format!("full screen on the chosen display: {e}"));
        }
    }
}

/// The displays to choose from.
#[tauri::command(async)]
pub fn full_screen_displays(window: WebviewWindow, state: tauri::State<'_, crate::state::AppState>) -> CmdResult<Choice> {
    let wanted = state.store.lock().map_err(|e| e.to_string())?.settings().full_screen_on;
    let free = free();
    let mut c = choice(free, if free { look(&window) } else { Vec::new() }, wanted.as_ref());
    c.together = c.screens.len() > 1 && crate::samescreen::possible();
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(name: &str, x: i32, w: u32) -> Monitor {
        Monitor { name: name.into(), at: (x, 0), size: (w, 1080) }
    }
    fn place(id: &str, name: &str, x: i32) -> ScreenPlace {
        ScreenPlace { id: id.into(), name: name.into(), x, y: 0 }
    }
    fn want(id: &str) -> DisplayName {
        DisplayName { id: id.into(), name: "TV".into() }
    }
    fn two() -> Vec<Spot> {
        spots(&[monitor(r"\\.\DISPLAY1", 0, 2560), monitor(r"\\.\DISPLAY2", -3840, 3840)], &[place("tv", "TV", -3840), place("desk", "", 0)])
    }

    #[test]
    fn displays_get_their_names_by_their_place() {
        assert_eq!(two().iter().map(|s| (s.id.as_str(), s.name.as_str(), s.w)).collect::<Vec<_>>(), [("desk", "", 2560), ("tv", "TV", 3840)]);
    }

    #[test]
    fn without_names_from_the_system_each_display_still_has_an_id_of_its_own() {
        let s = spots(&[monitor("Monitor #7", 0, 1), monitor("Monitor #7", 1, 1), monitor("Monitor #7", 2, 1), monitor("", 3, 1)], &[]);
        assert_eq!(s.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["Monitor #7", "Monitor #7#2", "Monitor #7#3", "display"]);
        assert!(s.iter().all(|s| s.name.is_empty()), "what the window system calls them is not for people");
    }

    #[test]
    fn there_is_a_choice_with_two_displays_or_when_the_chosen_one_is_away() {
        let one = || vec![two().remove(0)];
        assert!(!choice(true, one(), None).offered);
        assert!(choice(true, two(), None).offered);
        assert!(choice(true, one(), Some(&want("tv"))).offered);
        assert_eq!(choice(false, two(), Some(&want("tv"))), Choice::default(), "Game Mode and Wayland");
    }

    #[test]
    fn full_screen_goes_to_the_chosen_display_and_stays_silent_without_it() {
        let (tv, away) = (want("tv"), want("beamer"));
        assert_eq!(plan(true, false, false, Some(&tv), &two()), Plan::On((-3840, 0)));
        assert_eq!(plan(true, false, false, None, &two()), Plan::Here);
        assert_eq!(plan(true, false, false, Some(&away), &two()), Plan::Here);
        assert_eq!(plan(false, false, false, Some(&tv), &two()), Plan::Here);
    }

    #[test]
    fn a_window_that_is_full_screen_moves_only_when_the_choice_changed() {
        let (tv, away) = (want("tv"), want("beamer"));
        assert_eq!(plan(true, true, false, Some(&tv), &two()), Plan::Stay, "a pad that wakes up does not move it");
        assert_eq!(plan(true, true, true, Some(&tv), &two()), Plan::On((-3840, 0)));
        assert_eq!(plan(true, true, true, Some(&away), &two()), Plan::Stay);
        assert_eq!(plan(true, true, true, None, &two()), Plan::Stay);
    }
}
