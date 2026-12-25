//! Trophies of emulated games, shown like Steam's: RPCS3's own files on this PC, and RetroAchievements with the user's web API key.
//!
//! RetroAchievements is asked only when the user has entered a key, and only about games of emulators that are in the library. A game is
//! matched by the checksum of its file against the list of its console, never by its title; without a match nothing is shown. The key is in
//! the account vault, never in a file, a log or an answer to the page. The lists are kept for a month, as the site asks.

use crate::details::{cache_dir, read_cache, safe_lang, write_cache};
use crate::extras::{forget_failed, mark_failed, recently_failed};
use crate::state::AppState;
use crate::trophies::{emit, Paced};
use hex_accounts::trophies::GameTrophies;
use hex_accounts::{ps3trophy, retroach, AccError, Credential, UreqHttp};
use hex_shop::net::RateGate;
use hex_store::group::own_tile;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

const VAULT_KEY: &str = "retroachievements";
const FAIL_KEY: &str = "retroachievements";
const LIST_TTL: i64 = 30 * 86_400;
const GAME_TTL: i64 = 6 * 3600;
const SCAN_TTL: i64 = 24 * 3600;
/// Games asked about in one visit of the overview.
const SCAN_CAP: usize = 40;

/// The site refused the key: it is not asked again until the user enters one, or Hex starts anew.
static REFUSED: AtomicBool = AtomicBool::new(false);

fn http() -> Option<&'static UreqHttp> {
    static H: OnceLock<Option<UreqHttp>> = OnceLock::new();
    H.get_or_init(|| UreqHttp::for_hosts(retroach::HOSTS).ok()).as_ref()
}

/// The site names no number for this API, only that there is one and to be sparing: one call a second, 60 in five minutes.
fn gate() -> &'static RateGate {
    static G: OnceLock<RateGate> = OnceLock::new();
    G.get_or_init(|| RateGate::new(Duration::from_secs(1), 60, Duration::from_secs(300)))
}

struct Account {
    user: String,
    key: String,
}

fn account(app: &AppHandle) -> Option<Account> {
    let c = app.state::<AppState>().accounts.named_credential(VAULT_KEY)?;
    Some(Account { user: c.display_name.filter(|u| retroach::user_ok(u))?, key: c.access_token.filter(|k| retroach::key_ok(k))? })
}

/// A game of an emulator in the library.
#[derive(Debug, Clone)]
pub struct EmuGame {
    pub id: String,
    pub title: String,
    pub hidden: bool,
    files: Vec<PathBuf>,
}

impl EmuGame {
    /// `emulators:nes.metroid` -> `nes`.
    fn system(&self) -> &str {
        self.id.split_once(':').and_then(|x| x.1.split_once('.')).map_or("", |x| x.0)
    }
    /// A name for a file of the cache.
    fn slug(&self) -> Option<String> {
        let s = self.id.split_once(':')?.1;
        (s.len() <= 160 && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))).then(|| s.to_string())
    }
}

fn library(app: &AppHandle) -> Vec<EmuGame> {
    let state = app.state::<AppState>();
    let Ok(st) = state.store.lock() else { return Vec::new() };
    let games = st.shown_games().into_iter().filter(|g| own_tile(&g.id));
    games.map(|g| EmuGame { files: st.files_of(&g.id), id: g.id, title: g.title, hidden: g.hidden }).filter(|g| !g.files.is_empty()).collect()
}

fn one(app: &AppHandle, id: &str) -> Option<EmuGame> {
    let state = app.state::<AppState>();
    let st = state.store.lock().ok()?;
    let files = st.files_of(id);
    (!files.is_empty()).then(|| EmuGame { id: id.to_string(), title: st.shown_title(id).unwrap_or_default(), hidden: false, files })
}

// ---- RPCS3

fn drives(app: &AppHandle) -> Vec<PathBuf> {
    // finding the emulators looks into a few dozen folders: not for every game of the overview
    static KNOWN: Mutex<Option<(Instant, PathBuf, Vec<PathBuf>)>> = Mutex::new(None);
    let Some(file) = app.state::<AppState>().store.lock().ok().map(|s| s.paths().root.join("gamefolders.json")) else { return Vec::new() };
    let mut k = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, f, d)) = &*k {
        if *f == file && at.elapsed() < Duration::from_secs(600) {
            return d.clone();
        }
    }
    let d = hex_sources::emulators::rpcs3_drives(&file);
    *k = Some((Instant::now(), file, d.clone()));
    d
}

static PICTURES: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

/// A picture of a trophy that this file has just handed to the page (images.rs).
pub(crate) fn picture_allowed(p: &Path) -> bool {
    PICTURES.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.contains(p))
}

fn ps3(app: &AppHandle, g: &EmuGame, lang: &str) -> Option<GameTrophies> {
    let sets = hex_sources::emulators::trophy_sets(g.files.first()?);
    if sets.is_empty() {
        return None;
    }
    let t = ps3trophy::read(&drives(app), &sets, lang)?;
    let mut known = PICTURES.lock().unwrap_or_else(|e| e.into_inner());
    let known = known.get_or_insert_with(HashSet::new);
    if known.len() > 20_000 {
        known.clear();
    }
    known.extend(t.items.iter().filter_map(|x| x.icon.as_ref()).map(PathBuf::from));
    Some(t)
}

/// Name and description of one trophy, also of a secret. Only RPCS3's lists have secrets.
pub fn text_of(app: &AppHandle, id: &str, trophy: &str, lang: &str) -> Option<(String, String)> {
    let g = one(app, id).filter(|g| g.system() == "ps3")?;
    ps3trophy::text_of(&drives(app), &hex_sources::emulators::trophy_sets(g.files.first()?), lang, trophy)
}

// ---- RetroAchievements

fn game_path(dir: &Path, a: &Account, g: &EmuGame) -> Option<PathBuf> {
    Some(dir.join(format!("ra-game-{}-{}.json", a.user.to_ascii_lowercase(), g.slug()?)))
}

fn read_game(p: &Path, ttl: i64, stale: bool) -> Option<Option<GameTrophies>> {
    read_cache(p, ttl, stale).and_then(|v| serde_json::from_value(v).ok())
}

#[derive(Serialize, Deserialize)]
struct List(BTreeMap<String, u32>);

/// The checksum of the game. `Err(())`: its drive is not there, which says nothing about the game; what is known of it stays.
fn print_of(g: &EmuGame) -> Result<Option<String>, ()> {
    let Some(f) = g.files.first().filter(|f| f.exists()) else { return Err(()) };
    Ok(retroach::fingerprint(g.system(), f))
}

/// From the network. `Err(())`: not now (the caller shows what it has).
fn fetch(dir: &Path, a: &Account, g: &EmuGame) -> Result<Option<GameTrophies>, ()> {
    if REFUSED.load(Ordering::SeqCst) || recently_failed(FAIL_KEY) {
        return Err(());
    }
    let (Some(h), Some(path), Some(console)) = (http(), game_path(dir, a, g), retroach::console(g.system())) else { return Err(()) };
    let paced = Paced { inner: h, hit: AtomicBool::new(false), gate };
    let failed = |e: AccError| match e {
        AccError::Auth(_) => REFUSED.store(true, Ordering::SeqCst),
        _ if paced.hit.load(Ordering::SeqCst) => {}
        _ => mark_failed(FAIL_KEY),
    };
    // first the file: without one that can be recognised nobody has to be asked
    let print = print_of(g)?;
    let mut found = None;
    if let Some(print) = print {
        let lp = dir.join(format!("ra-list-{console}.json"));
        let list = match read_cache(&lp, LIST_TTL, false).and_then(|v| serde_json::from_value::<List>(v).ok()) {
            Some(l) => l,
            None => {
                let l = List(retroach::fetch_games(&paced, console, &a.key).map_err(failed)?);
                if let Ok(j) = serde_json::to_value(&l) {
                    write_cache(&lp, &j);
                }
                l
            }
        };
        if let Some(number) = list.0.get(&print) {
            found = retroach::fetch_progress(&paced, *number, &a.user, &a.key).map_err(failed)?;
        }
    }
    if let Ok(j) = serde_json::to_value(&found) {
        write_cache(&path, &j);
    }
    Ok(found)
}

// ---- what trophies.rs asks

/// What is on the disk already: RPCS3's files, the last answer of RetroAchievements.
fn on_disk(app: &AppHandle, g: &EmuGame, lang: &str) -> Option<GameTrophies> {
    if g.system() == "ps3" {
        return ps3(app, g, lang);
    }
    read_game(&game_path(&cache_dir(app)?, &account(app)?, g)?, 0, true).flatten()
}

pub fn all_on_disk(app: &AppHandle, lang: &str) -> Vec<(EmuGame, GameTrophies)> {
    let games = library(app).into_iter();
    games.filter_map(|g| on_disk(app, &g, lang).map(|t| (g, t))).collect()
}

pub fn of_game_on_disk(app: &AppHandle, id: &str, lang: &str) -> Option<GameTrophies> {
    on_disk(app, &one(app, id)?, lang)
}

/// `fresh`: a game has just ended, an answer of some hours ago will not do.
pub fn of_game(app: &AppHandle, id: &str, lang: &str, fresh: bool) -> Option<GameTrophies> {
    let (g, lang) = (one(app, id)?, safe_lang(lang));
    if g.system() == "ps3" {
        let t = ps3(app, &g, lang)?;
        SEEN.lock().unwrap_or_else(|e| e.into_inner()).insert(g.id, t.clone());
        return Some(t);
    }
    let (a, dir) = (account(app)?, cache_dir(app)?);
    let path = game_path(&dir, &a, &g)?;
    if let Some(t) = read_game(&path, GAME_TTL, false).filter(|_| !fresh) {
        return t;
    }
    fetch(&dir, &a, &g).unwrap_or_else(|()| read_game(&path, 0, true).flatten())
}

/// Games of RPCS3 as they were when they were last shown: its files have changed by the time a session ends.
static SEEN: Mutex<BTreeMap<String, GameTrophies>> = Mutex::new(BTreeMap::new());

/// How the game stood before the session that has just ended.
pub fn last_seen(app: &AppHandle, id: &str) -> Option<GameTrophies> {
    let g = one(app, id)?;
    if g.system() == "ps3" {
        return SEEN.lock().unwrap_or_else(|e| e.into_inner()).get(id).cloned();
    }
    on_disk(app, &g, "")
}

/// Asks about the games never asked about, or a day ago, one after the other in the background. A hidden game waits until its page is open.
pub fn scan(app: &AppHandle) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if account(app).is_none() || BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        struct Done;
        impl Drop for Done {
            fn drop(&mut self) {
                BUSY.store(false, Ordering::SeqCst);
            }
        }
        let _done = Done;
        let Some(dir) = cache_dir(&app) else { return };
        let mut asked = 0;
        for g in library(&app).into_iter().filter(|g| !g.hidden && retroach::console(g.system()).is_some()) {
            // read again each time: the user may have taken the key away, or hidden the game
            let Some(a) = account(&app) else { return };
            if app.state::<AppState>().store.lock().map_or(true, |s| s.all_hidden(std::slice::from_ref(&g.id))) {
                continue;
            }
            let Some(path) = game_path(&dir, &a, &g) else { continue };
            if read_game(&path, SCAN_TTL, false).is_some() || g.files.first().is_none_or(|f| !f.exists()) {
                continue;
            }
            match fetch(&dir, &a, &g) {
                Err(()) => return,
                Ok(None) => {}
                Ok(Some(_)) => {
                    emit(&app, serde_json::json!({ "scan": true }));
                    asked += 1;
                    if asked >= SCAN_CAP {
                        return;
                    }
                }
            }
        }
    });
}

// ---- the account

#[derive(Debug, Serialize)]
pub struct RetroView {
    /// The name there, when a key is stored. The key itself never leaves the vault.
    user: Option<String>,
    refused: bool,
    /// The library has a game this could say something about.
    possible: bool,
}

fn view(app: &AppHandle) -> RetroView {
    let user = account(app).map(|a| a.user);
    let possible = user.is_some() || library(app).iter().any(|g| retroach::console(g.system()).is_some());
    RetroView { refused: user.is_some() && REFUSED.load(Ordering::SeqCst), user, possible }
}

/// The answers are about a person: they go with the key, or when another name is entered.
fn forget_games(dir: &Path) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.file_name().to_str().is_some_and(|n| n.starts_with("ra-game-")) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

#[tauri::command]
pub async fn retro_account(app: AppHandle) -> Result<RetroView, String> {
    tauri::async_runtime::spawn_blocking(move || view(&app)).await.map_err(|e| e.to_string())
}

/// Stores the name and the web API key after the site has accepted them; an empty name takes both away.
/// Rejects with `user`, `key` (not of that form, or refused) or `network`.
#[tauri::command]
pub async fn set_retro_account(app: AppHandle, user: String, key: String) -> Result<RetroView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let accounts = app.state::<AppState>().accounts.clone();
        let (user, key) = (user.trim(), key.trim());
        if user.is_empty() {
            accounts.remove_named(VAULT_KEY).map_err(|e| e.to_string())?;
        } else {
            if !retroach::user_ok(user) {
                return Err("user".into());
            }
            if !retroach::key_ok(key) {
                return Err("key".into());
            }
            let h = http().ok_or("network")?;
            let name = match retroach::fetch_user(&Paced { inner: h, hit: AtomicBool::new(false), gate }, user, key) {
                Ok(Some(n)) => n,
                Ok(None) => return Err("user".into()),
                Err(AccError::Auth(_)) => return Err("key".into()),
                Err(_) => return Err("network".into()),
            };
            let c = Credential { access_token: Some(key.to_string()), display_name: Some(name), ..Default::default() };
            accounts.put_named(VAULT_KEY, c).map_err(|e| e.to_string())?;
        }
        REFUSED.store(false, Ordering::SeqCst);
        forget_failed(FAIL_KEY);
        if let Some(d) = cache_dir(&app) {
            forget_games(&d);
        }
        Ok(view(&app))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn systems_and_cache_names_come_from_the_id() {
        let g = |id: &str| EmuGame { id: id.into(), title: String::new(), hidden: false, files: vec![] };
        assert_eq!((g("emulators:nes.metroid").system(), g("emulators:odd").system(), g("x").system()), ("nes", "", ""));
        assert_eq!(g("emulators:nes.metroid-2").slug().as_deref(), Some("nes.metroid-2"));
        for bad in ["emulators:nes./../x", "emulators:nes.a\\b", "emulators:nes.a:b", "x"] {
            assert_eq!(g(bad).slug(), None, "{bad}");
        }
        assert_eq!(g(&format!("emulators:nes.{}", "a".repeat(200))).slug(), None);
    }

    #[test]
    fn what_was_read_about_a_person_goes_and_the_lists_stay() {
        let d = std::env::temp_dir().join(format!("hex-ra-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for f in ["ra-game-ann-nes.a.json", "ra-list-7.json", "trophy-1.json"] {
            std::fs::write(d.join(f), "{}").unwrap();
        }
        forget_games(&d);
        let mut left: Vec<_> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["ra-list-7.json", "trophy-1.json"]);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_game_on_a_drive_that_is_not_there_is_not_a_game_without_trophies() {
        let d = std::env::temp_dir().join(format!("hex-ra-away-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("game.nes");
        let g = EmuGame { id: "emulators:nes.a".into(), title: String::new(), hidden: false, files: vec![f.clone()] };
        assert_eq!(print_of(&g), Err(()));
        std::fs::write(&f, b"NES\x1a").unwrap();
        assert_eq!(print_of(&g), Ok(None), "there, but no game: an answer to keep");
        std::fs::write(&f, b"game").unwrap();
        assert!(print_of(&g).unwrap().is_some());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn only_pictures_handed_out_are_served() {
        let p = PathBuf::from("/x/TROP001.PNG");
        assert!(!picture_allowed(&p));
        PICTURES.lock().unwrap().get_or_insert_with(HashSet::new).insert(p.clone());
        assert!(picture_allowed(&p) && !picture_allowed(Path::new("/x/TROPUSR.DAT")));
    }
}
