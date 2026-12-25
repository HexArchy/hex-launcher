//! The menu bar of macOS in the language of the interface. Tauri's own one is English and has no "Settings…". The keys in it are the ones
//! the page knows as well (`ui/js/input.js`): the page hears them first, the menu gets what the page leaves.

use crate::texts::{self, t, T};
use hex_core::Lang;
use std::sync::Mutex;
use tauri::menu::{AboutMetadata, Menu, MenuItem, PredefinedMenuItem as Item, Submenu, WINDOW_SUBMENU_ID};
use tauri::{AppHandle, Emitter};

/// A command of the keyboard for the page, chosen in the menu.
const EVENT: &str = "app-command";
const SETTINGS: &str = "app-settings";
const QUIT: &str = "app-quit";
const FULL: &str = "app-full";

/// Puts the menu up, or in another language. Other systems have none.
pub fn sync(app: &AppHandle) {
    static SHOWN: Mutex<Option<Lang>> = Mutex::new(None);
    if crate::platform::get().os() != hex_platform::Os::Macos {
        return;
    }
    let lang = texts::lang(app);
    let Ok(mut shown) = SHOWN.lock() else { return };
    if *shown == Some(lang) {
        return;
    }
    if shown.is_none() {
        app.on_menu_event(|app, ev| chosen(app, ev.id().as_ref()));
    }
    match build(app, lang).and_then(|m| app.set_menu(m)) {
        Ok(_) => *shown = Some(lang),
        Err(e) => crate::diag::step(&format!("menu bar failed: {e}")),
    }
}

fn chosen(app: &AppHandle, id: &str) {
    match id {
        SETTINGS => {
            crate::sysmod::show_main(app);
            let _ = app.emit(EVENT, "settings");
        }
        // not the system's own either: that one takes Hex to a Space where no store can show a window (`fullscreen.rs`)
        FULL => drop(app.emit(EVENT, "fullscreen")),
        // not the system's own "quit": a child's game goes on being counted
        QUIT => {
            let app = app.clone();
            std::thread::spawn(move || crate::sysmod::quit_by_hand(&app));
        }
        _ => {}
    }
}

fn build(app: &AppHandle, lang: Lang) -> tauri::Result<Menu<tauri::Wry>> {
    let s = |k: T| t(lang, k);
    let about = AboutMetadata { version: Some(app.package_info().version.to_string()), ..Default::default() };
    let own = Submenu::with_items(
        app,
        "Hex Launcher",
        true,
        &[
            &Item::about(app, Some(s(T::menu_about)), Some(about))?,
            &Item::separator(app)?,
            &MenuItem::with_id(app, SETTINGS, s(T::menu_settings), true, Some("CmdOrCtrl+,"))?,
            &Item::separator(app)?,
            &Item::hide(app, Some(s(T::menu_hide)))?,
            &Item::hide_others(app, Some(s(T::menu_others)))?,
            &Item::show_all(app, Some(s(T::menu_all)))?,
            &Item::separator(app)?,
            &MenuItem::with_id(app, QUIT, s(T::menu_quit), true, Some("CmdOrCtrl+Q"))?,
        ],
    )?;
    // without these entries the keys do nothing in a text field
    let edit = Submenu::with_items(
        app,
        s(T::menu_edit),
        true,
        &[
            &Item::undo(app, Some(s(T::menu_undo)))?,
            &Item::redo(app, Some(s(T::menu_redo)))?,
            &Item::separator(app)?,
            &Item::cut(app, Some(s(T::menu_cut)))?,
            &Item::copy(app, Some(s(T::menu_copy)))?,
            &Item::paste(app, Some(s(T::menu_paste)))?,
            &Item::select_all(app, Some(s(T::menu_select)))?,
        ],
    )?;
    let window = Submenu::with_id_and_items(
        app,
        WINDOW_SUBMENU_ID,
        s(T::menu_window),
        true,
        &[
            &Item::minimize(app, Some(s(T::menu_minimize)))?,
            &Item::maximize(app, Some(s(T::menu_zoom)))?,
            &MenuItem::with_id(app, FULL, s(T::menu_full), true, Some("Ctrl+Cmd+F"))?,
            &Item::separator(app)?,
            &Item::close_window(app, Some(s(T::menu_close)))?,
        ],
    )?;
    Menu::with_items(app, &[&own, &edit, &window])
}
