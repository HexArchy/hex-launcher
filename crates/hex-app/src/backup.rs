//! Backup and restore of everything the user made in Hex (not game saves: that is `saves`). One file per backup in
//! `<data>\backups`, for the active profile. See "Library backup and sync" in docs/ARCHITECTURE.md.
//!
//! A new kind of data joins with one line in [`SECTIONS`]; a new key of `library.json` with one line in `hex_store::libdata`.
//! State of this PC and of this moment never joins: running games, downloads, caches, paths.

use crate::display::{self, Pref};
use crate::folderscan;
use crate::launchopts::{self, Opts};
use crate::state::AppState;
use crate::syncfolder::{self, within};
use crate::synclock::Place;
use crate::sysmod::{base_root, stamp, sync_tray};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use hex_core::Settings;
use hex_shop::{ShopBackup, ShopService};
use hex_store::folderscan::path_key;
use hex_store::libdata::{self, Contents, Effect, Here};
use hex_store::undo::{self, Recovered};
use hex_store::{sealed, Store};
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, Manager};

type CmdResult<T> = Result<T, String>;

/// Version of the file this build writes. Files before 2 had only settings, wishlist and display choices, and no checksum.
const FORMAT: u64 = 2;
const AUTO: &str = "hex-backup-auto-";
const KEEP_AUTO: usize = 10;
const LIST_MAX: usize = 60;
/// Pictures in one backup, in bytes. What does not fit is only named: it comes back on this PC, not on another.
const PICTURES_MAX: usize = 30 * 1024 * 1024;

fn err<E: std::fmt::Display>(e: E) -> String {
    let s = e.to_string();
    eprintln!("[hex] backup: {s}");
    s
}

static LOCK: Mutex<()> = Mutex::new(());

/// Is one of them at it now?
pub fn working() -> bool {
    matches!(LOCK.try_lock(), Err(std::sync::TryLockError::WouldBlock))
}

/// One restore or one sync at a time.
pub fn exclusive() -> MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// The places user data lives in.
pub struct Data<'a> {
    pub root: PathBuf,
    pub store: &'a Mutex<Store>,
    pub shop: &'a ShopService,
    pub display: &'a display::Prefs,
    pub launch: &'a launchopts::Prefs,
    /// Bytes of pictures the backup being made still has room for.
    pub room: Cell<usize>,
}

impl<'a> Data<'a> {
    pub fn of(app: &'a AppHandle) -> CmdResult<Data<'a>> {
        let st = app.state::<AppState>().inner();
        let root = st.store.lock().map_err(err)?.paths().root.clone();
        Ok(Data { root, store: &st.store, shop: &st.shop, display: &st.display_prefs, launch: &st.launch_opts, room: Cell::new(0) })
    }
    fn lib(&self) -> CmdResult<MutexGuard<'a, Store>> {
        self.store.lock().map_err(err)
    }
}

struct Section {
    /// Key in the file.
    key: &'static str,
    /// The switch in the restore screen that covers it: `library`, `settings`, `wishlist` or `options`.
    part: &'static str,
    /// The file it is kept in, below the profile's folder: put back when a restore fails.
    file: &'static str,
    export: fn(&Data) -> CmdResult<Value>,
    /// Applies and saves. `bool`: replace, else merge.
    restore: fn(&Data, &Value, bool) -> CmdResult<()>,
    /// Reads the file again after it was put back.
    reload: fn(&Data) -> CmdResult<()>,
}

const SECTIONS: &[Section] = &[
    Section { key: "library", part: "library", file: "library.json", export: export_library, restore: restore_library, reload: reload_store },
    // names and pictures the user gave games: in library.json too, their files in useart/
    Section { key: "looks", part: "library", file: "library.json", export: export_looks, restore: restore_looks, reload: reload_store },
    Section { key: "settings", part: "settings", file: "settings.json", export: export_settings, restore: restore_settings, reload: reload_store },
    Section { key: "shop", part: "wishlist", file: "shop/wishlist.json", export: export_shop, restore: restore_shop, reload: |d| d.shop.reload() },
    Section {
        key: "display",
        part: "options",
        file: "display-prefs.json",
        export: |d| to_value(&d.display.all()),
        restore: restore_display,
        reload: |d| d.display.reload(),
    },
    Section { key: "launch", part: "options", file: "launch-options.json", export: export_launch, restore: restore_launch, reload: |d| d.launch.reload() },
    // read from the disk every time it is needed: nothing to reload
    Section { key: "folders", part: "library", file: "gamefolders.json", export: export_folders, restore: restore_folders, reload: |_| Ok(()) },
];

/// Keys of the envelope: everything else that is no section comes from a newer version.
const ENVELOPE: [&str; 8] = ["app", "version", "createdAt", "format", "minFormat", "profile", TAG, "auto"];
/// Which profile of which PC it is from (`profiles::tag`): its PIN is asked before the file is shown.
const TAG: &str = "profileTag";

fn to_value<T: Serialize>(v: &T) -> CmdResult<Value> {
    serde_json::to_value(v).map_err(err)
}

pub fn home() -> String {
    crate::platform::get().paths().home_dir().map(|h| h.display().to_string()).unwrap_or_default()
}

fn on_this_pc(p: &str) -> bool {
    Path::new(p).exists()
}

fn here() -> Here<'static> {
    Here { home: home(), exists: &on_this_pc }
}

// ---- sections

fn reload_store(d: &Data) -> CmdResult<()> {
    d.lib()?.reload().map_err(err)
}

fn export_library(d: &Data) -> CmdResult<Value> {
    Ok(libdata::export(&d.lib()?.library_value().map_err(err)?, &here()))
}

fn restore_library(d: &Data, v: &Value, replace: bool) -> CmdResult<()> {
    let h = here();
    let mut st = d.lib()?;
    let mut lib = st.library_value().map_err(err)?;
    libdata::restore(&mut lib, v, replace, &h);
    st.replace_library(lib).map_err(err)
}

/// In the settings part: this profile had a PIN (`pin`) or was a child's (`child`).
const LOCK_KEY: &str = "familyLock";

/// Machine-specific parts of the settings are not carried over: the autostart entry, the wallpaper path and the display for full screen.
fn portable_settings(mut s: Settings) -> Settings {
    s.wallpaper = None;
    s.full_screen_on = None;
    s.autostart = false;
    s
}

fn export_settings(d: &Data) -> CmdResult<Value> {
    let mut v = to_value(&hex_store::settings_for_disk(portable_settings(d.lib()?.settings())))?;
    libdata::scrub(&mut v);
    libdata::drop_paths(&mut v);
    // PINs and limits are in no backup. That there were some is, so that a restore on another computer can say so.
    if let Some(p) = crate::family::protection() {
        v[LOCK_KEY] = p.into();
    }
    Ok(v)
}

/// The file's settings over the current ones, one by one: a value this version cannot read (a newer sort order, a new launcher)
/// leaves that one setting as it is. The machine-specific parts and the "wizard done" flag stay as they are.
fn merge_settings(cur: &Settings, imported: &Value) -> Settings {
    let Ok(Value::Object(mut all)) = serde_json::to_value(cur) else { return cur.clone() };
    let mut imported = imported.clone();
    libdata::drop_paths(&mut imported);
    imported.as_object_mut().map(|o| o.remove(LOCK_KEY));
    for (k, v) in imported.as_object().into_iter().flatten() {
        let old = all.insert(k.clone(), v.clone());
        if serde_json::from_value::<Settings>(Value::Object(all.clone())).is_err() {
            match old {
                Some(o) => drop(all.insert(k.clone(), o)),
                None => drop(all.remove(k)),
            }
        }
    }
    let mut s = serde_json::from_value::<Settings>(Value::Object(all)).map_or_else(|_| cur.clone(), hex_store::settings_from_disk).clamped();
    s.autostart = cur.autostart;
    s.wallpaper = cur.wallpaper.clone();
    s.full_screen_on = cur.full_screen_on.clone();
    s.setup_done = cur.setup_done;
    s.show_hidden = cur.show_hidden; // nothing reads it but the one message about it
    s.setup_offer = cur.setup_offer.clone();
    s
}

fn restore_settings(d: &Data, v: &Value, _: bool) -> CmdResult<()> {
    let mut st = d.lib()?;
    let s = merge_settings(&st.settings(), v);
    st.set_settings(s).map_err(err).map(drop)
}

fn export_shop(d: &Data) -> CmdResult<Value> {
    to_value(&d.shop.export_backup())
}

fn restore_shop(d: &Data, v: &Value, replace: bool) -> CmdResult<()> {
    let b: ShopBackup = serde_json::from_value(v.clone()).map_err(err)?;
    d.shop.import_backup(&b, replace).map_err(err).map(drop)
}

fn restore_display(d: &Data, v: &Value, replace: bool) -> CmdResult<()> {
    let mut all = if replace { BTreeMap::new() } else { d.display.all() };
    for (id, p) in v.as_object().into_iter().flatten() {
        if let Ok(p) = serde_json::from_value::<Pref>(p.clone()) {
            all.entry(id.clone()).or_insert(p);
        }
    }
    d.display.replace(all)
}

/// Arguments that look like a sign-in code or a password stay on this PC.
fn export_launch(d: &Data) -> CmdResult<Value> {
    let mut all = d.launch.all();
    all.retain(|_, o| {
        // mod managers and their profiles belong to this PC
        o.mods = None;
        !libdata::secret_text(&o.args) && !o.is_empty()
    });
    to_value(&all)
}

fn restore_launch(d: &Data, v: &Value, replace: bool) -> CmdResult<()> {
    let mut all = d.launch.all();
    if replace {
        all.retain(|_, o| {
            *o = Opts { mods: o.mods.take(), ..Default::default() };
            !o.is_empty()
        });
    }
    for (id, o) in v.as_object().into_iter().flatten() {
        let Ok(mut o) = serde_json::from_value::<Opts>(o.clone()) else { continue };
        o.mods = None;
        // the exe is only a path inside the game's folder; `launchopts::resolve_exe` checks it again before every start
        if launchopts::clean_args(&o.args).is_ok() && o.exe.as_deref().is_none_or(launchopts::is_plain_exe) {
            match all.get_mut(id) {
                // only the choice about mods is there: the rest comes from the file
                Some(own) if own.mods.is_some() && (Opts { mods: None, ..own.clone() }).is_empty() => *own = Opts { mods: own.mods.take(), ..o },
                Some(_) => {}
                None => _ = all.insert(id.clone(), o),
            }
        }
    }
    d.launch.replace(all)
}

/// A picture the user chose, as it is carried: `{ data? }`, the picture itself while there is room.
fn pack_picture(d: &Data, path: &Path) -> Value {
    let mut o = json!({});
    if d.room.get() > 0 {
        let bytes = std::fs::read(path).ok().and_then(hex_store::images::compact).filter(|b| b.len() <= d.room.get());
        if let Some(b) = bytes {
            d.room.set(d.room.get() - b.len());
            o["data"] = B64.encode(b).into();
        }
    }
    o
}

/// `{ games: { id: edit }, pictures: { file: { data? } } }`; empty without edits.
fn export_looks(d: &Data) -> CmdResult<Value> {
    let (games, files) = d.lib()?.export_edits().map_err(err)?;
    if files.is_empty() && games.as_object().is_none_or(Map::is_empty) {
        return Ok(json!({}));
    }
    let pictures: Map<String, Value> = files.into_iter().map(|(name, path)| (name, pack_picture(d, &path))).collect();
    Ok(json!({ "games": games, "pictures": pictures }))
}

fn restore_looks(d: &Data, v: &Value, replace: bool) -> CmdResult<()> {
    let data = |file: &str| B64.decode(v["pictures"][file]["data"].as_str()?).ok();
    d.lib()?.restore_edits(&v["games"], replace, &data).map_err(err)
}

/// Pictures nobody names go; those an automatic backup counts on stay.
fn sweep_pictures(d: &Data, dir: &Path) {
    let mut keep = BTreeSet::new();
    for b in list_in(dir).into_iter().filter(|b| b.auto) {
        let file = match sealed::read_limited(&dir.join(&b.name)).map_err(|e| e.code().to_string()).and_then(|x| parse(&x)) {
            Ok(f) => f,
            // can never be restored, so it needs no pictures
            Err(e) if e == "damaged" || e == "notOurs" => continue,
            // may count on any of them
            Err(_) => return,
        };
        keep.extend(file.get("looks").and_then(|l| l["pictures"].as_object()).into_iter().flatten().map(|(k, _)| k.clone()));
    }
    if let Ok(st) = d.lib() {
        st.sweep_user_art(&keep);
    }
}

fn folders_file(d: &Data) -> CmdResult<Value> {
    let v = hex_store::persist::read_json_lenient::<Value>(&d.root.join("gamefolders.json")).map_err(err)?.0;
    Ok(v.filter(Value::is_object).unwrap_or_else(|| json!({})))
}

/// Remembered folders of games: only where they are. What was already offered there is asked again.
fn export_folders(d: &Data) -> CmdResult<Value> {
    let _one = folderscan::FILE.lock().unwrap_or_else(|e| e.into_inner());
    let (v, h) = (folders_file(d)?, here());
    let list = v["folders"].as_array().into_iter().flatten().filter_map(|f| f["path"].as_str());
    Ok(json!({ "folders": list.map(|p| json!({ "path": h.portable(p) })).collect::<Vec<_>>() }))
}

/// Only folders that are on this PC come back.
fn restore_folders(d: &Data, v: &Value, replace: bool) -> CmdResult<()> {
    let h = here();
    let _one = folderscan::FILE.lock().unwrap_or_else(|e| e.into_inner());
    let mut file = folders_file(d)?;
    let old = file["folders"].as_array().cloned().unwrap_or_default();
    let same = |a: &Value, p: &str| a["path"].as_str().is_some_and(|a| path_key(Path::new(a)) == path_key(Path::new(p)));
    let mut all = if replace { Vec::new() } else { old.clone() };
    for p in v["folders"].as_array().into_iter().flatten().filter_map(|f| f["path"].as_str()) {
        let p = h.local(p);
        let dir = Path::new(&p);
        if !all.iter().any(|f| same(f, &p)) && dir.is_absolute() && !hex_store::is_unc(dir) && dir.is_dir() {
            all.push(old.iter().find(|f| same(f, &p)).cloned().unwrap_or_else(|| json!({ "path": p })));
        }
    }
    all.truncate(folderscan::MAX_FOLDERS);
    if all == old {
        return Ok(());
    }
    file["folders"] = all.into();
    hex_store::persist::write_json_atomic(&d.root.join("gamefolders.json"), &file).map_err(err)
}

// ---- the file

fn backups_dir() -> PathBuf {
    base_root().join("backups")
}

/// A plain file name of ours inside the backups folder: no folders, no tricks.
pub(crate) fn valid_name(n: &str) -> bool {
    n.len() <= 80 && n.starts_with("hex-backup-") && n.ends_with(".json") && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.' || c == '_')
}

/// The profile a backup is from.
#[derive(Default)]
struct Whose {
    /// The main one has none.
    name: String,
    tag: String,
}

/// The active profile.
fn whose() -> Whose {
    let base = base_root();
    let Some(p) = crate::profiles::view(&base).into_iter().find(|p| p.active) else { return Whose::default() };
    // better a backup that asks for no PIN than none
    let tag = crate::profiles::tag(&base, &p.id).inspect_err(|e| crate::diag::step(&format!("a backup without the tag of its profile: {e}")));
    Whose { name: p.name, tag: tag.unwrap_or_default() }
}

fn collect(d: &Data, now: i64, from: &Whose, auto: bool) -> CmdResult<Vec<u8>> {
    // an automatic one is for this PC, where the pictures are
    d.room.set(if auto { 0 } else { PICTURES_MAX });
    let mut o = Map::new();
    o.insert("version".into(), env!("CARGO_PKG_VERSION").into());
    o.insert("createdAt".into(), now.into());
    o.insert("format".into(), FORMAT.into());
    // the oldest format number a reader must know; raised only when an old reader would do harm
    o.insert("minFormat".into(), 1.into());
    o.insert("profile".into(), from.name.as_str().into());
    if !from.tag.is_empty() {
        o.insert(TAG.into(), from.tag.as_str().into());
    }
    o.insert("auto".into(), auto.into());
    for s in SECTIONS {
        o.insert(s.key.into(), (s.export)(d)?);
    }
    sealed::seal(o).map_err(err)
}

fn write_backup(d: &Data, dir: &Path, now: i64, from: &Whose, auto: bool) -> CmdResult<PathBuf> {
    let bytes = checked(d, now, from, auto)?;
    std::fs::create_dir_all(dir).map_err(err)?;
    let base = format!("{}{}", if auto { AUTO } else { "hex-backup-" }, stamp(now));
    let mut path = dir.join(format!("{base}.json"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{base}-{n}.json"));
        n += 1;
    }
    sealed::write_atomic(&path, &bytes).map_err(err)?;
    Ok(path)
}

fn checked(d: &Data, now: i64, from: &Whose, auto: bool) -> CmdResult<Vec<u8>> {
    let bytes = collect(d, now, from, auto)?;
    // what cannot be read back is not a backup
    parse(&bytes)?;
    Ok(bytes)
}

// ---- copies in the shared folder of sync: they survive this disk

/// Seconds the shared folder has to answer.
const FOLDER_WAIT: u64 = 15;
/// Weekly backups of one computer that stay in the shared folder.
const KEEP_WEEKLY: usize = 5;

/// A backup made by the user also goes to the shared folder, when it is wanted there. A failure is only noted: the backup exists.
fn copy_to_folder(root: &Path, file: &Path) {
    let Some(place) = crate::sync::backup_place(root) else { return };
    let (file, name) = (file.to_path_buf(), file.file_name().unwrap_or_default().to_string_lossy().into_owned());
    let copy = move || std::fs::read(&file).and_then(|b| place()?.put(&name, &b));
    if !within(FOLDER_WAIT, copy).is_some_and(|r| r.is_ok()) {
        crate::diag::step("a backup was not copied to the shared folder");
    }
}

/// The weekly backup of this computer in the shared folder, with pictures, so that a new computer can start from it.
pub fn weekly(d: &Data, place: Place, device: &str) -> CmdResult<()> {
    let now = hex_store::now_unix();
    let bytes = checked(d, now, &whose(), false)?;
    let end = format!("-{}.json", device.get(..8).unwrap_or(device));
    let name = format!("{AUTO}{}{end}", stamp(now));
    within(FOLDER_WAIT, move || {
        place.put(&name, &bytes)?;
        let all = place.list(crate::platform::get().clouds());
        let old = old_weekly(all.iter().map(|b| b.0.clone()).collect(), &end, &name);
        all.iter().filter(|b| old.contains(&b.0)).for_each(|b| syncfolder::remove(&b.1));
        std::io::Result::Ok(())
    })
    .and_then(Result::ok)
    .ok_or_else(|| "noWrite".into())
}

/// Only this computer's own ones, never the one just made.
fn old_weekly(all: Vec<String>, end: &str, new: &str) -> Vec<String> {
    let mut mine: Vec<String> = all.into_iter().filter(|n| valid_name(n) && n.starts_with(AUTO) && n.ends_with(end) && n != new).collect();
    mine.sort();
    mine.reverse();
    mine.split_off(mine.len().min(KEEP_WEEKLY - 1))
}

/// Backups in the shared folder that can be read now, with their names; the others are asked for. Also those of other computers.
fn in_folder(root: &Path) -> Option<(Place, Vec<(String, PathBuf)>)> {
    let place = crate::sync::backup_place(root)?;
    let list = move || place().map(|p| (p.clone(), p.list(crate::platform::get().clouds()))).ok();
    within(FOLDER_WAIT, list).flatten()
}

/// The backup Hex makes by itself before it changes a lot. The newest [`KEEP_AUTO`] are kept.
pub fn safety_backup(d: &Data) -> CmdResult<String> {
    let dir = backups_dir();
    let path = write_backup(d, &dir, hex_store::now_unix(), &whose(), true)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    for old in too_old(list_in(&dir), &name) {
        let _ = std::fs::remove_file(dir.join(old));
    }
    // the last backup that named a picture may be gone now
    sweep_pictures(d, &dir);
    Ok(name)
}

/// Deletes pictures an edit took out of use, unless an automatic backup counts on them. In a thread of its own: it reads the backups.
pub fn sweep_later(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let _one = exclusive();
        if let Ok(d) = Data::of(&app) {
            sweep_pictures(&d, &backups_dir());
        }
    });
}

/// Automatic backups to delete. Never the one just made: after the clock was set back its name is not the newest.
fn too_old(all: Vec<BackupEntry>, new: &str) -> Vec<String> {
    let mut autos: Vec<String> = all.into_iter().filter(|b| b.auto && b.name != new).map(|b| b.name).collect();
    autos.sort();
    autos.reverse();
    autos.split_off(autos.len().min(KEEP_AUTO - 1))
}

/// Reads a backup of any version. The error is a code the UI has a text for.
fn parse(bytes: &[u8]) -> CmdResult<Map<String, Value>> {
    let (o, sealed_ok) = sealed::unseal(bytes).map_err(|e| e.code().to_string())?;
    if o.get("app").and_then(Value::as_str).is_some_and(|a| a != "hex-launcher") || o.get("kind").is_some() {
        return Err("notOurs".into());
    }
    if !SECTIONS.iter().any(|s| o.contains_key(s.key)) {
        return Err("notOurs".into());
    }
    let num = |k: &str| o.get(k).and_then(Value::as_u64).unwrap_or(1);
    if num("minFormat") > FORMAT {
        return Err("newer".into());
    }
    if num("format") >= 2 && !sealed_ok {
        return Err("damaged".into());
    }
    Ok(o)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupEntry {
    pub name: String,
    pub at: i64,
    pub size: u64,
    /// Made by Hex itself before a restore or a sync.
    pub auto: bool,
    /// Lies only in the shared folder: a weekly one, or made on another computer.
    pub shared: bool,
}

fn entry(name: String, path: &Path, shared: bool) -> Option<BackupEntry> {
    let m = std::fs::metadata(path).ok().filter(std::fs::Metadata::is_file)?;
    let at = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64);
    valid_name(&name).then(|| BackupEntry { at, size: m.len(), auto: name.starts_with(AUTO), name, shared })
}

/// All of them, newest first.
fn list_in(dir: &Path) -> Vec<BackupEntry> {
    let mut v: Vec<BackupEntry> =
        std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| entry(e.file_name().to_string_lossy().into_owned(), &e.path(), false)).collect();
    newest(&mut v);
    v
}

fn newest(v: &mut [BackupEntry]) {
    v.sort_by(|a, b| b.at.cmp(&a.at).then(b.name.cmp(&a.name)));
}

// ---- preview and restore

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub at: i64,
    pub version: String,
    pub profile: String,
    /// Which switches the file has something for: `library`, `settings`, `wishlist`, `options`.
    pub parts: Vec<&'static str>,
    pub library: Option<Contents>,
    /// Entries of the library part this version cannot use.
    pub skipped: usize,
    /// Games with a name or pictures of the user's, and how many pictures can neither be found here nor taken from the file.
    pub looks: usize,
    pub looks_missing: usize,
    pub wishlist: usize,
    pub options: usize,
    /// Parts written by a newer version that this one leaves alone.
    pub unknown: usize,
    pub merge: Effect,
    pub replace: Effect,
    /// Wishlist games that replacing takes away.
    pub wishlist_removed: usize,
    /// Sync is on: the changes reach the other PCs.
    pub sync: bool,
    /// The profile had a PIN (`pin`) or limits (`child`) when this was saved, and has none here: the file does not bring them.
    pub lock: Option<&'static str>,
}

fn preview(d: &Data, file: &Map<String, Value>) -> CmdResult<Preview> {
    let mut p = Preview {
        at: file.get("createdAt").and_then(Value::as_i64).unwrap_or(0),
        version: file.get("version").and_then(Value::as_str).unwrap_or_default().chars().take(20).collect(),
        profile: file.get("profile").and_then(Value::as_str).unwrap_or_default().chars().take(40).collect(),
        unknown: file.keys().filter(|k| !ENVELOPE.contains(&k.as_str()) && !SECTIONS.iter().any(|s| s.key == *k)).count(),
        ..Default::default()
    };
    if crate::family::protection().is_none() {
        p.lock = file.get("settings").and_then(|s| s[LOCK_KEY].as_str()).and_then(|l| ["pin", "child"].into_iter().find(|k| *k == l));
    }
    for s in SECTIONS {
        let has = file.get(s.key).is_some_and(|v| v.as_object().is_some_and(|o| !o.is_empty()));
        if has && !p.parts.contains(&s.part) {
            p.parts.push(s.part);
        }
    }
    let count = |k: &str| file.get(k).and_then(Value::as_object).map_or(0, Map::len);
    p.options = count("display") + count("launch");
    if let Some(l) = file.get("looks") {
        // copies of one game share an edit and its number
        p.looks = l["games"].as_object().into_iter().flatten().map(|(_, e)| e["n"].as_u64()).collect::<BTreeSet<_>>().len();
        let st = d.lib()?;
        p.looks_missing = l["pictures"].as_object().into_iter().flatten().filter(|(f, p)| !p["data"].is_string() && !st.has_user_picture(f)).count();
    }
    if let Some(shop) = file.get("shop").and_then(|v| serde_json::from_value::<ShopBackup>(v.clone()).ok()) {
        p.wishlist = shop.items.len();
        p.wishlist_removed = d.shop.export_backup().items.iter().filter(|i| !shop.items.iter().any(|x| x.key == i.key)).count();
    }
    if let Some(part) = file.get("library") {
        let h = here();
        let now = d.lib()?.library_value().map_err(err)?;
        p.library = Some(libdata::contents(part, &h));
        let mut merged = now.clone();
        p.skipped = libdata::restore(&mut merged, part, false, &h);
        p.merge = libdata::effect(&now, &merged);
        let mut replaced = now.clone();
        libdata::restore(&mut replaced, part, true, &h);
        p.replace = libdata::effect(&now, &replaced);
    }
    Ok(p)
}

/// Applies the chosen parts: all of them, or none when one fails.
fn apply(d: &Data, file: &Map<String, Value>, parts: &[String], replace: bool) -> CmdResult<()> {
    let todo: Vec<(&Section, Value)> = SECTIONS
        .iter()
        .filter(|s| parts.iter().any(|p| p == s.part))
        .filter_map(|s| {
            let mut v = file.get(s.key)?.clone();
            // the store's own settings (region, notices) are settings, not wishlist
            if s.key == "shop" && !parts.iter().any(|p| p == "settings") {
                v.as_object_mut()?.remove("settings");
            }
            Some((s, v))
        })
        .collect();
    // clicks not written yet belong to the state that would be put back
    d.lib()?.flush().map_err(err)?;
    let mut files: Vec<&str> = todo.iter().map(|(s, _)| s.file).collect();
    files.dedup();
    let undo = undo::begin(&d.root, &files).map_err(err)?;
    let failed = todo.iter().find_map(|(s, v)| (s.restore)(d, v, replace).err());
    let e = match failed {
        Some(e) => e,
        None => match undo.commit() {
            Ok(()) => return Ok(()),
            Err(e) => err(e),
        },
    };
    // with the library locked until it is read again: a scan or a sync in between would save the half restored one over the old file
    let back = match d.lib() {
        Ok(mut st) => st.put_back(|| undo.roll_back()).0,
        Err(_) => undo.roll_back(),
    }
    .map_err(err);
    for (s, _) in &todo {
        if let Err(e) = (s.reload)(d) {
            crate::diag::step(&format!("restore: {} could not be read again: {e}", s.key));
        }
    }
    back?;
    Err(e)
}

/// What `recover_at_start` did, for `get_data_notices`: whose data, a kind and the folder with the files it took out of use.
static RECOVERED: Mutex<Option<(PathBuf, &'static str, String)>> = Mutex::new(None);

pub fn recovery_notice(root: &Path) -> Option<(&'static str, String)> {
    let of = RECOVERED.lock().unwrap_or_else(|e| e.into_inner()).clone();
    of.filter(|r| r.0 == root).map(|(_, kind, dir)| (kind, dir))
}

/// Before the data is opened: undoes a restore that a crash interrupted. On an error the data must stay closed: a later start
/// would put the old files back over everything done until then.
pub fn recover_at_start(root: &Path) -> Result<(), String> {
    let mut tries = 0;
    let (kind, dir) = loop {
        match undo::recover(root) {
            Ok(Recovered::Nothing) => return Ok(()),
            Ok(Recovered::Undone(p)) => break ("undone", p),
            Ok(Recovered::Lost(p)) => break ("undoLost", p),
            // an antivirus or a sync client may hold a file for a moment
            Err(_) if tries < 4 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(250 * tries));
            }
            Err(e) => {
                crate::diag::step(&format!("an interrupted restore could not be undone: {e}"));
                return Err(crate::texts::say_early(crate::texts::T::undo_failed, &[("why", &e.to_string())]));
            }
        }
    };
    // relative to the data folder: no full path leaves it
    let dir = dir.strip_prefix(root).unwrap_or(&dir).to_string_lossy().replace('\\', "/");
    crate::diag::step(&format!("an interrupted restore: {kind}, what it replaced is in {dir}"));
    *RECOVERED.lock().unwrap_or_else(|e| e.into_inner()) = Some((root.to_path_buf(), kind, dir));
    Ok(())
}

// ---- commands

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> CmdResult<T> + Send + 'static) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(err)?
}

/// The only way a command gets at what is in a backup. Asks for the PIN by what the file says, so its name and place change nothing,
/// and what was checked is what is used: the file is read once.
fn read_named(app: &AppHandle, name: &str, pin: Option<&str>) -> CmdResult<Map<String, Value>> {
    if !valid_name(name) {
        return Err("notOurs".into());
    }
    let path = backups_dir().join(name);
    let bytes = if path.exists() {
        within(FOLDER_WAIT * 4, move || sealed::read_limited(&path))
    } else {
        let (place, all) = in_folder(&Data::of(app)?.root).ok_or("unreadable")?;
        let path = all.into_iter().find(|b| b.0 == name).ok_or("unreadable")?.1;
        within(FOLDER_WAIT * 4, move || place.read(&path))
    }
    .ok_or("unreadable")?;
    let file = parse(&bytes.map_err(|e| e.code().to_string())?)?;
    crate::family::may_open_backup(file.get(TAG).and_then(Value::as_str), pin)?;
    Ok(file)
}

/// Writes a backup and returns its file name.
#[tauri::command]
pub async fn backup_create(app: AppHandle) -> CmdResult<String> {
    blocking(move || {
        let d = Data::of(&app)?;
        let path = write_backup(&d, &backups_dir(), hex_store::now_unix(), &whose(), false)?;
        copy_to_folder(&d.root, &path);
        Ok(path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
    })
    .await
}

#[tauri::command(async)]
pub fn backup_list(app: AppHandle) -> Vec<BackupEntry> {
    let mut v = list_in(&backups_dir());
    let shared = Data::of(&app).ok().and_then(|d| in_folder(&d.root)).map(|x| x.1).unwrap_or_default();
    let here: BTreeSet<String> = v.iter().map(|b| b.name.clone()).collect();
    v.extend(shared.into_iter().filter_map(|(n, p)| entry(n, &p, true)).filter(|b| !here.contains(&b.name)));
    newest(&mut v);
    v.truncate(LIST_MAX);
    v
}

#[tauri::command(async)]
pub fn backup_open_folder() -> CmdResult<()> {
    let dir = backups_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    crate::platform::get().launcher().open_path(&dir).map_err(|e| e.to_string())
}

/// What a backup holds and what restoring it would change. Changes nothing.
#[tauri::command]
pub async fn backup_preview(app: AppHandle, name: String, pin: Option<String>) -> CmdResult<Preview> {
    blocking(move || {
        let file = read_named(&app, &name, pin.as_deref())?;
        let d = Data::of(&app)?;
        Ok(Preview { sync: crate::sync::is_on(&d.root), ..preview(&d, &file)? })
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Restored {
    pub settings: Settings,
    /// The backup of the state before.
    pub safety: String,
}

/// Restores the chosen parts, after a safety backup. An error means nothing was changed.
#[tauri::command]
pub async fn backup_restore(app: AppHandle, name: String, parts: Vec<String>, replace: bool, pin: Option<String>) -> CmdResult<Restored> {
    blocking(move || {
        let file = read_named(&app, &name, pin.as_deref())?;
        let d = Data::of(&app)?;
        let _one = exclusive();
        let safety = safety_backup(&d).map_err(|_| "safety".to_string())?;
        apply(&d, &file, &parts, replace).map_err(|_| "failed".to_string())?;
        sweep_pictures(&d, &backups_dir());
        let mut settings = d.lib()?.settings();
        settings.autostart = crate::setup::autostart_enabled();
        crate::haptics::configure(&settings);
        crate::pulse::ring();
        let (a, on) = (app.clone(), settings.tray);
        let _ = app.run_on_main_thread(move || sync_tray(&a, on));
        let _ = app.emit("shop-changed", json!({ "what": "wishlist" }));
        let _ = crate::commands::emit_library_changed(&app);
        Ok(Restored { settings, safety })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_core::{ScannedGame, Session, Source};
    use hex_store::{custom, EditField, Paths};

    #[test]
    fn the_safety_backup_just_made_is_never_the_one_deleted() {
        let e = |y: u32| BackupEntry { name: format!("{AUTO}{y}.json"), at: 0, size: 1, auto: true, shared: false };
        let all: Vec<_> = (2030..2042).map(e).chain([e(2026)]).collect();
        let gone = too_old(all, &e(2026).name);
        assert_eq!(gone, [e(2032).name, e(2031).name, e(2030).name]);
        assert!(too_old(vec![e(1)], "x").is_empty());
    }

    struct Pc {
        root: PathBuf,
        store: Mutex<Store>,
        shop: ShopService,
        display: display::Prefs,
        launch: launchopts::Prefs,
    }

    impl Pc {
        fn new(name: &str) -> Pc {
            let root = std::env::temp_dir().join(format!("hex-test-backup-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            Pc::open(root)
        }
        fn open(root: PathBuf) -> Pc {
            Pc {
                store: Mutex::new(Store::open(Paths::new(&root)).unwrap()),
                shop: ShopService::open(&Paths::new(&root)),
                display: display::Prefs::open(&root),
                launch: launchopts::Prefs::open(&root),
                root,
            }
        }
        fn data(&self) -> Data<'_> {
            Data { root: self.root.clone(), store: &self.store, shop: &self.shop, display: &self.display, launch: &self.launch, room: Cell::new(0) }
        }
        fn filled(name: &str) -> Pc {
            let pc = Pc::new(name);
            {
                let mut s = pc.store.lock().unwrap();
                let game = |i: &str| ScannedGame::new(Source::Steam, i, format!("Game {i}"), true);
                let info = hex_core::LauncherInfo { installed: true, exe: None };
                s.apply_scan(vec![hex_sources::ScanReport { source: Source::Steam, info, result: Ok(vec![game("1"), game("2")]) }]).unwrap();
                s.set_favorite("steam:1", true).unwrap();
                s.set_status("steam:2", Some("done")).unwrap();
                s.set_rating("steam:1", Some(4)).unwrap();
                s.set_note("steam:1", "D:\\saves is where I left off").unwrap();
                s.set_trophy_pins("steam:1", &["ACH_1".into()]).unwrap();
                s.create_collection("Co-op").unwrap();
                s.set_in_collection("steam:1", "Co-op", true).unwrap();
                s.record_session("steam:1", Session { start: 1000, secs: 3600 }).unwrap();
                let def = custom::CustomDef { kind: "exe".into(), target: "D:\\g\\mine.exe".into(), ..Default::default() };
                s.add_custom(&custom::Resolved { def, name_hint: "Mine".into() }, "Mine").unwrap();
                let cfg = Settings {
                    theme: "black".into(),
                    setup_done: true,
                    text_size: "large".into(),
                    contrast: "on".into(),
                    home_pins: vec!["steam:2".into()],
                    home_rows: serde_json::from_value(json!([{ "id": "recent", "on": false }])).unwrap(),
                    ..s.settings()
                };
                s.set_settings(cfg).unwrap();
            }
            let wish: ShopBackup = serde_json::from_value(json!({ "items": [{ "key": "steam:10", "title": "W", "addedAt": 5 }] })).unwrap();
            pc.shop.import_backup(&wish, false).unwrap();
            pc.display.set("steam:1", Some(Pref { hdr: true, ..Default::default() })).unwrap();
            pc.launch.set("steam:1", Opts { args: "-windowed".into(), ..Default::default() }).unwrap();
            pc.launch.set("steam:2", Opts { args: "-password=hunter2".into(), ..Default::default() }).unwrap();
            pc
        }
        fn files(&self) -> Vec<Vec<u8>> {
            SECTIONS.iter().map(|s| std::fs::read(self.root.join(s.file)).unwrap_or_default()).collect()
        }
    }
    impl Drop for Pc {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn all_parts() -> Vec<String> {
        ["library", "settings", "wishlist", "options"].map(String::from).to_vec()
    }

    #[test]
    fn everything_reaches_a_new_pc_and_survives_a_reopen() {
        let a = Pc::filled("full-a");
        let bytes = collect(&a.data(), 7, &Whose::default(), false).unwrap();
        assert!(!String::from_utf8(bytes.clone()).unwrap().contains("hunter2"));
        let file = parse(&bytes).unwrap();
        for replace in [false, true] {
            let mut b = Pc::new(if replace { "full-r" } else { "full-m" });
            let p = preview(&b.data(), &file).unwrap();
            assert_eq!(p.parts, ["library", "settings", "wishlist", "options"]);
            let c = p.library.unwrap();
            assert_eq!((c.games, c.favorites, c.statuses, c.collections, c.play_secs, c.custom, c.custom_missing), (2, 1, 1, 1, 3600, 1, 1));
            assert_eq!((p.wishlist, p.options, p.unknown, p.skipped), (1, 2, 0, 0));
            assert!(b.store.lock().unwrap().collections().is_empty(), "a preview changes nothing");
            apply(&b.data(), &file, &all_parts(), replace).unwrap();
            for _ in 0..2 {
                {
                    let s = b.store.lock().unwrap();
                    assert_eq!((s.collections(), s.settings().theme.as_str()), (&["Co-op".to_string()][..], "black"));
                    let c = s.settings();
                    assert_eq!((c.text_size.as_str(), c.contrast.as_str(), c.home_pins.len(), c.home_rows[0].on), ("large", "on", 1, false));
                    let v = s.library_value().unwrap();
                    assert_eq!((&v["user"]["steam:1"]["favorite"], &v["user"]["steam:1"]["playtimeSecs"]), (&json!(true), &json!(3600)));
                    assert_eq!(v["user"]["steam:2"]["status"], "done");
                    assert_eq!(
                        (v["user"]["steam:1"]["rating"].as_u64(), v["user"]["steam:1"]["note"].as_str()),
                        (Some(4), Some("D:\\saves is where I left off"))
                    );
                    assert_eq!(v["user"]["steam:1"]["trophyPins"], json!(["ACH_1"]));
                    let mine = s.games().into_iter().find(|g| g.title == "Mine").unwrap();
                    assert!(!mine.installed, "its file is not on this PC");
                }
                assert_eq!(b.shop.export_backup().items.len(), 1);
                assert!(b.display.get("steam:1").unwrap().hdr);
                assert_eq!(b.launch.get("steam:1").unwrap().args, "-windowed");
                let root = b.root.clone();
                let again = Pc::open(root.clone());
                b.root = PathBuf::from("Z:\\none"); // keep the folder for the reopened one
                b = again;
            }
        }
    }

    #[test]
    fn the_choice_about_mods_stays_on_its_pc() {
        let mods = |args: &str, m: &str| Opts { args: args.into(), mods: Some(m.into()), ..Default::default() };
        let a = Pc::filled("mods-a");
        a.launch.set("steam:1", mods("-windowed", "mo2|there|Main")).unwrap();
        a.launch.set("steam:3", mods("", "redmod")).unwrap();
        let bytes = collect(&a.data(), 7, &Whose::default(), false).unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(!text.contains("mo2|") && !text.contains("redmod"));
        let file = parse(&bytes).unwrap();
        for replace in [false, true] {
            let b = Pc::new(if replace { "mods-r" } else { "mods-m" });
            b.launch.set("steam:1", mods("", "smapi")).unwrap();
            b.launch.set("steam:4", mods("-x", "off")).unwrap();
            apply(&b.data(), &file, &all_parts(), replace).unwrap();
            assert_eq!(b.launch.get("steam:1").unwrap(), mods("-windowed", "smapi"));
            assert_eq!(b.launch.get("steam:4").unwrap(), mods(if replace { "" } else { "-x" }, "off"));
            assert!(b.launch.get("steam:3").is_none());
        }
    }

    #[test]
    fn a_failure_in_any_section_changes_nothing_at_all() {
        let a = Pc::filled("fail-a");
        let good = parse(&collect(&a.data(), 7, &Whose::default(), false).unwrap()).unwrap();
        // the wishlist part has the wrong shape: library and settings are applied before it
        let mut bad = good.clone();
        bad.insert("shop".into(), json!({ "items": "no" }));
        let b = Pc::filled("fail-b");
        b.store.lock().unwrap().set_favorite("steam:2", true).unwrap(); // not flushed yet
        assert!(apply(&b.data(), &bad, &all_parts(), true).is_err());
        let s = b.store.lock().unwrap();
        assert!(s.game("steam:2").unwrap().favorite && s.game("steam:1").unwrap().favorite);
        assert!(!b.root.join("restore-undo").exists());
        drop(s);
        // a file that cannot be written: the same
        let before = b.files();
        std::fs::remove_file(b.root.join("launch-options.json")).unwrap();
        std::fs::create_dir(b.root.join("launch-options.json")).unwrap();
        assert!(apply(&b.data(), &good, &all_parts(), true).is_err());
        assert_eq!(b.files()[..4], before[..4]);
    }

    #[test]
    fn a_scan_that_saves_during_a_failed_restore_does_not_keep_half_of_it() {
        let mut bad = parse(&collect(&Pc::filled("race-a").data(), 7, &Whose::default(), false).unwrap()).unwrap();
        bad.insert("shop".into(), json!({ "items": "no" }));
        bad["library"]["user"]["steam:1"]["favorite"] = json!(false);
        let b = Pc::filled("race-b");
        let over = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|sc| {
            for _ in 0..2 {
                sc.spawn(|| {
                    while !over.load(std::sync::atomic::Ordering::SeqCst) {
                        let (_, save) = b.store.lock().unwrap().save_later(|s| s.save());
                        std::thread::sleep(std::time::Duration::from_millis(1)); // the disk
                        let _ = save.unwrap().write();
                    }
                });
            }
            let kept = (0..40).all(|_| apply(&b.data(), &bad, &all_parts(), true).is_err() && b.store.lock().unwrap().game("steam:1").unwrap().favorite);
            over.store(true, std::sync::atomic::Ordering::SeqCst);
            assert!(kept);
        });
    }

    #[test]
    fn data_is_not_opened_until_a_cut_off_restore_is_undone() {
        let pc = Pc::filled("recover");
        let (root, before) = (pc.root.clone(), pc.files());
        let files: Vec<&str> = SECTIONS.iter().map(|s| s.file).collect();
        drop(undo::begin(&root, &files).unwrap()); // the process dies
        let lib = root.join("library.json");
        std::fs::remove_file(&lib).unwrap();
        std::fs::create_dir(&lib).unwrap(); // cannot be read or replaced now
        assert!(recover_at_start(&root).is_err());
        std::fs::remove_dir(&lib).unwrap();
        std::fs::write(&lib, "half").unwrap();
        recover_at_start(&root).unwrap();
        assert_eq!(pc.files(), before);
        let (kind, dir) = recovery_notice(&root).unwrap();
        assert!(kind == "undone" && std::fs::read(root.join(dir).join("library.json")).unwrap() == b"half");
        // later starts leave it alone
        std::fs::write(&lib, "later").unwrap();
        recover_at_start(&root).unwrap();
        assert_eq!(std::fs::read(&lib).unwrap(), b"later");
    }

    fn png(w: u32) -> Vec<u8> {
        let mut out = Vec::new();
        let mut e = png::Encoder::new(&mut out, w, 20);
        e.set_color(png::ColorType::Grayscale);
        e.write_header().unwrap().write_image_data(&vec![7u8; w as usize * 20]).unwrap();
        out
    }

    fn look(pc: &Pc, id: &str) -> hex_core::Game {
        pc.store.lock().unwrap().library().games.into_iter().find(|g| g.id == id).unwrap()
    }

    #[test]
    fn names_and_pictures_travel_as_pictures_and_never_as_paths() {
        let set = |pc: &Pc, id: &str, f: EditField, w: u32| {
            pc.store.lock().unwrap().set_user_picture(id, f, &hex_store::prepare_picture(f, &png(w)).unwrap()).unwrap();
        };
        let a = Pc::filled("look-a");
        a.store.lock().unwrap().set_user_title("steam:1", Some("First")).unwrap();
        set(&a, "steam:1", EditField::Hero, 30);
        set(&a, "steam:1", EditField::Logo, 40);
        let bytes = collect(&a.data(), 7, &Whose::default(), false).unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(!text.contains("useart") && !text.contains("hex-test-backup"), "{text}");
        let mut file = parse(&bytes).unwrap();
        // no picture at all, too large, a name that leads out of the folder
        for (id, name, data) in [("steam:7", "x.png", Some(b"<html>".to_vec())), ("steam:8", "y.png", Some(png(17_000))), ("steam:9", "..\\library.json", None)]
        {
            file["looks"]["games"][id] = json!({ "hero": { "file": name }, "n": 90 });
            file["looks"]["pictures"][name] = json!({ "data": data.map(|d| B64.encode(d)) });
        }
        for replace in [false, true] {
            let b = Pc::filled(if replace { "look-r" } else { "look-m" });
            b.store.lock().unwrap().set_user_title("steam:1", Some("Mine")).unwrap();
            b.store.lock().unwrap().set_user_title("steam:2", Some("Second")).unwrap();
            let p = preview(&b.data(), &file).unwrap();
            assert_eq!((p.looks, p.looks_missing), (2, 1));
            apply(&b.data(), &file, &all_parts(), replace).unwrap();
            for _ in 0..2 {
                let (one, two) = (look(&b, "steam:1"), look(&b, "steam:2"));
                assert_eq!((one.title.as_str(), two.title.as_str()), if replace { ("First", "Game 2") } else { ("Mine", "Second") });
                assert_eq!(one.edited, ["title", "hero", "logo"]);
                assert!(one.hero.unwrap().starts_with(b.root.join("useart")));
                assert_eq!(std::fs::read_dir(b.root.join("useart")).unwrap().count(), 2, "nothing from the bad ones");
                b.store.lock().unwrap().reload().unwrap();
            }
        }
    }

    #[test]
    fn an_automatic_backup_counts_on_the_pictures_a_restore_took_away() {
        let a = Pc::filled("look-auto");
        a.store.lock().unwrap().set_user_picture("steam:1", EditField::Cover, &hex_store::prepare_picture(EditField::Cover, &png(30)).unwrap()).unwrap();
        let dir = a.root.join("b");
        let path = write_backup(&a.data(), &dir, 7, &Whose::default(), true).unwrap();
        let auto = parse(&std::fs::read(&path).unwrap()).unwrap();
        assert!(!auto["looks"].to_string().contains("data"));
        let mut empty = auto.clone();
        empty["looks"] = json!({});
        apply(&a.data(), &empty, &all_parts(), true).unwrap();
        sweep_pictures(&a.data(), &dir);
        assert!(look(&a, "steam:1").edited.is_empty());
        assert_eq!(preview(&a.data(), &auto).unwrap().looks_missing, 0);
        apply(&a.data(), &auto, &all_parts(), true).unwrap();
        assert_eq!(look(&a, "steam:1").edited, ["cover"]);
        apply(&a.data(), &empty, &all_parts(), true).unwrap();
        std::fs::remove_file(path).unwrap();
        sweep_pictures(&a.data(), &dir);
        assert_eq!(std::fs::read_dir(a.root.join("useart")).unwrap().count(), 0);
    }

    #[test]
    fn an_automatic_backup_counts_however_many_newer_ones_there_are() {
        let a = Pc::filled("look-many");
        let picture = hex_store::prepare_picture(EditField::Cover, &png(30)).unwrap();
        a.data().lib().unwrap().set_user_picture("steam:1", EditField::Cover, &picture).unwrap();
        let dir = a.root.join("b");
        let auto = write_backup(&a.data(), &dir, 7, &Whose::default(), true).unwrap();
        let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(9 * 86_400);
        std::fs::File::options().write(true).open(&auto).unwrap().set_modified(long_ago).unwrap();
        for i in 0..LIST_MAX {
            std::fs::write(dir.join(format!("hex-backup-{i}.json")), "{}").unwrap();
        }
        a.data().lib().unwrap().reset_user_edit("steam:1", None).unwrap();
        sweep_pictures(&a.data(), &dir);
        assert_eq!(std::fs::read_dir(a.root.join("useart")).unwrap().count(), 1);
        assert!(list_in(&dir).iter().any(|b| b.auto), "and it is still there to be deleted when it is too old");
    }

    #[test]
    fn a_replaced_or_reset_picture_stays_while_an_automatic_backup_names_it() {
        let a = Pc::filled("look-kept");
        let (dir, art) = (a.root.join("b"), a.root.join("useart"));
        let set = |w| a.data().lib().unwrap().set_user_picture("steam:1", EditField::Cover, &hex_store::prepare_picture(EditField::Cover, &png(w)).unwrap());
        let count = || std::fs::read_dir(&art).unwrap().count();
        // what the app does once a second
        let tick = || {
            if a.data().lib().unwrap().take_unused_art() {
                sweep_pictures(&a.data(), &dir);
            }
        };
        set(30).unwrap();
        set(31).unwrap();
        tick();
        assert_eq!(count(), 1, "nothing counts on the first one");
        let cover = look(&a, "steam:1").cover;
        let path = write_backup(&a.data(), &dir, 7, &Whose::default(), true).unwrap();
        set(32).unwrap();
        tick();
        a.data().lib().unwrap().reset_user_edit("steam:1", None).unwrap();
        tick();
        assert_eq!(count(), 1, "the one of the backup");
        apply(&a.data(), &parse(&std::fs::read(&path).unwrap()).unwrap(), &all_parts(), true).unwrap();
        assert_eq!(look(&a, "steam:1").cover, cover);
        a.data().lib().unwrap().reset_user_edit("steam:1", None).unwrap();
        // a damaged backup is no reason to keep anything
        std::fs::write(&path, "{").unwrap();
        tick();
        assert_eq!(count(), 0);
    }

    #[test]
    fn remembered_folders_come_back_only_where_they_exist() {
        let a = Pc::filled("dirs");
        let games = a.root.join("Games");
        std::fs::create_dir_all(&games).unwrap();
        let list = json!({ "folders": [{ "path": games, "lastScan": 5, "offered": ["x"] }, { "path": a.root.join("gone"), "lastScan": 5 }] });
        std::fs::write(a.root.join("gamefolders.json"), list.to_string()).unwrap();
        let file = parse(&collect(&a.data(), 7, &Whose::default(), false).unwrap()).unwrap();
        assert!(!file["folders"].to_string().contains("offered"));
        let b = Pc::new("dirs-b");
        apply(&b.data(), &file, &all_parts(), false).unwrap();
        assert_eq!(folders_file(&b.data()).unwrap()["folders"], json!([{ "path": games }]));
        apply(&a.data(), &file, &all_parts(), false).unwrap();
        assert_eq!(folders_file(&a.data()).unwrap()["folders"], list["folders"], "adding changes nothing that is here");
    }

    #[test]
    fn what_happens_now_is_neither_saved_nor_brought_back() {
        let a = Pc::filled("now");
        let open = json!({ "open": { "steam:1": { "start": 5000, "secs": 77 } }, "unsaved": [] }).to_string();
        let queue = json!({ "queue": [{ "id": "steam:99" }] }).to_string();
        let live = [("open-sessions.json", &open), ("downloads.json", &queue), ("downloads-journal.json", &queue)];
        for (f, text) in live {
            std::fs::write(a.root.join(f), text).unwrap();
        }
        let mut file = parse(&collect(&a.data(), 7, &Whose::default(), false).unwrap()).unwrap();
        let text = Value::Object(file.clone()).to_string();
        assert!(!text.contains("5000") && !text.contains("steam:99"));
        // a file that claims to have them
        for k in ["openSessions", "open", "downloads", "queue"] {
            file.insert(k.into(), json!({ "steam:1": { "start": 1, "secs": 1 } }));
        }
        file["library"]["openSessions"] = json!({ "steam:1": { "start": 1, "secs": 1 } });
        assert_eq!(preview(&a.data(), &file).unwrap().unknown, 4);
        apply(&a.data(), &file, &all_parts(), true).unwrap();
        for (f, text) in live {
            assert_eq!(&std::fs::read_to_string(a.root.join(f)).unwrap(), text, "a running game and a running download go on");
        }
        assert!(a.store.lock().unwrap().library_value().unwrap().get("openSessions").is_none());
        // the interrupted session is this PC's own: it is counted once at the next start, on top of what was restored
        let b = Pc::open(a.root.clone());
        let mut s = b.store.lock().unwrap();
        hex_store::playlog::OpenSessions::new(&a.root).recover(&mut s).unwrap();
        assert_eq!(s.library_value().unwrap()["user"]["steam:1"]["playtimeSecs"], 3677);
    }

    /// Which games have their saves copied or carried is for the folders of this PC: it is in no backup file, and none changes it.
    #[test]
    fn the_choices_about_saves_stay_on_this_pc() {
        let a = Pc::filled("saves");
        std::fs::create_dir_all(a.root.join("save-backups")).unwrap();
        let files = [
            ("save-backups/config.json", r#"{"autoAll":true,"games":{"steam:1":{"auto":false}}}"#),
            ("save-travel.json", r#"{"all":true,"games":{"steam:1":{"on":false}}}"#),
        ];
        for (f, text) in files {
            std::fs::write(a.root.join(f), text).unwrap();
        }
        let mut file = parse(&collect(&a.data(), 7, &Whose::default(), false).unwrap()).unwrap();
        let text = Value::Object(file.clone()).to_string();
        assert!(!text.contains("autoAll") && !text.contains("save-travel"));
        file.insert("saves".into(), json!({ "autoAll": false })); // a file that claims to know
        apply(&a.data(), &file, &all_parts(), true).unwrap();
        for (f, text) in files {
            assert_eq!(std::fs::read_to_string(a.root.join(f)).unwrap(), text);
        }
    }

    #[test]
    fn only_the_chosen_parts_are_touched() {
        let a = Pc::filled("parts-a");
        let file = parse(&collect(&a.data(), 7, &Whose::default(), false).unwrap()).unwrap();
        let b = Pc::new("parts-b");
        apply(&b.data(), &file, &["wishlist".to_string()], true).unwrap();
        assert_eq!(b.shop.export_backup().items.len(), 1);
        let s = b.store.lock().unwrap();
        assert!(s.collections().is_empty() && s.settings().theme == "dark" && b.launch.all().is_empty());
    }

    #[test]
    fn files_of_older_and_newer_versions() {
        // 0.4.9 wrote this: no format, no checksum, no library
        let old = json!({ "app": "hex-launcher", "version": "0.4.9", "createdAt": 5, "settings": { "theme": "black", "language": "en" },
            "shop": { "items": [{ "key": "steam:10", "title": "W" }], "ignored": [] }, "display": { "steam:1": { "hdr": true, "mode": null } } });
        let file = parse(serde_json::to_string_pretty(&old).unwrap().as_bytes()).unwrap();
        let b = Pc::filled("old");
        let p = preview(&b.data(), &file).unwrap();
        assert_eq!((p.parts.clone(), p.library.is_none()), (vec!["settings", "wishlist", "options"], true));
        apply(&b.data(), &file, &all_parts(), true).unwrap();
        assert!(b.store.lock().unwrap().game("steam:1").unwrap().favorite, "no library in the file: the library stays");

        // a newer version: unknown parts and values are left alone
        let mut new = parse(&collect(&b.data(), 7, &Whose::default(), false).unwrap()).unwrap();
        new.insert("format".into(), 9.into());
        new.insert("dreams".into(), json!({ "x": 1 }));
        new["settings"]["sort"] = "byMood".into();
        new["settings"]["accent"] = "grey".into();
        let file = parse(&sealed::seal(new.clone()).unwrap()).unwrap();
        assert_eq!(preview(&b.data(), &file).unwrap().unknown, 1);
        apply(&b.data(), &file, &all_parts(), false).unwrap();
        assert_eq!(b.store.lock().unwrap().settings().accent, "grey");
        new.insert("minFormat".into(), 9.into());
        assert_eq!(parse(&sealed::seal(new).unwrap()).unwrap_err(), "newer");
    }

    /// Whole files as 0.3.0 (the first with backups) and 0.4.9 wrote them, both ways to restore, on a PC that is in use.
    #[test]
    fn real_files_of_released_versions_restore() {
        for (v, bytes) in [
            ("0.3.0", include_bytes!("../tests/fixtures/backups/hex-backup-0.3.0.json").as_slice()),
            ("0.4.9", include_bytes!("../tests/fixtures/backups/hex-backup-0.4.9.json").as_slice()),
        ] {
            let file = parse(bytes).unwrap();
            for replace in [false, true] {
                let pc = Pc::filled(&format!("real-{v}-{replace}"));
                let p = preview(&pc.data(), &file).unwrap();
                assert_eq!((p.parts.clone(), p.unknown), (vec!["settings", "wishlist", "options"], 0), "{v}");
                apply(&pc.data(), &file, &all_parts(), replace).unwrap();
                let pc = Pc::open(pc.root.clone());
                let st = pc.store.lock().unwrap();
                let s = st.settings();
                assert_eq!((s.theme.as_str(), s.accent.as_str(), s.vibration.as_str(), s.cover_size, s.ui_scale), ("black", "grey", "strong", 260, 120), "{v}");
                assert_eq!((s.home_rows.len(), s.home_rows[1].on, s.disabled_sources.clone()), (3, false, vec![Source::Riot]), "{v}");
                // what those versions did not have stays as it is here
                assert_eq!((s.text_size.as_str(), s.home_pins.len(), s.setup_done, s.wallpaper.is_none()), ("large", 1, true, true), "{v}");
                assert!(st.game("steam:1").unwrap().favorite, "{v}");
                drop(st);
                let shop = pc.shop.export_backup();
                let w = shop.items.iter().find(|i| i.key == "steam:99").unwrap();
                assert_eq!((w.title.as_str(), w.target.as_ref().map(|t| t.minor)), ("Wanted", Some(19900)), "{v}");
                assert!(shop.ignored.contains(&"steam:66".to_string()) && shop.settings.unwrap().region == "KZ", "{v}");
                assert!(pc.display.all().contains_key("steam:10"), "{v}");
            }
        }
    }

    /// 0.4.9 refuses the whole file for one launcher it does not know.
    #[test]
    fn settings_in_a_backup_name_no_launcher_that_0_4_9_does_not_know() {
        let (a, b) = (Pc::filled("later-a"), Pc::filled("later-b"));
        let off = vec![Source::Epic, Source::Xbox];
        {
            let mut s = a.store.lock().unwrap();
            let cfg = Settings { disabled_sources: off.clone(), launcher: Some(Source::Itch), ..s.settings() };
            s.set_settings(cfg).unwrap();
        }
        let file = parse(&collect(&a.data(), 7, &Whose::default(), false).unwrap()).unwrap();
        assert_eq!((&file["settings"]["disabledLaunchers"], &file["settings"]["launcher"]), (&json!(["epic"]), &Value::Null));
        apply(&b.data(), &file, &all_parts(), false).unwrap();
        let s = b.store.lock().unwrap().settings();
        assert_eq!((s.disabled_sources, s.launcher, s.extra.is_empty()), (off, Some(Source::Itch), true));
    }

    #[test]
    fn damaged_and_foreign_files_are_refused() {
        let a = Pc::filled("damage");
        let bytes = collect(&a.data(), 7, &Whose::default(), false).unwrap();
        for n in [0, 1, bytes.len() / 2, bytes.len() - 1] {
            assert_eq!(parse(&bytes[..n]).unwrap_err(), "damaged");
        }
        let text = String::from_utf8(bytes).unwrap();
        assert_eq!(parse(text.replace("3600", "9600").as_bytes()).unwrap_err(), "damaged");
        let no_sum = text[..text.rfind(",\"sha256\"").unwrap()].to_string() + "}";
        assert_eq!(parse(no_sum.as_bytes()).unwrap_err(), "damaged", "a file of this version always has a checksum");
        for foreign in [r#"{"app":"other","settings":{}}"#, "{}", "[]", r#"{"app":"hex-launcher","kind":"hex-sync","library":{}}"#] {
            assert_eq!(parse(foreign.as_bytes()).unwrap_err(), "notOurs");
        }
    }

    #[test]
    fn a_backup_says_whose_it_is() {
        let a = Pc::filled("tag");
        let from = Whose { name: "Аня".into(), tag: "ab12".into() };
        let file = parse(&collect(&a.data(), 7, &from, false).unwrap()).unwrap();
        assert_eq!((file[TAG].as_str(), file["profile"].as_str()), (Some("ab12"), Some("Аня")));
        assert_eq!(preview(&a.data(), &file).unwrap().unknown, 0, "nothing a newer version wrote");
        assert!(!parse(&collect(&a.data(), 7, &Whose::default(), false).unwrap()).unwrap().contains_key(TAG));
    }

    #[test]
    fn only_old_weekly_backups_of_this_computer_go() {
        let n = |day: u32, dev: &str| format!("{AUTO}202612{day:02}-101500-{dev}.json");
        let mut all: Vec<String> = (1..9).map(|d| n(d, "aaaaaaaa")).collect();
        all.extend([n(1, "bbbbbbbb"), format!("{AUTO}20260101-101500.json"), "hex-backup-20260101-101500.json".into()]);
        let gone = old_weekly(all, "-aaaaaaaa.json", &n(8, "aaaaaaaa"));
        assert_eq!(gone, [n(3, "aaaaaaaa"), n(2, "aaaaaaaa"), n(1, "aaaaaaaa")]);
    }

    #[test]
    fn names_and_list() {
        assert!(valid_name("hex-backup-20261212-101500.json") && valid_name("hex-backup-auto-20261212-101500.json"));
        for bad in ["../hex-backup-1.json", "hex-backup-1.json\\..\\x", "other.json", "hex-backup-1.txt", "hex-backup-/x.json", "C:\\hex-backup-1.json", ""] {
            assert!(!valid_name(bad), "{bad}");
        }
        let a = Pc::filled("list");
        let dir = a.root.join("b");
        let one = write_backup(&a.data(), &dir, 5, &Whose::default(), false).unwrap();
        let two = write_backup(&a.data(), &dir, 5, &Whose::default(), false).unwrap();
        write_backup(&a.data(), &dir, 5, &Whose::default(), true).unwrap();
        assert_ne!(one, two, "a backup never overwrites another");
        std::fs::write(dir.join("notes.txt"), "x").unwrap();
        let l = list_in(&dir);
        assert_eq!((l.len(), l.iter().filter(|b| b.auto).count()), (3, 1));
    }

    #[test]
    fn machine_specific_settings_stay() {
        let cur = Settings { autostart: true, wallpaper: Some("C:\\w\\a.png".into()), setup_done: true, ..Default::default() };
        let theirs = Settings { theme: "black".into(), ui_scale: 120, wallpaper: Some("D:\\x.png".into()), ..Default::default() };
        let m = merge_settings(&cur, &serde_json::to_value(portable_settings(theirs)).unwrap());
        assert_eq!((m.theme.as_str(), m.ui_scale, m.autostart, m.setup_done), ("black", 120, true, true));
        assert_eq!(m.wallpaper.as_deref(), Some("C:\\w\\a.png"));
        let bogus = merge_settings(&cur, &json!({ "theme": "x", "uiScale": 9999, "language": 5 }));
        assert_eq!((bogus.theme.as_str(), bogus.ui_scale, bogus.language.as_str()), ("dark", Settings::UI_SCALE_MAX, "auto"));
    }
}
