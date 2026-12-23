//! The user's own screenshots and clips of all games in one place: Steam, Xbox Game Bar, NVIDIA and AMD.
//!
//! The index is both the list the gallery shows and the allow-list of the image protocol. A file is served, copied, or
//! revealed only when it is in the index and its real path is still inside the folder it was found in. The page can never name a
//! folder, no file is ever changed or deleted, and nothing here is uploaded.
//!
//! Data: `<profile>/media.json` (chosen backgrounds), `<profile>/media-index.json` (cache),
//! `<profile>/media-thumbs` (small copies, at most `THUMBS_MAX`), `<profile>/backdrops` (pictures chosen as a game's background).

mod os;
mod places;
mod scan;
mod serve;

use crate::state::AppState;
use hex_store::persist;
use scan::{Index, Matcher, Root};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

pub use serve::serve;

type CmdResult<T> = Result<T, String>;

const EVENT_CHANGED: &str = "media-changed";
/// The gallery asks for a fresh look at the folders when the last one is older than this.
const FRESH: Duration = Duration::from_secs(30);

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Cfg {
    /// Game id -> picture in `backdrops/`.
    backdrops: BTreeMap<String, PathBuf>,
}

/// The index with its lookup by path.
#[derive(Default)]
struct Loaded {
    ix: Index,
    by_path: HashMap<PathBuf, usize>,
}

impl Loaded {
    fn new(ix: Index) -> Loaded {
        let by_path = ix.entries.iter().enumerate().map(|(i, e)| (ix.path_of(e), i)).collect();
        Loaded { ix, by_path }
    }
}

fn read_cfg(root: &Path) -> Cfg {
    persist::read_json_lenient::<Cfg>(&root.join("media.json")).ok().and_then(|r| r.0).unwrap_or_default()
}

pub struct Media {
    root: PathBuf,
    cfg: Mutex<Cfg>,
    loaded: RwLock<Arc<Loaded>>,
    scanned: Mutex<Option<Instant>>,
    scanning: AtomicBool,
    /// One walk at a time.
    walk: Mutex<()>,
}

impl Media {
    pub fn open(app: &AppHandle) -> Media {
        let root = app.state::<AppState>().store.lock().map(|s| s.paths().root.clone()).unwrap_or_else(|e| e.into_inner().paths().root.clone());
        Media::open_at(root)
    }

    pub fn open_at(root: PathBuf) -> Media {
        let cfg = read_cfg(&root);
        Media { root, cfg: Mutex::new(cfg), loaded: RwLock::default(), scanned: Mutex::new(None), scanning: AtomicBool::new(false), walk: Mutex::new(()) }
    }

    fn edit<T>(&self, f: impl FnOnce(&mut Cfg) -> T) -> CmdResult<T> {
        let mut c = self.cfg.lock().unwrap_or_else(PoisonError::into_inner);
        let mut next = c.clone();
        let r = f(&mut next);
        persist::write_json_atomic(&self.root.join("media.json"), &next).map_err(err)?;
        *c = next;
        Ok(r)
    }

    /// Chosen backgrounds, for backups.
    pub fn chosen(&self) -> BTreeMap<String, PathBuf> {
        self.cfg.lock().unwrap_or_else(PoisonError::into_inner).backdrops.clone()
    }
    /// Pictures that are no longer named stay in the folder: an automatic backup may still name them.
    pub fn replace_chosen(&self, all: BTreeMap<String, PathBuf>) -> CmdResult<()> {
        self.edit(|c| c.backdrops = all)
    }
    pub fn reload(&self) {
        *self.cfg.lock().unwrap_or_else(PoisonError::into_inner) = read_cfg(&self.root);
    }

    fn loaded(&self) -> Arc<Loaded> {
        self.loaded.read().unwrap_or_else(PoisonError::into_inner).clone()
    }
    fn store(&self, ix: Index) {
        *self.loaded.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(Loaded::new(ix));
    }

    fn cache_file(&self) -> PathBuf {
        self.root.join("media-index.json")
    }
    fn thumbs(&self) -> PathBuf {
        self.root.join("media-thumbs")
    }
    pub fn backdrops(&self) -> PathBuf {
        self.root.join("backdrops")
    }

    /// The real path of an indexed file, still inside its folder. None for anything else.
    fn check(&self, path: &Path) -> Option<PathBuf> {
        let l = self.loaded();
        let e = &l.ix.entries[*l.by_path.get(path)?];
        inside(path, &l.ix.roots[l.ix.dirs[e.dir].root].path)
    }

    /// A picture in use as a game's background.
    fn check_backdrop(&self, path: &Path) -> Option<PathBuf> {
        self.cfg.lock().unwrap_or_else(PoisonError::into_inner).backdrops.values().any(|p| p == path).then(|| inside(path, &self.backdrops()))?
    }
}

/// The canonical path of a regular file when it lies under `root` after every link is resolved.
fn inside(path: &Path, root: &Path) -> Option<PathBuf> {
    if hex_store::is_unc(path) || path.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return None;
    }
    let real = std::fs::canonicalize(path).ok()?;
    (real.starts_with(std::fs::canonicalize(root).ok()?) && real.is_file()).then_some(real)
}

fn roots(app: &AppHandle) -> Vec<Root> {
    places::known(|| hex_store::steamart::steam_root_from(&app.state::<AppState>().sources))
}

/// Walks the folders now. `polite` waits while the launcher is in the background (a game may be running).
fn scan_now(app: &AppHandle, polite: bool) {
    let m = app.state::<Media>();
    let _one = m.walk.lock().unwrap_or_else(PoisonError::into_inner);
    let pause = || {
        while polite && crate::background::is_background() {
            std::thread::sleep(Duration::from_secs(2));
        }
    };
    pause();
    let ix = scan::collect(roots(app), &pause);
    *m.scanned.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
    if ix == m.loaded().ix {
        return;
    }
    if let Err(e) = std::fs::File::create(m.cache_file()).map_err(err).and_then(|f| serde_json::to_writer(std::io::BufWriter::new(f), &ix).map_err(err)) {
        crate::diag::step(&format!("media index not saved: {e}"));
    }
    m.store(ix);
    let _ = app.emit(EVENT_CHANGED, ());
}

/// Makes sure there is an index: the cached one at once, with a fresh walk behind it on its own quiet thread.
fn ensure(app: &AppHandle, force: bool) {
    let m = app.state::<Media>();
    let last = *m.scanned.lock().unwrap_or_else(PoisonError::into_inner);
    if last.is_none() && m.loaded().ix.roots.is_empty() {
        let cached = std::fs::read(m.cache_file()).ok().and_then(|b| serde_json::from_slice::<Index>(&b).ok()).filter(Index::is_sound);
        // what the cache lists must still be the folders of this PC
        if let Some(ix) = cached.filter(|ix| ix.roots == roots(app)) {
            m.store(ix);
        }
    }
    if (!force && last.is_some_and(|t| t.elapsed() < FRESH)) || m.scanning.swap(true, Ordering::SeqCst) {
        return;
    }
    let a = app.clone();
    let spawned = std::thread::Builder::new().name("media-scan".into()).spawn(move || {
        crate::background::thread_priority(true);
        scan_now(&a, true);
        a.state::<Media>().scanning.store(false, Ordering::SeqCst);
        let _ = a.emit(EVENT_CHANGED, ());
    });
    if spawned.is_err() {
        m.scanning.store(false, Ordering::SeqCst);
    }
}

/// Titles and Steam ids of the library's tiles, rebuilt only when the library or the index changed.
fn matcher(app: &AppHandle, ix: &Index) -> Matcher {
    let state = app.state::<AppState>();
    let Ok(st) = state.store.lock() else { return Matcher::default() };
    let by_title: HashMap<String, String> =
        st.games().into_iter().map(|g| (hex_store::normalize_title(&g.title), g.id)).filter(|(t, _)| !t.is_empty()).collect();
    let mut apps: Vec<u32> = ix.dirs.iter().filter_map(|d| d.appid).collect();
    apps.sort_unstable();
    apps.dedup();
    let by_app = apps.into_iter().filter_map(|a| Some((a, by_title.get(&hex_store::normalize_title(&st.title_of(&format!("steam:{a}"))?))?.clone()))).collect();
    Matcher { by_title, by_app }
}

// ---- commands

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaList {
    dirs: Vec<String>,
    /// Between a folder and a file name.
    sep: char,
    games: Vec<String>,
    /// `[folder, name, taken at, bytes, game or -1]`, newest first. Tuples keep 10,000 rows small.
    items: Vec<(usize, String, i64, u64, i32)>,
    scanning: bool,
    truncated: bool,
    can_copy: bool,
}

#[tauri::command(async)]
pub fn media_list(app: AppHandle, rescan: bool) -> CmdResult<MediaList> {
    ensure(&app, rescan);
    let m = app.state::<Media>();
    let l = m.loaded();
    let mt = matcher(&app, &l.ix);
    let mut games: Vec<String> = Vec::new();
    let mut at: HashMap<&String, i32> = HashMap::new();
    let items =
        l.ix.entries
            .iter()
            .zip(mt.resolve(&l.ix))
            .map(|(e, g)| {
                let g = g.map_or(-1, |g| {
                    *at.entry(g).or_insert_with(|| {
                        games.push(g.clone());
                        games.len() as i32 - 1
                    })
                });
                (e.dir, e.name.clone(), e.at, e.size, g)
            })
            .collect();
    Ok(MediaList {
        dirs: l.ix.dirs.iter().map(|d| d.path.to_string_lossy().into_owned()).collect(),
        sep: std::path::MAIN_SEPARATOR,
        games,
        items,
        scanning: m.scanning.load(Ordering::SeqCst),
        truncated: l.ix.truncated,
        can_copy: os::CAN_COPY,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameMedia {
    items: Vec<GameShot>,
    total: usize,
    can_copy: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameShot {
    path: String,
    taken_at: i64,
    size: u64,
}

/// The newest captures of one game, for the second screen of its page.
#[tauri::command(async)]
pub fn media_game(app: AppHandle, id: String) -> CmdResult<GameMedia> {
    const LIMIT: usize = 40;
    ensure(&app, false);
    let m = app.state::<Media>();
    if m.scanned.lock().unwrap_or_else(PoisonError::into_inner).is_none() && m.loaded().ix.roots.is_empty() {
        scan_now(&app, false); // the very first look: there is nothing cached to answer from
    }
    let l = m.loaded();
    let mt = matcher(&app, &l.ix);
    let mine: Vec<&scan::Entry> = l.ix.entries.iter().zip(mt.resolve(&l.ix)).filter(|(_, g)| g.is_some_and(|g| *g == id)).map(|(e, _)| e).collect();
    let items = mine.iter().take(LIMIT).map(|e| GameShot { path: l.ix.path_of(e).to_string_lossy().into_owned(), taken_at: e.at, size: e.size }).collect();
    Ok(GameMedia { items, total: mine.len(), can_copy: os::CAN_COPY })
}

#[cfg(windows)]
fn main_hwnd(app: &AppHandle) -> isize {
    app.get_webview_window("main").and_then(|w| w.hwnd().ok()).map_or(0, |h| h.0 as isize)
}

fn known(app: &AppHandle, path: &str) -> CmdResult<PathBuf> {
    app.state::<Media>().check(Path::new(path)).ok_or_else(|| "not in the gallery".to_string())
}

#[tauri::command(async)]
pub fn media_reveal(app: AppHandle, path: String) -> CmdResult<()> {
    let p = known(&app, &path)?;
    crate::platform::get().launcher().reveal(&places::plain(&p)).map_err(err)
}

#[tauri::command(async)]
pub fn media_copy(app: AppHandle, path: String) -> CmdResult<()> {
    let p = known(&app, &path)?;
    let rgb =
        (cfg!(windows) && scan::is_image(&path)).then(|| std::fs::read(&p).ok().and_then(|b| hex_store::images::decode_bytes(&b).ok())).flatten().map(|i| {
            let i = i.to_rgb8();
            let (w, h) = (i.width() as usize, i.height() as usize);
            (i.into_raw(), w, h)
        });
    #[cfg(windows)]
    let hwnd = main_hwnd(&app);
    #[cfg(not(windows))]
    let hwnd = 0;
    os::copy(hwnd, &places::plain(&p), rgb)
}

/// A small still of a clip, drawn by the page (there is no video decoder here). Kept with the thumbnails.
#[tauri::command(async)]
pub fn media_poster(app: AppHandle, path: String, jpeg: Vec<u8>) -> CmdResult<()> {
    const MAX: usize = 300 * 1024;
    let p = known(&app, &path)?;
    if !scan::is_video(&path) || jpeg.len() > MAX || !jpeg.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Err("not a poster".into());
    }
    let dir = app.state::<Media>().thumbs();
    std::fs::create_dir_all(&dir).map_err(err)?;
    std::fs::write(dir.join(serve::poster_name(&p).ok_or("gone")?), jpeg).map_err(err)?;
    serve::prune_sometimes(&dir);
    Ok(())
}

/// Game id -> the user's own background picture.
#[tauri::command(async)]
pub fn media_backdrops(app: AppHandle) -> BTreeMap<String, String> {
    app.state::<Media>()
        .cfg
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .backdrops
        .iter()
        .filter(|(_, p)| p.is_file())
        .map(|(k, p)| (k.clone(), p.to_string_lossy().into_owned()))
        .collect()
}

/// Use this capture as the game's background (a copy is kept, so deleting the capture changes nothing). `None` = the usual one again.
#[tauri::command(async)]
pub fn media_set_backdrop(app: AppHandle, id: String, path: Option<String>) -> CmdResult<BTreeMap<String, String>> {
    let m = app.state::<Media>();
    let dir = m.backdrops();
    let next = match path {
        Some(p) => {
            let real = known(&app, &p)?;
            if !scan::is_image(&p) || app.state::<AppState>().store.lock().map_err(err)?.title_of(&id).is_none() {
                return Err("not a picture of a known game".into());
            }
            // a new name every time: the page caches pictures by address
            let stem = format!("{}-{}", hex_store::images::dir_name(&id), hex_store::now_unix());
            Some(hex_store::images::cache_image(&real, &dir, &stem, (3840, 2160)).map_err(err)?.0)
        }
        None => None,
    };
    let old = m.edit(|c| match next {
        Some(n) => c.backdrops.insert(id, n),
        None => c.backdrops.remove(&id),
    })?;
    if let Some(o) = old.filter(|o| o.parent() == Some(dir.as_path())) {
        let _ = std::fs::remove_file(o);
    }
    Ok(media_backdrops(app.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use scan::Kind;

    fn media(root: &Path) -> Media {
        Media {
            root: root.into(),
            cfg: Mutex::default(),
            loaded: RwLock::default(),
            scanned: Mutex::new(None),
            scanning: AtomicBool::new(false),
            walk: Mutex::new(()),
        }
    }

    #[test]
    fn only_indexed_files_inside_their_folder_pass() {
        let d = std::env::temp_dir().join(format!("hex-media-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let shots = d.join("shots").join("Hades");
        std::fs::create_dir_all(&shots).unwrap();
        for f in [shots.join("a.png"), shots.join("notes.txt"), d.join("secret.png")] {
            std::fs::write(f, b"x").unwrap();
        }
        let root = places::local_dir(&d.join("shots")).unwrap();
        let ix = scan::collect(vec![Root { kind: Kind::Amd, path: root.clone() }], &|| {});
        assert_eq!(ix.entries.len(), 1, "pictures only");
        let m = media(&d);
        m.store(ix.clone());
        let good = root.join("Hades").join("a.png");
        assert!(m.check(&good).is_some());
        for p in [
            root.join("Hades").join("notes.txt"),
            d.join("secret.png"),
            root.join("Hades").join("..").join("..").join("secret.png"),
            PathBuf::from(r"\\srv\s\a.png"),
        ] {
            assert!(m.check(&p).is_none(), "{}", p.display());
        }
        // an index entry whose file now leads outside its folder (a tampered cache, a link put there later)
        let mut bad = ix;
        bad.dirs[0].path = places::local_dir(&d).unwrap();
        bad.entries[0].name = "secret.png".into();
        let p = bad.path_of(&bad.entries[0]);
        m.store(bad);
        assert!(m.check(&p).is_none());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(d.join("secret.png"), shots.join("link.png")).unwrap();
            assert_eq!(scan::collect(vec![Root { kind: Kind::Amd, path: root }], &|| {}).entries.len(), 1, "links are not followed");
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
