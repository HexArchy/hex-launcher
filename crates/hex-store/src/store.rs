use crate::group::normalize_title;
use crate::{persist, StoreError};
use hex_core::{summarize_launchers, Game, HeroArt, LauncherInfo, LibraryPayload, ScannedGame, Session, Settings, SortKey, Source, UserState};
use hex_sources::ScanReport;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, RwLock};

/// A child module: it works on the store's private library file.
#[path = "away.rs"]
mod away;
#[path = "captures.rs"]
pub mod captures;
/// A child module: it works on the store's private library file.
#[path = "copies.rs"]
pub mod copies;
/// A child module: it works on the store's private library file.
#[path = "installs.rs"]
mod installs;
#[path = "playrows.rs"]
pub mod playrows;
#[path = "useredits.rs"]
pub mod useredits;

/// The store as the app shares it between commands, the launch sink and background rescans.
pub type SharedStore = Arc<Mutex<Store>>;

/// The store, also after a thread panicked while it held the lock. A lock that stays poisoned would answer every click, every end of a game
/// and every save with an error until Hex is started again, for one step that went wrong. What that step had changed counts as unsaved.
pub fn mended(store: &Mutex<Store>) -> MutexGuard<'_, Store> {
    store.lock().unwrap_or_else(|poisoned| {
        let mut st = poisoned.into_inner();
        st.later = false;
        st.images.rebuild(&st.lib);
        st.mark_dirty();
        store.clear_poison();
        st
    })
}

/// Result of the (disk and decode heavy) stand-in check of one Steam game's covers, see [`Store::pending_cover_jobs`].
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CoverCheck {
    /// The Steam header picture beside the game's `librarycache` cover.
    pub header: Option<PathBuf>,
    /// Per cover path: whether it is Steam's generated stand-in (header pasted on a smeared canvas).
    pub stand_in: HashMap<PathBuf, bool>,
    /// mtime and length of every file the verdict rests on (covers and header) when it was made; a change invalidates it.
    pub stamps: HashMap<PathBuf, Option<FileStamp>>,
    /// Library revision the check ran for; a missing header is looked for again once per revision.
    #[serde(skip)]
    pub rev: u64,
}

/// `cover-checks.json`: verdicts kept between starts, so the same pictures are not decoded again every time. A cache: losing it costs time only.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct CoverCheckFile {
    checks: HashMap<PathBuf, CoverCheck>,
}

/// Modification time and length of a file (None: it is not there).
pub type FileStamp = (std::time::SystemTime, u64);

fn file_stamp(p: &Path) -> Option<FileStamp> {
    let m = std::fs::metadata(p).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// One unit of background work: the game's `librarycache` cover (the key) and every cover of its layers.
#[derive(Debug, Clone)]
pub struct CoverJob {
    pub key: PathBuf,
    pub covers: Vec<PathBuf>,
    /// Library revision when the job was made.
    pub rev: u64,
}

/// A cover that has a verdict (`known`: the files it rests on) or needs one.
struct CoverLook {
    job: CoverJob,
    known: Option<Vec<(PathBuf, Option<FileStamp>)>>,
}

impl CoverLook {
    /// No verdict, or one of its files changed. Reads the disk for a known one.
    fn is_due(&self) -> bool {
        self.known.as_ref().is_none_or(|files| files.iter().any(|(p, s)| *s != file_stamp(p)))
    }
}

/// A background picture and the stamp of its verdict, if any.
type HeroLook = (PathBuf, Option<(u64, i64)>);

fn hero_is_due((p, known): &HeroLook) -> bool {
    // not there: nothing to judge
    crate::logo::stamp(p).is_some_and(|s| *known != Some(s))
}

fn pending_heroes(looks: Vec<HeroLook>) -> Vec<PathBuf> {
    looks.into_iter().filter(hero_is_due).map(|l| l.0).collect()
}

fn pending_covers(looks: Vec<CoverLook>) -> Vec<CoverJob> {
    looks.into_iter().filter(CoverLook::is_due).map(|l| l.job).collect()
}

fn is_librarycache(p: &Path) -> bool {
    p.to_string_lossy().to_ascii_lowercase().contains("librarycache")
}

/// Does the disk work of a [`CoverJob`] (read_dir, decoding); never call it under the store lock.
pub fn run_cover_job(job: &CoverJob) -> CoverCheck {
    let header = crate::images::steam_header_beside(&job.key);
    let mut stand_in = HashMap::new();
    let mut stamps = HashMap::new();
    if let Some(h) = header.as_deref() {
        // stamps first: a file that changes while it is decoded shows up as changed on the next look
        for p in job.covers.iter().map(PathBuf::as_path).chain(std::iter::once(h)) {
            stamps.insert(p.to_path_buf(), file_stamp(p));
        }
        let head = crate::images::decode(h);
        for c in &job.covers {
            if !stand_in.contains_key(c) {
                stand_in.insert(c.clone(), head.as_ref().is_some_and(|h| crate::images::is_stand_in_of(c, h)));
            }
        }
    }
    CoverCheck { header, stand_in, stamps, rev: job.rev }
}

/// Judges every background picture that has no verdict yet (decoding outside the lock); true when the library should be re-sent.
fn run_pending_hero_checks(store: &SharedStore) -> bool {
    let mut changed = false;
    for _ in 0..64 {
        // the lock is held for the list only, never for the disk
        let Some(looks) = store.lock().ok().map(|s| s.hero_looks()) else { break };
        let jobs = pending_heroes(looks);
        if jobs.is_empty() {
            break;
        }
        // a picture that cannot be decoded would come back for ever without a verdict: count it as art
        let done: Vec<_> = jobs
            .into_iter()
            .take(16)
            .map(|p| {
                let v = crate::logo::check_file(&p).unwrap_or(false);
                (p, Some(v))
            })
            .collect();
        match store.lock() {
            Ok(mut s) => changed |= s.apply_hero_checks(done),
            Err(_) => break,
        }
    }
    changed
}

/// Checks everything pending (disk work outside the lock); true when something was filled in and the library should be re-sent.
pub fn run_pending_cover_checks(store: &SharedStore) -> bool {
    let mut changed = false;
    for _ in 0..8 {
        let Some(looks) = store.lock().ok().map(|s| s.cover_looks()) else { break };
        let jobs = pending_covers(looks);
        if jobs.is_empty() {
            break;
        }
        let done: Vec<_> = jobs.iter().map(|j| (j.key.clone(), run_cover_job(j))).collect();
        let keep = match store.lock() {
            Ok(mut s) => {
                changed |= s.apply_cover_checks(done);
                (
                    s.paths.cover_checks(),
                    CoverCheckFile { checks: s.cover_checks.iter().filter(|c| c.1.header.is_some()).map(|(k, c)| (k.clone(), c.clone())).collect() },
                )
            }
            Err(_) => break,
        };
        if !keep.1.checks.is_empty() {
            let _ = persist::write_big_json_atomic(&keep.0, &keep.1);
        }
    }
    changed | run_pending_hero_checks(store)
}

pub fn now_unix() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Art files of one game (absolute paths), see [`Store::set_art`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ArtSet {
    pub cover: Option<PathBuf>,
    /// Square art for the home tiles (see `squareart`).
    pub square: Option<PathBuf>,
    pub hero: Option<PathBuf>,
    pub logo: Option<PathBuf>,
    /// Every background candidate, best first; `hero` is the first one (see `heroes`).
    pub heroes: Vec<HeroArt>,
}

/// File layout under the data root.
#[derive(Debug, Clone)]
pub struct Paths {
    pub root: PathBuf,
}

impl Paths {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Paths { root: root.into() }
    }
    /// Data root by hex-platform's per-OS rules: `HEX_DATA`, else `<exe dir>/data` if it exists (portable), else the OS
    /// default. On Windows that is `%USERPROFILE%\.hex-launcher`, never AppData, because programs started from Explorer
    /// would not see virtualised writes there.
    pub fn default_root() -> PathBuf {
        use hex_platform::paths::{resolve, PathEnv};
        resolve(hex_platform::Os::current(), &PathEnv::from_process(), Path::is_dir).data
    }
    pub fn library(&self) -> PathBuf {
        self.root.join("library.json")
    }
    pub fn settings(&self) -> PathBuf {
        self.root.join("settings.json")
    }
    /// Measured sizes of games whose launcher states none (see `diskuse`).
    pub fn disk_sizes(&self) -> PathBuf {
        self.root.join("disk-sizes.json")
    }
    /// Cached stand-in verdicts of Steam covers.
    fn cover_checks(&self) -> PathBuf {
        self.root.join("cover-checks.json")
    }
    /// Optional downloadable components (`tools\<id>`).
    pub fn tools(&self) -> PathBuf {
        self.root.join("tools")
    }
    /// Wallpapers the user put there (any image; shown as the custom background).
    pub fn wallpapers(&self) -> PathBuf {
        self.root.join("wallpapers")
    }
    /// Cache for downloaded/derived covers.
    pub fn covers(&self) -> PathBuf {
        self.root.join("covers")
    }
    /// Pictures the user chose for games (see `useredits`). Unlike the covers they cannot be fetched again.
    pub fn user_art(&self) -> PathBuf {
        self.root.join("useart")
    }
}

pub(crate) const MAX_COLLECTION_NAME: usize = 40;
pub(crate) const MAX_COLLECTIONS: usize = 50;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct LibraryFile {
    /// Last good scan per game id (lets the UI start instantly and survives a failing source).
    #[serde(deserialize_with = "readable_entries")]
    scanned: BTreeMap<String, ScannedGame>,
    /// Games known only from an import (Playnite): owned-but-not-installed titles, art, titles.
    /// Live scan data wins field by field; user state lives in `user`, never here.
    #[serde(deserialize_with = "readable_entries")]
    imported: BTreeMap<String, ScannedGame>,
    /// Games bought on a signed-in store account (owned, usually not installed). Live scan wins field by field; survives `apply_scan`.
    #[serde(deserialize_with = "readable_entries")]
    owned: BTreeMap<String, ScannedGame>,
    user: BTreeMap<String, UserState>,
    /// High-resolution art fetched by the background pass (`steamart`); wins over scan/import art.
    art: BTreeMap<String, ArtSet>,
    /// `"<appid>:<kind>"` -> unix time of a definite miss (404 / not an image); not retried for a month.
    art_failed: BTreeMap<String, i64>,
    /// Last known detection result per source.
    #[serde(deserialize_with = "readable_items")]
    launchers: Vec<(Source, LauncherInfo)>,
    /// User collection names in creation order (a collection may be empty).
    collections: Vec<String>,
    /// Saved filters, kept as raw JSON so nothing of another build is lost (see [`crate::smart`]).
    #[serde(skip_serializing_if = "serde_json::Value::is_null")]
    smart_collections: serde_json::Value,
    /// Unix time a game id was first seen (0 = was there before tracking began or came with a new launcher/account: not "new").
    first_seen: BTreeMap<String, i64>,
    /// When each installed game was installed (see `installs`).
    installs: BTreeMap<String, installs::Install>,
    /// Launcher -> [`SCAN_RULES`] of its last good scan. Only about this PC, so neither synced nor in a backup.
    scan_rules: BTreeMap<String, u32>,
    /// How each game added by hand starts (`custom:<id>` -> file or link). The game record itself lives in `scanned`.
    custom: BTreeMap<String, crate::custom::CustomDef>,
    /// Game id -> Steam app id whose pictures it borrows (custom and Hydra games; chosen by the user or found by title).
    art_links: BTreeMap<String, u32>,
    /// Unix time of the last picture lookup per game id (so a game with no match is not searched at every start).
    link_tried: BTreeMap<String, i64>,
    /// Verdicts of the logo check per background picture (see `logo`): `[length, mtime, is_logo]`. Persisted so that a
    /// wordmark never flashes up at a start before the background check has run again.
    hero_checks: BTreeMap<String, (u64, i64, bool)>,
    /// Copies the user split, joined or chose to start (see `copies`).
    #[serde(deserialize_with = "copies::lenient", skip_serializing_if = "copies::CopyRules::is_empty")]
    copy_rules: copies::CopyRules,
    /// Names and pictures the user gave games, by copy id (see `useredits`).
    #[serde(deserialize_with = "useredits::lenient", skip_serializing_if = "BTreeMap::is_empty")]
    user_edits: useredits::UserEdits,
    /// Titles of games that only other PCs have (written by sync), by their ids there: what was played there belongs to the same tile.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    elsewhere: BTreeMap<String, String>,
    /// Top-level keys of a newer build, kept and written back so an older build never drops them.
    #[serde(flatten, deserialize_with = "newer_keys", skip_serializing_if = "BTreeMap::is_empty")]
    extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct SettingsFile {
    #[serde(deserialize_with = "readable_settings")]
    settings: Settings,
}

/// Launchers that Hex up to 0.4.9 does not know. One record of them makes it refuse the whole file and start empty, so they are kept
/// under a key of their own that it carries along unread. The versions since leave out what they do not know, so a launcher added
/// later is listed only for somebody who goes all the way back.
fn is_later(s: Source) -> bool {
    s.is_small() || matches!(s, Source::Xbox | Source::Itch | Source::Amazon | Source::Rockstar | Source::Emulators)
}

const LATER: &str = "laterLaunchers";

/// Raised when the adapters learn to find games they used to miss. What a launcher's first scan under new rules brings was there all
/// along: it is not announced as new and does not push the played games off the home screen after an update of Hex.
const SCAN_RULES: u32 = 2;

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Later {
    #[serde(deserialize_with = "readable_entries")]
    scanned: BTreeMap<String, ScannedGame>,
    #[serde(deserialize_with = "readable_entries")]
    imported: BTreeMap<String, ScannedGame>,
    #[serde(deserialize_with = "readable_entries")]
    owned: BTreeMap<String, ScannedGame>,
    #[serde(deserialize_with = "readable_items")]
    launchers: Vec<(Source, LauncherInfo)>,
}

impl LibraryFile {
    /// As it is written, when that differs from what is in memory.
    fn for_disk(&self) -> Option<LibraryFile> {
        let any = |m: &BTreeMap<String, ScannedGame>| m.values().any(|g| is_later(g.source));
        if !any(&self.scanned) && !any(&self.imported) && !any(&self.owned) && !self.launchers.iter().any(|l| is_later(l.0)) {
            return None;
        }
        let mut f = self.clone();
        let take = |m: &mut BTreeMap<String, ScannedGame>| {
            let (later, rest) = std::mem::take(m).into_iter().partition(|(_, g)| is_later(g.source));
            *m = rest;
            later
        };
        let (scanned, imported, owned) = (take(&mut f.scanned), take(&mut f.imported), take(&mut f.owned));
        let (launchers, rest) = std::mem::take(&mut f.launchers).into_iter().partition(|l| is_later(l.0));
        f.launchers = rest;
        f.extra.insert(LATER.into(), serde_json::to_value(Later { scanned, imported, owned, launchers }).ok()?);
        Some(f)
    }

    fn with_later(mut self) -> LibraryFile {
        let Some(l) = self.extra.remove(LATER).and_then(|v| serde_json::from_value::<Later>(v).ok()) else { return self };
        for (to, from) in [(&mut self.scanned, l.scanned), (&mut self.imported, l.imported), (&mut self.owned, l.owned)] {
            for (id, g) in from {
                to.entry(id).or_insert(g);
            }
        }
        for x in l.launchers {
            if !self.launchers.iter().any(|y| y.0 == x.0) {
                self.launchers.push(x);
            }
        }
        self
    }
}

/// The same for the settings, in their file and in a backup: the launcher filter, the switched-off launchers and the order "Recently added".
pub fn settings_for_disk(mut s: Settings) -> Settings {
    let filter = s.launcher.filter(|l| is_later(*l));
    let (off, rest): (Vec<Source>, _) = s.disabled_sources.iter().partition(|l| is_later(**l));
    let added = s.sort == SortKey::Added;
    s.extra.remove(LATER);
    if filter.is_some() || !off.is_empty() || added {
        let mut later = serde_json::json!({ "launcher": filter, "disabled": off });
        if added {
            later["sort"] = serde_json::json!(s.sort);
            s.sort = SortKey::Recent;
        }
        s.extra.insert(LATER.into(), later);
        s.disabled_sources = rest;
        s.launcher = s.launcher.filter(|_| filter.is_none());
    }
    s
}

pub fn settings_from_disk(mut s: Settings) -> Settings {
    let Some(v) = s.extra.remove(LATER) else { return s };
    let read = |v: &serde_json::Value| Source::deserialize(v).ok();
    s.launcher = s.launcher.or_else(|| read(&v["launcher"]));
    // another order chosen in the old version since then stays
    if s.sort == SortKey::Recent {
        s.sort = SortKey::deserialize(&v["sort"]).unwrap_or(s.sort);
    }
    for l in v["disabled"].as_array().into_iter().flatten().filter_map(read) {
        if !s.disabled_sources.contains(&l) {
            s.disabled_sources.push(l);
        }
    }
    s
}

/// Without `schemaVersion`: that is the file's version, written by every save, and must not be written twice.
fn newer_keys<'de, D: serde::Deserializer<'de>>(d: D) -> Result<BTreeMap<String, serde_json::Value>, D::Error> {
    let mut m = BTreeMap::deserialize(d)?;
    m.remove("schemaVersion");
    Ok(m)
}

/// Game records of a launcher this build does not know (written by a newer one) are left out: a scan or a sync brings them back.
/// Failing the whole file for them would throw away the library with all play time and collections.
fn readable_entries<'de, D: serde::Deserializer<'de>>(d: D) -> Result<BTreeMap<String, ScannedGame>, D::Error> {
    let raw = BTreeMap::<String, serde_json::Value>::deserialize(d)?;
    Ok(raw.into_iter().filter_map(|(k, v)| Some((k, serde_json::from_value(v).ok()?))).collect())
}

fn readable_items<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<(Source, LauncherInfo)>, D::Error> {
    let raw = Vec::<serde_json::Value>::deserialize(d)?;
    Ok(raw.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect())
}

/// One setting with a value this build does not know (a newer build's sort order, a new launcher) goes back to its default; the
/// others are kept.
fn readable_settings<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Settings, D::Error> {
    use serde_json::Value;
    let v = Value::deserialize(d)?;
    if let Ok(s) = Settings::deserialize(&v) {
        return Ok(s);
    }
    let Value::Object(mut m) = v else { return Err(serde::de::Error::custom("settings are not an object")) };
    for k in ["disabledLaunchers", "disabledSources"] {
        if let Some(Value::Array(a)) = m.get_mut(k) {
            a.retain(|s| Source::deserialize(s).is_ok());
        }
    }
    m.retain(|k, v| Settings::deserialize(&Value::Object([(k.clone(), v.clone())].into_iter().collect())).is_ok());
    Settings::deserialize(&Value::Object(m)).map_err(serde::de::Error::custom)
}

/// What of the library may be seen: a child profile sees the games a parent chose, a locked profile not the hidden ones.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum View {
    #[default]
    All,
    NoHidden,
    /// Ids of single copies.
    Only(HashSet<String>),
}

/// The file of the library. Its text is made under the store lock, the disk is waited for without it: a slow one holds up nobody who
/// only wants to read. Writers take turns, and one that comes too late with an older state writes nothing.
struct LibraryOut {
    path: PathBuf,
    bell: Arc<Bell>,
    /// Held by whoever writes. Never take the store lock while holding it.
    turn: Mutex<()>,
    /// Number of the last text made, and of the last one on the disk.
    made: AtomicU64,
    saved: AtomicU64,
}

/// The library as it was when this was made: [`PendingSave::write`] it after the store lock is given back. One that is dropped or
/// fails is not lost: the library counts as unsaved until a later write.
#[must_use = "write it once the store lock is released"]
pub struct PendingSave {
    out: Arc<LibraryOut>,
    number: u64,
    text: Vec<u8>,
}

impl PendingSave {
    pub fn write(self) -> Result<(), StoreError> {
        let _turn = self.out.turn.lock().unwrap_or_else(PoisonError::into_inner);
        if self.out.saved.load(Ordering::SeqCst) < self.number {
            persist::write_bytes_atomic(&self.out.path, &self.text)?;
            self.out.saved.store(self.number, Ordering::SeqCst);
        }
        Ok(())
    }
}

impl Drop for PendingSave {
    fn drop(&mut self) {
        if self.out.saved.load(Ordering::SeqCst) < self.number {
            self.out.bell.ring();
        }
    }
}

/// In-memory library + user state with write-through persistence. Share as [`SharedStore`].
///
/// The same game owned on several launchers is folded into ONE tile (see [`Store::games`]); the
/// other copies stay reachable through [`Store::copies`] / [`Store::alternatives`].
pub struct Store {
    paths: Paths,
    lib: LibraryFile,
    /// Files the image protocol may serve: a snapshot kept outside the store mutex (see [`ImageIndex`]).
    images: Arc<ImageIndex>,
    settings: Settings,
    /// Per-source error text of the last scan (not persisted).
    errors: HashMap<Source, String>,
    warnings: Vec<String>,
    /// Steam stand-in cover verdicts, filled by the background check (not persisted); unknown means "not a stand-in".
    cover_checks: HashMap<PathBuf, CoverCheck>,
    /// See [`Store::set_measured_sizes`].
    measured: BTreeMap<String, u64>,
    /// Bumped whenever the set of games or titles changes (cache key for derived title maps).
    rev: u64,
    /// The library holds user-state changes (favourite, hidden, status, collections) not yet written: [`Store::flush`] writes them.
    dirty: AtomicBool,
    out: Arc<LibraryOut>,
    /// See [`Store::save_later`].
    later: bool,
    /// Rung when there is something for the thread that writes later.
    pub(crate) bell: Arc<Bell>,
    /// See [`Store::settings_doubtful`].
    settings_doubtful: bool,
    /// See [`Store::take_unused_art`].
    unused_art: AtomicBool,
    /// See [`Store::change_count`].
    changes: AtomicU64,
    /// What of the library may be seen now (not persisted; see [`View`]).
    view: View,
    /// The last multi-select change, for its undo (see `batch`; not persisted).
    pub(crate) last_batch: Option<crate::batch::Undo>,
    /// The same for what was taken over from Steam (see `shelves`).
    pub(crate) last_shelves: Option<crate::shelves::ShelvesUndo>,
}

/// Wakes the thread that writes what clicks changed: it has no timer, and a ring before its wait is not lost.
#[derive(Default)]
pub struct Bell(Mutex<bool>, Condvar);

impl Bell {
    pub fn ring(&self) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.1.notify_all();
    }
    pub fn wait(&self) {
        let g = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        *self.1.wait_while(g, |rung| !*rung).unwrap_or_else(PoisonError::into_inner) = false;
    }
}

impl Store {
    pub fn bell(&self) -> Arc<Bell> {
        self.bell.clone()
    }

    pub fn open(paths: Paths) -> Result<Store, StoreError> {
        persist::tidy_leftovers(&paths.root);
        let (lib, w1) = persist::read_json_all_ways::<LibraryFile>(&paths.library())?;
        let (settings, w2) = persist::read_json_or_backup::<SettingsFile>(&paths.settings())?;
        let settings_doubtful = settings.is_none() || w2.is_some();
        let mut lib = lib.unwrap_or_default().with_later();
        let mended = w1.as_ref().is_some_and(|w| w.starts_with("mended"));
        if mended {
            // what was left out was not taken back by the user: sync fills it in again from the other PCs
            lib.extra.remove(crate::libsync::REV);
        }
        let checks = persist::read_json::<CoverCheckFile>(&paths.cover_checks()).ok().flatten().unwrap_or_default();
        let had_setup_key = std::fs::read_to_string(paths.settings()).map(|t| t.contains("\"setupDone\"") || t.contains("\"onboarded\"")).unwrap_or(false);
        let mut settings = settings.map(|f| settings_from_disk(f.settings).clamped());
        // Migration: data from before the wizard existed (a library, settings without the flag) counts as set up.
        if let Some(s) = settings.as_mut() {
            if !had_setup_key && !lib.scanned.is_empty() {
                s.setup_done = true;
            }
        }
        let images = Arc::new(ImageIndex::new(&paths));
        images.rebuild(&lib);
        let measured = crate::diskuse::SizeCache::load(&paths.disk_sizes()).games;
        let bell: Arc<Bell> = Arc::default();
        let out = LibraryOut { path: paths.library(), bell: bell.clone(), turn: Mutex::new(()), made: AtomicU64::new(0), saved: AtomicU64::new(0) };
        let s = Store {
            paths,
            lib,
            images,
            settings: settings.unwrap_or_default(),
            errors: HashMap::new(),
            warnings: w1.into_iter().chain(w2).collect(),
            cover_checks: checks.checks.into_iter().filter(|c| c.1.header.is_some()).collect(),
            measured,
            rev: 0,
            dirty: AtomicBool::new(false),
            out: Arc::new(out),
            later: false,
            bell,
            settings_doubtful,
            unused_art: AtomicBool::new(false),
            changes: AtomicU64::new(0),
            view: View::All,
            last_batch: None,
            last_shelves: None,
        };
        if mended {
            // without that number also at the next start, whatever happens in this one
            let _ = s.write_library();
        }
        Ok(s)
    }

    pub fn paths(&self) -> &Paths {
        &self.paths
    }

    /// Narrows what every list, lookup and log answers with. Nothing is deleted: the files, backup and sync keep all of it.
    pub fn set_view(&mut self, view: View) {
        self.view = view;
        self.rev += 1;
    }

    fn in_view(&self, id: &str) -> bool {
        match &self.view {
            View::All => true,
            View::NoHidden => !self.lib.user.get(id).is_some_and(|u| u.hidden),
            View::Only(ids) => ids.contains(id),
        }
    }

    /// The game is in the library, but the view leaves it out.
    pub fn is_veiled(&self, id: &str) -> bool {
        self.known(id) && !self.in_view(id)
    }

    /// The view leaves games out: a list made now is no reason to forget what is not on it.
    pub fn is_narrowed(&self) -> bool {
        self.all_ids().into_iter().any(|id| !self.in_view(id))
    }

    /// The user hid games (whether the view shows them or not).
    pub fn has_hidden(&self) -> bool {
        self.lib.user.iter().any(|(id, u)| u.hidden && self.known(id))
    }

    /// Every copy whatever the view and the switched-off launchers say: for questions about running programs, never for a list.
    pub fn every_copy(&self) -> Vec<Game> {
        self.all_copies_raw()
    }

    /// The copy with this id and the others of its game, whatever the view says: for a parent who is asked to allow it.
    pub fn whole_game(&self, id: &str) -> Vec<Game> {
        self.fold(self.all_copies_raw()).into_iter().find(|g| g.iter().any(|c| c.id == id)).unwrap_or_default()
    }

    /// Problems found while opening (a damaged file that was moved aside). Empty normally.
    pub fn open_warnings(&self) -> &[String] {
        &self.warnings
    }

    /// There was no settings file at the start, or a damaged one was replaced: what is not set was not taken back by the user.
    pub fn settings_doubtful(&self) -> bool {
        self.settings_doubtful
    }

    pub fn trust_settings(&mut self) {
        self.settings_doubtful = false;
    }

    pub fn settings(&self) -> Settings {
        self.settings.clone()
    }
    pub fn set_settings(&mut self, s: Settings) -> Result<Settings, StoreError> {
        self.settings = s.clamped();
        persist::write_json_atomic(&self.paths.settings(), &SettingsFile { settings: settings_for_disk(self.settings.clone()) })?;
        Ok(self.settings.clone())
    }

    /// Live scan data overlaid on the import: live wins, missing art/size is filled from the import.
    fn effective(&self, id: &str) -> Option<ScannedGame> {
        let mut g = self.effective_base(id)?;
        if let Some(a) = self.lib.art.get(id) {
            g.cover = a.cover.clone().or(g.cover);
            g.hero = a.hero.clone().filter(|h| !self.hero_is_logo(h)).or(g.hero);
            g.logo = a.logo.clone().or(g.logo);
        }
        Some(g)
    }

    /// The layers of one game, strongest first: live scan, account (owned), Playnite import.
    fn layers(&self, id: &str) -> Vec<&ScannedGame> {
        [self.lib.scanned.get(id), self.lib.owned.get(id), self.lib.imported.get(id)].into_iter().flatten().collect()
    }

    /// The strongest layer: it decides title, source and install state.
    fn strongest(&self, id: &str) -> Option<&ScannedGame> {
        self.lib.scanned.get(id).or_else(|| self.lib.owned.get(id)).or_else(|| self.lib.imported.get(id))
    }

    /// Every id known to any layer.
    fn all_ids(&self) -> BTreeSet<&String> {
        self.lib.scanned.keys().chain(self.lib.owned.keys()).chain(self.lib.imported.keys()).collect()
    }

    fn effective_base(&self, id: &str) -> Option<ScannedGame> {
        // each layer fills what the stronger one lacks
        let all = self.layers(id);
        let mut layers = all.iter().copied();
        let mut g = layers.next()?.clone();
        // Steam's generated stand-in cover (its header pasted on a smeared canvas, also copied as is into other
        // layers) gives way to real art from any layer; when every cover is one, the header itself is the cover.
        let key = all.iter().filter_map(|l| l.cover.as_deref()).find(|c| is_librarycache(c));
        if let Some(chk) = key.and_then(|k| self.cover_checks.get(k)) {
            let stand = |c: &PathBuf| chk.stand_in.get(c).copied().unwrap_or(false);
            let covers: Vec<&PathBuf> = all.iter().filter_map(|l| l.cover.as_ref()).collect();
            if let (Some(h), true) = (chk.header.as_ref(), covers.first().is_some_and(|c| stand(c))) {
                g.cover = Some(covers.iter().find(|c| !stand(c)).map(|c| (*c).clone()).unwrap_or_else(|| h.clone()));
            }
        }
        g.hero = g.hero.filter(|h| !self.hero_is_logo(h));
        for i in layers {
            g.cover = g.cover.or_else(|| i.cover.clone());
            g.hero = g.hero.or_else(|| i.hero.clone().filter(|h| !self.hero_is_logo(h)));
            g.logo = g.logo.or_else(|| i.logo.clone());
            g.icon = g.icon.or_else(|| i.icon.clone());
            g.size_bytes = g.size_bytes.or(i.size_bytes);
            g.last_played = g.last_played.max(i.last_played);
        }
        // numbers do not depend on which layer happens to win: the larger one is the truth (an empty local config must not hide
        // the account's hours). Both are the same client's; an imported number is not (it is in the user state).
        g.playtime_secs = [&self.lib.scanned, &self.lib.owned].iter().filter_map(|l| l.get(id)).map(|l| l.playtime_secs).max().unwrap_or(0);
        Some(g)
    }

    /// Background pictures already judged to be a logo / wordmark (see `logo`); an unknown picture counts as art until the
    /// background check ([`Store::pending_hero_jobs`]) has looked at it.
    fn hero_is_logo(&self, p: &Path) -> bool {
        self.lib.hero_checks.get(p.to_string_lossy().as_ref()).is_some_and(|c| c.2)
    }

    /// Every background picture a game could show, from all layers.
    fn hero_candidates(&self) -> BTreeSet<PathBuf> {
        let mut set = BTreeSet::new();
        for l in self.lib.scanned.values().chain(self.lib.owned.values()).chain(self.lib.imported.values()) {
            set.extend(l.hero.clone());
        }
        for a in self.lib.art.values() {
            set.extend(a.hero.clone());
            set.extend(a.heroes.iter().map(|h| h.path.clone()));
        }
        set
    }

    /// Background pictures with no (or an outdated) logo verdict. Pictures of Steam's own library cache and the ones our Steam
    /// pass downloads (`art-*`) are the store's key art and are not looked at. Cheap: one `stat` per picture.
    pub fn pending_hero_jobs(&self) -> Vec<PathBuf> {
        pending_heroes(self.hero_looks())
    }

    fn hero_looks(&self) -> Vec<HeroLook> {
        let trusted = |p: &Path| is_librarycache(p) || p.file_stem().and_then(|s| s.to_str()).is_some_and(|s| s.starts_with("art-"));
        self.hero_candidates()
            .into_iter()
            .filter(|p| !trusted(p))
            .map(|p| {
                let known = self.lib.hero_checks.get(p.to_string_lossy().as_ref()).map(|c| (c.0, c.1));
                (p, known)
            })
            .collect()
    }

    /// Store the verdicts of [`crate::logo::check_file`] (disk work done outside the lock); true when what the library shows changed.
    pub fn apply_hero_checks(&mut self, done: Vec<(PathBuf, Option<bool>)>) -> bool {
        let mut changed = false;
        for (p, verdict) in done {
            let (Some(logo), Some((len, t))) = (verdict, crate::logo::stamp(&p)) else { continue };
            let key = p.to_string_lossy().to_string();
            let was = self.lib.hero_checks.insert(key, (len, t, logo)).is_some_and(|c| c.2);
            changed |= was != logo;
        }
        // written by the next flush: a few hundred new pictures are not worth a rewrite of the library per batch
        self.mark_dirty();
        changed
    }

    /// Anything for the background checks to do (Steam stand-in covers, logo-like backgrounds).
    pub fn has_pending_checks(&self) -> bool {
        !self.pending_cover_jobs().is_empty() || !self.pending_hero_jobs().is_empty()
    }

    /// Steam games whose stand-in verdict is not known yet or out of date (one `stat` per picture).
    pub fn pending_cover_jobs(&self) -> Vec<CoverJob> {
        pending_covers(self.cover_looks())
    }

    /// Every distinct cover set with a `librarycache` cover, except those that need no look. Memory only.
    fn cover_looks(&self) -> Vec<CoverLook> {
        let mut looks: Vec<CoverLook> = Vec::new();
        let mut seen: HashSet<Vec<PathBuf>> = HashSet::new();
        for id in self.all_ids() {
            let covers: Vec<PathBuf> = self.layers(id).iter().filter_map(|l| l.cover.clone()).collect();
            let Some(key) = covers.iter().find(|c| is_librarycache(c)).cloned() else { continue };
            let known = match self.cover_checks.get(&key) {
                // no header found: look again after the next library change, not before
                Some(CoverCheck { header: None, rev, .. }) if *rev == self.rev => continue,
                Some(c @ CoverCheck { header: Some(h), .. }) if covers.iter().all(|p| c.stand_in.contains_key(p)) => {
                    covers.iter().chain(std::iter::once(h)).map(|p| c.stamps.get(p).map(|s| (p.clone(), *s))).collect()
                }
                _ => None,
            };
            // the key is the first librarycache cover of the set, so the set alone tells two jobs apart
            if seen.insert(covers.clone()) {
                looks.push(CoverLook { job: CoverJob { key, covers, rev: self.rev }, known });
            }
        }
        looks
    }

    /// Store the results of [`run_cover_job`]; true when a verdict changed what the library shows.
    pub fn apply_cover_checks(&mut self, done: Vec<(PathBuf, CoverCheck)>) -> bool {
        let mut changed = false;
        for (k, c) in done {
            let hit = c.stand_in.values().any(|v| *v);
            let e = self.cover_checks.entry(k).or_default();
            // a verdict that was a stand-in and is not any more changes the library as well
            changed |= hit || e.stand_in.values().any(|v| *v);
            e.header = c.header;
            e.stand_in.extend(c.stand_in);
            e.stamps = c.stamps;
            e.rev = c.rev;
        }
        changed
    }

    /// Changes whenever games or titles change.
    pub fn revision(&self) -> u64 {
        self.rev
    }

    /// Remember the art files of a game (persisted by the next [`Store::save`]).
    pub fn set_art(&mut self, id: &str, art: ArtSet) {
        self.images.add_art(&art);
        self.lib.art.insert(id.to_string(), art);
    }
    pub fn art(&self, id: &str) -> Option<&ArtSet> {
        self.lib.art.get(id)
    }
    /// The hero picture the scan or import itself supplied (before any downloaded or enhanced art).
    pub fn base_hero(&self, id: &str) -> Option<PathBuf> {
        self.effective_base(id).and_then(|g| g.hero)
    }
    /// Whether this very copy is installed.
    pub fn is_installed(&self, id: &str) -> bool {
        self.strongest(id).is_some_and(|g| g.installed)
    }
    /// Downloaded / derived art files that can be fetched again: those the art map points to inside the covers folder.
    pub fn art_cache_files(&self) -> Vec<PathBuf> {
        let covers = self.paths.covers();
        let mut v: Vec<PathBuf> = self
            .lib
            .art
            .values()
            .flat_map(|a| {
                [a.cover.clone(), a.square.clone(), a.hero.clone(), a.logo.clone()].into_iter().flatten().chain(a.heroes.iter().map(|h| h.path.clone()))
            })
            .filter(|p| p.starts_with(&covers))
            .collect();
        v.sort();
        v.dedup();
        v
    }
    /// Forget all downloaded art (the files are removed by the caller): the next art pass fetches it again. Persists.
    pub fn clear_art(&mut self) -> Result<(), StoreError> {
        self.rev += 1;
        self.lib.art.clear();
        self.lib.art_failed.clear();
        self.save_library()
    }
    pub fn art_failed_at(&self, key: &str) -> Option<i64> {
        self.lib.art_failed.get(key).copied()
    }
    /// How many misses of pictures are remembered, for the diagnostics.
    pub fn art_misses(&self) -> usize {
        self.lib.art_failed.len()
    }
    pub fn mark_art_failed(&mut self, key: &str) {
        self.lib.art_failed.insert(key.to_string(), now_unix());
    }
    /// Ids of every individual copy that is shown (junk imports excluded).
    pub fn copy_ids(&self) -> Vec<String> {
        self.shown_ids().cloned().collect()
    }
    /// Ids of all copies behind the tiles the user hid, and of hidden games that are not in the library right now.
    pub fn hidden_ids(&self) -> HashSet<String> {
        let mut out: HashSet<String> = self.lib.user.iter().filter(|(_, u)| u.hidden).map(|(id, _)| id.clone()).collect();
        for g in self.groups().iter().filter(|g| !g.iter().all(|c| c.hidden)) {
            for c in g.iter() {
                out.remove(&c.id);
            }
        }
        out
    }
    /// Ids of the installed games, copies too, that may be named outside of this PC: the sync file, the list of a streaming program.
    /// Never a hidden game. Every such list asks here, so a further rule about who may see what belongs into this function.
    pub fn listable_installed(&self) -> Vec<String> {
        let hidden = self.hidden_ids();
        let mut out: Vec<String> = Vec::new();
        for g in self.games().into_iter().filter(|g| !g.hidden) {
            out.extend((g.installed && !g.away).then_some(g.id));
            out.extend(g.copies.into_iter().filter(|c| c.installed && !c.away).map(|c| c.id));
        }
        out.retain(|id| !hidden.contains(id));
        out.sort();
        out.dedup();
        out
    }
    /// Titles, folder and program names, and the ids of everything the library holds, hidden games and switched-off launchers
    /// included: what a bug report must not mention.
    pub fn private_words(&self) -> (Vec<String>, Vec<String>) {
        let (mut words, mut ids) = (Vec::new(), Vec::new());
        let maps = [&self.lib.scanned, &self.lib.owned, &self.lib.imported];
        words.extend(maps.iter().flat_map(|m| m.values()).map(|g| g.title.clone()));
        ids.extend(maps.iter().flat_map(|m| m.keys()).chain(self.lib.user.keys()).cloned());
        for g in self.all_copies_raw() {
            words.extend([g.title, g.original_title.unwrap_or_default()]);
            words.extend(g.install_dir.as_deref().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned()));
            words.extend(g.exe_hint.as_deref().map(|e| e.rsplit(['\\', '/']).next().unwrap_or(e).to_string()));
        }
        ids.sort();
        ids.dedup();
        (words, ids)
    }
    /// The user hid the game these copies belong to. Cheap: hiding marks every copy of a tile.
    pub fn all_hidden(&self, ids: &[String]) -> bool {
        !ids.is_empty() && ids.iter().all(|id| self.lib.user.get(id).is_some_and(|u| u.hidden))
    }
    /// May pictures of this game be fetched now? Never for a hidden one: nothing about it leaves the PC in the background.
    pub fn may_fetch_art(&self, ids: &[String]) -> bool {
        self.settings.download_art && !self.all_hidden(ids)
    }
    /// May the game's name be sent to a store's search for pictures?
    pub fn may_send_title(&self, ids: &[String]) -> bool {
        self.may_search_art() && self.may_fetch_art(ids)
    }
    /// The same for a title that is not of the library: a tile of the Store, a game a friend plays.
    pub fn may_search_art(&self) -> bool {
        self.settings.download_art && self.settings.art_by_title
    }
    /// Title of a known copy.
    pub fn title_of(&self, id: &str) -> Option<String> {
        self.strongest(id).map(|g| g.title.clone()).or_else(|| self.lib.elsewhere.get(id).cloned())
    }

    fn known(&self, id: &str) -> bool {
        self.lib.scanned.contains_key(id) || self.lib.owned.contains_key(id) || self.lib.imported.contains_key(id)
    }

    fn merged(&self, id: &str) -> Option<Game> {
        let s = self.effective(id)?;
        let mut g = Game::merge(s, &self.lib.user.get(id).cloned().unwrap_or_default());
        if let Some(d) = self.lib.custom.get(id).filter(|d| d.is_exe()) {
            let exe = Path::new(&d.target);
            g.away = hex_platform::drives::is_away(exe);
            g.installed = g.away || exe.is_file();
        }
        // the account says whose it is; the scan of this PC cannot know
        let bought = self.lib.owned.get(id);
        g.family = bought.is_some_and(|o| o.family);
        g.owned = g.installed || (bought.is_some() && !g.family);
        g.hours.imported = self.lib.imported.contains_key(id);
        (g.playtime_secs, g.playtime_from) = g.hours.shown();
        // backgrounds judged to be logos / wordmarks are not offered; the next real one (or the UI's cover backdrop) takes over
        g.heroes = self.lib.art.get(id).map(|a| a.heroes.iter().filter(|h| !self.hero_is_logo(&h.path)).cloned().collect()).unwrap_or_default();
        if g.hero.is_none() {
            g.hero = g.heroes.first().map(|h| h.path.clone());
        }
        g.square = self.lib.art.get(id).and_then(|a| a.square.clone());
        g.added_at = self.lib.first_seen.get(id).copied().filter(|t| *t > 0);
        g.installed_at = self.installed_at(id).filter(|_| g.installed);
        Some(g)
    }

    /// [`Self::merged`] as it is shown: an installed game whose launcher states no size has the measured one.
    fn sized(&self, id: &str) -> Option<Game> {
        let mut g = self.merged(id)?;
        if g.installed && !g.away && g.size_bytes.is_none() {
            g.size_bytes = self.measured.get(id).copied();
        }
        Some(g)
    }

    /// Sizes Hex measured itself (game id -> bytes). [`Store::game`] leaves them out: it answers with what the launcher states.
    /// True: something changed.
    pub fn set_measured_sizes(&mut self, sizes: BTreeMap<String, u64>) -> bool {
        let changed = self.measured != sizes;
        self.measured = sizes;
        changed
    }

    /// Leftovers of the Playnite import that are not real games (betas, test servers, extras).
    fn is_junk_import(title: &str) -> bool {
        let n = title.to_ascii_lowercase();
        hex_sources::is_non_game_name(title) || n.ends_with(" beta") || n.ends_with("beta") || n.contains("digital goodies") || n.contains("soundtrack")
    }

    /// A not-installed game the local scan guessed (Steam keeps art and playtime of games seen in the store, played on
    /// another account of this PC, free weekends, family sharing) that the signed-in account of that launcher does not own.
    /// The account list is authoritative once it exists.
    fn is_unowned_leftover(&self, id: &str) -> bool {
        let Some(s) = self.lib.scanned.get(id) else { return false };
        if s.installed || self.lib.owned.contains_key(id) || self.lib.imported.contains_key(id) {
            return false;
        }
        let prefix = format!("{}:", s.source.as_str());
        self.lib.owned.range(prefix.clone()..).next().is_some_and(|(k, _)| k.starts_with(&prefix))
    }

    /// Ids of every real copy, leftovers and junk left out, switched-off launchers INCLUDED.
    fn real_ids(&self) -> impl Iterator<Item = &String> {
        self.all_ids()
            .into_iter()
            .filter(|id| {
                self.lib.scanned.contains_key(*id)
                    || self.lib.owned.contains_key(*id)
                    || !self.lib.imported.get(*id).is_some_and(|i| Self::is_junk_import(&i.title))
            })
            .filter(|id| !self.is_unowned_leftover(id))
    }

    /// [`Self::real_ids`] of the enabled launchers.
    fn enabled_ids(&self) -> impl Iterator<Item = &String> {
        self.real_ids().filter(|id| self.strongest(id).is_some_and(|g| !self.settings.disabled_sources.contains(&g.source)))
    }

    /// [`Self::enabled_ids`] the view lets through.
    fn shown_ids(&self) -> impl Iterator<Item = &String> {
        self.enabled_ids().filter(|id| self.in_view(id))
    }

    /// Every individual copy (one per launcher id), unfolded.
    fn all_copies_raw(&self) -> Vec<Game> {
        self.real_ids().filter_map(|id| self.merged(id)).collect()
    }

    /// Copies of enabled launchers (what the library shows).
    fn all_copies(&self) -> Vec<Game> {
        self.shown_ids().filter_map(|id| self.sized(id)).collect()
    }

    /// How many installed copies the launchers that are on have, without building the tiles.
    pub fn installed_count(&self) -> u32 {
        self.shown_ids().filter(|id| self.strongest(id).is_some_and(|g| g.installed)).count() as u32
    }

    /// `(games, installed)` per launcher, hidden games excluded, INCLUDING switched-off launchers (for the setup wizard).
    pub fn source_counts(&self) -> BTreeMap<Source, (u32, u32)> {
        let mut m: BTreeMap<Source, (u32, u32)> = BTreeMap::new();
        for g in self.all_copies_raw().into_iter().filter(|g| !g.hidden && self.in_view(&g.id)) {
            let e = m.entry(g.source).or_default();
            e.0 += 1;
            e.1 += u32::from(g.installed);
        }
        m
    }

    /// Fold copies by normalised title, then by the user's own rules (`copies`). Each group is sorted best-first.
    pub(crate) fn groups(&self) -> Vec<Vec<Game>> {
        self.fold(self.all_copies())
    }

    /// [`Self::groups`] with the games the view leaves out: for a change that concerns all of them, never for a list.
    pub(crate) fn tiles_whatever_the_view(&self) -> Vec<Vec<Game>> {
        self.fold(self.enabled_ids().filter_map(|id| self.merged(id)))
    }

    fn title_key(&self, id: &str) -> Option<String> {
        self.strongest(id).map(|g| fold_key(id, &g.title))
    }

    fn fold(&self, copies: impl IntoIterator<Item = Game>) -> Vec<Vec<Game>> {
        let mut by_key: BTreeMap<String, Vec<Game>> = BTreeMap::new();
        for g in copies {
            by_key.entry(fold_key(&g.id, &g.title)).or_default().push(g);
        }
        let by_title = by_key
            .into_values()
            .map(|mut v| {
                v.sort_by(pref_cmp);
                v
            })
            .collect();
        self.lib.copy_rules.apply(by_title)
    }

    fn group_of(&self, id: &str) -> Option<Vec<Game>> {
        if !self.in_view(id) {
            return None;
        }
        if self.lib.copy_rules.shapes_tiles() {
            // only the titles a split or join can tie to this one; the rest of the library is not merged for it
            let start = self.title_key(id)?;
            let keys = self.lib.copy_rules.linked_keys(start, |i| self.title_key(i));
            let near = self.shown_ids().filter(|i| self.title_key(i).is_some_and(|k| keys.contains(&k))).filter_map(|i| self.sized(i));
            if let Some(g) = self.fold(near).into_iter().find(|g| g.iter().any(|c| c.id == id)) {
                return Some(g);
            }
        }
        let key = normalize_title(&self.strongest(id)?.title);
        if key.is_empty() || crate::group::own_tile(id) {
            return self.sized(id).map(|g| vec![g]);
        }
        let mut v: Vec<Game> = self
            .shown_ids()
            .filter(|i| !crate::group::own_tile(i) && self.strongest(i).is_some_and(|g| normalize_title(&g.title) == key))
            .filter_map(|i| self.sized(i))
            .collect();
        v.sort_by(pref_cmp);
        self.lib.copy_rules.put_front(&mut v);
        Some(v)
    }

    /// The tiles the UI shows: one `Game` per distinct title, ordered by id. The tile is the best copy
    /// (installed first, then the user's choice, then launcher order, then most played) with the playtime of that copy's store (see `tile_hours`),
    /// last-played = newest, favourite = any copy, hidden = all copies, collections of all copies, and missing status and art
    /// borrowed from the others.
    pub fn games(&self) -> Vec<Game> {
        let mut tiles: Vec<Game> = self.groups().into_iter().map(into_tile).collect();
        self.add_elsewhere(&mut tiles);
        tiles.sort_by(|a, b| a.id.cmp(&b.id));
        tiles
    }

    /// The same tiles, each with the ids of all its copies.
    pub fn games_with_copies(&self) -> Vec<(Game, Vec<String>)> {
        self.groups().iter().map(|m| (make_tile(m), m.iter().map(|g| g.id.clone()).collect())).collect()
    }

    /// One specific copy by its own id (what `play`/`install` act on), with only its own playtime.
    pub fn game(&self, id: &str) -> Option<Game> {
        self.any_game(id).filter(|_| self.in_view(id))
    }

    /// [`Store::game`] whatever the view says: for what goes on after a game (its save backup, its screen), which must not depend on
    /// Hex being locked meanwhile. Never for an answer to the UI.
    pub fn any_game(&self, id: &str) -> Option<Game> {
        let mut g = self.merged(id)?;
        if let Some(t) = self.lookup_title(&g) {
            g.title = t;
        }
        Some(g)
    }

    /// The tile that contains `id` (same shape as an entry of [`Store::games`]).
    pub fn tile(&self, id: &str) -> Option<Game> {
        let mut t = [self.group_of(id).map(|m| make_tile(&m))?];
        self.add_elsewhere(&mut t);
        let [t] = t;
        Some(t)
    }

    /// Hex's own hours are one count whichever copy was started, also a copy only another PC has.
    fn add_elsewhere(&self, tiles: &mut [Game]) {
        let mut by_title: HashMap<String, (u64, Option<i64>)> = HashMap::new();
        for (id, title) in &self.lib.elsewhere {
            let Some(u) = self.lib.user.get(id).filter(|_| self.strongest(id).is_none() && !self.lib.copy_rules.is_split(id)) else { continue };
            let u = u.corrected();
            if u.last_played.is_none() && u.sessions.is_empty() {
                continue;
            }
            let e = by_title.entry(fold_key(id, title)).or_default();
            e.0 = u.sessions.iter().fold(e.0, |a, s| a.saturating_add(s.secs));
            e.1 = e.1.max(u.last_played);
        }
        if by_title.is_empty() {
            return;
        }
        let mut done: HashSet<String> = HashSet::new();
        for t in tiles.iter_mut().filter(|t| !self.lib.copy_rules.is_split(&t.id)) {
            let key = fold_key(&t.id, t.original_title.as_ref().unwrap_or(&t.title));
            let Some((secs, last)) = by_title.get(&key).filter(|_| done.insert(key.clone())) else { continue };
            t.hours.sessions = t.hours.sessions.saturating_add(*secs);
            (t.playtime_secs, t.playtime_from) = t.hours.shown();
            t.last_played = t.last_played.max(*last);
        }
    }

    /// All copies of the game `id` belongs to, best first (the first one is the tile's id).
    pub fn copies(&self, id: &str) -> Vec<Game> {
        self.group_of(id).unwrap_or_default()
    }

    /// The other copies of the tile (same title on other launchers), best first.
    pub fn alternatives(&self, id: &str) -> Vec<Game> {
        let mut v = self.copies(id);
        if !v.is_empty() {
            v.remove(0);
        }
        v
    }

    /// The tiles as they are shown, with the user's own names and pictures (see `useredits`).
    pub fn shown_games(&self) -> Vec<Game> {
        let mut tiles: Vec<Game> = self.groups().iter().map(|m| self.shown_tile(m)).collect();
        self.add_elsewhere(&mut tiles);
        tiles.sort_by(|a, b| a.id.cmp(&b.id));
        tiles
    }

    pub fn library(&self) -> LibraryPayload {
        let games = self.shown_games();
        let launchers = summarize_launchers(&games, &self.lib.launchers);
        LibraryPayload { games, launchers, collections: self.lib.collections.clone(), smart: self.smart_collections() }
    }
    /// Errors of the last scan, per source (for diagnostics UI).
    pub fn scan_errors(&self) -> &HashMap<Source, String> {
        &self.errors
    }

    /// Stamp every known id that has no first-seen time yet. `fresh` = id prefixes of a launcher / account that was just added: all its
    /// games count as "were there already" (0), like everything on the very first run.
    fn note_seen(&mut self, fresh: &[String]) {
        let baseline = self.lib.first_seen.is_empty();
        let now = now_unix();
        let new: Vec<String> = self.all_ids().into_iter().filter(|id| !self.lib.first_seen.contains_key(*id)).cloned().collect();
        if !baseline {
            self.hide_new_copies(&new.iter().map(String::as_str).collect());
        }
        for id in new {
            let old = baseline || fresh.iter().any(|p| id.starts_with(p.as_str()));
            self.lib.first_seen.insert(id, if old { 0 } else { now });
        }
        self.absorb_new_copies();
    }

    /// A copy that turns up of a game the user hid (another store, a launcher Hex did not know before) is hidden like the others:
    /// a tile is hidden only while all its copies are.
    fn hide_new_copies(&mut self, new: &HashSet<&str>) {
        if new.is_empty() || !self.lib.user.values().any(|u| u.hidden) {
            return;
        }
        for tile in self.fold(self.all_copies_raw()) {
            let (added, known): (Vec<&Game>, Vec<&Game>) = tile.iter().partition(|g| new.contains(g.id.as_str()));
            if !known.is_empty() && known.iter().all(|g| g.hidden) {
                for g in added {
                    self.lib.user.entry(g.id.clone()).or_default().hidden = true;
                }
            }
        }
    }

    /// Apply scan results. A source that failed keeps its previous games. Persists.
    pub fn apply_scan(&mut self, reports: Vec<ScanReport>) -> Result<(), StoreError> {
        self.rev += 1;
        self.settle_installs();
        let mut fresh: Vec<String> = Vec::new();
        // most scans find what the last one found: then there is nothing to write
        let mut changed = false;
        for r in reports {
            changed |= !self.lib.launchers.contains(&(r.source, r.info.clone()));
            let client = self.lib.launchers.iter().position(|(s, _)| *s == r.source).map(|i| self.lib.launchers.remove(i).1);
            let found = r.info.installed;
            self.lib.launchers.push((r.source, r.info));
            match r.result {
                Ok(games) => {
                    let games = self.with_known_names(games);
                    let games = if r.source == Source::Emulators { games } else { self.with_away(r.source, games, found, client.and_then(|c| c.exe)) };
                    self.errors.remove(&r.source);
                    let prefix = format!("{}:", r.source.as_str());
                    let rules = self.lib.scan_rules.insert(r.source.as_str().into(), SCAN_RULES);
                    changed |= rules != Some(SCAN_RULES);
                    if rules != Some(SCAN_RULES) || !self.lib.scanned.keys().any(|id| id.starts_with(&prefix)) {
                        fresh.push(prefix.clone());
                    }
                    let away = if r.source == Source::Emulators { self.on_missing_drives(&prefix) } else { Vec::new() };
                    let mut before = BTreeMap::new();
                    self.lib.scanned.retain(|id, g| {
                        let keep = !id.starts_with(&prefix);
                        if !keep {
                            before.insert(id.clone(), g.clone());
                        }
                        keep
                    });
                    let mut now: BTreeMap<String, ScannedGame> = away.into_iter().map(|g| (g.id(), ScannedGame { installed: false, ..g })).collect();
                    now.extend(games.into_iter().map(|g| (g.id(), g)));
                    changed |= now != before;
                    self.lib.scanned.append(&mut now);
                }
                Err(e) => {
                    self.errors.insert(r.source, e.to_string());
                    changed |= self.look_for_drives(r.source);
                }
            }
        }
        self.drop_second_reports();
        let seen = self.lib.first_seen.len();
        self.note_seen(&fresh);
        changed |= self.note_installs(&fresh);
        // the file is written for the first scan too, however little it found
        if changed || self.lib.first_seen.len() != seen || self.is_dirty() || !self.paths.library().is_file() {
            return self.save_library();
        }
        Ok(())
    }

    /// A store that cannot read its own list of names still says which games it saw: they keep what the library knew of them. One it never
    /// knew stays out, nobody could say what it is. Installed games and those on missing drives (`away`) have their own rules.
    fn with_known_names(&self, mut games: Vec<ScannedGame>) -> Vec<ScannedGame> {
        games.retain_mut(|g| {
            if !g.title.is_empty() || g.installed || g.away.is_some() {
                return true;
            }
            let Some(old) = self.lib.scanned.get(&g.id()).filter(|o| !o.title.is_empty()) else { return false };
            g.title = old.title.clone();
            g.playtime_secs = g.playtime_secs.max(old.playtime_secs);
            g.last_played = g.last_played.max(old.last_played);
            true
        });
        games
    }

    /// Emulated games whose file or emulator lies on a drive that is not connected now: they are not gone, only out of reach.
    fn on_missing_drives(&self, prefix: &str) -> Vec<ScannedGame> {
        let os = hex_platform::Os::current();
        let mut present: HashMap<PathBuf, bool> = HashMap::new();
        let mut missing = |p: &PathBuf| {
            // a share is never asked: that would send this user's Windows credentials to it
            let root = Some(p).filter(|p| !crate::is_unc(p)).and_then(|p| hex_platform::drives::detached_root(os, p));
            root.is_some_and(|r| !*present.entry(r).or_insert_with_key(|r| r.is_dir()))
        };
        self.lib
            .scanned
            .range(prefix.to_string()..)
            .take_while(|(k, _)| k.starts_with(prefix))
            .map(|(_, g)| g)
            .filter(|g| g.files.iter().chain(&g.runner).any(&mut missing))
            .cloned()
            .collect()
    }

    /// What an emulated game consists of on the disk. Empty for every other game.
    pub fn files_of(&self, id: &str) -> Vec<PathBuf> {
        self.lib.scanned.get(id).map(|g| g.files.clone()).unwrap_or_default()
    }

    /// Emulated games that can be played now, with their files: for the disk space screen.
    pub fn emulated(&self) -> Vec<(String, Vec<PathBuf>)> {
        let prefix = format!("{}:", Source::Emulators.as_str());
        let list = self.lib.scanned.range(prefix.clone()..).take_while(|(k, _)| k.starts_with(&prefix));
        list.filter(|(_, g)| g.installed && !g.files.is_empty()).map(|(id, g)| (id.clone(), g.files.clone())).collect()
    }

    /// The user forgot the folder these emulators are in: their games leave the list also when the drive is away. Notes and times stay
    /// under the games' ids and come back with them.
    pub fn forget_runners(&mut self, programs: &[PathBuf]) -> Result<(), StoreError> {
        let before = self.lib.scanned.len();
        self.lib.scanned.retain(|_, g| !g.runner.as_ref().is_some_and(|r| programs.contains(r)));
        if self.lib.scanned.len() == before {
            return Ok(());
        }
        self.rev += 1;
        self.save_library()
    }

    /// Replace the owned layer of one launcher (games bought on its account). Persists. Entries are never "installed":
    /// install state belongs to the adapters, so `installed` is forced to false here.
    pub fn set_owned(&mut self, source: Source, games: Vec<ScannedGame>) -> Result<(), StoreError> {
        self.rev += 1;
        let prefix = format!("{}:", source.as_str());
        let fresh = if self.lib.owned.keys().any(|id| id.starts_with(&prefix)) { vec![] } else { vec![prefix.clone()] };
        self.lib.owned.retain(|id, _| !id.starts_with(&prefix));
        let mut lent = Vec::new();
        for mut g in games {
            if g.source != source {
                continue;
            }
            if g.family && !self.lib.first_seen.contains_key(&g.id()) {
                lent.push(g.id());
            }
            g.installed = false;
            g.install_dir = None;
            self.lib.owned.insert(g.id(), g);
        }
        self.note_seen(&fresh);
        // Steam names a game of the family once it was played: that is not new
        for id in lent {
            self.lib.first_seen.insert(id, 0);
        }
        self.save_library()
    }

    /// A degraded fetch (fallback after 429, failed catalog chunks, early end of paging): add and update, never remove, never
    /// lower the playtime already known. Persists.
    pub fn merge_owned(&mut self, source: Source, games: Vec<ScannedGame>) -> Result<(), StoreError> {
        self.rev += 1;
        let prefix = format!("{}:", source.as_str());
        let fresh = if self.lib.owned.keys().any(|id| id.starts_with(&prefix)) { vec![] } else { vec![prefix] };
        for mut g in games {
            if g.source != source {
                continue;
            }
            g.installed = false;
            g.install_dir = None;
            if let Some(old) = self.lib.owned.get(&g.id()) {
                g.playtime_secs = g.playtime_secs.max(old.playtime_secs);
                g.last_played = g.last_played.max(old.last_played);
                g.family &= old.family;
            }
            self.lib.owned.insert(g.id(), g);
        }
        self.note_seen(&fresh);
        self.save_library()
    }

    /// Forget the owned games of one launcher (sign-out).
    pub fn clear_owned(&mut self, source: Source) -> Result<(), StoreError> {
        self.set_owned(source, Vec::new())
    }

    /// Number of owned-layer games of one launcher.
    pub fn owned_count(&self, source: Source) -> usize {
        let prefix = format!("{}:", source.as_str());
        self.lib.owned.keys().filter(|id| id.starts_with(&prefix)).count()
    }

    /// Replace the import layer (games known from Playnite). Does not touch user state or persist:
    /// call [`Store::save`] afterwards.
    pub fn set_imported(&mut self, games: Vec<ScannedGame>) {
        self.rev += 1;
        if self.lib.first_seen.is_empty() {
            self.note_seen(&[]);
        }
        self.lib.imported = games.into_iter().map(|g| (g.id(), g)).collect();
        for id in self.lib.imported.keys() {
            self.lib.first_seen.entry(id.clone()).or_insert(0);
        }
        self.images.rebuild(&self.lib);
    }

    /// Add (or find) a custom game for a resolved file. Returns `(id, already_there)`. The game counts as installed.
    pub fn add_custom(&mut self, r: &crate::custom::Resolved, title: &str) -> Result<(String, bool), StoreError> {
        let out = self.insert_custom(r, title)?;
        if !out.1 {
            self.note_seen(&[]);
            self.save_library()?;
        }
        Ok(out)
    }

    /// Add many games with one write of the library: `(file, title)`. A bad title leaves that game out.
    pub fn add_custom_many(&mut self, items: &[(crate::custom::Resolved, String)]) -> Result<Vec<Option<(String, bool)>>, StoreError> {
        let mut out = Vec::with_capacity(items.len());
        for (r, title) in items {
            out.push(self.insert_custom(r, title).ok());
        }
        self.note_seen(&[]);
        self.save_library()?;
        Ok(out)
    }

    /// Takes over games added by hand from another profile's library, under the same ids: the ones of `ids` that are not here yet.
    pub fn adopt_custom(&mut self, from: &Store, ids: &BTreeSet<String>) -> Result<(), StoreError> {
        let new: Vec<&String> = ids.iter().filter(|id| from.lib.custom.contains_key(*id) && !self.known(id)).collect();
        if new.is_empty() {
            return Ok(());
        }
        for id in new {
            let (Some(def), Some(g)) = (from.lib.custom.get(id), from.lib.scanned.get(id)) else { continue };
            let mut g = g.clone();
            g.title = from.shown_title(id).unwrap_or(g.title);
            self.lib.scanned.insert(id.clone(), g);
            self.lib.custom.insert(id.clone(), def.clone());
            if let Some(a) = from.lib.art_links.get(id) {
                self.lib.art_links.insert(id.clone(), *a);
            }
        }
        self.rev += 1;
        self.note_seen(&[]);
        self.save_library()
    }

    /// Programs of the custom games.
    pub fn custom_targets(&self) -> Vec<PathBuf> {
        self.lib.custom.values().filter(|d| d.is_exe()).map(|d| PathBuf::from(&d.target)).collect()
    }

    /// Install folders the launchers reported (custom games not included).
    pub fn store_install_dirs(&self) -> Vec<PathBuf> {
        self.lib.scanned.values().filter(|g| g.source != Source::Custom).filter_map(|g| g.install_dir.clone()).collect()
    }

    fn insert_custom(&mut self, r: &crate::custom::Resolved, title: &str) -> Result<(String, bool), StoreError> {
        let title = custom_title(title)?;
        let key = r.def.target.to_lowercase();
        if let Some((id, _)) = self.lib.custom.iter().find(|(_, d)| d.target.to_lowercase() == key) {
            return Ok((id.clone(), true));
        }
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in key.bytes() {
            h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
        }
        // the id may be taken by a game added from this file and moved to another one since: that game must not be replaced
        let mut native = format!("{:08x}", h & 0xffff_ffff);
        while self.known(&Source::Custom.make_id(&native)) {
            h = h.wrapping_mul(0x0100_0000_01b3).wrapping_add(1);
            native = format!("{:08x}", h & 0xffff_ffff);
        }
        let mut g = ScannedGame::new(Source::Custom, native, title, true);
        fill_custom_paths(&mut g, &r.def);
        let id = g.id();
        self.rev += 1;
        self.lib.scanned.insert(id.clone(), g);
        self.lib.custom.insert(id.clone(), r.def.clone());
        Ok((id, false))
    }

    /// Change a custom game's title and/or file. Playtime, status, art links and the rest stay.
    pub fn update_custom(&mut self, id: &str, title: Option<&str>, file: Option<&crate::custom::Resolved>) -> Result<(), StoreError> {
        if !self.lib.custom.contains_key(id) {
            return Err(StoreError::UnknownGame(id.to_string()));
        }
        let new_title = title.map(custom_title).transpose()?;
        if let Some(r) = file {
            let key = r.def.target.to_lowercase();
            if self.lib.custom.iter().any(|(i, d)| i != id && d.target.to_lowercase() == key) {
                return Err(StoreError::Other("that file is already in the library".into()));
            }
        }
        self.rev += 1;
        let mut g = self.lib.scanned.get(id).cloned().ok_or_else(|| StoreError::UnknownGame(id.to_string()))?;
        if let Some(t) = new_title {
            g.title = t;
        }
        if let Some(r) = file {
            fill_custom_paths(&mut g, &r.def);
            self.lib.custom.insert(id.to_string(), r.def.clone());
        }
        self.lib.scanned.insert(id.to_string(), g);
        self.save_library()
    }

    /// Remove a custom game with everything the launcher keeps about it (the file itself is never touched).
    pub fn remove_custom(&mut self, id: &str) -> Result<(), StoreError> {
        match self.remove_custom_many(&[id.to_string()])? {
            0 => Err(StoreError::UnknownGame(id.to_string())),
            _ => Ok(()),
        }
    }

    /// Remove several custom games with one write; ids that are not custom games are left alone. Returns how many went.
    pub fn remove_custom_many(&mut self, ids: &[String]) -> Result<usize, StoreError> {
        let mut n = 0;
        let edits = self.lib.user_edits.clone();
        for id in ids {
            if self.lib.custom.remove(id).is_none() {
                continue;
            }
            n += 1;
            self.rev += 1;
            self.lib.scanned.remove(id);
            self.lib.user.remove(id);
            self.lib.art.remove(id);
            self.lib.first_seen.remove(id);
            self.lib.art_links.remove(id);
            self.lib.link_tried.remove(id);
            self.lib.copy_rules.forget(id);
            self.lib.user_edits.remove(id);
        }
        if n > 0 {
            self.save_library()?;
            self.note_unused(&edits);
        }
        Ok(n)
    }

    /// It was played: its time and sessions exist nowhere but here.
    pub fn was_played(&self, id: &str) -> bool {
        self.lib.user.get(id).is_some_and(|u| u.playtime_secs > 0 || !u.sessions.is_empty())
    }

    pub fn custom_def(&self, id: &str) -> Option<&crate::custom::CustomDef> {
        self.lib.custom.get(id)
    }

    /// The Steam app whose pictures this game uses (custom and Hydra games without a Steam id of their own).
    pub fn art_link(&self, id: &str) -> Option<u32> {
        self.lib.art_links.get(id).copied()
    }

    /// Link a game to a Steam app for its pictures, or clear the link (`None`). Old pictures of the game are dropped so the
    /// next art pass fills in the new ones.
    pub fn set_art_link(&mut self, id: &str, appid: Option<u32>) -> Result<(), StoreError> {
        if !self.known(id) {
            return Err(StoreError::UnknownGame(id.to_string()));
        }
        self.rev += 1;
        if let Some(a) = appid {
            self.lib.art_links.insert(id.to_string(), a);
        } else {
            self.lib.art_links.remove(id);
        }
        self.lib.art.remove(id);
        self.lib.link_tried.insert(id.to_string(), now_unix());
        self.save_library()
    }

    pub fn art_links(&self) -> &BTreeMap<String, u32> {
        &self.lib.art_links
    }

    /// Games that should get an automatic picture lookup by title: every game that is not a Steam app, has no link yet,
    /// lacks a cover or a background (own or borrowed from a Steam copy of the same title) and was not looked up in the last
    /// 30 days. Installed or not, any store (EA, Epic, GOG, Riot ...), except hidden games and launchers that are switched off.
    /// The name of a game added by hand may be personal: it is asked about once, right after it was added. `(id, title)`.
    pub fn needs_art_link(&self) -> Vec<(String, String)> {
        /// 2026-12-13: Steam title links also take edition names ("... Enhanced", "... The Final Cut"), see `artlink::pick_link`.
        const LINK_RULES_SINCE: i64 = 1_797_120_000;
        const EMULATED_AT_ONCE: usize = 60;
        let now = now_unix();
        let mut v: Vec<Game> = self
            .shown_ids()
            .filter(|id| self.may_send_title(std::slice::from_ref(id)))
            .filter_map(|id| self.merged(id))
            .filter(|g| match g.source {
                Source::Steam => false,
                // the person named the instance, and no store sells it
                Source::Prism => false,
                Source::Hydra => hex_sources::hydra::steam_appid(g.native_id()).is_none(),
                // a bottle's Steam game carries its app id; its other shortcuts are matched by title
                Source::Crossover => hex_sources::bottles::steam_appid(g.native_id()).is_none(),
                // a game with a cover and a background already has its own art: the link would replace it
                Source::Custom | Source::Thirdparty | Source::Heroic | Source::Lutris => true,
                // the emulator's own picture of a console game is the right one
                Source::Emulators => g.cover.is_none(),
                _ => g.cover.is_none() || g.hero.is_none(),
            })
            .filter(|g| !self.lib.art_links.contains_key(&g.id))
            // a miss is remembered 30 days; misses from before the edition-aware match (0.4.2) are asked once more now
            .filter(|g| self.lib.link_tried.get(&g.id).is_none_or(|t| g.source != Source::Custom && (*t < LINK_RULES_SINCE || hex_core::age_secs(now, *t) > 30 * 24 * 3600)))
            .collect();
        // a folder of console games can hold thousands of names: a few at a time, played ones first, and after everything else
        v.sort_by_key(|g| (g.source == Source::Emulators).then_some(std::cmp::Reverse(g.last_played)));
        let first = v.iter().position(|g| g.source == Source::Emulators).unwrap_or(v.len());
        v.truncate(first + EMULATED_AT_ONCE);
        v.into_iter()
            .map(|g| {
                let t = self.lookup_title(&g);
                (g.id, t.unwrap_or(g.title))
            })
            .collect()
    }

    /// Remember that a lookup was made (found nothing sure) so it is not repeated at every start.
    pub fn mark_link_tried(&mut self, id: &str) {
        self.lib.link_tried.insert(id.to_string(), now_unix());
        let _ = self.save_library();
    }

    #[cfg(test)]
    pub fn age_link_tried(&mut self, id: &str, days: i64) {
        self.lib.link_tried.insert(id.to_string(), now_unix() - days * 24 * 3600);
    }

    /// Ids present in the import layer.
    pub fn imported_ids(&self) -> Vec<String> {
        self.lib.imported.keys().cloned().collect()
    }

    /// Whether a live scan (not just the import) knows this game, by id or by title.
    pub fn is_live(&self, id: &str) -> bool {
        if self.lib.scanned.contains_key(id) {
            return true;
        }
        let Some(i) = self.lib.imported.get(id) else { return false };
        let key = normalize_title(&i.title);
        !key.is_empty() && self.lib.scanned.values().any(|s| normalize_title(&s.title) == key)
    }

    fn user_mut(&mut self, id: &str) -> Result<&mut UserState, StoreError> {
        if !self.in_view(id) {
            return Err(StoreError::UnknownGame(id.to_string()));
        }
        self.any_user_mut(id)
    }

    pub(crate) fn any_user_mut(&mut self, id: &str) -> Result<&mut UserState, StoreError> {
        if !self.known(id) {
            return Err(StoreError::UnknownGame(id.to_string()));
        }
        Ok(self.lib.user.entry(id.to_string()).or_default())
    }

    /// Favourite / hidden apply to the whole tile (every copy of the title).
    fn group_ids(&self, id: &str) -> Result<Vec<String>, StoreError> {
        if !self.known(id) || !self.in_view(id) {
            return Err(StoreError::UnknownGame(id.to_string()));
        }
        Ok(self.group_of(id).unwrap_or_default().into_iter().map(|g| g.id).collect())
    }

    pub fn set_favorite(&mut self, id: &str, favorite: bool) -> Result<(), StoreError> {
        for gid in self.group_ids(id)? {
            self.user_mut(&gid)?.favorite = favorite;
        }
        self.mark_dirty();
        Ok(())
    }
    pub fn set_hidden(&mut self, id: &str, hidden: bool) -> Result<(), StoreError> {
        for gid in self.group_ids(id)? {
            self.user_mut(&gid)?.hidden = hidden;
        }
        self.mark_dirty();
        Ok(())
    }
    /// Play status of the whole tile; `None` clears it.
    pub fn set_status(&mut self, id: &str, status: Option<&str>) -> Result<(), StoreError> {
        if let Some(s) = status {
            if !hex_core::STATUSES.contains(&s) {
                return Err(StoreError::Other(format!("unknown status {s}")));
            }
        }
        for gid in self.group_ids(id)? {
            let u = self.user_mut(&gid)?;
            crate::playnext::status_changes(u, status);
            u.status = status.map(str::to_string);
        }
        self.mark_dirty();
        Ok(())
    }

    /// The user's rating of the whole tile, 1..=5; `None` clears it.
    pub fn set_rating(&mut self, id: &str, rating: Option<u8>) -> Result<(), StoreError> {
        if rating.is_some_and(|r| !(1..=hex_core::RATING_MAX).contains(&r)) {
            return Err(StoreError::Other("rating out of range".into()));
        }
        for gid in self.group_ids(id)? {
            self.user_mut(&gid)?.rating = rating;
        }
        self.mark_dirty();
        Ok(())
    }
    /// The private note of a tile. It is not in [`Game`]; this is the only way to read it.
    pub fn note(&self, id: &str) -> Result<Option<String>, StoreError> {
        Ok(self.note_of(&self.group_ids(id)?))
    }
    /// The first note among these copies.
    fn note_of(&self, ids: &[String]) -> Option<String> {
        ids.iter().find_map(|id| self.lib.user.get(id)?.note.clone())
    }
    /// Set the private note of the whole tile; an empty text removes it.
    pub fn set_note(&mut self, id: &str, note: &str) -> Result<(), StoreError> {
        let text = note.replace("\r\n", "\n").replace(|c: char| c.is_control() && c != '\n', " ");
        let text = text.trim();
        if text.chars().count() > hex_core::NOTE_MAX {
            return Err(StoreError::Other("note too long".into()));
        }
        let note = (!text.is_empty()).then(|| text.to_string());
        for gid in self.group_ids(id)? {
            self.user_mut(&gid)?.note = note.clone();
        }
        self.mark_dirty();
        Ok(())
    }

    /// The trophies the user marked in this game (the whole tile), in that order.
    pub fn trophy_pins(&self, id: &str) -> Result<Vec<String>, StoreError> {
        Ok(self.pins_of(&self.group_ids(id)?))
    }
    pub(super) fn pins_of(&self, ids: &[String]) -> Vec<String> {
        ids.iter().filter_map(|id| self.lib.user.get(id)).map(|u| &u.trophy_pins).find(|p| !p.is_empty()).cloned().unwrap_or_default()
    }
    pub fn set_trophy_pins(&mut self, id: &str, pins: &[String]) -> Result<(), StoreError> {
        let mut list: Vec<String> = Vec::new();
        for p in pins {
            if !hex_core::trophy_id_ok(p) {
                return Err(StoreError::Other("bad trophy".into()));
            }
            if !list.contains(p) {
                list.push(p.clone());
            }
        }
        if list.len() > hex_core::TROPHY_PINS_MAX {
            return Err(StoreError::Other("too many trophies".into()));
        }
        for gid in self.group_ids(id)? {
            self.user_mut(&gid)?.trophy_pins = list.clone();
        }
        self.mark_dirty();
        Ok(())
    }

    pub fn collections(&self) -> &[String] {
        &self.lib.collections
    }
    pub fn smart_collections(&self) -> Vec<hex_core::SmartCollection> {
        crate::smart::list(&self.lib.smart_collections)
    }
    /// Create (`id` = None) or change a smart collection. Names are unique among ordinary and smart collections together.
    pub fn save_smart_collection(
        &mut self,
        id: Option<&str>,
        name: &str,
        rules: serde_json::Map<String, serde_json::Value>,
    ) -> Result<hex_core::SmartCollection, StoreError> {
        let name = collection_name(name)?;
        let low = name.to_lowercase();
        let taken = self.lib.collections.iter().any(|c| c.to_lowercase() == low)
            || self.smart_collections().iter().any(|s| Some(s.id.as_str()) != id && s.name.to_lowercase() == low);
        if taken {
            return Err(StoreError::Other("name taken".into()));
        }
        let r = crate::smart::save(&mut self.lib.smart_collections, id, &name, rules, now_unix())?;
        self.mark_dirty();
        Ok(r)
    }
    pub fn delete_smart_collection(&mut self, id: &str) -> Result<(), StoreError> {
        crate::smart::remove(&mut self.lib.smart_collections, id)?;
        self.mark_dirty();
        Ok(())
    }

    /// Create a collection (idempotent, case-insensitive); returns its canonical name.
    pub fn create_collection(&mut self, name: &str) -> Result<String, StoreError> {
        let name = collection_name(name)?;
        if self.smart_collections().iter().any(|s| s.name.to_lowercase() == name.to_lowercase()) {
            return Err(StoreError::Other("name taken".into()));
        }
        if let Some(x) = self.lib.collections.iter().find(|c| c.to_lowercase() == name.to_lowercase()) {
            return Ok(x.clone());
        }
        if self.lib.collections.len() >= MAX_COLLECTIONS {
            return Err(StoreError::Other("too many collections".into()));
        }
        self.lib.collections.push(name.clone());
        self.mark_dirty();
        Ok(name)
    }
    pub fn delete_collection(&mut self, name: &str) -> Result<(), StoreError> {
        self.lib.collections.retain(|c| c != name);
        for u in self.lib.user.values_mut() {
            u.collections.retain(|c| c != name);
        }
        self.mark_dirty();
        Ok(())
    }
    /// Some game is in the collection.
    pub(crate) fn collection_used(&self, name: &str) -> bool {
        self.lib.user.values().any(|u| u.collections.iter().any(|c| c == name))
    }
    /// Put the whole tile into / take it out of a collection.
    pub fn set_in_collection(&mut self, id: &str, name: &str, on: bool) -> Result<(), StoreError> {
        if !self.lib.collections.iter().any(|c| c == name) {
            return Err(StoreError::Other("unknown collection".into()));
        }
        for gid in self.group_ids(id)? {
            let u = self.user_mut(&gid)?;
            u.collections.retain(|c| c != name);
            if on {
                u.collections.push(name.to_string());
            }
        }
        self.mark_dirty();
        Ok(())
    }
    /// Record a finished play session (called from the launch sink). `id` is the copy that was launched.
    pub fn record_session(&mut self, id: &str, session: Session) -> Result<(), StoreError> {
        // a rescan may have dropped the game while it ran (its manifest was being rewritten, its drive went away): the time counts
        // all the same and shows when the game is back. A custom game is only ever dropped by the user.
        if !self.known(id) && id.starts_with("custom:") {
            return Err(StoreError::UnknownGame(id.to_string()));
        }
        let u = self.lib.user.entry(id.to_string()).or_default();
        u.playtime_secs = u.playtime_secs.saturating_add(session.secs);
        u.last_played = Some(u.last_played.map_or(session.start, |p| p.max(session.start)));
        u.sessions.push(session);
        crate::playlog::compact(&mut u.sessions);
        self.save_library()
    }
    /// Whether `session` is in the log already. One game is never played twice at the same time, so any overlap is the same play:
    /// a journal entry may be shorter than what was recorded.
    pub(crate) fn has_session(&self, id: &str, session: Session) -> bool {
        let end = |s: &Session| s.start.saturating_add_unsigned(s.secs);
        self.lib.user.get(id).is_some_and(|u| u.sessions.iter().any(|s| s.start == session.start || (s.start < end(&session) && session.start < end(s))))
    }
    /// Every recorded play session of every copy: (copy id, title, session). The play log behind the stats screen.
    pub fn all_sessions(&self) -> Vec<(String, String, Session)> {
        let mut out = Vec::new();
        let named = self.shown_titles();
        for (id, u) in &self.lib.user {
            let u = u.corrected();
            if u.sessions.is_empty() || !self.in_view(id) {
                continue;
            }
            let title = named.get(id).cloned().or_else(|| self.title_of(id)).unwrap_or_else(|| id.clone());
            out.extend(u.sessions.iter().map(|s| (id.clone(), title.clone(), *s)));
        }
        out
    }
    /// Direct access to user state for importers.
    pub fn user_state_mut(&mut self, id: &str) -> Result<&mut UserState, StoreError> {
        self.user_mut(id)
    }
    pub fn save(&self) -> Result<(), StoreError> {
        self.save_library()
    }

    fn save_library(&self) -> Result<(), StoreError> {
        self.images.rebuild(&self.lib);
        self.write_library()
    }

    fn write_library(&self) -> Result<(), StoreError> {
        if self.later {
            self.changes.fetch_add(1, Ordering::SeqCst);
            self.dirty.store(true, Ordering::SeqCst);
            return Ok(());
        }
        self.pending_save()?.write()
    }

    fn pending_save(&self) -> Result<PendingSave, StoreError> {
        self.changes.fetch_add(1, Ordering::SeqCst);
        let text = persist::big_json(self.lib.for_disk().as_ref().unwrap_or(&self.lib)).inspect_err(|_| {
            self.dirty.store(true, Ordering::SeqCst);
            self.bell.ring();
        })?;
        // cleared here: a change made while the file is written marks it again and is written by the next flush
        self.dirty.store(false, Ordering::SeqCst);
        Ok(PendingSave { out: self.out.clone(), number: self.out.made.fetch_add(1, Ordering::SeqCst) + 1, text })
    }

    /// Runs `change`, whose saves then wait for [`PendingSave::write`]: one write for all of them, made by the caller after the store
    /// lock is released. Not for what has to be on the disk before the next step (a play session, a restore, a sync).
    pub fn save_later<T>(&mut self, change: impl FnOnce(&mut Store) -> T) -> (T, Option<PendingSave>) {
        self.later = true;
        let r = change(self);
        self.later = false;
        (r, self.flush_later())
    }

    /// [`Store::flush`] for a caller that writes after it has given the store lock back. `None`: nothing to write.
    pub fn flush_later(&self) -> Option<PendingSave> {
        // a library that cannot be put into words stays marked as unsaved
        self.is_dirty().then(|| self.pending_save().ok()).flatten()
    }

    /// A user-state change (favourite, hidden, status, collections) is kept in memory and written by the next [`Store::flush`]:
    /// a burst of clicks becomes one write instead of one full rewrite and fsync of the library each. These fields name no image,
    /// so the image allow-list is not rebuilt for them.
    pub(crate) fn mark_dirty(&self) {
        self.changes.fetch_add(1, Ordering::SeqCst);
        self.dirty.store(true, Ordering::SeqCst);
        self.bell.ring();
    }

    /// Whether user-state changes are waiting for [`Store::flush`].
    pub fn is_dirty(&self) -> bool {
        self.dirty.load(Ordering::SeqCst) || self.out.saved.load(Ordering::SeqCst) < self.out.made.load(Ordering::SeqCst)
    }

    /// Writes the library if user-state changes are waiting; returns whether it wrote. The app calls it about once a second and
    /// before the process ends. Any other save writes them too.
    pub fn flush(&self) -> Result<bool, StoreError> {
        // somebody may be writing the very state right now: after this it is on the disk, or it is written here
        drop(self.out.turn.lock().unwrap_or_else(PoisonError::into_inner));
        if !self.is_dirty() {
            return Ok(false);
        }
        self.write_library().map(|()| true)
    }

    /// `library.json` as JSON, for backup and sync (see `libdata`, `libsync`).
    pub fn library_value(&self) -> Result<serde_json::Value, StoreError> {
        Ok(serde_json::to_value(&self.lib)?)
    }

    /// Puts a changed [`Store::library_value`] in place and writes it. On any error the library stays as it was.
    pub fn replace_library(&mut self, v: serde_json::Value) -> Result<(), StoreError> {
        let mut new: LibraryFile = serde_json::from_value(v)?;
        new.extra.remove("schemaVersion"); // the file's version: every save writes it anew
        let old = std::mem::replace(&mut self.lib, new);
        self.rev += 1;
        if let Err(e) = self.save_library() {
            self.lib = old;
            self.images.rebuild(&self.lib);
            return Err(e);
        }
        Ok(())
    }

    /// Runs `old_files`, which puts older files in the place of these (a restore failed half way), and reads them. A library that was made
    /// before and still waits for the disk is from the state given up: it is not written any more, neither over the old file nor before it is read.
    pub fn put_back<T>(&mut self, old_files: impl FnOnce() -> T) -> (T, Result<(), StoreError>) {
        let out = self.out.clone();
        let r = {
            let _turn = out.turn.lock().unwrap_or_else(PoisonError::into_inner);
            out.saved.store(out.made.load(Ordering::SeqCst), Ordering::SeqCst);
            old_files()
        };
        (r, self.reload())
    }

    /// Reads both files again (a restore that failed half way has put the old ones back).
    pub fn reload(&mut self) -> Result<(), StoreError> {
        let out = self.out.clone();
        let _turn = out.turn.lock().unwrap_or_else(PoisonError::into_inner);
        let mut lib = persist::read_json::<LibraryFile>(&self.paths.library())?.unwrap_or_default().with_later();
        lib.extra.remove("schemaVersion");
        let settings = persist::read_json::<SettingsFile>(&self.paths.settings())?.unwrap_or_default();
        self.lib = lib;
        self.settings = settings_from_disk(settings.settings).clamped();
        self.rev += 1;
        self.dirty.store(false, Ordering::SeqCst);
        // a save made before this must not come over the file that was put back
        out.saved.store(out.made.load(Ordering::SeqCst), Ordering::SeqCst);
        self.images.rebuild(&self.lib);
        Ok(())
    }

    /// Ids of the copies behind each tile that has more than one.
    pub fn copy_groups(&self) -> Vec<Vec<String>> {
        // the whole library: sync writes with these, and a view must not split a game for it
        let all = self.fold(self.enabled_ids().filter_map(|id| self.merged(id)));
        all.into_iter().filter(|g| g.len() > 1).map(|g| g.into_iter().map(|x| x.id).collect()).collect()
    }

    /// Every game of the library, each with its copies, whatever the view hides: for questions about running programs.
    pub fn whole_tiles(&self) -> Vec<Vec<Game>> {
        self.fold(self.enabled_ids().filter_map(|id| self.merged(id)))
    }

    /// Counts library writes and pending changes: a cheap "did anything happen since".
    pub fn change_count(&self) -> u64 {
        self.changes.load(Ordering::SeqCst)
    }

    /// Whether the image protocol may serve this file: an image referenced by a known game, or one inside the covers cache.
    pub fn is_image_allowed(&self, path: &Path) -> bool {
        self.images.allowed(path)
    }

    /// The allow-list snapshot, shareable without holding the store lock (the image protocol uses it).
    pub fn image_index(&self) -> Arc<ImageIndex> {
        self.images.clone()
    }
}

/// Which files the image protocol may serve: images referenced by a game's layers or art set, plus anything in the covers
/// and wallpapers folders. It has its own `RwLock` and is rebuilt on every library change, so an image request never
/// waits on the store mutex.
pub struct ImageIndex {
    files: RwLock<HashSet<PathBuf>>,
    covers: PathBuf,
    wallpapers: PathBuf,
    user_art: PathBuf,
}

impl ImageIndex {
    fn new(paths: &Paths) -> ImageIndex {
        ImageIndex { files: RwLock::default(), covers: paths.covers(), wallpapers: paths.wallpapers(), user_art: paths.user_art() }
    }

    fn rebuild(&self, lib: &LibraryFile) {
        let mut set: HashSet<PathBuf> = HashSet::new();
        for g in lib.scanned.values().chain(lib.imported.values()) {
            set.extend([&g.cover, &g.hero, &g.logo, &g.icon].into_iter().flatten().cloned());
        }
        for a in lib.art.values() {
            Self::art_paths(a, &mut set);
        }
        *self.files.write().unwrap_or_else(PoisonError::into_inner) = set;
    }

    fn art_paths(a: &ArtSet, set: &mut HashSet<PathBuf>) {
        set.extend([&a.cover, &a.square, &a.hero, &a.logo].into_iter().flatten().cloned());
        set.extend(a.heroes.iter().map(|h| h.path.clone()));
    }

    fn add_art(&self, a: &ArtSet) {
        let mut set = self.files.write().unwrap_or_else(PoisonError::into_inner);
        Self::art_paths(a, &mut set);
    }

    /// Where display-size copies of big pictures are cached (`images::thumbnail`).
    pub fn thumbs_dir(&self) -> PathBuf {
        self.covers.with_file_name("thumbs")
    }

    pub fn allowed(&self, path: &Path) -> bool {
        let ok_ext = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp" | "ico" | "bmp" | "gif"));
        if !ok_ext || path.components().any(|c| c.as_os_str() == "..") || crate::is_unc(path) {
            return false;
        }
        [&self.covers, &self.wallpapers, &self.user_art].iter().any(|d| path.starts_with(d))
            || self.files.read().unwrap_or_else(PoisonError::into_inner).contains(path)
    }
}

pub(crate) fn collection_name(name: &str) -> Result<String, StoreError> {
    let name = hex_platform::files::nfc(&name.split_whitespace().collect::<Vec<_>>().join(" "));
    if name.is_empty() || name.chars().count() > MAX_COLLECTION_NAME {
        return Err(StoreError::Other("bad collection name".into()));
    }
    Ok(name)
}

/// A custom game's title with runs of whitespace squeezed; 1 to 120 characters.
fn custom_title(title: &str) -> Result<String, StoreError> {
    // on a Mac the title often comes from a file name
    let t = hex_platform::files::nfc(&title.split_whitespace().collect::<Vec<_>>().join(" "));
    if t.is_empty() || t.chars().count() > 120 {
        return Err(StoreError::Other("bad title".into()));
    }
    Ok(t)
}

fn fill_custom_paths(g: &mut ScannedGame, d: &crate::custom::CustomDef) {
    if d.is_exe() {
        let p = Path::new(&d.target);
        g.install_dir = p.parent().map(Path::to_path_buf);
        g.exe_hint = p.file_name().filter(|_| !crate::custom::is_script(p)).map(|n| n.to_string_lossy().into_owned());
    } else {
        g.install_dir = None;
        g.exe_hint = None;
    }
}

/// Copies with the same key are one game by title; titles without any letters are never merged.
fn fold_key(id: &str, title: &str) -> String {
    let n = normalize_title(title);
    if n.is_empty() || crate::group::own_tile(id) {
        format!("\u{0}{id}")
    } else {
        n
    }
}

/// Best copy first: installed (on a drive that is there before one that is not), then launcher-bar order, then most played, then id.
fn pref_cmp(a: &Game, b: &Game) -> std::cmp::Ordering {
    let order = |s: Source| Source::ALL.iter().position(|x| *x == s).unwrap_or(usize::MAX);
    // a Riot game is always the Riot Client's copy when there is one (an older Epic copy of VALORANT only opens the Riot Client)
    let home = |g: &Game| g.source == Source::Riot && hex_sources::riot::product_for_title(&g.title).is_some();
    let ready = |g: &Game| (g.installed && !g.away, g.installed);
    ready(b)
        .cmp(&ready(a))
        .then(home(b).cmp(&home(a)))
        .then(order(a.source).cmp(&order(b.source)))
        .then(b.playtime_secs.cmp(&a.playtime_secs))
        .then(a.id.cmp(&b.id))
}

/// [`make_tile`] without copying a game that has only one copy: its tile is the game itself.
fn into_tile(mut members: Vec<Game>) -> Game {
    match members.pop() {
        Some(only) if members.is_empty() => only,
        last => {
            members.extend(last);
            make_tile(&members)
        }
    }
}

/// A tile's play time is what the client of its first copy counted. Other clients' numbers stay out: they may have counted the
/// same hours. Hex's own sessions are one client whichever copy they started, so those add up.
fn tile_hours(members: &[Game]) -> hex_core::Hours {
    let mut h = members[0].hours;
    h.sessions = members.iter().fold(0, |a, g| a.saturating_add(g.hours.sessions));
    // one client may list a game under two ids (EA: the bought offer and the installed game)
    for g in members[1..].iter().filter(|g| g.source == members[0].source) {
        h.store = h.store.max(g.hours.store);
        h.counter = h.counter.max(g.hours.counter);
        h.imported |= g.hours.imported;
    }
    h
}

fn make_tile(members: &[Game]) -> Game {
    let mut t = members[0].clone();
    t.hours = tile_hours(members);
    (t.playtime_secs, t.playtime_from) = t.hours.shown();
    t.last_played = members.iter().filter_map(|g| g.last_played).max();
    t.installed_at = members.iter().filter_map(|g| g.installed_at).max();
    t.favorite = members.iter().any(|g| g.favorite);
    t.owned = members.iter().any(|g| g.owned);
    t.family = members.iter().any(|g| g.family) && !members.iter().any(Game::is_bought);
    t.hidden = members.iter().all(|g| g.hidden);
    t.status = members.iter().find_map(|g| g.status.clone());
    t.rating = members.iter().find_map(|g| g.rating);
    t.play_next = members.iter().find_map(|g| g.play_next);
    for c in members[1..].iter().flat_map(|g| &g.collections) {
        if !t.collections.contains(c) {
            t.collections.push(c.clone());
        }
    }
    if members.len() > 1 {
        t.copies = members.iter().map(|g| hex_core::CopyRef { id: g.id.clone(), source: g.source, installed: g.installed, away: g.away }).collect();
    }
    t.cover = members.iter().find_map(|g| g.cover.clone());
    t.square = members.iter().find_map(|g| g.square.clone());
    t.hero = members.iter().find_map(|g| g.hero.clone());
    t.heroes = members.iter().find(|g| g.hero.is_some()).map(|g| g.heroes.clone()).unwrap_or_default();
    t.logo = members.iter().find_map(|g| g.logo.clone());
    t.icon = members.iter().find_map(|g| g.icon.clone());
    t
}

/// Last chance for user-state changes not yet flushed (tools and tests that drop the store); the app flushes on its own exit path.
impl Drop for Store {
    fn drop(&mut self) {
        // nothing to report to here; the next open reads the last good file
        let _ = self.flush();
        self.bell.ring(); // the thread that writes later sees that there is no store any more
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_core::SourceError;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-test-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn report(src: Source, games: Result<Vec<ScannedGame>, SourceError>) -> ScanReport {
        ScanReport { source: src, info: LauncherInfo { installed: true, exe: None }, result: games }
    }

    #[test]
    fn emulated_games_on_a_drive_that_is_away_stay_with_notes_and_times() {
        let d = tmp("emuaway");
        // a place where this system would mount a disk that is not there
        let away = match hex_platform::Os::current() {
            hex_platform::Os::Windows => ('D'..='Z').map(|c| PathBuf::from(format!("{c}:\\"))).find(|p| !p.exists()).expect("a free letter"),
            hex_platform::Os::Macos => "/Volumes/hex-no-such-disk".into(),
            hex_platform::Os::Linux => "/run/media/nobody/hex-no-such-disk".into(),
        };
        let here = d.join("here.iso");
        let game = |id: &str, file: PathBuf, runner: PathBuf| ScannedGame {
            files: vec![file],
            runner: Some(runner),
            ..ScannedGame::new(Source::Emulators, id, id, true)
        };
        let report = |games| ScanReport { source: Source::Emulators, info: LauncherInfo::default(), result: Ok(games) };
        let mut st = Store::open(Paths::new(&d)).unwrap();
        st.apply_scan(vec![report(vec![
            game("usb", away.join("a.iso"), d.join("emu")),
            game("portable", here.clone(), away.join("emu/emu")),
            game("deleted", here.clone(), d.join("emu")),
        ])])
        .unwrap();
        st.set_favorite("emulators:usb", true).unwrap();
        st.apply_scan(vec![report(vec![])]).unwrap();
        let g = st.game("emulators:usb").expect("kept");
        assert!(!g.installed && g.favorite);
        assert!(st.game("emulators:portable").is_some_and(|g| !g.installed));
        assert!(st.game("emulators:deleted").is_none(), "its drive is here and the file is not");
        assert!(st.emulated().is_empty(), "nothing to measure on it");
        // back again
        st.apply_scan(vec![report(vec![game("usb", away.join("a.iso"), d.join("emu"))])]).unwrap();
        assert!(st.game("emulators:usb").is_some_and(|g| g.installed && g.favorite));
        assert_eq!(st.game("emulators:portable").map(|g| g.installed), Some(false));
        st.forget_runners(&[away.join("emu/emu")]).unwrap();
        assert!(st.game("emulators:portable").is_none() && st.game("emulators:usb").is_some());
    }

    #[test]
    fn a_measured_size_fills_only_what_the_launcher_leaves_open() {
        let d = tmp("measured");
        std::fs::create_dir_all(&d).unwrap();
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let mut stated = ScannedGame::new(Source::Riot, "a", "A", true);
        stated.size_bytes = Some(1);
        let games = vec![stated, ScannedGame::new(Source::Riot, "b", "B", true), ScannedGame::new(Source::Riot, "c", "C", false)];
        st.apply_scan(vec![report(Source::Riot, Ok(games))]).unwrap();
        let sizes: BTreeMap<String, u64> = ["a", "b", "c"].iter().map(|i| (format!("riot:{i}"), 7)).collect();
        let mut cache = crate::diskuse::SizeCache::default();
        cache.games = sizes.clone();
        cache.save(&st.paths().disk_sizes()).unwrap();
        assert!(st.set_measured_sizes(sizes.clone()) && !st.set_measured_sizes(sizes));
        // now and after a start
        for st in [&st, &Store::open(Paths::new(&d)).unwrap()] {
            assert_eq!(st.shown_games().iter().map(|g| g.size_bytes).collect::<Vec<_>>(), [Some(1), Some(7), None]);
            assert_eq!((st.copies("riot:b")[0].size_bytes, st.game("riot:b").unwrap().size_bytes), (Some(7), None));
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_riot_game_is_the_riot_clients_copy() {
        let d = tmp("riot-home");
        std::fs::create_dir_all(&d).unwrap();
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let epic = ScannedGame::new(Source::Epic, "602eb4abc8764c87b7f2607a1ef8c18e", "VALORANT", true);
        let riot = ScannedGame::new(Source::Riot, "valorant.live", "VALORANT", true);
        let other = ScannedGame::new(Source::Epic, "ff", "Fortnite", true);
        let other_riot = ScannedGame::new(Source::Steam, "1", "Fortnite", true);
        st.apply_scan(vec![report(Source::Epic, Ok(vec![epic, other])), report(Source::Riot, Ok(vec![riot])), report(Source::Steam, Ok(vec![other_riot]))])
            .unwrap();
        let games = st.games();
        assert_eq!(games.iter().find(|g| g.title == "VALORANT").unwrap().id, "riot:valorant.live", "Riot before Epic for Riot's games");
        assert_eq!(games.iter().find(|g| g.title == "Fortnite").unwrap().id, "steam:1", "other games keep the launcher order");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn unknown_library_keys_and_user_fields_are_kept_on_save() {
        let d = tmp("future-keys");
        std::fs::create_dir_all(&d).unwrap();
        let p = Paths::new(&d);
        std::fs::write(p.library(), r#"{"schemaVersion":1,"newTopLevel":{"x":[1,2]},"user":{"steam:1":{"favorite":true,"newPerGame":"keep me"}}}"#).unwrap();
        let st = Store::open(Paths::new(&d)).unwrap();
        st.save().unwrap();
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(p.library()).unwrap()).unwrap();
        assert_eq!(v["newTopLevel"]["x"][1], 2);
        assert_eq!(v["user"]["steam:1"]["newPerGame"], "keep me");
        assert_eq!(v["user"]["steam:1"]["favorite"], true);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Adding a folder of games next to joined, split and chosen copies, then taking it back: the user's own rules stay.
    #[test]
    fn a_batch_of_custom_games_and_its_undo_leave_joins_alone() {
        use crate::custom::{CustomDef, Resolved};
        let d = tmp("custom-batch");
        std::fs::create_dir_all(&d).unwrap();
        let file = |n: &str| {
            let f = d.join(format!("{n}.exe"));
            std::fs::write(&f, b"x").unwrap();
            let p = f.to_string_lossy().to_string();
            Resolved { def: CustomDef { kind: "exe".into(), target: p.clone(), cwd: None, args: vec![], source_file: p }, name_hint: n.into() }
        };
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let (old, _) = st.add_custom(&file("old"), "Gothic").unwrap();
        let (ext, _) = st.add_custom(&file("ext"), "Gothic Playable Teaser").unwrap();
        st.join_games(&old, &ext).unwrap();
        st.set_preferred_copy(&ext, true).unwrap();
        let ids = |st: &Store, id: &str| {
            let mut v: Vec<String> = st.copies(id).into_iter().map(|g| g.id).collect();
            v.sort();
            v
        };
        let before = (ids(&st, &old), st.tile(&old).unwrap().id, st.games().len());
        assert_eq!((before.0.len(), before.1.as_str(), before.2), (2, ext.as_str(), 1));

        let added = st
            .add_custom_many(&[(file("new"), "Gothic".into()), (file("solo"), "Risen".into()), (file("old"), "Again".into()), (file("bad"), " ".into())])
            .unwrap();
        let new: Vec<String> = added.iter().flatten().filter(|x| !x.1).map(|x| x.0.clone()).collect();
        assert_eq!((new.len(), added[2].clone(), added[3].clone()), (2, Some((old.clone(), true)), None));
        assert_eq!(ids(&st, &old).len(), 3, "the same title joins the joined game");
        assert_eq!(st.tile(&new[0]).unwrap().id, ext, "the chosen copy still starts");

        assert!(!st.was_played(&new[0]));
        st.record_session(&new[0], Session { start: 5, secs: 60 }).unwrap();
        assert!(st.was_played(&new[0]));
        assert_eq!(st.remove_custom_many(&new).unwrap(), 2);
        assert_eq!((ids(&st, &old), st.tile(&old).unwrap().id, st.games().len()), before);
        drop(st);
        let st = Store::open(Paths::new(&d)).unwrap();
        assert_eq!((ids(&st, &old), st.tile(&old).unwrap().id, st.games().len()), before, "and on disk");
        drop(st);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// `library.json` without what builds after 0.4.9 added to it.
    fn as_0_4_9_left_it(p: &Paths) {
        let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(p.library()).unwrap()).unwrap();
        v.as_object_mut().unwrap().remove("scanRules");
        std::fs::write(p.library(), v.to_string()).unwrap();
    }

    #[test]
    fn a_hidden_game_stays_hidden_when_another_copy_turns_up() {
        let d = tmp("hidden-copy");
        let g = |s, id: &str, t: &str| ScannedGame::new(s, id, t, true);
        let mut st = Store::open(Paths::new(&d)).unwrap();
        st.apply_scan(vec![report(Source::Epic, Ok(vec![g(Source::Epic, "a", "Secret"), g(Source::Epic, "b", "Shown")]))]).unwrap();
        st.set_hidden("epic:a", true).unwrap();
        st.save().unwrap();
        drop(st);
        as_0_4_9_left_it(&Paths::new(&d));
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let scan = |st: &mut Store| st.apply_scan(vec![report(Source::Xbox, Ok(vec![g(Source::Xbox, "a", "Secret"), g(Source::Xbox, "b", "Shown")]))]).unwrap();
        scan(&mut st);
        assert_eq!((st.tile("xbox:a").unwrap().hidden, st.tile("xbox:b").unwrap().hidden), (true, false));
        assert_eq!(st.listable_installed(), ["epic:b", "xbox:b"], "no copy of a hidden game is named outside of this PC");
        // bought on an account too
        st.set_owned(Source::Gog, vec![g(Source::Gog, "a", "Secret")]).unwrap();
        assert!(st.tile("gog:a").unwrap().hidden);
        // shown again by the user: a scan does not hide it
        st.set_hidden("epic:a", false).unwrap();
        scan(&mut st);
        assert!(!st.tile("epic:a").unwrap().hidden);
        assert_eq!(st.listable_installed(), ["epic:a", "epic:b", "xbox:a", "xbox:b"], "bought but not installed is not listed");
        drop(st);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_console_game_is_a_tile_of_its_own_and_keeps_its_own_picture() {
        let d = tmp("emulated");
        let emu = |id: &str, title: &str, system: &str| {
            let mut s = ScannedGame::new(Source::Emulators, id, title, true);
            s.system = Some(system.into());
            s
        };
        let mut with_cover = emu("ps2.okami", "Okami", "PlayStation 2");
        with_cover.cover = Some("covers/okami.png".into());
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let steam = ScannedGame::new(Source::Steam, "1", "Final Fantasy X", true);
        let list = vec![emu("ps2.ffx", "Final Fantasy X", "PlayStation 2"), emu("vita.ffx", "Final Fantasy X", "PS Vita"), with_cover];
        st.apply_scan(vec![report(Source::Steam, Ok(vec![steam])), report(Source::Emulators, Ok(list))]).unwrap();
        assert_eq!(st.games().len(), 4);
        assert_eq!(st.tile("emulators:ps2.ffx").unwrap().system.as_deref(), Some("PlayStation 2"));
        assert!(st.tile("steam:1").unwrap().copies.is_empty());
        let titles = crate::steamart::steam_titles(&st);
        assert_eq!(crate::steamart::appid_for("emulators:ps2.ffx", "Final Fantasy X", &titles), None);
        let ask: Vec<String> = st.needs_art_link().into_iter().map(|x| x.0).collect();
        assert_eq!(ask, ["emulators:ps2.ffx", "emulators:vita.ffx"], "a game with a cover of the emulator is not looked up");
        // favourites are per console, and hiding one leaves the others
        st.set_favorite("emulators:ps2.ffx", true).unwrap();
        assert!(!st.tile("steam:1").unwrap().favorite && !st.tile("emulators:vita.ffx").unwrap().favorite);
        // a folder with thousands of games is asked about little by little, played ones first
        let many = (0..500).map(|i| {
            let mut g = emu(&format!("nes.g{i}"), &format!("Game {i}"), "NES");
            g.last_played = (i == 499).then_some(1_700_000_000);
            g
        });
        st.apply_scan(vec![report(Source::Emulators, Ok(many.collect()))]).unwrap();
        let ask = st.needs_art_link();
        assert_eq!((ask.len(), ask[0].0.as_str()), (60, "emulators:nes.g499"));
        drop(st);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn games_only_a_newer_scan_finds_are_not_new_after_an_update() {
        let d = tmp("scan-rules");
        let games = |n: u32| Ok((1..=n).map(|i| ScannedGame::new(Source::Steam, i.to_string(), format!("G{i}"), false)).collect());
        let mut st = Store::open(Paths::new(&d)).unwrap();
        st.apply_scan(vec![report(Source::Steam, games(2))]).unwrap();
        drop(st);
        as_0_4_9_left_it(&Paths::new(&d));
        let mut st = Store::open(Paths::new(&d)).unwrap();
        // a launcher that failed the first time gets its chance later
        st.apply_scan(vec![report(Source::Steam, Err(SourceError::NotInstalled))]).unwrap();
        st.apply_scan(vec![report(Source::Steam, games(100))]).unwrap();
        assert!(st.games().iter().all(|g| g.added_at.is_none()));
        st.apply_scan(vec![report(Source::Steam, games(101))]).unwrap();
        assert_eq!(st.games().iter().filter(|g| g.added_at.is_some()).map(|g| g.id.as_str()).collect::<Vec<_>>(), ["steam:101"], "really new");
        drop(st);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Hex 0.4.9 reads `source` strictly: one unknown launcher anywhere and it starts with an empty library.
    #[test]
    fn going_back_to_0_4_9_keeps_the_library() {
        const OLD: [&str; 13] =
            ["steam", "epic", "ea", "riot", "gog", "ubisoft", "battlenet", "hydra", "heroic", "lutris", "crossover", "thirdparty", "custom"];
        let d = tmp("downgrade");
        let info = || LauncherInfo { installed: true, exe: None };
        let game = |s: Source| ScannedGame::new(s, "1", format!("{s:?}"), true);
        let all = [Source::Steam, Source::Xbox, Source::Itch, Source::Amazon, Source::Rockstar, Source::VkPlay, Source::Prism, Source::Emulators];
        let mut st = Store::open(Paths::new(&d)).unwrap();
        st.apply_scan(all.iter().map(|s| ScanReport { source: *s, info: info(), result: Ok(vec![game(*s)]) }).collect()).unwrap();
        st.set_owned(Source::Xbox, vec![ScannedGame::new(Source::Xbox, "2", "Owned", false)]).unwrap();
        st.set_favorite("xbox:1", true).unwrap();
        let s = Settings { launcher: Some(Source::Itch), disabled_sources: vec![Source::Epic, Source::Amazon], ..st.settings() };
        let s = st.set_settings(s).unwrap();
        st.save().unwrap();
        let ids = |st: &Store| st.all_copies_raw().into_iter().map(|g| (g.id, g.favorite)).collect::<BTreeSet<_>>();
        let before = ids(&st);
        assert_eq!(before.len(), 9);
        drop(st);

        let read = |p: PathBuf| serde_json::from_slice::<serde_json::Value>(&std::fs::read(p).unwrap()).unwrap();
        let p = Paths::new(&d);
        let v = read(p.library());
        for k in ["scanned", "imported", "owned"] {
            assert!(v[k].as_object().unwrap().values().all(|g| OLD.contains(&g["source"].as_str().unwrap())), "{k}");
        }
        assert!(v["launchers"].as_array().unwrap().iter().all(|l| OLD.contains(&l[0].as_str().unwrap())));
        let v = read(p.settings());
        assert_eq!((&v["settings"]["launcher"], &v["settings"]["disabledLaunchers"]), (&serde_json::Value::Null, &serde_json::json!(["epic"])));

        let st = Store::open(Paths::new(&d)).unwrap();
        assert_eq!(ids(&st), before);
        let now = st.settings();
        assert_eq!((now.launcher, now.disabled_sources), (s.launcher, s.disabled_sources));
        assert!(now.extra.is_empty() && !st.lib.extra.contains_key(LATER));
        drop(st);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn hex_0_4_9_never_sees_the_order_recently_added() {
        let d = tmp("sort-added");
        let p = Paths::new(&d);
        let on_disk = || serde_json::from_slice::<serde_json::Value>(&std::fs::read(p.settings()).unwrap()).unwrap();
        let sort = |set: serde_json::Value| {
            std::fs::write(p.settings(), serde_json::json!({ "schemaVersion": 1, "settings": set }).to_string()).unwrap();
            Store::open(Paths::new(&d)).unwrap().settings().sort
        };
        let mut st = Store::open(Paths::new(&d)).unwrap();
        st.set_settings(Settings { sort: SortKey::Added, theme: "black".into(), ..st.settings() }).unwrap();
        drop(st);
        let mut v = on_disk()["settings"].take();
        assert_eq!(v["sort"], "recent", "0.4.9 refuses the whole file over a value it does not know");
        assert_eq!(sort(v.clone()), SortKey::Added);
        // the old version carries the key along; what was chosen there counts
        v["sort"] = serde_json::json!("name");
        assert_eq!(sort(v.clone()), SortKey::Name);
        v["sort"] = serde_json::json!("recent");
        v[LATER]["sort"] = serde_json::json!("rating");
        assert_eq!(sort(v), SortKey::Recent, "an order of a still newer version");
        let mut st = Store::open(Paths::new(&d)).unwrap();
        st.set_settings(Settings { sort: SortKey::Size, ..st.settings() }).unwrap();
        assert!(on_disk()["settings"].get(LATER).is_none());
        drop(st);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_library_of_a_newer_build_with_an_unknown_launcher_keeps_everything_else() {
        let d = tmp("newer-source");
        std::fs::create_dir_all(&d).unwrap();
        let p = Paths::new(&d);
        let game = |s: &str| serde_json::json!({ "source": s, "nativeId": "1", "title": s, "installed": true });
        let lib = serde_json::json!({ "schemaVersion": 1, "scanned": { "steam:1": game("steam"), "newstore:1": game("newstore") },
            "launchers": [["steam", { "installed": true, "exe": null }], ["newstore", { "installed": true, "exe": null }]],
            "collections": ["RPG"], "user": { "steam:1": { "playtimeSecs": 500 }, "newstore:1": { "favorite": true, "playtimeSecs": 900 } } });
        std::fs::write(p.library(), lib.to_string()).unwrap();
        let set = serde_json::json!({ "schemaVersion": 1, "settings": { "sort": "rating", "launcher": "newstore", "theme": "black", "setupDone": true,
            "disabledLaunchers": ["epic", "newstore"] } });
        std::fs::write(p.settings(), set.to_string()).unwrap();
        let st = Store::open(Paths::new(&d)).unwrap();
        assert!(st.open_warnings().is_empty(), "{:?}", st.open_warnings());
        assert_eq!((st.games().len(), st.game("steam:1").unwrap().playtime_secs, st.collections().len()), (1, 500, 1));
        let s = st.settings();
        assert_eq!((s.theme.as_str(), s.setup_done, s.disabled_sources, s.launcher), ("black", true, vec![Source::Epic], None));
        st.save().unwrap();
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(p.library()).unwrap()).unwrap();
        assert_eq!(v["user"]["newstore:1"]["playtimeSecs"], 900, "what the user did in the newer build waits for it");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_new_custom_game_never_replaces_one_that_was_moved_to_another_file() {
        use crate::custom::{CustomDef, Resolved};
        let d = tmp("custom-id");
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let exe = |p: &str| Resolved {
            def: CustomDef { kind: "exe".into(), target: p.into(), cwd: None, args: vec![], source_file: p.into() },
            name_hint: "x".into(),
        };
        let (a, _) = st.add_custom(&exe("D:/g/a.exe"), "A").unwrap();
        st.record_session(&a, Session { start: 1, secs: 99 }).unwrap();
        st.update_custom(&a, None, Some(&exe("D:/g/b.exe"))).unwrap();
        let (b, existing) = st.add_custom(&exe("D:/g/a.exe"), "B").unwrap();
        assert!(!existing && a != b);
        assert_eq!((st.game(&a).unwrap().title.as_str(), st.game(&a).unwrap().playtime_secs), ("A", 99));
        assert_eq!((st.game(&b).unwrap().title.as_str(), st.game(&b).unwrap().playtime_secs), ("B", 0));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_session_counts_when_the_game_left_the_scan_while_it_ran() {
        let d = tmp("session-gone");
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let g = || ScannedGame::new(Source::Epic, "x", "X", true);
        st.apply_scan(vec![report(Source::Epic, Ok(vec![g()]))]).unwrap();
        st.apply_scan(vec![report(Source::Epic, Ok(vec![]))]).unwrap();
        st.record_session("epic:x", Session { start: 1, secs: 3600 }).unwrap();
        st.apply_scan(vec![report(Source::Epic, Ok(vec![g()]))]).unwrap();
        assert_eq!(st.game("epic:x").unwrap().playtime_secs, 3600);
        assert!(st.record_session("custom:gone", Session { start: 1, secs: 9 }).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn custom_exe_is_installed_only_while_the_file_exists() {
        use crate::custom::{CustomDef, Resolved};
        let d = tmp("custom-exe");
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("Game.exe");
        std::fs::write(&f, b"x").unwrap();
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let p = f.to_string_lossy().to_string();
        let (id, _) = st
            .add_custom(
                &Resolved { def: CustomDef { kind: "exe".into(), target: p.clone(), cwd: None, args: vec![], source_file: p }, name_hint: "x".into() },
                "G",
            )
            .unwrap();
        assert!(st.game(&id).unwrap().installed);
        std::fs::remove_file(&f).unwrap();
        assert!(!st.game(&id).unwrap().installed);
    }

    #[test]
    fn custom_games_are_added_edited_removed_and_survive_a_rescan() {
        use crate::custom::{CustomDef, Resolved};
        /// A Windows-style fixture path as this OS writes it: `D:\Games\Hades` stays on Windows and becomes `/Games/Hades` elsewhere.
        fn p(s: &'static str) -> &'static str {
            if cfg!(windows) {
                return s;
            }
            let s = s.replace('\\', "/");
            let s = match s.as_bytes() {
                [d, b':', ..] if d.is_ascii_alphabetic() => s[2..].to_string(),
                _ => s,
            };
            Box::leak(s.into_boxed_str())
        }

        let d = tmp("custom");
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let exe = |p: &str| Resolved {
            def: CustomDef { kind: "exe".into(), target: p.into(), cwd: None, args: vec![], source_file: p.into() },
            name_hint: "x".into(),
        };
        let w = |s: &'static str| p(s);
        let (id, existing) = st.add_custom(&exe(w(r"D:\Games\Hades\Hades.exe")), "  Hades   II ").unwrap();
        assert!(!existing && id.starts_with("custom:"));
        let g = st.game(&id).unwrap();
        assert_eq!((g.title.as_str(), g.installed, g.source), ("Hades II", false, Source::Custom)); // the fake path does not exist: not installed
        assert_eq!((g.exe_hint.as_deref(), g.install_dir.as_deref()), (Some("Hades.exe"), Some(Path::new(w(r"D:\Games\Hades")))));
        assert_eq!(st.add_custom(&exe(&w(r"d:\games\hades\HADES.EXE").to_lowercase()), "Again").unwrap(), (id.clone(), true), "the same file is the same game");
        assert!(st.add_custom(&exe(w(r"D:\x.exe")), "   ").is_err());
        // a scan of the real launchers does not drop it; user state stays through an edit
        st.apply_scan(vec![report(Source::Steam, Ok(vec![ScannedGame::new(Source::Steam, "1", "A", true)]))]).unwrap();
        st.set_favorite(&id, true).unwrap();
        st.record_session(&id, Session { start: 100, secs: 60 }).unwrap();
        st.update_custom(&id, Some("Hades 2"), Some(&exe(w(r"E:\New\Hades2.exe")))).unwrap();
        let g = st.game(&id).unwrap();
        assert_eq!((g.title.as_str(), g.exe_hint.as_deref(), g.favorite, g.playtime_secs), ("Hades 2", Some("Hades2.exe"), true, 60));
        assert_eq!(st.custom_def(&id).unwrap().target, w(r"E:\New\Hades2.exe"));
        let (other, _) = st.add_custom(&exe(w(r"E:\Other\o.exe")), "Other").unwrap();
        assert!(st.update_custom(&other, None, Some(&exe(w(r"E:\New\Hades2.exe")))).is_err(), "no two games on one file");
        assert!(st.update_custom("custom:nope", Some("x"), None).is_err());
        drop(st);
        let mut st = Store::open(Paths::new(&d)).unwrap();
        assert_eq!(st.game(&id).unwrap().title, "Hades 2");
        assert_eq!(st.library().launchers.iter().find(|l| l.source == Source::Custom).map(|l| l.game_count), Some(2));
        st.set_art_link(&id, Some(1145350)).unwrap();
        st.remove_custom(&id).unwrap();
        assert!(st.game(&id).is_none() && st.custom_def(&id).is_none() && st.art_link(&id).is_none());
        assert!(st.all_sessions().is_empty(), "the play log goes with the game");
        assert!(st.remove_custom(&id).is_err());
        assert!(st.game(&other).is_some());
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn status_and_collections_persist_and_cascade() {
        let d = tmp("collections");
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let a = ScannedGame::new(Source::Steam, "1", "A", true);
        st.apply_scan(vec![report(Source::Steam, Ok(vec![a]))]).unwrap();
        st.set_status("steam:1", Some("playing")).unwrap();
        assert!(st.set_status("steam:1", Some("bogus")).is_err());
        assert!(st.set_status("nope:1", Some("done")).is_err());
        assert_eq!(st.game("steam:1").unwrap().status.as_deref(), Some("playing"));
        assert_eq!(st.create_collection("  Co  op ").unwrap(), "Co op");
        assert_eq!(st.create_collection("co OP").unwrap(), "Co op", "case-insensitive duplicate");
        assert!(st.create_collection("   ").is_err());
        assert!(st.create_collection(&"x".repeat(41)).is_err());
        assert!(st.set_in_collection("steam:1", "missing", true).is_err());
        st.set_in_collection("steam:1", "Co op", true).unwrap();
        st.set_in_collection("steam:1", "Co op", true).unwrap();
        assert_eq!(st.game("steam:1").unwrap().collections, vec!["Co op".to_string()]);
        drop(st);
        let mut st = Store::open(Paths::new(&d)).unwrap();
        assert_eq!(st.library().collections, vec!["Co op".to_string()]);
        assert_eq!(st.game("steam:1").unwrap().status.as_deref(), Some("playing"));
        assert_eq!(st.game("steam:1").unwrap().added_at, None, "first run: everything was already there");
        st.apply_scan(vec![report(Source::Steam, Ok(vec![ScannedGame::new(Source::Steam, "1", "A", true), ScannedGame::new(Source::Steam, "2", "B", true)]))])
            .unwrap();
        assert!(st.game("steam:2").unwrap().added_at.is_some(), "a game that shows up later is new");
        assert_eq!(st.game("steam:1").unwrap().added_at, None);
        st.apply_scan(vec![report(Source::Epic, Ok(vec![ScannedGame::new(Source::Epic, "e", "E", true)]))]).unwrap();
        assert_eq!(st.game("epic:e").unwrap().added_at, None, "a launcher found later does not flood the new list");
        st.set_status("steam:1", None).unwrap();
        assert_eq!(st.game("steam:1").unwrap().status, None);
        st.delete_collection("Co op").unwrap();
        assert!(st.game("steam:1").unwrap().collections.is_empty());
        assert!(st.collections().is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn smart_collections_round_trip_and_share_names() {
        let d = tmp("smart");
        let mut st = Store::open(Paths::new(&d)).unwrap();
        st.create_collection("Co op").unwrap();
        let rules = serde_json::json!({ "genre": 3, "futureRule": { "x": [1] } }).as_object().cloned().unwrap();
        let a = st.save_smart_collection(None, " Short  RPGs ", rules.clone()).unwrap();
        assert_eq!(a.name, "Short RPGs");
        assert!(st.save_smart_collection(None, "co OP", rules.clone()).is_err() && st.create_collection("short rpgs").is_err());
        st.save_smart_collection(Some(&a.id), "short RPGs", rules.clone()).unwrap();
        drop(st);
        let st = Store::open(Paths::new(&d)).unwrap();
        let got = st.library().smart;
        assert_eq!((got.len(), got[0].name.as_str(), &got[0].rules), (1, "short RPGs", &rules));
        drop(st);
        // a block this build can not read must not count as a damaged library
        let p = Paths::new(&d).library();
        let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        v["smartCollections"] = serde_json::json!(["new", "format"]);
        std::fs::write(&p, v.to_string()).unwrap();
        let mut st = Store::open(Paths::new(&d)).unwrap();
        assert!(st.open_warnings().is_empty() && st.library().smart.is_empty());
        st.create_collection("Later").unwrap();
        drop(st);
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        assert_eq!(v["smartCollections"], serde_json::json!(["new", "format"]));
        assert_eq!(v["collections"], serde_json::json!(["Co op", "Later"]));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn stand_in_cover_is_replaced_only_after_the_background_check() {
        let d = tmp("standin");
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let lc = PathBuf::from("C:\\steam\\appcache\\librarycache\\1\\library_600x900.jpg");
        let mut a = ScannedGame::new(Source::Steam, "1", "A", true);
        a.cover = Some(lc.clone());
        st.apply_scan(vec![report(Source::Steam, Ok(vec![a]))]).unwrap();
        // unknown verdict: the cover is taken as real, no disk access
        assert_eq!(st.game("steam:1").unwrap().cover, Some(lc.clone()));
        let jobs = st.pending_cover_jobs();
        assert_eq!(jobs.len(), 1);
        let header = PathBuf::from("C:\\steam\\appcache\\librarycache\\1\\header.jpg");
        let chk = CoverCheck {
            header: Some(header.clone()),
            stand_in: HashMap::from([(lc.clone(), true)]),
            stamps: HashMap::from([(lc.clone(), None), (header.clone(), None)]),
            ..Default::default()
        };
        assert!(st.apply_cover_checks(vec![(jobs[0].key.clone(), chk)]));
        assert!(st.pending_cover_jobs().is_empty());
        assert_eq!(st.game("steam:1").unwrap().cover, Some(header));
    }

    #[test]
    fn cover_verdicts_are_rechecked_when_files_change_or_header_was_missing() {
        let d = tmp("verdict-inval");
        let dir = d.join("steam").join("appcache").join("librarycache").join("1");
        std::fs::create_dir_all(&dir).unwrap();
        let lc = dir.join("library_600x900.jpg");
        let header = dir.join("header.jpg");
        std::fs::write(&lc, b"a").unwrap();
        let mut st = Store::open(Paths::new(d.join("data"))).unwrap();
        let mut a = ScannedGame::new(Source::Steam, "1", "A", true);
        a.cover = Some(lc.clone());
        st.apply_scan(vec![report(Source::Steam, Ok(vec![a.clone()]))]).unwrap();
        // no header yet: checked once, then left alone until the library changes
        let jobs = st.pending_cover_jobs();
        assert_eq!(jobs.len(), 1);
        st.apply_cover_checks(vec![(jobs[0].key.clone(), run_cover_job(&jobs[0]))]);
        assert!(st.pending_cover_jobs().is_empty());
        st.apply_scan(vec![report(Source::Steam, Ok(vec![a]))]).unwrap();
        assert_eq!(st.pending_cover_jobs().len(), 1, "header None is looked for again after a library change");
        // header appears: verdict (undecodable files: not a stand-in) is made with stamps, then a changed file invalidates it
        std::fs::write(&header, b"h").unwrap();
        let jobs = st.pending_cover_jobs();
        st.apply_cover_checks(vec![(jobs[0].key.clone(), run_cover_job(&jobs[0]))]);
        assert!(st.pending_cover_jobs().is_empty());
        std::fs::write(&lc, b"changed length").unwrap();
        assert_eq!(st.pending_cover_jobs().len(), 1, "a changed cover file invalidates its verdict");
        let jobs = st.pending_cover_jobs();
        st.apply_cover_checks(vec![(jobs[0].key.clone(), run_cover_job(&jobs[0]))]);
        assert!(st.pending_cover_jobs().is_empty());
        std::fs::write(&header, b"header changed").unwrap();
        assert_eq!(st.pending_cover_jobs().len(), 1, "a changed header invalidates it too");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn scan_merge_persist_and_isolation() {
        let d = tmp("store");
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let mut a = ScannedGame::new(Source::Steam, "1", "A", true);
        a.cover = Some(PathBuf::from("C:\\x\\a.jpg"));
        st.apply_scan(vec![
            report(Source::Steam, Ok(vec![a, ScannedGame::new(Source::Steam, "2", "B", false)])),
            report(Source::Epic, Ok(vec![ScannedGame::new(Source::Epic, "e", "E", true)])),
        ])
        .unwrap();
        st.set_favorite("steam:1", true).unwrap();
        st.record_session("steam:1", Session { start: 100, secs: 60 }).unwrap();
        assert!(st.set_favorite("nope:1", true).is_err());

        // failing source keeps old games; other source updates
        st.apply_scan(vec![report(Source::Steam, Err(SourceError::Io("locked".into()))), report(Source::Epic, Ok(vec![]))]).unwrap();
        assert!(st.game("steam:1").is_some());
        assert!(st.game("epic:e").is_none());
        assert!(st.scan_errors().contains_key(&Source::Steam));

        // reload from disk
        let st2 = Store::open(Paths::new(&d)).unwrap();
        let g = st2.game("steam:1").unwrap();
        assert!(g.favorite);
        assert_eq!((g.playtime_secs, g.last_played), (60, Some(100)));
        let lib = st2.library();
        assert_eq!(lib.games.len(), 2);
        assert_eq!(lib.launchers[0].source, Source::Steam);
        assert_eq!(lib.launchers[0].installed_count, 1);

        assert!(st2.is_image_allowed(Path::new("C:\\x\\a.jpg")));
        assert!(!st2.is_image_allowed(Path::new("C:\\x\\b.jpg")));
        assert!(!st2.is_image_allowed(Path::new("C:\\Windows\\win.ini")));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn library_file_keeps_newer_fields_and_one_version() {
        let d = tmp("bigjson");
        std::fs::create_dir_all(&d).unwrap();
        let old = r#"{"scanned":{"gog:1":{"source":"gog","nativeId":"1","title":"T","installed":false}},"schemaVersion":1,"fromTheFuture":{"a":[1,2]},
            "user":{"gog:1":{"favorite":true,"later":5}}}"#;
        std::fs::write(d.join("library.json"), old).unwrap();
        Store::open(Paths::new(&d)).unwrap().save().unwrap();
        let text = std::fs::read_to_string(d.join("library.json")).unwrap();
        assert_eq!(text.matches("schemaVersion").count(), 1, "{text}");
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!((v["schemaVersion"].as_u64(), v["fromTheFuture"]["a"][1].as_u64()), (Some(1), Some(2)));
        assert_eq!(v["user"]["gog:1"]["later"].as_u64(), Some(5));
        assert!(Store::open(Paths::new(&d)).unwrap().game("gog:1").unwrap().favorite);
        // a key written twice is still a readable file, the last one counts
        std::fs::write(d.join("library.json"), old.replace("\"schemaVersion\":1,", "\"schemaVersion\":1,\"schemaVersion\":1,")).unwrap();
        let st = Store::open(Paths::new(&d)).unwrap();
        assert!(st.game("gog:1").is_some() && st.open_warnings().is_empty());
        std::fs::write(d.join("library.json"), r#"{"schemaVersion":999,"scanned":[]}"#).unwrap();
        assert!(matches!(Store::open(Paths::new(&d)), Err(StoreError::NewerSchema { .. })));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn settings_persist_clamped() {
        let d = tmp("settings");
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let s = Settings { cover_size: 5000, ..Default::default() };
        assert_eq!(st.set_settings(s).unwrap().cover_size, 360);
        assert_eq!(Store::open(Paths::new(&d)).unwrap().settings().cover_size, 360);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn same_title_becomes_one_tile_preferring_installed() {
        let d = tmp("dedupe");
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let mut steam = ScannedGame::new(Source::Steam, "1", "Hades II", false);
        steam.playtime_secs = 100;
        steam.cover = Some(PathBuf::from("C:\\art\\steam.jpg"));
        let mut epic = ScannedGame::new(Source::Epic, "ep", "HADES II™", true);
        epic.playtime_secs = 50;
        epic.last_played = Some(900);
        let other = ScannedGame::new(Source::Gog, "g", "Something Else", false);
        st.apply_scan(vec![report(Source::Steam, Ok(vec![steam])), report(Source::Epic, Ok(vec![epic])), report(Source::Gog, Ok(vec![other]))]).unwrap();

        let games = st.games();
        assert_eq!(games.len(), 2);
        let tile = games.iter().find(|g| g.title.starts_with("HADES")).unwrap();
        assert_eq!(tile.id, "epic:ep", "installed copy represents the tile");
        assert!(tile.installed);
        assert_eq!(tile.playtime_secs, 50, "the chosen copy's store, never the sum of two clients");
        assert_eq!(tile.last_played, Some(900));
        assert_eq!(tile.cover.as_deref(), Some(Path::new("C:\\art\\steam.jpg")), "art borrowed from the other copy");
        let alts = st.alternatives("epic:ep");
        assert_eq!(alts.len(), 1);
        assert_eq!(alts[0].id, "steam:1");
        assert_eq!(st.alternatives("steam:1")[0].id, "steam:1", "alternatives = every copy except the tile");
        assert_eq!(st.copies("steam:1")[0].id, "epic:ep");
        // each copy is still individually reachable for play/install
        assert_eq!(st.game("steam:1").unwrap().playtime_secs, 100);

        // favourite / hidden apply to the whole tile
        st.set_favorite("steam:1", true).unwrap();
        assert!(st.game("epic:ep").unwrap().favorite && st.game("steam:1").unwrap().favorite);
        st.set_hidden("epic:ep", true).unwrap();
        assert!(st.tile("steam:1").unwrap().hidden);
        assert_eq!(st.hidden_ids(), ["steam:1", "epic:ep"].map(String::from).into(), "every copy, not only the tile");
        let lib = st.library();
        assert_eq!(lib.launchers.iter().find(|l| l.source == Source::Steam).unwrap().game_count, 0);
        assert_eq!(lib.launchers.iter().find(|l| l.source == Source::Epic).unwrap().game_count, 0);
        st.set_hidden("epic:ep", false).unwrap();
        assert!(st.hidden_ids().is_empty());

        // uninstalled everywhere: falls back to launcher order
        st.apply_scan(vec![report(Source::Epic, Ok(vec![ScannedGame::new(Source::Epic, "ep", "Hades II", false)]))]).unwrap();
        assert_eq!(st.tile("epic:ep").unwrap().id, "steam:1");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn untitled_games_never_merge() {
        let d = tmp("untitled");
        let mut st = Store::open(Paths::new(&d)).unwrap();
        st.apply_scan(vec![report(
            Source::Steam,
            Ok(vec![ScannedGame::new(Source::Steam, "1", "™", false), ScannedGame::new(Source::Steam, "2", "®", false)]),
        )])
        .unwrap();
        assert_eq!(st.games().len(), 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn logo_backgrounds_are_found_by_the_background_check_and_dropped() {
        use image::{Rgb, RgbImage};
        let d = tmp("herologo");
        std::fs::create_dir_all(&d).unwrap();
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let (logo, art) = (d.join("logo-hero.png"), d.join("real-hero.jpg"));
        RgbImage::from_fn(1976, 551, |x, _| if (x / 60) % 2 == 0 { Rgb([255, 255, 255]) } else { Rgb([0, 0, 0]) }).save(&logo).unwrap();
        RgbImage::from_fn(1920, 1080, |x, y| Rgb([(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8])).save(&art).unwrap();
        let mut a = ScannedGame::new(Source::Epic, "Sugar", "Fortnite", false);
        a.hero = Some(logo.clone());
        let mut b = ScannedGame::new(Source::Gog, "1", "Real", false);
        b.hero = Some(art.clone());
        st.set_imported(vec![a, b]);
        // before the check nothing is known: shown as is
        assert_eq!(st.game("epic:Sugar").unwrap().hero.as_deref(), Some(logo.as_path()));
        let jobs = st.pending_hero_jobs();
        assert_eq!(jobs.len(), 2);
        let done = jobs
            .into_iter()
            .map(|p| {
                let v = crate::logo::check_file(&p);
                (p, v)
            })
            .collect();
        assert!(st.apply_hero_checks(done), "a logo was found");
        assert!(st.game("epic:Sugar").unwrap().hero.is_none(), "the wordmark is no background any more");
        assert_eq!(st.game("gog:1").unwrap().hero.as_deref(), Some(art.as_path()));
        assert!(st.pending_hero_jobs().is_empty(), "verdicts are kept");
        // the verdicts survive a restart; a changed picture is judged again
        st.save().unwrap();
        let mut st = Store::open(Paths::new(&d)).unwrap();
        assert!(st.game("epic:Sugar").unwrap().hero.is_none() && st.pending_hero_jobs().is_empty());
        RgbImage::from_fn(1976, 551, |x, y| Rgb([(x % 256) as u8, (y % 256) as u8, 77])).save(&logo).unwrap();
        assert_eq!(st.pending_hero_jobs(), vec![logo.clone()]);
        let done = vec![(logo.clone(), crate::logo::check_file(&logo))];
        assert!(st.apply_hero_checks(done));
        assert_eq!(st.game("epic:Sugar").unwrap().hero.as_deref(), Some(logo.as_path()));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn imported_layer_survives_scans_and_live_data_wins() {
        let d = tmp("imported");
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let mut imp = ScannedGame::new(Source::Steam, "10", "Owned Game", false);
        imp.cover = Some(PathBuf::from("C:\\hex\\covers\\steam_10\\cover.jpg"));
        imp.hero = Some(PathBuf::from("C:\\hex\\covers\\steam_10\\hero.jpg"));
        st.set_imported(vec![imp, ScannedGame::new(Source::Steam, "11", "Other Owned", false)]);
        st.user_state_mut("steam:10").unwrap().playtime_secs = 7200;
        st.save().unwrap();

        // live scan lists only the installed one, without art
        let mut live = ScannedGame::new(Source::Steam, "10", "Owned Game", true);
        live.install_dir = Some(PathBuf::from("C:\\Games\\Owned"));
        live.hero = Some(PathBuf::from("C:\\live\\hero.jpg"));
        st.apply_scan(vec![report(Source::Steam, Ok(vec![live]))]).unwrap();

        let all = st.games();
        assert_eq!(all.len(), 2, "uninstalled import entry remains after a scan that omits it");
        let g = st.game("steam:10").unwrap();
        assert!(g.installed);
        assert_eq!(g.playtime_secs, 7200);
        assert_eq!(g.hero.as_deref(), Some(Path::new("C:\\live\\hero.jpg")), "live art wins");
        assert!(g.cover.is_some(), "missing live art filled from import");
        assert!(!st.game("steam:11").unwrap().installed);
        assert!(st.is_image_allowed(Path::new("C:\\hex\\covers\\steam_10\\cover.jpg")));
        assert!(st.is_live("steam:10") && !st.is_live("steam:11"));
        st.record_session("steam:11", Session { start: 5, secs: 10 }).unwrap();

        let st2 = Store::open(Paths::new(&d)).unwrap();
        assert_eq!(st2.games().len(), 2);
        assert_eq!(st2.game("steam:11").unwrap().playtime_secs, 10);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn one_value_of_another_shape_does_not_cost_the_library() {
        let d = tmp("mended");
        std::fs::create_dir_all(&d).unwrap();
        let game = |id: &str| ScannedGame::new(Source::Steam, id, "Doom", true);
        let lib = serde_json::json!({
            "schemaVersion": 1,
            "syncRev": 9,
            "scanned": { "steam:1": game("1"), "steam:2": game("2") },
            "user": {
                "steam:1": { "favorite": "yes", "playtimeSecs": 7200, "note": "my note", "sessions": [{ "start": 100, "secs": 3600 }, { "start": "?", "secs": 1 }], "newer": 5 },
                "steam:2": { "hidden": true, "playtimeSecs": 60 },
            },
            "collections": ["Shooters", 7],
            "firstSeen": { "steam:1": "today", "steam:2": 5 },
        });
        std::fs::write(d.join("library.json"), lib.to_string()).unwrap();
        let s = Store::open(Paths::new(&d)).unwrap();
        assert!(s.open_warnings()[0].starts_with("mended: "));
        let (a, b) = (&s.lib.user["steam:1"], &s.lib.user["steam:2"]);
        assert_eq!((a.favorite, a.playtime_secs, a.note.as_deref(), a.sessions.len()), (false, 7200, Some("my note"), 1));
        assert!(!s.lib.extra.contains_key("syncRev"), "sync does not take what was left out for a removal");
        assert!(a.extra.contains_key("newer") && b.hidden && b.playtime_secs == 60);
        assert_eq!((s.lib.scanned.len(), s.lib.collections.len(), s.lib.first_seen.len()), (2, 1, 1));
        // nothing was saved in that session
        drop(s);
        let s = Store::open(Paths::new(&d)).unwrap();
        assert!(s.open_warnings().is_empty() && !s.lib.extra.contains_key("syncRev"));
        assert_eq!((s.lib.scanned.len(), s.lib.user["steam:1"].playtime_secs), (2, 7200));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Each game must not be tried together with all the others.
    #[test]
    fn a_large_library_is_mended_in_time() {
        let d = tmp("mendlarge");
        std::fs::create_dir_all(&d).unwrap();
        let games: serde_json::Map<_, _> =
            (0..2000).map(|i| (format!("steam:{i}"), serde_json::to_value(ScannedGame::new(Source::Steam, i.to_string(), "Doom", true)).unwrap())).collect();
        let mut user: serde_json::Map<_, _> = (0..2000).map(|i| (format!("steam:{i}"), serde_json::json!({ "playtimeSecs": i }))).collect();
        user["steam:7"]["favorite"] = "yes".into();
        std::fs::write(d.join("library.json"), serde_json::json!({ "schemaVersion": 1, "scanned": games, "user": user }).to_string()).unwrap();
        let from = hex_platform::cputime::this_thread();
        let s = Store::open(Paths::new(&d)).unwrap();
        let took = hex_platform::cputime::this_thread() - from;
        assert_eq!((s.lib.scanned.len(), s.lib.user.len(), s.lib.user["steam:7"].playtime_secs), (2000, 2000, 7));
        assert!(took.as_secs() < 5, "{took:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn corrupt_files_are_moved_aside_and_newer_schema_refused() {
        let d = tmp("corrupt");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("library.json"), "{ not json").unwrap();
        let st = Store::open(Paths::new(&d)).unwrap();
        assert_eq!(st.games().len(), 0);
        assert_eq!(st.open_warnings().len(), 1);
        let n = std::fs::read_dir(&d).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with("library.json.corrupt-")).count();
        assert_eq!(n, 1);

        std::fs::write(d.join("library.json"), r#"{"schemaVersion":99}"#).unwrap();
        assert!(matches!(Store::open(Paths::new(&d)), Err(StoreError::NewerSchema { .. })));
        assert!(std::fs::read_to_string(d.join("library.json")).unwrap().contains("99"), "newer file untouched");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn store_is_thread_shareable() {
        fn send<T: Send>() {}
        send::<Store>();
        send::<SharedStore>();
        let d = tmp("threads");
        let st: SharedStore = Arc::new(Mutex::new(Store::open(Paths::new(&d)).unwrap()));
        st.lock().unwrap().apply_scan(vec![report(Source::Steam, Ok(vec![ScannedGame::new(Source::Steam, "1", "A", true)]))]).unwrap();
        let hs: Vec<_> = (0..8)
            .map(|i| {
                let st = st.clone();
                std::thread::spawn(move || {
                    for k in 0..10 {
                        st.lock().unwrap().record_session("steam:1", Session { start: i * 100 + k, secs: 1 }).unwrap();
                    }
                })
            })
            .collect();
        for h in hs {
            h.join().unwrap();
        }
        assert_eq!(st.lock().unwrap().game("steam:1").unwrap().playtime_secs, 80);
        assert!(Store::open(Paths::new(&d)).unwrap().game("steam:1").is_some(), "file valid after concurrent writes");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn playtime_is_the_max_of_the_layers_and_partial_owned_never_removes() {
        let d = tmp("ptime");
        let mut st = Store::open(Paths::new(&d)).unwrap();
        // scan says 0 h (empty localconfig on a new PC), the account says 500 h
        st.apply_scan(vec![report(Source::Steam, Ok(vec![ScannedGame::new(Source::Steam, "570", "Dota 2", true)]))]).unwrap();
        let mut acc = ScannedGame::new(Source::Steam, "570", "Dota 2", false);
        acc.playtime_secs = 500 * 3600;
        acc.last_played = Some(1_700_000_000);
        st.set_owned(Source::Steam, vec![acc, ScannedGame::new(Source::Steam, "730", "Counter-Strike 2", false)]).unwrap();
        let dota = st.games().into_iter().find(|g| g.id == "steam:570").unwrap();
        assert_eq!((dota.playtime_secs, dota.last_played), (500 * 3600, Some(1_700_000_000)));
        // of two dates of the same client the later one is the truth, and a session of the user's own that is newer than both
        let mut scan = ScannedGame::new(Source::Steam, "570", "Dota 2", true);
        scan.last_played = Some(1_600_000_000);
        st.apply_scan(vec![report(Source::Steam, Ok(vec![scan]))]).unwrap();
        assert_eq!(st.game("steam:570").unwrap().last_played, Some(1_700_000_000));
        st.record_session("steam:570", Session { start: 1_750_000_000, secs: 60 }).unwrap();
        assert!(st.game("steam:570").unwrap().last_played >= Some(1_750_000_000));
        // a degraded fetch (only one game, no playtime) adds and updates but removes nothing and lowers nothing
        st.merge_owned(
            Source::Steam,
            vec![ScannedGame::new(Source::Steam, "570", "Dota 2", false), ScannedGame::new(Source::Steam, "10", "Counter-Strike", false)],
        )
        .unwrap();
        assert_eq!(st.owned_count(Source::Steam), 3);
        st.apply_scan(vec![report(Source::Steam, Ok(vec![]))]).unwrap();
        assert_eq!(st.games().into_iter().find(|g| g.id == "steam:570").unwrap().playtime_secs, 500 * 3600);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_game_of_the_steam_family_stays_and_is_not_bought() {
        let d = tmp("family");
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let lent = |id: &str, title: &str| ScannedGame { family: true, playtime_secs: 60, ..ScannedGame::new(Source::Steam, id, title, false) };
        let bought = || ScannedGame::new(Source::Steam, "1", "Bought", false);
        // the scan saw both, played on this PC once
        let here = vec![bought(), ScannedGame::new(Source::Steam, "2", "Lent", false), ScannedGame::new(Source::Steam, "3", "Gone", false)];
        st.apply_scan(vec![report(Source::Steam, Ok(here))]).unwrap();
        st.set_owned(Source::Steam, vec![bought(), lent("2", "Lent"), lent("4", "Other")]).unwrap();
        let seen = |st: &Store| st.games().into_iter().map(|g| (g.id, g.owned, g.family)).collect::<Vec<_>>();
        let id = |n: &str| format!("steam:{n}");
        assert_eq!(seen(&st), [(id("1"), true, false), (id("2"), false, true), (id("4"), false, true)]);
        assert_eq!(st.game("steam:4").unwrap().added_at, None, "played before, so it is not new");
        let wire = serde_json::to_string(&st.game("steam:1").unwrap()).unwrap();
        assert!(!wire.contains("family"), "a bought game reads as ever");
        // installed: playable, and still not bought, whatever the scan says
        st.apply_scan(vec![report(Source::Steam, Ok(vec![ScannedGame::new(Source::Steam, "2", "Lent", true)]))]).unwrap();
        let g = st.game("steam:2").unwrap();
        assert!(g.owned && g.family && !g.is_bought());
        // a copy bought elsewhere makes the tile a bought one
        st.set_owned(Source::Epic, vec![ScannedGame::new(Source::Epic, "x", "Lent", false)]).unwrap();
        let t = st.tile("steam:2").unwrap();
        assert!(t.is_bought() && st.game("steam:2").unwrap().family);
        // an incomplete answer takes nothing away and turns nothing bought into a lent one
        st.merge_owned(Source::Steam, vec![lent("1", "Bought")]).unwrap();
        assert!(st.game("steam:1").unwrap().is_bought() && st.any_game("steam:4").is_some());
        // the whole answer: 2 was bought meanwhile, 4 left the family
        st.set_owned(Source::Steam, vec![bought(), ScannedGame::new(Source::Steam, "2", "Lent", false)]).unwrap();
        assert!(st.game("steam:2").unwrap().is_bought() && st.game("steam:4").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_game_seen_without_a_name_keeps_the_one_it_had() {
        let d = tmp("nameless");
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let game = |id: &str, title: &str, secs, last| {
            let mut g = ScannedGame::new(Source::Steam, id, title, false);
            (g.playtime_secs, g.last_played) = (secs, last);
            g
        };
        let healthy = vec![game("1", "One", 600, Some(100)), game("2", "Two", 60, None)];
        st.apply_scan(vec![report(Source::Steam, Ok(healthy.clone()))]).unwrap();
        st.apply_scan(vec![report(Source::Steam, Ok(vec![game("1", "", 0, Some(200)), game("2", "", 90, None), game("3", "", 5, None)]))]).unwrap();
        let seen: Vec<_> = st.games().into_iter().map(|g| (g.id, g.title, g.playtime_secs, g.last_played)).collect();
        assert_eq!(seen, [("steam:1".into(), "One".to_string(), 600, Some(200)), ("steam:2".into(), "Two".into(), 90, None)], "3 was never known");
        assert!(st.lib.scanned.values().all(|g| !g.title.is_empty()));
        // the list is healthy again: it alone counts
        st.apply_scan(vec![report(Source::Steam, Ok(healthy[..1].to_vec()))]).unwrap();
        assert_eq!(st.games().iter().map(|g| (g.id.as_str(), g.last_played)).collect::<Vec<_>>(), [("steam:1", Some(100))]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn owned_layer_merges_with_scan_survives_rescan_and_clears() {
        let d = tmp("owned");
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let mut local = ScannedGame::new(Source::Steam, "570", "Dota 2", true);
        local.cover = Some(PathBuf::from("C:\\x\\dota.jpg"));
        st.apply_scan(vec![report(Source::Steam, Ok(vec![local]))]).unwrap();
        let mut remote_dota = ScannedGame::new(Source::Steam, "570", "Dota 2", true);
        remote_dota.playtime_secs = 10;
        st.set_owned(
            Source::Steam,
            vec![remote_dota, ScannedGame::new(Source::Steam, "730", "Counter-Strike 2", true), ScannedGame::new(Source::Epic, "x", "wrong source", false)],
        )
        .unwrap();
        let games = st.games();
        assert_eq!(games.len(), 2, "same game from scan + account is ONE entry; foreign source entries are ignored");
        let dota = games.iter().find(|g| g.id == "steam:570").unwrap();
        assert!(dota.installed && dota.owned && dota.cover.is_some());
        let cs = games.iter().find(|g| g.id == "steam:730").unwrap();
        assert!(!cs.installed && cs.owned, "owned entries are never installed, whatever the account said");
        // a rescan keeps the owned layer
        st.apply_scan(vec![report(Source::Steam, Ok(vec![]))]).unwrap();
        assert_eq!(st.games().len(), 2);
        assert!(!st.games().iter().find(|g| g.id == "steam:570").unwrap().installed);
        // the same title owned on another store folds into the installed copy's tile
        st.set_owned(Source::Gog, vec![ScannedGame::new(Source::Gog, "1", "Counter Strike 2", false)]).unwrap();
        assert_eq!(st.games().len(), 2);
        // user state works on owned-only games and survives reopen
        st.set_favorite("steam:730", true).unwrap();
        st.flush().unwrap();
        let st2 = Store::open(Paths::new(&d)).unwrap();
        assert!(st2.games().iter().find(|g| g.id == "steam:730").unwrap().favorite);
        assert_eq!(st2.owned_count(Source::Steam), 2);
        // sign-out clears just that launcher
        let mut st2 = st2;
        st2.clear_owned(Source::Steam).unwrap();
        assert_eq!(st2.owned_count(Source::Steam), 0);
        assert_eq!(st2.owned_count(Source::Gog), 1);
        assert!(st2.games().iter().all(|g| g.id != "steam:730"));
        let _ = std::fs::remove_dir_all(&d);
    }

    fn scan(src: Source, id: &str) -> ScanReport {
        ScanReport { source: src, info: LauncherInfo { installed: true, exe: None }, result: Ok(vec![ScannedGame::new(src, id, id, true)]) }
    }

    #[test]
    fn existing_data_skips_the_wizard_but_new_data_gets_it() {
        let d = tmp("setup-migrate");
        std::fs::create_dir_all(&d).unwrap();
        let mut st = Store::open(Paths::new(&d)).unwrap();
        assert!(!st.settings().setup_done, "fresh install: wizard");
        st.apply_scan(vec![scan(Source::Steam, "1")]).unwrap();
        // an old settings.json written before the wizard existed (no flag at all)
        std::fs::write(d.join("settings.json"), r#"{"schemaVersion":1,"settings":{"coverSize":200,"aiUpscale":true}}"#).unwrap();
        let st = Store::open(Paths::new(&d)).unwrap();
        assert!(st.settings().setup_done, "library exists, flag missing: treated as set up");
        assert!(st.settings().ai_upscale);
        // an explicit false (user re-runs the wizard) is respected
        std::fs::write(d.join("settings.json"), r#"{"schemaVersion":1,"settings":{"setupDone":false}}"#).unwrap();
        assert!(!Store::open(Paths::new(&d)).unwrap().settings().setup_done);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn switched_off_launcher_is_hidden_but_counted_for_the_wizard() {
        let d = tmp("setup-disabled");
        std::fs::create_dir_all(&d).unwrap();
        let mut st = Store::open(Paths::new(&d)).unwrap();
        st.apply_scan(vec![scan(Source::Steam, "1"), scan(Source::Epic, "2")]).unwrap();
        assert_eq!(st.games().len(), 2);
        let mut s = st.settings();
        s.disabled_sources = vec![Source::Epic];
        st.set_settings(s).unwrap();
        let ids: Vec<_> = st.games().into_iter().map(|g| g.id).collect();
        assert_eq!(ids, vec!["steam:1"]);
        assert_eq!(st.source_counts()[&Source::Epic], (1, 1), "still countable so the toggle can show the number");
        assert_eq!(st.library().launchers.iter().find(|l| l.source == Source::Epic).map(|l| l.game_count), Some(0));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn art_cache_lists_only_covers_files_and_clears() {
        let d = tmp("artcache");
        std::fs::create_dir_all(&d).unwrap();
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let inside = d.join("covers").join("a.jpg");
        let outside = d.join("elsewhere").join("b.jpg");
        st.set_art("steam:1", ArtSet { cover: Some(inside.clone()), hero: Some(outside), ..Default::default() });
        st.mark_art_failed("1:hero");
        assert_eq!(st.art_cache_files(), vec![inside]);
        st.clear_art().unwrap();
        assert!(st.art_cache_files().is_empty() && st.art("steam:1").is_none() && st.art_failed_at("1:hero").is_none());
        let again = Store::open(Paths::new(&d)).unwrap();
        assert!(again.art("steam:1").is_none(), "persisted");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_scan_that_finds_nothing_new_writes_nothing() {
        let d = tmp("samescan");
        let file = Paths::new(&d).library();
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let game = |title: &str| ScannedGame::new(Source::Steam, "1", title, true);
        let scan = |games: Vec<ScannedGame>| vec![report(Source::Steam, Ok(games)), report(Source::Gog, Ok(vec![]))];
        st.apply_scan(scan(vec![game("A")])).unwrap();
        std::fs::remove_file(&file).unwrap();
        st.apply_scan(scan(vec![game("A")])).unwrap();
        assert!(file.is_file(), "a missing file is written again");
        std::fs::write(&file, "untouched").unwrap();
        let untouched = || std::fs::read_to_string(&file).unwrap() == "untouched";
        st.apply_scan(scan(vec![game("A")])).unwrap();
        assert!(untouched(), "the same games");
        st.apply_scan(vec![report(Source::Steam, Err(hex_core::SourceError::Other("away".into())))]).unwrap();
        assert!(untouched(), "a launcher that failed keeps its games");
        for games in [vec![game("B")], vec![], vec![game("B")]] {
            std::fs::write(&file, "untouched").unwrap();
            st.apply_scan(scan(games)).unwrap();
            assert!(!untouched(), "another title, a game gone, a game back");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_store_answers_while_the_disk_is_slow_and_an_older_state_never_comes_last() {
        let d = tmp("later");
        let store: SharedStore = Arc::new(Mutex::new(Store::open(Paths::new(&d)).unwrap()));
        let scan = |n: usize| vec![report(Source::Steam, Ok((0..n).map(|i| ScannedGame::new(Source::Steam, i.to_string(), "A", true)).collect()))];
        let on_disk = || Store::open(Paths::new(&d)).unwrap().copy_ids().len();
        let (r, first) = store.lock().unwrap().save_later(|s| s.apply_scan(scan(1)));
        r.unwrap();
        let out = store.lock().unwrap().out.clone();
        let slow = out.turn.lock().unwrap(); // a disk that does not answer
        let writer = std::thread::spawn(move || first.unwrap().write());
        assert_eq!(store.lock().unwrap().copy_ids().len(), 1, "nobody waits for the disk");
        let (r, second) = store.lock().unwrap().save_later(|s| s.apply_scan(scan(2)));
        r.unwrap();
        assert!(store.lock().unwrap().is_dirty(), "not on the disk yet");
        assert!(!Paths::new(&d).library().exists());
        drop(slow);
        writer.join().unwrap().unwrap();
        second.unwrap().write().unwrap();
        assert!(!store.lock().unwrap().is_dirty());
        assert_eq!(on_disk(), 2);

        // made first, written last
        let (_, old) = store.lock().unwrap().save_later(|s| s.apply_scan(scan(3)));
        store.lock().unwrap().apply_scan(scan(4)).unwrap();
        old.unwrap().write().unwrap();
        assert_eq!(on_disk(), 4);

        // the exit does not leave before a save that somebody still holds is on the disk
        let (_, held) = store.lock().unwrap().save_later(|s| s.apply_scan(scan(5)));
        assert!(store.lock().unwrap().flush().unwrap());
        assert_eq!(on_disk(), 5);
        held.unwrap().write().unwrap();
        // one that is never written is still owed, and the thread that writes later is told
        let rung = || *store.lock().unwrap().bell.0.lock().unwrap();
        assert!(!rung());
        drop(store.lock().unwrap().save_later(|s| s.apply_scan(scan(6))));
        assert!(rung() && store.lock().unwrap().is_dirty());

        // files put back by hand are not overwritten by a save from before
        let before = std::fs::read(Paths::new(&d).library()).unwrap();
        let (_, old) = store.lock().unwrap().save_later(|s| s.apply_scan(scan(7)));
        std::fs::write(Paths::new(&d).library(), &before).unwrap();
        store.lock().unwrap().reload().unwrap();
        old.unwrap().write().unwrap();
        assert_eq!((on_disk(), store.lock().unwrap().is_dirty()), (5, false));

        // nor is one written between the old files and the look at them
        let (_, old) = store.lock().unwrap().save_later(|s| s.apply_scan(scan(8)));
        let mut writer = None;
        let (_, read) = store.lock().unwrap().put_back(|| {
            std::fs::write(Paths::new(&d).library(), &before).unwrap();
            writer = Some(std::thread::spawn(move || old.unwrap().write()));
            std::thread::sleep(std::time::Duration::from_millis(50));
        });
        read.unwrap();
        writer.unwrap().join().unwrap().unwrap();
        assert_eq!((on_disk(), store.lock().unwrap().copy_ids().len()), (5, 5));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn one_panic_under_the_lock_does_not_end_the_session() {
        let d = tmp("poisoned");
        let store: SharedStore = Arc::new(Mutex::new(Store::open(Paths::new(&d)).unwrap()));
        let on_disk = || Store::open(Paths::new(&d)).unwrap().copy_ids().len();
        let scan = |n: usize| vec![report(Source::Steam, Ok((0..n).map(|i| ScannedGame::new(Source::Steam, i.to_string(), "A", true)).collect()))];
        let (s, first) = (store.clone(), scan(1));
        let fell = std::thread::spawn(move || {
            let _ = s.lock().unwrap().save_later(|s| {
                s.apply_scan(first).unwrap();
                panic!("meant to");
            });
        });
        assert!(fell.join().is_err() && store.lock().is_err());
        assert!(mended(&store).is_dirty(), "the thread that saves is rung");
        // from here on everybody gets the store again, and a save goes to the disk
        assert!(store.lock().unwrap().flush().unwrap());
        assert_eq!(on_disk(), 1);
        store.lock().unwrap().apply_scan(scan(2)).unwrap();
        assert_eq!(on_disk(), 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The other half of the next test: a process of its own that saves until it is killed.
    #[test]
    fn saves_until_it_is_killed() {
        let Some(d) = std::env::var_os("HEX_TEST_SAVES") else { return };
        let store = Mutex::new(Store::open(Paths::new(PathBuf::from(d))).unwrap());
        for n in 0..u32::MAX {
            // the title says how much there is: a mixture of two states would be noticed
            let title = format!("{n} {}", "x".repeat(200));
            let games = (0..2000).map(|i| ScannedGame::new(Source::Steam, i.to_string(), title.as_str(), true)).collect();
            let (r, save) = store.lock().unwrap().save_later(|s| s.apply_scan(vec![report(Source::Steam, Ok(games))]));
            r.unwrap();
            save.unwrap().write().unwrap();
            println!("saved {n}");
        }
    }

    #[test]
    fn a_process_killed_while_it_saves_leaves_a_whole_library() {
        use std::io::BufRead;
        let d = tmp("killed");
        for round in 0..8u64 {
            let mut c = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "store::tests::saves_until_it_is_killed", "--nocapture"])
                .env("HEX_TEST_SAVES", &d)
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            let mut lines = std::io::BufReader::new(c.stdout.take().unwrap()).lines();
            let told = |l: Option<std::io::Result<String>>| l.and_then(|l| l.unwrap().rsplit_once("saved ").and_then(|(_, n)| n.parse::<u64>().ok()));
            while told(Some(lines.next().expect("it goes on until it is killed"))) != Some(1) {}
            // somewhere in the next save: its text, its bytes, the flush, the change of names
            std::thread::sleep(std::time::Duration::from_millis(round * 7));
            c.kill().unwrap();
            let last = lines.filter_map(|l| told(Some(l))).last().unwrap_or(1);
            c.wait().unwrap();
            let st = Store::open(Paths::new(&d)).unwrap();
            assert!(st.open_warnings().is_empty(), "{:?}", st.open_warnings());
            let states: HashSet<u64> = st.lib.scanned.values().map(|g| g.title.split(' ').next().unwrap().parse().unwrap()).collect();
            assert!(states.len() == 1 && st.lib.scanned.len() == 2000, "one state: {states:?}");
            let n = *states.iter().next().unwrap();
            assert!(n == last || n == last + 1, "what was said to be saved is there: {n}, told {last}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn user_state_changes_are_coalesced_until_flush() {
        let d = tmp("coalesce");
        let mut st = Store::open(Paths::new(&d)).unwrap();
        st.apply_scan(vec![report(Source::Steam, Ok(vec![ScannedGame::new(Source::Steam, "1", "A", true)]))]).unwrap();
        assert!(!st.is_dirty(), "a scan writes the library at once");
        let on_disk = || std::fs::read_to_string(Paths::new(&d).library()).unwrap();
        let before = on_disk();
        st.set_favorite("steam:1", true).unwrap();
        st.set_hidden("steam:1", true).unwrap();
        st.create_collection("Later").unwrap();
        st.set_in_collection("steam:1", "Later", true).unwrap();
        assert!(st.is_dirty());
        assert_eq!(on_disk(), before, "clicks wait for the next flush");
        assert!(st.flush().unwrap(), "the first flush writes");
        assert!(!st.flush().unwrap(), "nothing left to write");
        let reopened = Store::open(Paths::new(&d)).unwrap();
        let g = reopened.game("steam:1").unwrap();
        assert!(g.favorite && g.hidden);
        assert_eq!(g.collections, vec!["Later".to_string()]);
        drop(reopened);
        st.set_status("steam:1", Some("playing")).unwrap();
        drop(st);
        let reopened = Store::open(Paths::new(&d)).unwrap();
        assert_eq!(reopened.game("steam:1").unwrap().status.as_deref(), Some("playing"), "dropping the store flushes");
    }
}
