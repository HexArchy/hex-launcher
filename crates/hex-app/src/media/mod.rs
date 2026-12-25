//! The user's own screenshots and clips of all games in one place, from the programs that make them ([`places`]).
//!
//! The index is both the list the gallery shows and the allow-list of the image protocol. A file is served, copied, or
//! revealed only when it is in the index and its real path is still inside the folder it was found in. The page can never name a
//! folder, no file is ever changed (a trimmed clip is a new one, [`trim`]), one is deleted only when the user says so (into the system's recycle bin), and nothing is uploaded.
//! Whose pictures may be seen is decided in [`sight`].
//!
//! Data: `<profile>/media-index.json` (cache), `<profile>/media-thumbs` (small copies, at most `THUMBS_MAX`) and
//! `<profile>/media-marks.json` (favourites, what was looked at). A capture used as a
//! game's background becomes one of the user's pictures of that game (`artedit`).

mod marks;
mod places;
mod scan;
mod send;
mod serve;
mod sight;
mod trim;

use crate::state::AppState;
use hex_platform::files::plain;
use hex_store::{persist, CaptureGame, Sight};
use marks::Marks;
use scan::{Index, Root};
use serde::{Deserialize, Serialize};
use sight::{Games, NEVER, OTHER};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

pub use send::*;
pub use serve::serve;
pub use trim::*;

/// The small copies of the gallery count as pictures of the cache (Settings).
pub fn thumbs_size(root: &Path) -> u64 {
    serve::thumbs_size(&root.join("media-thumbs"))
}
pub fn clear_thumbs(root: &Path) {
    serve::clear_thumbs(&root.join("media-thumbs"));
}

type CmdResult<T> = Result<T, String>;

const EVENT_CHANGED: &str = "media-changed";
/// The gallery asks for a fresh look at the folders when the last one is older than this.
const FRESH: Duration = Duration::from_secs(30);

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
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

pub struct Media {
    root: PathBuf,
    loaded: RwLock<Arc<Loaded>>,
    scanned: Mutex<Option<Instant>>,
    scanning: AtomicBool,
    /// One walk at a time.
    walk: Mutex<()>,
    /// The last answer to "who may see what", and how often that was thrown away.
    look: RwLock<(u64, Option<Arc<Look>>)>,
    marks: Mutex<Option<Marks>>,
    /// Deleted while a walk was under way, which may have seen them before. Held by everything that changes the index.
    gone: Mutex<HashSet<PathBuf>>,
}

impl Media {
    pub fn open(app: &AppHandle) -> Media {
        let state = app.state::<AppState>();
        let mut st = state.store.lock().unwrap_or_else(PoisonError::into_inner);
        let root = st.paths().root.clone();
        adopt_backdrops(&root, &mut st);
        Media::at(root)
    }

    fn at(root: PathBuf) -> Media {
        Media {
            root,
            loaded: RwLock::default(),
            scanned: Mutex::new(None),
            scanning: AtomicBool::new(false),
            walk: Mutex::new(()),
            look: RwLock::default(),
            marks: Mutex::new(None),
            gone: Mutex::default(),
        }
    }

    fn with_marks<T>(&self, f: impl FnOnce(&mut Marks) -> T) -> T {
        let mut m = self.marks.lock().unwrap_or_else(PoisonError::into_inner);
        f(m.get_or_insert_with(|| Marks::open(&self.root.join("media-marks.json"))))
    }
    fn marks(&self) -> Marks {
        self.with_marks(|m| m.clone())
    }
    /// Changes the marks and saves them when the change says it did something.
    fn mark(&self, f: impl FnOnce(&mut Marks) -> bool) -> CmdResult<()> {
        self.with_marks(|m| if f(m) { m.save(&self.root.join("media-marks.json")) } else { Ok(()) })
    }

    fn save_index(&self, ix: &Index) {
        if let Err(e) = std::fs::File::create(self.cache_file()).map_err(err).and_then(|f| serde_json::to_writer(std::io::BufWriter::new(f), ix).map_err(err)) {
            crate::diag::step(&format!("media index not saved: {e}"));
        }
    }

    fn drop_entry(&self, path: &Path) {
        let mut gone = self.gone.lock().unwrap_or_else(PoisonError::into_inner);
        gone.insert(path.to_path_buf());
        let l = self.loaded();
        if let Some(i) = l.by_path.get(path) {
            let mut ix = l.ix.clone();
            ix.entries.remove(*i);
            self.save_index(&ix);
            self.store(ix);
        }
    }

    /// Takes over what a walk found, without the files deleted since it began. False: nothing is new.
    fn settle(&self, mut ix: Index) -> bool {
        // held until the new index is in place: a file deleted right now is taken out of that one
        let gone = self.gone.lock().unwrap_or_else(PoisonError::into_inner);
        if !gone.is_empty() {
            let dirs = std::mem::take(&mut ix.dirs);
            ix.entries.retain(|e| !gone.contains(&dirs[e.dir].path.join(&e.name)));
            ix.dirs = dirs;
        }
        let new = ix != self.loaded().ix;
        if new {
            self.save_index(&ix);
            self.store(ix);
        }
        new
    }

    /// Works out who may see what, and keeps it. Begins again when the rules change meanwhile: an answer from before must not stay.
    fn judge(&self, mut answer: impl FnMut(Arc<Loaded>) -> Look) -> Arc<Look> {
        loop {
            let before = self.look.read().unwrap_or_else(PoisonError::into_inner).0;
            let l = Arc::new(answer(self.loaded()));
            let mut k = self.look.write().unwrap_or_else(PoisonError::into_inner);
            if k.0 == before {
                k.1 = Some(l.clone());
                return l;
            }
        }
    }
    fn forget(&self) {
        let mut k = self.look.write().unwrap_or_else(PoisonError::into_inner);
        *k = (k.0 + 1, None);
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
}

/// Backgrounds chosen in older builds are in `media.json` and `backdrops/`; now they are edits of the game.
/// What cannot be moved (a full disk) stays and is tried again at the next start.
fn adopt_backdrops(root: &Path, st: &mut hex_store::Store) {
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct Old {
        backdrops: BTreeMap<String, PathBuf>,
    }
    let list = root.join("media.json");
    if !list.is_file() {
        return;
    }
    // held by another program: it says which picture belongs to which game, so it waits for the next start
    let Ok((old, _)) = persist::read_json_lenient::<Old>(&list) else { return };
    let old = old.unwrap_or_default();
    let dir = root.join("backdrops");
    let mut left = false;
    for (id, p) in old.backdrops.iter().filter(|(_, p)| p.parent() == Some(dir.as_path()) && p.is_file()) {
        match st.adopt_background(id, p) {
            Ok(()) => drop(std::fs::remove_file(p)),
            Err(e) => {
                crate::diag::step(&format!("a chosen background was not moved: {e}"));
                left |= e.to_string() != "not-image";
            }
        }
    }
    if !left {
        let _ = std::fs::remove_file(&list);
        let _ = std::fs::remove_dir(&dir); // only when empty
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

fn steam_root(app: &AppHandle) -> Option<PathBuf> {
    hex_store::steamart::steam_root_from(&app.state::<AppState>().sources)
}

fn roots(app: &AppHandle) -> Vec<Root> {
    places::known(|| steam_root(app))
}

/// Walks the folders now. `polite` waits while the launcher is in the background (a game may be running).
fn scan_now(app: &AppHandle, polite: bool) {
    let m = app.state::<Media>();
    let _one = m.walk.lock().unwrap_or_else(PoisonError::into_inner);
    let pause = || {
        while polite && crate::background::is_background() {
            crate::pulse::nap(Duration::from_secs(2), Duration::from_secs(60));
        }
    };
    pause();
    m.gone.lock().unwrap_or_else(PoisonError::into_inner).clear();
    let games = games(app);
    let ix = scan::collect(places::fresh(|| steam_root(app)), &|t| games.at(t).is_some(), &pause);
    let new = m.settle(ix);
    *m.scanned.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
    if new {
        let _ = app.emit(EVENT_CHANGED, ());
    }
}

/// Ends the scan on every way out: a flag left behind by a panic would stop every later scan.
struct Scanning<'a>(&'a AtomicBool);

impl Drop for Scanning<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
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
        {
            let _done = Scanning(&a.state::<Media>().inner().scanning);
            scan_now(&a, true);
        }
        let _ = a.emit(EVENT_CHANGED, ());
    });
    if spawned.is_err() {
        m.scanning.store(false, Ordering::SeqCst);
    }
}

/// The index together with the games of now.
struct Look {
    of: Arc<Loaded>,
    games: Games,
    /// Per entry, see [`Games::resolve`].
    at: Vec<i32>,
}

impl Look {
    /// The real path of an indexed file that may be shown, still inside its folder. None for anything else.
    fn check(&self, path: &Path) -> Option<PathBuf> {
        let l = &self.of;
        let i = *l.by_path.get(path)?;
        let e = &l.ix.entries[i];
        (self.at[i] != NEVER).then(|| inside(path, &l.ix.roots[l.ix.dirs[e.dir].root].path)).flatten()
    }
    fn game(&self, i: usize) -> Option<&CaptureGame> {
        usize::try_from(self.at[i]).ok().and_then(|g| self.games.list.get(g))
    }
}

fn games(app: &AppHandle) -> Games {
    let list = app.state::<AppState>().store.lock().map(|st| st.capture_games()).unwrap_or_default();
    Games::new(list, crate::family::is_child())
}

/// What may be shown now, worked out anew: before every list.
fn look(app: &AppHandle) -> Arc<Look> {
    app.state::<Media>().judge(|of| {
        let games = games(app);
        let at = games.resolve(&of.ix);
        Look { of, games, at }
    })
}

/// The last answer, for the many requests of the pictures themselves.
fn last_look(app: &AppHandle) -> Arc<Look> {
    let m = app.state::<Media>();
    let last = m.look.read().unwrap_or_else(PoisonError::into_inner).1.clone();
    last.filter(|l| Arc::ptr_eq(&l.of, &m.loaded())).unwrap_or_else(|| look(app))
}

/// Who may see what changed (a PIN was given or taken back, a child's games): the next picture is judged anew.
pub fn forget(app: &AppHandle) {
    if let Some(m) = app.try_state::<Media>() {
        m.forget();
    }
    crate::phone::unsend();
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
    /// Indexes into `items`.
    favourites: Vec<usize>,
    scanning: bool,
    truncated: bool,
    can_copy: bool,
    can_trash: bool,
    /// The kinds of HDR screenshots this system can read (`jxr`, `heic`), for those without an ordinary twin.
    hdr: &'static [&'static str],
}

/// `game`: only the pictures of this one, which is also the only place where those of a hidden game are.
#[tauri::command(async)]
pub fn media_list(app: AppHandle, rescan: bool, game: Option<String>) -> CmdResult<MediaList> {
    ensure(&app, rescan);
    let m = app.state::<Media>();
    let k = look(&app);
    let l = &k.of;
    let marks = m.marks();
    let mut names: Vec<String> = Vec::new();
    let mut at: HashMap<i32, i32> = HashMap::new();
    let mut items = Vec::with_capacity(l.ix.entries.len());
    let mut favourites = Vec::new();
    for (i, e) in l.ix.entries.iter().enumerate() {
        let g = k.game(i);
        let show = match (&game, g) {
            (Some(want), g) => g.is_some_and(|g| g.id == *want),
            (None, Some(g)) => g.sight == Sight::Shown,
            (None, None) => k.at[i] == OTHER,
        };
        if !show {
            continue;
        }
        let n = g.map_or(-1, |g| {
            *at.entry(k.at[i]).or_insert_with(|| {
                names.push(g.id.clone());
                names.len() as i32 - 1
            })
        });
        if !marks.favourites.is_empty() && marks.favourites.contains(&*l.ix.path_of(e).to_string_lossy()) {
            favourites.push(items.len());
        }
        items.push((e.dir, e.name.clone(), e.at, e.size, n));
    }
    let p = crate::platform::get();
    Ok(MediaList {
        dirs: l.ix.dirs.iter().map(|d| d.path.to_string_lossy().into_owned()).collect(),
        sep: std::path::MAIN_SEPARATOR,
        games: names,
        items,
        favourites,
        scanning: m.scanning.load(Ordering::SeqCst),
        truncated: l.ix.truncated,
        can_copy: crate::dialogs::can_copy(),
        can_trash: p.trash().support().is_usable() && !crate::family::is_child(),
        hdr: p.hdr_pictures().kinds(),
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameMedia {
    items: Vec<GameShot>,
    total: usize,
    /// Taken the last time the game was played and not looked at yet.
    fresh: usize,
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
    let k = look(&app);
    let ix = &k.of.ix;
    let mine: Vec<&scan::Entry> = ix.entries.iter().enumerate().filter(|(i, _)| k.game(*i).is_some_and(|g| g.id == id)).map(|(_, e)| e).collect();
    let last = k.games.list.iter().find(|g| g.id == id).and_then(|g| g.sessions.iter().map(|s| s.0).max());
    let items = mine.iter().take(LIMIT).map(|e| GameShot { path: ix.path_of(e).to_string_lossy().into_owned(), taken_at: e.at, size: e.size }).collect();
    Ok(GameMedia { items, total: mine.len(), fresh: marks::fresh(mine.iter().map(|e| e.at), last, m.marks().seen(&id)) })
}

/// Whether a picture of this game is known already. Looks for no new ones.
pub fn has_any(app: &AppHandle, id: &str) -> bool {
    let k = look(app);
    (0..k.of.ix.entries.len()).any(|i| k.game(i).is_some_and(|g| g.id == id))
}

/// The pictures of a game (or, without one, all of them) were looked at.
#[tauri::command(async)]
pub fn media_seen(app: AppHandle, id: Option<String>) -> CmdResult<()> {
    app.state::<Media>().mark(|k| k.see(id.as_deref(), hex_store::now_unix()))
}

#[tauri::command(async)]
pub fn media_favourite(app: AppHandle, path: String, on: bool) -> CmdResult<()> {
    known(&app, &path)?;
    app.state::<Media>().mark(|k| k.favourite(&path, on))
}

/// To the system's recycle bin; the page has asked before. Never for good: a file the bin does not take stays.
#[tauri::command(async)]
pub fn media_delete(app: AppHandle, path: String) -> CmdResult<()> {
    let real = known(&app, &path)?;
    if scan::is_recording(real.file_name().and_then(|n| n.to_str()).unwrap_or("")) {
        return Err("steam-recording".into());
    }
    let m = app.state::<Media>();
    let copies = serve::copies(&real, &m.thumbs());
    let bin = crate::platform::get().trash();
    bin.put(&plain(&real)).map_err(err)?;
    copies.iter().for_each(|p| drop(std::fs::remove_file(p)));
    // the HDR half of the same screenshot goes with it
    for ext in scan::HDR {
        let twin = real.with_extension(ext);
        if twin != real && twin.symlink_metadata().is_ok_and(|m| m.is_file()) {
            let _ = bin.put(&plain(&twin));
        }
    }
    m.drop_entry(Path::new(&path));
    m.mark(|k| k.favourite(&path, false))
}

/// The bytes of a picture for another program: an HDR one as an ordinary JPEG.
fn picture_file(app: &AppHandle, real: &Path) -> CmdResult<PathBuf> {
    let name = real.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if !scan::is_hdr(name) {
        return Ok(plain(real));
    }
    serve::hdr_copy(real, None, &app.state::<Media>().thumbs()).ok_or_else(|| "hdr".to_string())
}

fn known(app: &AppHandle, path: &str) -> CmdResult<PathBuf> {
    last_look(app).check(Path::new(path)).ok_or_else(|| "not in the gallery".to_string())
}

#[tauri::command(async)]
pub fn media_reveal(app: AppHandle, path: String) -> CmdResult<()> {
    let p = known(&app, &path)?;
    crate::platform::get().launcher().reveal(&plain(&p)).map_err(err)
}

#[tauri::command(async)]
pub fn media_copy(app: AppHandle, path: String) -> CmdResult<()> {
    let p = known(&app, &path)?;
    let picture = || {
        let bytes = scan::is_image(&path).then(|| std::fs::read(picture_file(&app, &p).ok()?).ok()).flatten()?;
        let i = hex_store::images::decode_bytes(&bytes).ok()?.to_rgb8();
        let (width, height) = (i.width() as usize, i.height() as usize);
        Some(hex_platform::desk::Picture { rgb: i.into_raw(), width, height })
    };
    crate::dialogs::copy_file(&app, &plain(&p), &picture)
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

/// Use this capture as the game's background (a copy is kept, so deleting the capture changes nothing).
#[tauri::command(async)]
pub fn media_set_backdrop(app: AppHandle, id: String, path: String) -> CmdResult<()> {
    let real = known(&app, &path)?;
    if !scan::is_image(&path) {
        return Err("not-image".into());
    }
    crate::artedit::use_file(&app, &id, hex_store::EditField::Hero, &picture_file(&app, &real)?)
}

/// The one screenshot in the wallpapers folder; the page knows it by this name.
const WALL: &str = "hex-shot-";

/// Use this capture as the wallpaper: a copy in this profile's wallpapers folder, in place of the one chosen before. Returns its path.
#[tauri::command(async)]
pub fn media_set_wallpaper(app: AppHandle, state: tauri::State<'_, AppState>, path: String) -> CmdResult<String> {
    let real = known(&app, &path)?;
    if !scan::is_image(&path) {
        return Err("not-image".into());
    }
    let dir = state.store.lock().map_err(err)?.paths().wallpapers();
    keep_wallpaper(&picture_file(&app, &real)?, &dir).map(|p| p.display().to_string()).map_err(err)
}

fn keep_wallpaper(from: &Path, dir: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let to = dir.join(format!("{WALL}{}", from.file_name().unwrap_or_default().to_string_lossy()));
    std::fs::copy(from, &to)?;
    for old in std::fs::read_dir(dir)?.flatten().filter(|e| e.path() != to && e.file_name().to_string_lossy().starts_with(WALL)) {
        let _ = std::fs::remove_file(old.path());
    }
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use scan::Kind;

    #[test]
    fn one_screenshot_is_the_wallpaper_and_other_pictures_stay() {
        let d = std::env::temp_dir().join(format!("hex-media-wall-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let walls = d.join("wallpapers");
        std::fs::create_dir_all(&walls).unwrap();
        for f in ["a.png", "b.jpg", "wallpapers/own.png"] {
            std::fs::write(d.join(f), f).unwrap();
        }
        keep_wallpaper(&d.join("a.png"), &walls).unwrap();
        let now = keep_wallpaper(&d.join("b.jpg"), &walls).unwrap();
        assert_eq!(keep_wallpaper(&d.join("b.jpg"), &walls).unwrap(), now);
        let mut names: Vec<_> = std::fs::read_dir(&walls).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
        names.sort();
        assert_eq!(names, ["hex-shot-b.jpg", "own.png"]);
        assert!(d.join("a.png").is_file());
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Everything of the index with a library that knows nothing.
    fn see(m: &Media, strict: bool) -> Look {
        let of = m.loaded();
        let games = Games::new(Vec::new(), strict);
        let at = games.resolve(&of.ix);
        Look { of, games, at }
    }

    #[test]
    fn an_answer_from_before_a_change_of_the_rules_does_not_stay() {
        let m = Media::at(std::env::temp_dir().join("hex-media-none"));
        let mut asked = 0;
        let l = m.judge(|_| {
            asked += 1;
            if asked == 1 {
                m.forget(); // a PIN was given while this was worked out
            }
            see(&m, asked > 1)
        });
        assert_eq!(asked, 2);
        assert!(m.look.read().unwrap().1.as_ref().is_some_and(|k| Arc::ptr_eq(k, &l)));
        m.forget();
        assert!(m.look.read().unwrap().1.is_none());
    }

    #[test]
    fn backgrounds_of_older_builds_become_edits_once() {
        let d = std::env::temp_dir().join(format!("hex-media-adopt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let file = d.join("backdrops").join("steam_1-5.png");
        std::fs::create_dir_all(d.join("backdrops")).unwrap();
        std::fs::write(&file, b"\x89PNG\x0d\x0a\x1a\x0a\x00\x00\x00\x0dIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x00\x00\x00\x00:~\x9bU\x00\x00\x00\x0aIDATx\x9cc`\x00\x00\x00\x02\x00\x01H\xaf\xa4q\x00\x00\x00\x00IEND\xaeB`\x82").unwrap();
        std::fs::write(d.join("media.json"), serde_json::json!({ "backdrops": { "steam:1": file, "steam:2": d.join("other.png") } }).to_string()).unwrap();
        let mut st = hex_store::Store::open(hex_store::Paths::new(&d)).unwrap();
        st.set_imported(vec![hex_core::ScannedGame::new(hex_core::Source::Steam, "1", "Doom", false)]);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let _scanner = std::fs::File::options().read(true).share_mode(4).open(d.join("media.json")).unwrap();
            adopt_backdrops(&d, &mut st);
            assert!(file.is_file());
        }
        adopt_backdrops(&d, &mut st);
        let g = st.library().games.remove(0);
        assert_eq!(g.edited, ["hero"]);
        assert!(g.hero.unwrap().starts_with(d.join("useart")));
        assert!(!d.join("media.json").exists() && !d.join("backdrops").exists());
        drop(st);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Times with 10,000 files: `cargo test -p hex-app ten_thousand -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn ten_thousand_files() {
        let d = std::env::temp_dir().join("hex-media-10k");
        let _ = std::fs::remove_dir_all(&d);
        for g in 0..100 {
            let dir = d.join("shots").join(format!("Game {g}"));
            std::fs::create_dir_all(&dir).unwrap();
            for n in 0..100 {
                std::fs::write(dir.join(format!("shot {n}.png")), b"x").unwrap();
            }
        }
        let game = |i: usize| CaptureGame {
            id: format!("steam:{i}"),
            titles: vec![format!("Game {i}")],
            apps: vec![],
            sight: Sight::Shown,
            sessions: (0..20).map(|s| (s * 9000, 3600)).collect(),
        };
        let games = Games::new((0..2000).map(game).collect(), false);
        let root = places::local_dir(&d.join("shots")).unwrap();
        let t = Instant::now();
        let ix = scan::collect(vec![Root { kind: Kind::Amd, path: root }], &|t| games.at(t).is_some(), &|| {});
        let walk = t.elapsed();
        assert_eq!(ix.entries.len(), 10_000);
        let m = Media::at(d.clone());
        let t = Instant::now();
        m.save_index(&ix);
        let saved = t.elapsed();
        let t = Instant::now();
        let back: Index = serde_json::from_slice(&std::fs::read(m.cache_file()).unwrap()).unwrap();
        assert!(back.is_sound());
        m.store(back);
        let read = t.elapsed();
        let t = Instant::now();
        let at = games.resolve(&m.loaded().ix);
        let resolve = t.elapsed();
        assert!(at.iter().all(|g| *g >= 0));
        let size = std::fs::metadata(m.cache_file()).unwrap().len();
        println!("10,000 files, 2,000 games: walk {walk:?}, index written {saved:?} ({size} bytes), read {read:?}, games found {resolve:?}");
        let _ = std::fs::remove_dir_all(&d);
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
        let ix = scan::collect(vec![Root { kind: Kind::Amd, path: root.clone() }], &|_| false, &|| {});
        assert_eq!(ix.entries.len(), 1, "pictures only");
        let m = Media::at(d.clone());
        m.store(ix.clone());
        let good = root.join("Hades").join("a.png");
        assert!(see(&m, false).check(&good).is_some());
        assert!(see(&m, true).check(&good).is_none(), "a child does not see what belongs to no game");
        for p in [
            root.join("Hades").join("notes.txt"),
            d.join("secret.png"),
            root.join("Hades").join("..").join("..").join("secret.png"),
            PathBuf::from(r"\\srv\s\a.png"),
        ] {
            assert!(see(&m, false).check(&p).is_none(), "{}", p.display());
        }
        // an index entry whose file now leads outside its folder (a tampered cache, a link put there later)
        let mut bad = ix;
        bad.dirs[0].path = places::local_dir(&d).unwrap();
        bad.entries[0].name = "secret.png".into();
        let p = bad.path_of(&bad.entries[0]);
        m.store(bad);
        assert!(see(&m, false).check(&p).is_none());
        m.store(scan::collect(vec![Root { kind: Kind::Amd, path: root.clone() }], &|_| false, &|| {}));
        m.drop_entry(&good);
        assert!(see(&m, false).check(&good).is_none() && m.loaded().ix.entries.is_empty());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(d.join("secret.png"), shots.join("link.png")).unwrap();
            assert_eq!(scan::collect(vec![Root { kind: Kind::Amd, path: root }], &|_| false, &|| {}).entries.len(), 1, "links are not followed");
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
