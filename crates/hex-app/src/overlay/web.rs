//! Hex's browser beside a running game: guides, the community of the game, a search and any other page. One window of the system's web
//! engine with a session of its own, apart from the sign-ins of the stores. The pages get nothing of Hex: no command, no event. A bar
//! ([`BAR`]) is put into every page; the one thing it can ask for is [`CLOSE`], an address that is never loaded.
//!
//! Only `https`; no other program is started by a page and nothing is downloaded. Closed, or when the game is over, nothing of it runs.

use crate::state::AppState;
use crate::texts::{say, T};
use hex_core::GameRunState;
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const LABEL: &str = "beside-web";
const BAR: &str = include_str!("web.js");
const CLOSE: &str = "https://close.hex.invalid/";
const SEARCH: &str = "https://www.google.com/search?q=";

/// The page each game was left at, and whose window it is now. In memory only.
#[derive(Default)]
struct Seen {
    last: HashMap<String, Url>,
    game: String,
}
static SEEN: Mutex<Option<Seen>> = Mutex::new(None);

fn seen<T>(f: impl FnOnce(&mut Seen) -> T) -> T {
    f(SEEN.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default())
}

pub fn search(words: &str) -> Url {
    let mut u: Url = SEARCH.parse().expect("a fixed address");
    u.query_pairs_mut().clear().append_pair("q", words);
    u
}

/// The pages of a game on Steam. `None`: Steam does not know it.
pub fn guides(appid: Option<u32>, title: &str) -> Url {
    appid.and_then(|n| format!("https://steamcommunity.com/app/{n}/guides/").parse().ok()).unwrap_or_else(|| search(&format!("{title} guide")))
}
pub fn community(appid: u32) -> Option<Url> {
    format!("https://steamcommunity.com/app/{appid}/").parse().ok()
}

/// All achievements, for everybody to see: no sign-in is asked for.
pub fn trophies(appid: u32) -> Option<Url> {
    format!("https://steamcommunity.com/stats/{appid}/achievements").parse().ok()
}

/// Where it goes on: the page this game was left at, else a search for it.
pub fn start(id: &str, title: &str) -> Url {
    seen(|s| s.last.get(id).cloned()).unwrap_or_else(|| search(title))
}

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(LABEL)
}

/// The number of the window among all of the system, where it can be told.
pub fn number(app: &AppHandle) -> Option<u64> {
    #[cfg(windows)]
    return window(app)?.hwnd().ok().map(|h| h.0 as usize as u64);
    #[cfg(not(windows))]
    {
        let _ = app;
        None
    }
}

/// It has the keyboard, and the pad with it.
pub fn is_in_front(app: &AppHandle) -> bool {
    window(app).is_some_and(|w| w.is_focused().unwrap_or(false))
}

pub fn close(app: &AppHandle) {
    if let Some(w) = window(app) {
        let _ = w.destroy();
    }
}

/// The game is over: its pages go too, and their memory.
pub fn on_game_state(app: &AppHandle, id: &str, state: GameRunState) {
    if state == GameRunState::Stopped && seen(|s| s.game == id) {
        close(app);
    }
}

#[derive(Debug, PartialEq)]
enum Way {
    Load,
    Close,
    No,
}

fn way(u: &Url) -> Way {
    match u.scheme() {
        "https" if u.host_str() == Some("close.hex.invalid") => Way::Close,
        "https" => Way::Load,
        "about" => {
            if u.as_str() == "about:blank" || u.as_str() == "about:srcdoc" {
                Way::Load
            } else {
                Way::No
            }
        }
        _ => Way::No,
    }
}

fn bar(app: &AppHandle, title: &str, appid: Option<u32>) -> String {
    let word = |k: T| say(app, k, &[]);
    let mut places = vec![(word(T::in_guides), guides(appid, title).to_string())];
    places.extend(appid.and_then(community).map(|u| (word(T::in_talks), u.to_string())));
    let swap = app.state::<AppState>().store.lock().is_ok_and(|s| s.settings().pad_confirm == "right");
    let hex = serde_json::json!({
        "words": { "ask": word(T::in_web_ask), "back": word(T::in_back), "game": word(T::in_to_game) },
        "places": places, "google": SEARCH, "close": CLOSE, "swap": swap,
        "lang": crate::texts::lang(app).code(),
    });
    // `<` cannot end anything here, a line of its own could: JSON has none of the two
    format!("(() => {{ const HEX = {hex};\n{BAR}\n}})();")
}

/// Opens this page, in the window that is there or in a new one. Not on the main thread.
pub fn open(app: &AppHandle, id: &str, title: &str, appid: Option<u32>, url: Url) -> Result<(), String> {
    let same = seen(|s| std::mem::replace(&mut s.game, id.into()) == id);
    if let Some(w) = window(app) {
        if same {
            if w.url().ok().as_ref() != Some(&url) {
                w.navigate(url).map_err(|e| e.to_string())?;
            }
            let _ = w.unminimize();
            return w.set_focus().map_err(|e| e.to_string());
        }
        // the bar knows the other game
        let _ = w.destroy();
        for _ in 0..40 {
            if window(app).is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
    }
    let offscreen = crate::devenv::is_set("HEX_OFFSCREEN");
    let profile = crate::sysmod::base_root().join("webview").join("beside-web");
    std::fs::create_dir_all(&profile).map_err(|e| e.to_string())?;
    let (go, news, of) = (app.clone(), app.clone(), id.to_string());
    let b = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::External(url))
        .title("Hex")
        .inner_size(960.0, 820.0)
        .min_inner_size(420.0, 420.0)
        .background_color(tauri::window::Color(17, 18, 20, 255))
        .focused(!offscreen)
        .zoom_hotkeys_enabled(true)
        .initialization_script(bar(app, title, appid))
        .on_navigation(move |u| match way(u) {
            Way::Load => true,
            Way::No => false,
            Way::Close => {
                // not from inside of the page's own question
                let app = go.clone();
                std::thread::spawn(move || close(&app));
                false
            }
        })
        .on_page_load(move |_, p| {
            if matches!(p.event(), tauri::webview::PageLoadEvent::Finished) && way(p.url()) == Way::Load && p.url().scheme() == "https" {
                let (id, url) = (of.clone(), p.url().clone());
                seen(|s| s.last.insert(id, url));
            }
        })
        .on_document_title_changed(|w, name| _ = w.set_title(&name))
        // one window: what wants a second one opens in this one
        .on_new_window(move |u, _| {
            if let Some(w) = window(&news).filter(|_| way(&u) == Way::Load && u.scheme() == "https") {
                let _ = w.navigate(u);
            }
            NewWindowResponse::Deny
        })
        .on_download(|_, _| false);
    let b = if offscreen { b.position(-32000.0, -32000.0).skip_taskbar(true) } else { crate::samescreen::middle(app, b) };
    crate::webprofile::keep_in(b, &profile).build().map(|_| ()).map_err(|e| e.to_string())
}

/// `HEX_BROWSE=<game id>|<title>|<script>` in a test build: the window without a game, and what the page is to do eight seconds later.
pub fn try_out(app: &AppHandle) {
    let Some(v) = crate::devenv::var("HEX_BROWSE") else { return };
    let app = app.clone();
    std::thread::spawn(move || {
        let mut parts = v.splitn(3, '|');
        let (id, title, script) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""), parts.next());
        let appid = id.strip_prefix("steam:").and_then(|n| n.parse().ok());
        if let Err(e) = open(&app, id, title, appid, guides(appid, title)) {
            crate::diag::step(&format!("browser: {e}"));
        }
        if let Some(js) = script {
            std::thread::sleep(std::time::Duration::from_secs(8));
            let _ = window(&app).map(|w| w.eval(js));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pages_of_the_web() {
        let of = |s: &str| way(&s.parse().unwrap());
        for s in ["https://steamcommunity.com/app/620/guides/", "https://www.google.com/search?q=a", "about:blank"] {
            assert_eq!(of(s), Way::Load, "{s}");
        }
        assert_eq!(of(CLOSE), Way::Close);
        for s in ["steam://run/620", "file:///C:/x", "http://example.com/", "javascript:alert(1)", "data:text/html,x", "tauri://localhost/", "ms-settings:x"] {
            assert_eq!(of(s), Way::No, "{s}");
        }
    }

    #[test]
    fn the_pages_of_a_game() {
        assert_eq!(guides(Some(620), "Portal 2").as_str(), "https://steamcommunity.com/app/620/guides/");
        assert_eq!(guides(None, "A & B").as_str(), "https://www.google.com/search?q=A+%26+B+guide");
        assert_eq!(community(620).unwrap().as_str(), "https://steamcommunity.com/app/620/");
        assert_eq!(start("epic:x", "Кот #1").as_str(), search("Кот #1").as_str());
        assert!(!search("a#b&c=d").as_str().contains("#"));
    }

    /// The script gets its words in front of it and closes what it opens.
    #[test]
    fn the_bar_is_a_page_script_of_its_own() {
        assert!(BAR.contains("= HEX;") && !BAR.contains("innerHTML") && !BAR.contains("__TAURI"));
        assert!(BAR.contains("mode: 'closed'"));
    }
}
