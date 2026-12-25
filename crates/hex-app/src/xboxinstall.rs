//! Xbox and Game Pass games that come or go while Hex runs. The Store and the Xbox app tell nobody, so the supervisor (`wake.rs`) looks at
//! the names of the installed packages; only when those have changed are the Xbox games read, and only when these are others the library.
//!
//! An install that was asked for in Hex ends with "ready to play" (`dldone.rs`). There is no row or percentage for it on the way: Windows
//! does not say how far it is.
//!
//! `xbox-products.json` of the profile keeps the Store's number of every Xbox game that was ever seen here, for the link to its page.

use crate::state::AppState;
use hex_core::{DownloadItem, DownloadKind, DownloadState, Source};
use hex_sources::xbox;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

/// An install that did not come in this time was given up, or is told by the library alone.
const PATIENCE: Duration = Duration::from_secs(12 * 3600);

static BUSY: AtomicBool = AtomicBool::new(false);
/// What [`keep_products`] has seen of `xbox::learned`. The largest number: the file was not read yet.
static KEPT: AtomicU64 = AtomicU64::new(u64::MAX);
const FILE: &str = "xbox-products.json";
/// Two thousand entries are a tenth of it.
const FILE_MAX: u64 = 2 << 20;

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Products {
    #[serde(default)]
    products: BTreeMap<String, String>,
}

type Asked = Vec<(String, Instant)>;

/// What is still waited for, and what has lapsed.
fn split(asked: Asked, now: Instant) -> (BTreeSet<String>, BTreeSet<String>) {
    let (open, old): (Asked, Asked) = asked.into_iter().partition(|(_, t)| now.saturating_duration_since(*t) < PATIENCE);
    let names = |l: Asked| l.into_iter().map(|(f, _)| f).collect();
    (names(open), names(old))
}

/// Whether the library has to be read again, and which of the awaited games are there now.
fn compare(here: &BTreeSet<String>, known: &BTreeSet<String>, open: &BTreeSet<String>) -> (bool, Vec<String>) {
    (here != known, open.intersection(here).cloned().collect())
}

fn awaited() -> BTreeSet<String> {
    let (open, old) = split(xbox::asked(), Instant::now());
    old.iter().for_each(|f| xbox::forget(f));
    open
}

pub fn is_awaited() -> bool {
    !awaited().is_empty()
}

/// Reads the file once and writes it when a scan has learned something. Nearly always it compares two numbers.
pub fn keep_products(app: &AppHandle) {
    let (seen, now) = (KEPT.load(Ordering::SeqCst), xbox::learned());
    // off Windows there is nothing to learn and no such file
    if seen == now || seen == u64::MAX && hex_platform::Os::current() != hex_platform::Os::Windows {
        return;
    }
    let Some(root) = app.try_state::<AppState>().and_then(|s| s.store.try_lock().ok().map(|st| st.paths().root.clone())) else { return };
    let file = root.join(FILE);
    let old = load(&file);
    if seen == u64::MAX {
        // what a scan has read since the start is newer
        xbox::learn(old.clone().into_iter().filter(|(f, _)| xbox::product_of(f).is_none()));
    }
    let (rev, all) = xbox::products();
    if all != old && hex_store::persist::write_json_atomic(&file, &Products { products: all }).is_err() {
        crate::diag::note("the Store numbers of Xbox games could not be written");
    }
    KEPT.store(rev, Ordering::SeqCst);
}

/// Unreadable is empty: the next scan learns the installed ones again.
fn load(file: &Path) -> BTreeMap<String, String> {
    if std::fs::metadata(file).is_ok_and(|m| m.len() > FILE_MAX) {
        return BTreeMap::new();
    }
    hex_store::persist::read_json_lenient::<Products>(file).ok().and_then(|r| r.0).unwrap_or_default().products
}

/// Not now: a game runs, Xbox games are switched off, the first setup is not done, or the last look still goes on. The change is seen later.
pub fn is_off(app: &AppHandle) -> bool {
    if BUSY.load(Ordering::SeqCst) || crate::downloads::game_running(app) {
        return true;
    }
    let Some(state) = app.try_state::<AppState>() else { return true };
    let Ok(store) = state.store.try_lock() else { return true };
    let s = store.settings();
    !s.setup_done || s.disabled_sources.contains(&Source::Xbox)
}

/// The packages have changed: are these other games?
pub fn look(app: &AppHandle) {
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    let started = std::thread::Builder::new().name("xbox-games".into()).spawn(move || {
        struct Done;
        impl Drop for Done {
            fn drop(&mut self) {
                BUSY.store(false, Ordering::SeqCst);
            }
        }
        let _done = Done;
        read(&app);
    });
    if started.is_err() {
        BUSY.store(false, Ordering::SeqCst);
    }
}

fn read(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Ok(source) = crate::commands::source_of(&state, Source::Xbox) else { return };
    let Some(Ok(games)) = hex_sources::scan_each(&[source], |_| {}).pop().map(|r| r.result) else { return };
    // without a title: its drive is away, which is the business of the drives
    let here: BTreeSet<String> = games.into_iter().filter(|g| g.installed && !g.title.is_empty()).map(|g| g.native_id).collect();
    let known: BTreeSet<String> = {
        let Ok(store) = state.store.lock() else { return };
        let games = store.whole_tiles().into_iter().flatten();
        games.filter(|g| g.source == Source::Xbox && g.installed && !g.away).map(|g| g.native_id().to_string()).collect()
    };
    let (other, arrived) = compare(&here, &known, &awaited());
    if other {
        crate::diag::step("Xbox games came or went: reading the libraries again");
        let _ = tauri::async_runtime::block_on(crate::commands::refresh(app.clone()));
    }
    for family in arrived {
        xbox::forget(&family);
        let id = format!("{}:{family}", Source::Xbox.as_str());
        let title = state.store.lock().ok().and_then(|s| s.shown_title(&id));
        if let Some(title) = title {
            crate::dldone::ended(app, &installed(id, title));
        }
    }
}

fn installed(id: String, title: String) -> DownloadItem {
    let now = hex_store::now_unix();
    DownloadItem {
        id,
        source: Source::Xbox,
        title,
        kind: DownloadKind::Install,
        state: DownloadState::Done,
        wait: None,
        issue: None,
        bytes_done: None,
        bytes_total: None,
        estimated: false,
        speed_bps: None,
        eta_secs: None,
        folder: None,
        drive: None,
        external: false,
        actions: Vec::new(),
        started_at: now,
        finished_at: Some(now),
        due_at: None,
        wait_for: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_other_games_are_a_reason_to_read_and_only_what_was_asked_for_is_told() {
        let names = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>();
        let (old, both) = (names(&["Contoso.Cards_x"]), names(&["Contoso.Cards_x", "Contoso.Racer_x"]));
        assert_eq!(compare(&old, &old, &names(&[])), (false, vec![]), "an ordinary app got another version");
        assert_eq!(compare(&both, &old, &names(&[])), (true, vec![]), "installed in the Store: it just appears");
        assert_eq!(compare(&both, &old, &names(&["Contoso.Racer_x"])), (true, vec!["Contoso.Racer_x".to_string()]));
        assert_eq!(compare(&both, &both, &names(&["Contoso.Racer_x"])), (false, vec!["Contoso.Racer_x".to_string()]), "the page has read it meanwhile");
        assert_eq!(compare(&old, &both, &names(&["Contoso.Racer_x"])), (true, vec![]), "removed");
    }

    #[test]
    fn store_numbers_survive_a_restart_and_a_broken_file_is_empty() {
        let dir = std::env::temp_dir().join(format!("hex-xbox-products-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(FILE);
        assert!(load(&file).is_empty());
        let products = BTreeMap::from([("Contoso.Racer_x".to_string(), "9NZTKMP36L8J".to_string())]);
        hex_store::persist::write_json_atomic(&file, &Products { products: products.clone() }).unwrap();
        assert_eq!(load(&file), products);
        std::fs::write(&file, "{ broken").unwrap();
        let _ = std::fs::remove_file(dir.join(format!("{FILE}.bak")));
        assert!(load(&file).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_install_is_waited_for_half_a_day() {
        let t = Instant::now();
        let asked: Asked = vec![("Contoso.Racer_x".into(), t), ("Contoso.Cards_x".into(), t + Duration::from_secs(3600))];
        let names = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>();
        assert_eq!(split(asked.clone(), t + Duration::from_secs(60)), (names(&["Contoso.Cards_x", "Contoso.Racer_x"]), names(&[])));
        assert_eq!(split(asked, t + PATIENCE), (names(&["Contoso.Cards_x"]), names(&["Contoso.Racer_x"])));
    }
}
