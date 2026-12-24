//! "Ready to play": one message for what has just been downloaded.
//!
//! A quiet line in Hex when it is in front, a system notification otherwise. What ends together is told together, and while a game runs
//! nothing is told until it is over. An update a store made by itself is no news unless the user wants it (`notifyUpdates`). A game the
//! user hid is never named.

use crate::state::AppState;
use hex_core::{DownloadItem, DownloadKind};
use serde::Serialize;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

const EVENT: &str = "download-done";
/// Games that end within this time are one message.
const GATHER: Duration = Duration::from_secs(15);
/// Somebody watches the list: only as long as the library needs to read the game.
const GATHER_IN_FRONT: Duration = Duration::from_secs(3);
const GAME_LOOK: Duration = Duration::from_secs(10);

static ENDED: Mutex<Vec<Ended>> = Mutex::new(Vec::new());

#[derive(Debug, Clone, PartialEq, Eq)]
struct Ended {
    id: String,
    title: String,
    kind: DownloadKind,
    external: bool,
}

/// What the page gets when it is in front; `title` is empty for a hidden game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Message {
    id: String,
    title: String,
    kind: DownloadKind,
    more: usize,
}

fn is_news(e: &Ended, updates: bool) -> bool {
    match e.kind {
        DownloadKind::Install => true,
        DownloadKind::Update => !e.external || updates,
        DownloadKind::Move => !e.external,
    }
}

/// One message for all of them. A game with a name leads.
fn message(list: Vec<Ended>, hidden: impl Fn(&str) -> bool, updates: bool) -> Option<Message> {
    let mut news: Vec<Ended> = Vec::new();
    for e in list.into_iter().filter(|e| is_news(e, updates)) {
        if news.iter().all(|n| n.id != e.id) {
            news.push(e);
        }
    }
    let more = news.len().checked_sub(1)?;
    let first = news.iter().position(|e| !hidden(&e.id));
    let lead = news.swap_remove(first.unwrap_or(0));
    Some(match first {
        Some(_) => Message { id: lead.id, title: lead.title, kind: lead.kind, more },
        None => Message { id: String::new(), title: String::new(), kind: lead.kind, more },
    })
}

/// Called while the download service holds its lock: only takes note.
pub fn ended(app: &AppHandle, item: &DownloadItem) {
    let e = Ended { id: item.id.clone(), title: item.title.clone(), kind: item.kind, external: item.external };
    let mut l = ENDED.lock().unwrap_or_else(PoisonError::into_inner);
    let first = l.is_empty();
    l.push(e);
    if first {
        let app = app.clone();
        let _ = std::thread::Builder::new().name("hex-dl-done".into()).spawn(move || tell(&app));
    }
}

fn tell(app: &AppHandle) {
    std::thread::sleep(if crate::sysmod::in_front(app) { GATHER_IN_FRONT } else { GATHER });
    while crate::downloads::game_running(app) {
        std::thread::sleep(GAME_LOOK);
    }
    let list = std::mem::take(&mut *ENDED.lock().unwrap_or_else(PoisonError::into_inner));
    let (hidden, updates) = match app.state::<AppState>().store.lock() {
        Ok(st) => (st.hidden_ids(), st.settings().notify_updates),
        Err(_) => return, // without the rules nothing is named
    };
    let Some(m) = message(list, |id| hidden.contains(id), updates) else { return };
    if crate::sysmod::in_front(app) && !crate::family::is_shut() {
        let _ = app.emit(EVENT, m);
    } else {
        let more = if m.more > 0 { m.more.to_string() } else { String::new() };
        crate::sysmod::announce(app, "done", &m.id, &m.title, &more);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use DownloadKind::{Install, Move, Update};

    fn e(id: &str, kind: DownloadKind, external: bool) -> Ended {
        Ended { id: id.into(), title: id.to_uppercase(), kind, external }
    }
    fn told(l: Vec<Ended>, updates: bool) -> Option<(String, usize)> {
        message(l, |id| id.starts_with("secret"), updates).map(|m| (m.title, m.more))
    }

    #[test]
    fn updates_the_store_makes_by_itself_are_no_news() {
        assert_eq!(told(vec![e("a", Update, true)], false), None);
        assert_eq!(told(vec![e("a", Update, true)], true), Some(("A".into(), 0)));
        assert_eq!(told(vec![e("a", Update, false)], false), Some(("A".into(), 0)), "the user asked for this one");
        assert_eq!(told(vec![e("a", Install, true)], false), Some(("A".into(), 0)), "started in Steam's window");
        assert_eq!(told(vec![e("a", Move, true)], true), None);
        assert_eq!(told(vec![], true), None);
    }

    #[test]
    fn several_are_one_and_a_hidden_game_has_no_name() {
        assert_eq!(told(vec![e("a", Install, true), e("b", Install, true), e("a", Update, false), e("c", Update, true)], false), Some(("A".into(), 1)));
        assert_eq!(told(vec![e("secret", Install, false), e("b", Install, false)], false), Some(("B".into(), 1)));
        let m = message(vec![e("secret", Install, false)], |_| true, false).unwrap();
        assert!(m.id.is_empty() && m.title.is_empty(), "{m:?}");
    }
}
