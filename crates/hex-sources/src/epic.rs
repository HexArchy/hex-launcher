//! Epic Games adapter: read-only. Installed games come from `%ProgramData%\Epic\EpicGamesLauncher\Data\Manifests\*.item`
//! (the classic launcher) and from the per-user launcher (installed under `%LocalAppData%\Epic Games\Launcher`), which keeps
//! its installs in `installations.jsonl` of its data folder (`HKCU\Software\Epic Games\EpicGamesLauncher\AppDataPath`, by
//! default `%LocalAppData%\com.epicgames.eglv2`; names from `cache\<environment>\catalog-cache.json` there); owned titles from the classic launcher's catalog cache
//! (`Data\Catalog\catcache.bin`) when it exists. Launching goes through the `com.epicgames.launcher://` protocol; nothing is
//! executed here.

use crate::reg;
use crate::report;
use crate::util::{exe_from_command, in_reach, is_away, program_data, read_text, win_path};
use base64::Engine;
use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use serde::de::IgnoredAny;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

#[derive(Debug, Default, Clone)]
pub struct EpicSource {
    /// Test/diagnostic override of `%ProgramData%\Epic`.
    data_root: Option<PathBuf>,
    /// Test/diagnostic override of the per-user launcher's data folder (with `data_root` set and this unset: none).
    user_root: Option<PathBuf>,
}

impl EpicSource {
    pub fn new() -> Self {
        Self { data_root: None, user_root: None }
    }
    pub fn with_data_root(p: impl Into<PathBuf>) -> Self {
        Self { data_root: Some(p.into()), user_root: None }
    }
    pub fn with_roots(data: impl Into<PathBuf>, user: impl Into<PathBuf>) -> Self {
        Self { data_root: Some(data.into()), user_root: Some(user.into()) }
    }
    /// The per-user launcher's data folder (Windows only).
    fn user_data(&self) -> Option<PathBuf> {
        if self.data_root.is_some() {
            return self.user_root.clone();
        }
        user_data_root()
    }
    /// Windows: `%ProgramData%\Epic\EpicGamesLauncher\Data`; macOS: the same folder under Application Support; Linux has no Epic client.
    fn data(&self) -> Option<PathBuf> {
        let dirs = self.data_dirs();
        dirs.iter().find(|d| d.join("Manifests").is_dir()).or(dirs.first()).cloned()
    }
    /// Every place the classic launcher's `Data` folder can be: the default under `%ProgramData%`, and where the registry says it
    /// is (`AppDataPath` of the launcher's machine key, the overlay's `ModSdkMetadataDir`; a moved or portable launcher).
    fn data_dirs(&self) -> Vec<PathBuf> {
        if let Some(d) = &self.data_root {
            return vec![d.clone()];
        }
        let mut v: Vec<PathBuf> = Vec::new();
        if cfg!(windows) {
            const KEYS: [(reg::Hive, &str, &str); 4] = [
                (reg::Hive::Lm, r"SOFTWARE\WOW6432Node\Epic Games\EpicGamesLauncher", "AppDataPath"),
                (reg::Hive::Lm, r"SOFTWARE\Epic Games\EpicGamesLauncher", "AppDataPath"),
                (reg::Hive::Cu, r"Software\Epic Games\EpicGamesLauncher", "AppDataPath"),
                (reg::Hive::Cu, r"Software\Epic Games\EOS", "ModSdkMetadataDir"),
            ];
            for (hive, key, value) in KEYS {
                let got = reg::string(hive, key, value);
                report::key("registry", &format!(r"{}\{key}\{value}", if hive == reg::Hive::Lm { "HKLM" } else { "HKCU" }), got.is_some());
                let Some(p) = got.map(|s| win_path(&s)) else { continue };
                // ModSdkMetadataDir names the Manifests folder itself; AppDataPath its parent (or the per-user launcher's folder)
                let p = if p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("Manifests")) { p.parent().map(Path::to_path_buf).unwrap_or(p) } else { p };
                if p.join("Manifests").is_dir() {
                    v.push(p);
                }
            }
        }
        v.extend(program_data().map(|p| p.join("Epic").join("EpicGamesLauncher").join("Data")));
        v.extend(crate::util::unix_store_root(hex_platform::StoreId::Epic));
        let mut seen = std::collections::BTreeSet::new();
        v.retain(|p| seen.insert(p.to_string_lossy().to_lowercase()));
        v
    }
    /// `%ProgramData%\Epic\UnrealEngineLauncher\LauncherInstalled.dat` (tests: `LauncherInstalled.dat` inside the data override).
    fn installed_dat(&self) -> Option<PathBuf> {
        match &self.data_root {
            Some(d) => Some(d.join("LauncherInstalled.dat")),
            None => program_data().map(|p| p.join("Epic").join("UnrealEngineLauncher").join("LauncherInstalled.dat")),
        }
    }
    /// What the download service looks at: the `.item` folder and `LauncherInstalled.dat` of the classic launcher, the data folder
    /// of the per-user one. Only those that exist.
    pub fn state_files(&self) -> (Option<PathBuf>, Option<PathBuf>, Option<PathBuf>) {
        (self.data().map(|d| d.join("Manifests")).filter(|p| p.is_dir()), self.installed_dat().filter(|p| p.is_file()), self.user_data())
    }
    pub fn exe() -> Option<PathBuf> {
        let from_handler = reg::protocol_command("com.epicgames.launcher").and_then(|c| exe_from_command(&c));
        let tail = ["Epic Games", "Launcher", "Portal", "Binaries"];
        let mut defaults: Vec<PathBuf> = Vec::new();
        for pf in [crate::util::program_files_x86(), crate::util::program_files()].into_iter().flatten() {
            for arch in ["Win64", "Win32"] {
                defaults.push(tail.iter().fold(pf.clone(), |p, t| p.join(t)).join(arch).join("EpicGamesLauncher.exe"));
            }
        }
        from_handler.into_iter().chain(defaults).find(|p| p.is_file())
    }
}

/// Why a manifest is not a game of its own (`None`: it is one). Same rules as Playnite's Epic library: add-ons that cannot be
/// started, engine plugins and engines are skipped; a manifest without categories is a game.
fn not_a_game(v: &Value, app: &str) -> Option<&'static str> {
    let low = |k: &str| -> Vec<String> {
        v.get(k).and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|c| c.as_str().map(str::to_lowercase)).collect()).unwrap_or_default()
    };
    let cats = low("AppCategories");
    let launchable = cats.iter().any(|c| c == "addons/launchable");
    if app.starts_with("UE_") || cats.iter().any(|c| c == "engines" || c.starts_with("engines/")) {
        return Some("engine");
    }
    if cats.iter().any(|c| c == "plugins" || c.starts_with("plugins/"))
        || low("CompatibleApps").iter().any(|c| c.starts_with("ue_"))
        || v.get("TechnicalType").and_then(|x| x.as_str()).is_some_and(|t| t.to_lowercase().contains("plugins"))
    {
        return Some("engine plugin");
    }
    if !launchable && cats.iter().any(|c| c == "addons" || c.starts_with("addons/")) {
        return Some("DLC / add-on");
    }
    if let Some(main) = v.get("MainGameAppName").and_then(|x| x.as_str()) {
        if !launchable && !main.is_empty() && main != app {
            return Some("DLC of another game");
        }
    }
    None
}

/// The folder is there with something in it. An uninstall that stopped half way leaves an empty folder, or only Epic's own `.egstore`.
fn holds_game(dir: &Path) -> bool {
    !is_away(dir) && std::fs::read_dir(dir).is_ok_and(|mut d| d.any(|e| e.map_or(true, |e| !e.file_name().eq_ignore_ascii_case(".egstore"))))
}

/// What Epic's record says holds as long as nobody can look.
fn installed_in(dir: &Path) -> bool {
    is_away(dir) || holds_game(dir)
}

/// One `.item` manifest -> a game, or why it is not one (DLC, engine, malformed file). A manifest whose folder is missing or
/// whose install is incomplete is a known, not installed game.
pub fn classify_item(text: &str) -> Result<ScannedGame, String> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}').trim()).map_err(|e| format!("not JSON: {e}"))?;
    let app = v.get("AppName").and_then(|x| x.as_str()).filter(|s| !s.is_empty()).ok_or("no AppName")?.to_string();
    if let Some(why) = not_a_game(&v, &app) {
        return Err(why.to_string());
    }
    let loc = v.get("InstallLocation").and_then(|x| x.as_str()).filter(|s| !s.trim().is_empty()).map(win_path);
    // Playnite's fallback for a manifest without a name: the install folder's name
    let title = v
        .get("DisplayName")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| loc.as_ref().and_then(|l| l.file_name()).map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| app.clone());
    let mut g = ScannedGame::new(Source::Epic, app, title, false);
    let incomplete = v.get("bIsIncompleteInstall").and_then(Value::as_bool).unwrap_or(false);
    if let Some(loc) = loc.filter(|l| installed_in(l) && !incomplete) {
        g.installed = true;
        g.install_dir = Some(loc);
        g.size_bytes = v.get("InstallSize").and_then(Value::as_u64).filter(|&n| n > 0);
    }
    g.exe_hint =
        v.get("LaunchExecutable").and_then(|x| x.as_str()).filter(|s| !s.is_empty()).map(|s| if cfg!(windows) { s.replace('/', "\\") } else { s.to_string() });
    Ok(g)
}

/// Why a game read from a manifest is not installed (for the detection report).
fn not_installed_reason(text: &str) -> &'static str {
    let v = json(text);
    let incomplete = v.as_ref().and_then(|v| v.get("bIsIncompleteInstall")?.as_bool()).unwrap_or(false);
    let has_loc = v.as_ref().and_then(|v| v.get("InstallLocation")?.as_str().map(|s| !s.trim().is_empty())).unwrap_or(false);
    if incomplete {
        "incomplete install"
    } else if has_loc {
        "install folder missing"
    } else {
        "no install folder in the manifest"
    }
}

/// One install of the classic launcher's `LauncherInstalled.dat` (`%ProgramData%\Epic\UnrealEngineLauncher`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatInstall {
    pub app: String,
    pub dir: String,
}

/// `{"InstallationList":[{"InstallLocation":..,"AppName":..,"ArtifactId":..,"NamespaceId":..,"ItemId":..}]}`.
pub fn parse_launcher_installed(text: &str) -> Vec<DatInstall> {
    let Some(v) = json(text) else { return Vec::new() };
    let Some(list) = v.get("InstallationList").and_then(|x| x.as_array()) else { return Vec::new() };
    list.iter()
        .filter_map(|e| {
            let s = |k: &str| e.get(k).and_then(|x| x.as_str()).map(str::trim).filter(|x| !x.is_empty()).map(str::to_string);
            Some(DatInstall { app: s("AppName").or_else(|| s("ArtifactId"))?, dir: s("InstallLocation")? })
        })
        .collect()
}

/// Owned games from the decoded catalog cache JSON (array of catalog items).
pub fn parse_catalog(json: &str) -> Vec<ScannedGame> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(json) else { return Vec::new() };
    let mut out = Vec::new();
    for it in items {
        let Some(title) = it.get("title").and_then(|x| x.as_str()) else { continue };
        let Some(app) = it.pointer("/releaseInfo/0/appId").and_then(|x| x.as_str()) else { continue };
        if it.get("mainGameItem").is_some_and(|m| !m.is_null()) {
            continue; // DLC
        }
        let cats: Vec<String> = it
            .get("categories")
            .and_then(|x| x.as_array())
            .map(|a| a.iter().filter_map(|c| c.get("path").and_then(|p| p.as_str()).map(str::to_lowercase)).collect())
            .unwrap_or_default();
        if !cats.iter().any(|c| c == "games" || c.starts_with("games/")) {
            continue;
        }
        if cats.iter().any(|c| c.starts_with("addons") || c.starts_with("digitalextras") || c.starts_with("editors")) {
            continue;
        }
        out.push(ScannedGame::new(Source::Epic, app, title, false));
    }
    out
}

/// `catcache.bin` is base64 of the JSON array.
pub fn decode_catcache(raw: &[u8]) -> Option<String> {
    let text: String = String::from_utf8_lossy(raw).chars().filter(|c| !c.is_whitespace()).collect();
    let bytes = base64::engine::general_purpose::STANDARD.decode(text.as_bytes()).ok()?;
    String::from_utf8(bytes).ok()
}

/// One install of the per-user launcher (the last line of its id in `installations.jsonl`). Texts it lacks are empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserInstall {
    pub id: String,
    pub app: String,
    pub namespace: String,
    pub item: String,
    pub dir: String,
    pub exe: Option<String>,
    /// The install this one belongs to: it is an add-on.
    pub parent: Option<String>,
    /// From Fab, Epic's shop for makers of games.
    pub fab: bool,
    /// `false`: being installed or updated, see [`UserInstall::updating`].
    pub complete: bool,
    /// The version an update waits for.
    pub pending: Option<String>,
    pub written_at: String,
    /// The folder in the last line that said `complete`.
    was_in: Option<String>,
}

impl UserInstall {
    /// Why this is no game of its own. Not even with a program: the launcher itself says that it belongs to another install.
    fn not_a_game(&self) -> Option<&'static str> {
        if self.parent.is_some() {
            return Some("DLC / add-on (per-user launcher)");
        }
        self.fab.then_some("Fab content")
    }

    /// An installed game the launcher works on. The log says `complete: false` then as it does for a first install, so three things have
    /// to agree: it was complete in this folder before, the folder still holds a game, and the program it starts by is there. On a drive
    /// that is not connected the log is all there is.
    pub fn updating(&self) -> bool {
        if self.complete || self.was_in.as_deref().is_none_or(|d| place(d) != place(&self.dir)) {
            return false;
        }
        let dir = win_path(&self.dir);
        let exe = || self.exe.as_deref().is_none_or(|e| inside(&dir, e).is_some_and(|p| p.is_file()));
        is_away(&dir) || holds_game(&dir) && exe()
    }
}

/// A folder for comparing: Epic writes the same one with either slash and in different case.
fn place(p: &str) -> String {
    p.trim().replace('\\', "/").trim_end_matches('/').to_lowercase()
}

/// A program the launcher names by its path below the game's folder; `None` for a path that leaves it.
fn inside(dir: &Path, rel: &str) -> Option<PathBuf> {
    let rel = rel.replace('\\', "/");
    let parts = rel.split('/').filter(|p| !p.is_empty() && *p != ".");
    parts.into_iter().try_fold(dir.to_path_buf(), |d, p| (p != ".." && !p.contains(':')).then(|| d.join(p)))
}

/// `%LocalAppData%\com.epicgames.eglv2` (or where the launcher's registry value points). `None` off Windows.
pub fn user_data_root() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    // the value may also name the classic launcher's Data folder (no installations.jsonl there): then the default place is tried
    let from_reg = reg::string(reg::Hive::Cu, r"Software\Epic Games\EpicGamesLauncher", "AppDataPath").map(|s| win_path(&s));
    let default = std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("com.epicgames.eglv2"));
    let cands: Vec<PathBuf> = from_reg.into_iter().chain(default).filter(|p| p.is_dir()).collect();
    cands.iter().find(|p| p.join("installations.jsonl").is_file()).or(cands.first()).cloned()
}

fn json(text: &str) -> Option<Value> {
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

/// `installations.jsonl` as it stands now.
#[derive(Debug, Clone, Default)]
pub struct InstallLog {
    pub header_version: Option<u64>,
    /// In the order of their last lines.
    pub installs: Vec<UserInstall>,
}

/// The file is a log: a header line, then one line per write of an install. The last line of an install wins, and one that says
/// `deleted` or `removed` ends it whatever else it holds. A line without an id, or one cut off while it was written, says nothing.
pub fn read_log(text: &str) -> InstallLog {
    let mut log = InstallLog::default();
    for v in text.lines().map(str::trim).filter(|l| !l.is_empty()).filter_map(json) {
        let s = |k: &str| v.get(k).and_then(Value::as_str).filter(|x| !x.is_empty()).map(str::to_string);
        let is = |k: &str| v.get(k).and_then(Value::as_bool);
        let Some(id) = s("installationId") else {
            log.header_version = log.header_version.or_else(|| v.get("version")?.as_u64());
            continue;
        };
        let old = log.installs.iter().position(|i| i.id == id).map(|at| log.installs.remove(at));
        if is("deleted") == Some(true) || is("removed") == Some(true) {
            continue;
        }
        let (dir, complete) = (s("dir"), is("complete") != Some(false));
        log.installs.push(UserInstall {
            id,
            app: s("artifactId").unwrap_or_default(),
            namespace: s("namespace").unwrap_or_default(),
            item: s("itemId").unwrap_or_default(),
            exe: s("launchExecutable"),
            parent: s("parentInstallationId"),
            fab: is("isFab") == Some(true),
            complete,
            pending: s("pendingVersion"),
            written_at: s("writtenAt").unwrap_or_default(),
            was_in: if complete { dir.clone() } else { old.and_then(|o| o.was_in) },
            dir: dir.unwrap_or_default(),
        });
    }
    log
}

impl InstallLog {
    /// The games among the records `keep` lets through. Of two records of one game the one written last (their times are ISO texts).
    pub fn games(&self, keep: impl Fn(&UserInstall) -> bool) -> Vec<&UserInstall> {
        let mut out: Vec<&UserInstall> = Vec::new();
        for i in self.installs.iter().filter(|i| i.not_a_game().is_none() && !i.app.is_empty() && keep(i)) {
            match out.iter_mut().find(|o| (&o.namespace, &o.item, &o.app) == (&i.namespace, &i.item, &i.app)) {
                Some(o) if i.written_at >= o.written_at => *o = i,
                Some(_) => {}
                None => out.push(i),
            }
        }
        out
    }

    /// The installed games. One that is being updated is still one.
    pub fn installed(&self) -> Vec<&UserInstall> {
        self.games(|i| !i.dir.is_empty() && (i.complete || i.updating()))
    }
}

/// One item of the per-user launcher's catalogue.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CatItem {
    title: Option<String>,
    addon: bool,
}
type CatFile = BTreeMap<String, CatItem>;

/// Larger files of the launcher are left alone, and so are folders beyond this many.
const CATALOG_MAX: u64 = 32 * 1024 * 1024;
const CATALOG_FOLDERS: usize = 8;

/// `{"items":{"<item id>":{"item":{"title":..,"mainGameItem":..}}}}`; `None`: something else.
fn parse_user_catalog(bytes: &[u8]) -> Option<CatFile> {
    // a value of another kind than expected is skipped, not the end of the file
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Loose<T> {
        Is(T),
        Other(IgnoredAny),
    }
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Main {
        Id(String),
        Item(BTreeMap<String, IgnoredAny>),
        Other(IgnoredAny),
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Item {
        title: Option<Loose<String>>,
        main_game_item: Option<Main>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Entry {
        item: Option<Item>,
        main_game_item: Option<Main>,
    }
    #[derive(Deserialize)]
    struct File {
        items: BTreeMap<String, Entry>,
    }
    let names_one = |m: &Option<Main>| match m {
        Some(Main::Id(s)) => !s.is_empty(),
        Some(Main::Item(m)) => !m.is_empty(),
        Some(Main::Other(_)) | None => false,
    };
    let clean = |t: Loose<String>| match t {
        Loose::Is(s) => Some(s.trim().to_string()).filter(|s| (1..=300).contains(&s.chars().count()) && !s.chars().any(char::is_control)),
        Loose::Other(_) => None,
    };
    let file: File = serde_json::from_slice(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes)).ok()?;
    let one = |e: Entry| {
        let beside = names_one(&e.main_game_item);
        let (title, within) = e.item.map_or((None, false), |i| (i.title.and_then(clean), names_one(&i.main_game_item)));
        CatItem { title, addon: beside || within }
    };
    Some(file.items.into_iter().map(|(id, e)| (id, one(e))).collect())
}

/// The per-user launcher's catalogue, `cache\<environment>\catalog-cache.json`: the names of its games. A file is read again only when
/// it changed. The later file counts more, so `prod` stands last.
fn user_catalog(root: &Path) -> Vec<Arc<CatFile>> {
    const NAME: &str = "catalog-cache.json";
    type Seen = BTreeMap<PathBuf, (SystemTime, u64, Option<Arc<CatFile>>)>;
    static SEEN: Mutex<Seen> = Mutex::new(BTreeMap::new());
    let dirs = std::fs::read_dir(root.join("cache")).into_iter().flatten().flatten();
    let mut files: Vec<(bool, PathBuf)> =
        dirs.map(|e| (e.file_name().eq_ignore_ascii_case("prod"), e.path().join(NAME))).filter(|(_, p)| p.is_file()).collect();
    files.sort();
    files.drain(..files.len().saturating_sub(CATALOG_FOLDERS));
    let mut out = Vec::new();
    for (_, p) in files {
        report::path("per-user launcher catalogue", &p);
        let Some((at, len)) = std::fs::metadata(&p).ok().and_then(|m| Some((m.modified().ok()?, m.len()))) else { continue };
        if len > CATALOG_MAX {
            report::problem(NAME, "too large");
            continue;
        }
        let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
        let known = seen.get(&p).filter(|(t, n, _)| (*t, *n) == (at, len)).map(|s| s.2.clone());
        let read = match known {
            Some(k) => k,
            None => match std::fs::read(&p) {
                Ok(b) => {
                    let read = parse_user_catalog(&b).map(Arc::new);
                    seen.insert(p, (at, len, read.clone()));
                    read
                }
                Err(e) => {
                    report::unreadable(NAME, &e);
                    continue;
                }
            },
        };
        match read {
            Some(c) => out.push(c),
            None => report::problem(NAME, "unknown format"),
        }
    }
    out
}

/// What the launcher's copy of a classic manifest (`import-scan\v1-items\*.item`) says about an app.
#[derive(Default)]
struct ItemCopy {
    title: Option<String>,
    size: Option<u64>,
    exe: Option<String>,
}

/// The installs of the per-user launcher as games. Titles come from its catalogue, else like the sizes from its copy of the classic
/// manifests; both also say what is an add-on. A game without a title has an empty one: `scan` looks further.
/// With them the ids that are no games: the classic launcher's list may name them too.
fn scan_user_data(root: &Path) -> Result<(Vec<ScannedGame>, Vec<String>), SourceError> {
    let file = root.join("installations.jsonl");
    if !report::path("per-user launcher installs", &file) {
        return Ok(Default::default());
    }
    let text = match read_text(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Default::default()),
        Err(e) => {
            report::unreadable("installations.jsonl", &e);
            return Err(e.into());
        }
    };
    let bad = text.lines().map(str::trim).filter(|l| !l.is_empty() && json(l).is_none()).count();
    report::not_understood("installations.jsonl (lines)", bad, text.lines().count());
    let lines = text.lines().filter(|l| l.contains("\"installationId\"")).count();
    report::read(lines);
    let mut meta: BTreeMap<String, ItemCopy> = BTreeMap::new();
    let mut skip: Vec<String> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(root.join("import-scan").join("v1-items")) {
        for e in rd.flatten().filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("item"))) {
            let Ok(t) = read_text(&e.path()) else { continue };
            let v = json(&t);
            match classify_item(&t) {
                Ok(g) => {
                    let title = v.as_ref().and_then(|v| v.get("DisplayName")?.as_str()).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
                    // the size of the copy, whatever its folder says (the install itself is checked below)
                    let size = v.as_ref().and_then(|v| v.get("InstallSize")?.as_u64()).filter(|&n| n > 0);
                    meta.insert(g.native_id, ItemCopy { title, size, exe: g.exe_hint });
                }
                // DLC, engines: not games of their own
                Err(_) => skip.extend(v.and_then(|v| v.get("AppName")?.as_str().map(str::to_string))),
            }
        }
    }
    let log = read_log(&text);
    let mut rejected = Vec::new();
    for i in &log.installs {
        if let Some(why) = i.not_a_game() {
            report::dropped(&i.app, why);
            rejected.push(i.app.clone());
        }
    }
    let catalog = user_catalog(root);
    let mut out = Vec::new();
    for i in log.installed() {
        if skip.contains(&i.app) || i.app.starts_with("UE_") {
            report::dropped(&i.app, "DLC or engine (per-user launcher)");
            rejected.push(i.app.clone());
            continue;
        }
        let named: Vec<&CatItem> = catalog.iter().rev().filter_map(|c| c.get(&i.item)).collect();
        if named.first().is_some_and(|c| c.addon) {
            report::dropped(&i.app, "DLC / add-on (the launcher's catalogue)");
            rejected.push(i.app.clone());
            continue;
        }
        let dir = win_path(&i.dir);
        let m = meta.remove(&i.app).unwrap_or_default();
        let title = named.iter().find_map(|c| c.title.clone()).or(m.title);
        let mut g = ScannedGame::new(Source::Epic, i.app.clone(), title.unwrap_or_default(), false);
        if installed_in(&dir) {
            g.installed = true;
            g.install_dir = Some(dir);
            g.size_bytes = m.size;
        } else {
            report::game_note(format!("not installed: {} (folder missing: {})", i.app, dir.display()));
        }
        g.exe_hint = i.exe.as_ref().map(|s| if cfg!(windows) { s.replace('/', "\\") } else { s.clone() }).or(m.exe);
        out.push(g);
    }
    Ok((out, rejected))
}

/// The launcher's full app path (`namespace:item:app`) of a game, for the launch link; `None` when unknown.
fn catalog_path(app: &str, data: Option<&Path>, user: Option<&Path>) -> Option<String> {
    let from_user = user
        .and_then(|u| read_text(&u.join("installations.jsonl")).ok())
        .and_then(|t| read_log(&t).installed().into_iter().find(|i| i.app == app && !i.namespace.is_empty() && !i.item.is_empty()).cloned());
    if let Some(i) = from_user {
        return Some(format!("{}:{}:{}", i.namespace, i.item, i.app));
    }
    for e in std::fs::read_dir(data?.join("Manifests")).ok()?.flatten() {
        let Some(v) = read_text(&e.path()).ok().and_then(|t| json(&t)) else { continue };
        if v.get("AppName").and_then(|x| x.as_str()) == Some(app) {
            let ns = v.get("CatalogNamespace").and_then(|x| x.as_str()).unwrap_or_default();
            let item = v.get("CatalogItemId").and_then(|x| x.as_str()).unwrap_or_default();
            return (!ns.is_empty() && !item.is_empty()).then(|| format!("{ns}:{item}:{app}"));
        }
    }
    None
}

/// The launch link. With the full app path (the form the launcher's own desktop shortcuts use) the per-user launcher starts
/// the game as well; the bare app name is the classic form.
pub fn launch_uri(app: &str, path: Option<&str>) -> String {
    let p = path.map(|p| p.replace(':', "%3A")).unwrap_or_else(|| app.to_string());
    format!("com.epicgames.launcher://apps/{p}?action=launch&silent=true")
}

/// Epic's launcher asks and removes the game. Not for a Riot game, whose entry here is only a link, nor for a game Heroic installed.
pub fn uninstall_cmd(game: &Game) -> Option<LaunchCmd> {
    let ours = crate::riot::product_for_title(&game.title).is_none() && crate::heroic::launch_cmd(Source::Epic, game.native_id()).is_none();
    (ours && EpicSource::exe().is_some()).then(|| crate::removal::epic(game.native_id())).flatten()
}

/// Games of the classic launcher's `Data` folder, plus the app names of the manifests that are not games (DLC, add-ons, plugins, engines).
/// An error when the manifests are there and cannot be listed: "no games" would empty the library.
pub fn scan_data(data: &Path) -> Result<(Vec<ScannedGame>, Vec<String>), SourceError> {
    let mut by_id: BTreeMap<String, ScannedGame> = BTreeMap::new();
    let mut rejected: Vec<String> = Vec::new();
    let manifests = data.join("Manifests");
    if report::path("manifests", &manifests) {
        let (mut all, mut bad) = (0, 0);
        match std::fs::read_dir(&manifests) {
            Ok(rd) => {
                for e in rd.flatten() {
                    let p = e.path();
                    if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("item")) {
                        continue;
                    }
                    report::read(1);
                    all += 1;
                    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let text = match read_text(&p) {
                        Ok(t) => t,
                        Err(e) => {
                            bad += 1;
                            report::dropped(&name, &format!("unreadable: {e}"));
                            continue;
                        }
                    };
                    match classify_item(&text) {
                        Ok(g) => {
                            if !g.installed {
                                report::game_note(format!("not installed: {} ({})", g.title, not_installed_reason(&text)));
                            }
                            // two manifests of one app (a leftover and the real install): the installed one wins
                            match by_id.get(&g.native_id) {
                                Some(o) if o.installed && !g.installed => {}
                                _ => {
                                    by_id.insert(g.native_id.clone(), g);
                                }
                            }
                        }
                        Err(why) => {
                            let v = json(&text);
                            bad += usize::from(v.as_ref().and_then(|v| v.get("AppName")).is_none());
                            rejected.extend(v.as_ref().and_then(|v| v.get("AppName")?.as_str().map(str::to_string)));
                            let title = v.and_then(|v| v.get("DisplayName")?.as_str().map(str::to_string)).unwrap_or(name);
                            report::dropped(&title, &why);
                        }
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                report::unreadable("Manifests folder", &e);
                return Err(e.into());
            }
        }
        report::not_understood("Manifests/*.item", bad, all);
    }
    let cat = data.join("Catalog").join("catcache.bin");
    if report::path("owned-games cache", &cat) {
        if let Some(json) = std::fs::read(&cat).ok().and_then(|raw| decode_catcache(&raw)) {
            let owned = parse_catalog(&json);
            if !matches!(serde_json::from_str::<Value>(&json), Ok(Value::Array(_))) {
                report::problem("catcache.bin (owned games)", "unknown format");
            }
            report::note(format!("owned games in the cache: {}", owned.len()));
            for g in owned {
                by_id.entry(g.native_id.clone()).or_insert(g);
            }
        } else {
            report::problem("catcache.bin (owned games)", "unreadable or in an unknown format");
        }
    }
    let mut v: Vec<_> = by_id.into_values().collect();
    v.sort_by_key(|g| g.title.to_lowercase());
    rejected.retain(|a| !v.iter().any(|g| g.native_id == *a));
    Ok((v, rejected))
}

/// Installs listed in `LauncherInstalled.dat` complete the manifests: a game whose manifest points at a missing folder (or has
/// no manifest at all) but whose folder the launcher recorded there is installed. Apps whose manifest is not a game
/// (`rejected`: DLC, add-ons, plugins) stay out, and so does an entry in the folder of a game already known (a DLC of it).
/// Known games are placed first, so a DLC listed before its game cannot take the game's folder.
pub fn merge_launcher_installed(out: &mut Vec<ScannedGame>, list: &[DatInstall], rejected: &[String]) {
    report::read(list.len());
    let (known, rest): (Vec<&DatInstall>, Vec<&DatInstall>) = list.iter().partition(|i| out.iter().any(|g| g.native_id == i.app));
    for i in known {
        let dir = win_path(&i.dir);
        if let Some(g) = out.iter_mut().find(|g| g.native_id == i.app) {
            // a game that was moved: the record of the missing drive is the old one
            let better = if g.installed { !in_reach(g) && holds_game(&dir) } else { installed_in(&dir) };
            if better {
                report::game_note(format!("installed by LauncherInstalled.dat: {}", g.title));
                g.installed = true;
                g.install_dir = Some(dir);
            }
        }
    }
    for i in rest {
        let dir = win_path(&i.dir);
        if i.app.starts_with("UE_") {
            report::dropped(&i.app, "engine");
            continue;
        }
        if rejected.contains(&i.app) {
            report::dropped(&i.app, "not a game by its manifest (LauncherInstalled.dat)");
            continue;
        }
        if !installed_in(&dir) {
            report::dropped(&i.app, "folder from LauncherInstalled.dat missing");
            continue;
        }
        let key = dir.to_string_lossy().to_lowercase();
        if out.iter().any(|g| g.install_dir.as_ref().is_some_and(|d| d.to_string_lossy().to_lowercase() == key)) {
            report::dropped(&i.app, "inside another game's folder (DLC)");
            continue;
        }
        let title = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| i.app.clone());
        report::game_note(format!("from LauncherInstalled.dat only: {title}"));
        let mut g = ScannedGame::new(Source::Epic, i.app.clone(), title, true);
        g.install_dir = Some(dir);
        out.push(g);
    }
}

impl LibrarySource for EpicSource {
    fn id(&self) -> Source {
        Source::Epic
    }
    fn detect(&self) -> LauncherInfo {
        let exe = Self::exe();
        // the macOS client is an app bundle, not an exe: its manifests folder is the proof
        let installed = exe.is_some()
            || crate::util::client_app(hex_platform::StoreId::Epic).is_some()
            || self.user_data().is_some_and(|u| u.join("installations.jsonl").is_file())
            || (!cfg!(windows) && (self.data().is_some_and(|d| d.join("Manifests").is_dir()) || crate::heroic::installed().is_some()));
        LauncherInfo { installed, exe }
    }
    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        let mut out: Vec<ScannedGame> = Vec::new();
        let mut rejected: Vec<String> = Vec::new();
        for d in self.data_dirs() {
            let (games, rej) = scan_data(&d)?;
            rejected.extend(rej);
            for g in games {
                match out.iter_mut().find(|o| o.native_id == g.native_id) {
                    Some(o) if g.installed && !o.installed => *o = g,
                    Some(_) => {}
                    None => out.push(g),
                }
            }
        }
        let user = self.user_data();
        if user.is_none() && cfg!(windows) && self.data_root.is_none() {
            report::note("per-user launcher data folder (com.epicgames.eglv2): not found");
        }
        // read before `LauncherInstalled.dat`, which names add-ons as if they were games
        let of_user = match &user {
            Some(u) => {
                let (games, rej) = scan_user_data(u)?;
                rejected.extend(rej);
                Some(games)
            }
            None => None,
        };
        if let Some(dat) = self.installed_dat() {
            if report::path("LauncherInstalled.dat", &dat) {
                match read_text(&dat) {
                    Ok(t) => {
                        rejected.retain(|a| !out.iter().any(|g| g.native_id == *a));
                        if json(&t).is_none_or(|v| !v.get("InstallationList").is_some_and(Value::is_array)) {
                            report::problem("LauncherInstalled.dat", "unknown format");
                        }
                        merge_launcher_installed(&mut out, &parse_launcher_installed(&t), &rejected);
                    }
                    Err(e) => report::unreadable("LauncherInstalled.dat", &e),
                }
            }
        }
        // its installs win over what the classic launcher still lists (a game moved over, or reinstalled)
        if let Some(games) = of_user {
            for g in games {
                match out.iter_mut().find(|o| o.native_id == g.native_id) {
                    Some(o) if (g.installed || !o.installed) && (in_reach(&g) || !in_reach(o)) => {
                        let title = if g.title.is_empty() { o.title.clone() } else { g.title.clone() };
                        *o = ScannedGame { title, size_bytes: g.size_bytes.or(o.size_bytes), ..g };
                    }
                    Some(_) => {}
                    None => out.push(g),
                }
            }
            // only after the classic launcher was asked: its title is better than the name of a folder
            for g in out.iter_mut().filter(|g| g.title.is_empty()) {
                let folder = g.install_dir.as_deref().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned());
                g.title = folder.unwrap_or_else(|| g.native_id.clone());
            }
        }
        out.sort_by_key(|g| g.title.to_lowercase());
        // Linux / macOS: Heroic's Epic games (nothing on Windows)
        if self.data_root.is_none() {
            crate::heroic::merge_into(Source::Epic, &mut out);
        }
        // Epic's entry of a Riot game is only a link to the Riot Client: its size (seen: 72 MB for VALORANT) is not the game's
        for g in out.iter_mut().filter(|g| crate::riot::product_for_title(&g.title).is_some()) {
            g.size_bytes = None;
        }
        Ok(out)
    }
    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        // a Riot game listed by Epic (VALORANT, League of Legends): Epic's link only opens the Riot Client, so the Riot Client
        // is asked for the game directly
        if let Some(c) = crate::riot::product_for_title(&game.title).and_then(|p| crate::riot::client_launch_cmd(&format!("{p}.live"))) {
            return Ok(c);
        }
        if let Some(c) = crate::heroic::launch_cmd(Source::Epic, game.native_id()) {
            return Ok(c);
        }
        let path = catalog_path(game.native_id(), self.data().as_deref(), self.user_data().as_deref());
        Ok(LaunchCmd::uri(launch_uri(game.native_id(), path.as_deref())))
    }
    fn install_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        if let Some(c) = crate::heroic::install_cmd(Source::Epic, game.native_id()) {
            return Ok(c);
        }
        Ok(LaunchCmd::uri(format!("com.epicgames.launcher://apps/{}?action=install", game.native_id())))
    }
    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        let heroic = || crate::heroic::stands_in(Source::Epic).then(crate::heroic::open_cmd).flatten();
        match Self::exe().map(|exe| LaunchCmd::exe(exe.to_string_lossy(), vec![])).or_else(heroic) {
            Some(cmd) => Ok(cmd),
            None => Ok(LaunchCmd::uri("com.epicgames.launcher://apps")),
        }
    }
}

#[cfg(test)]
mod user_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use hex_core::UserState;

    fn tmp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("hex-epic-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn item_installed_and_dlc() {
        let dir = tmp("item");
        std::fs::write(dir.join("a.exe"), b"x").unwrap();
        let item = format!(
            r#"{{"AppName":"Sugar","DisplayName":"Fortnite","InstallLocation":{:?},"LaunchExecutable":"FortniteGame/Binaries/Win64/FortniteClient.exe","InstallSize":1234,"AppCategories":["public","games","applications"],"MainGameAppName":"Sugar","bIsIncompleteInstall":false}}"#,
            dir.to_string_lossy()
        );
        let g = classify_item(&item).unwrap();
        assert!(g.installed);
        assert_eq!(g.native_id, "Sugar");
        assert_eq!(g.size_bytes, Some(1234));
        assert_eq!(
            g.exe_hint.as_deref(),
            Some(if cfg!(windows) { r"FortniteGame\Binaries\Win64\FortniteClient.exe" } else { "FortniteGame/Binaries/Win64/FortniteClient.exe" })
        );
        assert!(classify_item(r#"{"AppName":"dlc","DisplayName":"X","MainGameAppName":"Sugar"}"#).is_err());
        assert!(classify_item(r#"{"AppName":"UE_5.3","DisplayName":"Unreal Engine","AppCategories":["engines"]}"#).is_err());
        assert!(classify_item("not json").is_err());
        // location missing -> known but not installed
        let g = classify_item(&format!(r#"{{"AppName":"a","DisplayName":"A","InstallLocation":{:?}}}"#, dir.join("nope").to_string_lossy())).unwrap();
        assert!(!g.installed && g.install_dir.is_none());
        // incomplete install is not installed
        let inc = format!(r#"{{"AppName":"a","DisplayName":"A","InstallLocation":{:?},"bIsIncompleteInstall":true}}"#, dir.to_string_lossy());
        assert!(!classify_item(&inc).unwrap().installed);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn catalog_filters() {
        let json = r#"[
          {"id":"1","title":"Rocket League","releaseInfo":[{"appId":"Sugar2"}],"categories":[{"path":"games"},{"path":"applications"}]},
          {"id":"2","title":"Some DLC","releaseInfo":[{"appId":"dlc"}],"categories":[{"path":"addons"}]},
          {"id":"3","title":"Edition","mainGameItem":{"id":"1"},"releaseInfo":[{"appId":"e"}],"categories":[{"path":"games"}]},
          {"id":"4","title":"No app id","categories":[{"path":"games"}]}
        ]"#;
        let g = parse_catalog(json);
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].title, "Rocket League");
        assert!(!g[0].installed);
        assert!(parse_catalog("{}").is_empty());
    }

    #[test]
    fn catcache_roundtrip_and_scan() {
        let root = tmp("scan");
        std::fs::create_dir_all(root.join("Catalog")).unwrap();
        std::fs::create_dir_all(root.join("Manifests")).unwrap();
        let json = r#"[{"title":"Alan Wake 2","releaseInfo":[{"appId":"aw2"}],"categories":[{"path":"games"}]}]"#;
        let enc = base64::engine::general_purpose::STANDARD.encode(json);
        std::fs::write(root.join("Catalog").join("catcache.bin"), enc).unwrap();
        std::fs::write(root.join("Manifests").join("A.item"), r#"{"AppName":"aw2","DisplayName":"Alan Wake II"}"#).unwrap();
        let games = EpicSource::with_data_root(&root).scan().unwrap();
        assert_eq!(games.len(), 1); // manifest wins, no duplicate
        assert_eq!(games[0].title, "Alan Wake II");
        let empty = tmp("empty");
        assert!(EpicSource::with_data_root(&empty).scan().unwrap().is_empty());
        // there, but not to be listed
        std::fs::write(empty.join("Manifests"), "x").unwrap();
        assert!(matches!(EpicSource::with_data_root(&empty).scan(), Err(SourceError::Io(_))));
        let _ = std::fs::remove_dir_all(root);
        let _ = std::fs::remove_dir_all(empty);
    }

    #[test]
    fn per_user_launcher_installs() {
        let root = tmp("eglv2");
        let user = root.join("user");
        let game = root.join("Fortnite");
        std::fs::create_dir_all(user.join("import-scan").join("v1-items")).unwrap();
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("a.exe"), b"x").unwrap();
        let dir = serde_json::to_string(&game.to_string_lossy()).unwrap();
        let line = |id: &str, app: &str, complete: bool, dir: &str| {
            format!(
                r#"{{"installationId":"{id}","complete":{complete},"dir":{dir},"platform":"Windows","namespace":"fn","itemId":"4fe7","artifactId":"{app}","launchExecutable":"FortniteGame/Binaries/Win64/FortniteBootstrapper.exe"}}"#
            )
        };
        let jsonl = [
            r#"{"version":1,"writtenAt":"2026-12-14T08:28:28Z","entries":3}"#.to_string(),
            line("A", "Fortnite", false, &dir),
            line("A", "Fortnite", true, &dir),
            line("B", "Gone", true, &dir),
            line("B", "Gone", false, &dir),
            line("C", "NoMeta", true, &serde_json::to_string(&root.join("nope")).unwrap()),
            "garbage".into(),
        ]
        .join("\n");
        std::fs::write(user.join("installations.jsonl"), jsonl).unwrap();
        std::fs::write(
            user.join("import-scan").join("v1-items").join("A.item"),
            r#"{"AppName":"Fortnite","DisplayName":"Fortnite","InstallSize":42,"CatalogNamespace":"fn","CatalogItemId":"4fe7","MainGameAppName":""}"#,
        )
        .unwrap();
        let log = read_log(&std::fs::read_to_string(user.join("installations.jsonl")).unwrap());
        assert_eq!(log.installed().iter().map(|i| i.app.as_str()).collect::<Vec<_>>(), ["Fortnite", "NoMeta"]);
        let classic = root.join("classic");
        std::fs::create_dir_all(&classic).unwrap();
        let s = EpicSource::with_roots(&classic, &user);
        let games = s.scan().unwrap();
        let f = games.iter().find(|g| g.native_id == "Fortnite").unwrap();
        assert!(f.installed && f.install_dir.as_deref() == Some(game.as_path()) && f.size_bytes == Some(42));
        assert!(f.exe_hint.as_deref().unwrap().ends_with("FortniteBootstrapper.exe"));
        let n = games.iter().find(|g| g.native_id == "NoMeta").unwrap();
        assert!(!n.installed && n.title == "NoMeta");
        assert!(s.detect().installed);
        let g = Game::merge(ScannedGame::new(Source::Epic, "Fortnite", "Fortnite", true), &UserState::default());
        assert_eq!(s.launch_cmd(&g).unwrap(), LaunchCmd::uri("com.epicgames.launcher://apps/fn%3A4fe7%3AFortnite?action=launch&silent=true"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn manifest_layouts_launcher_installed_and_encodings() {
        let root = tmp("layouts");
        let data = root.join("Data");
        std::fs::create_dir_all(data.join("Manifests")).unwrap();
        let (a, b, c, d) = (root.join("Игры").join("Alpha"), root.join("Beta"), root.join("Gamma"), root.join("Delta"));
        for p in [&a, &b, &c, &d] {
            std::fs::create_dir_all(p).unwrap();
            std::fs::write(p.join("a.exe"), b"x").unwrap();
        }
        let js = |p: &Path| serde_json::to_string(&p.to_string_lossy()).unwrap();
        // a game without a "games" category (only applications), in a non-ASCII folder, as UTF-16 with a BOM
        let alpha = format!(r#"{{"AppName":"alpha","DisplayName":"Alpha","InstallLocation":{},"AppCategories":["public","applications"]}}"#, js(&a));
        let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain(alpha.encode_utf16().flat_map(|u| u.to_le_bytes())).collect();
        std::fs::write(data.join("Manifests").join("A.item"), utf16).unwrap();
        // a launchable add-on is a game; a plain add-on is not
        let launchable = format!(
            r#"{{"AppName":"beta","DisplayName":"Beta Mode","InstallLocation":{},"MainGameAppName":"alpha","AppCategories":["addons","addons/launchable"]}}"#,
            js(&b)
        );
        std::fs::write(data.join("Manifests").join("B.item"), launchable).unwrap();
        std::fs::write(data.join("Manifests").join("C.item"), r#"{"AppName":"dlc1","DisplayName":"Pack","AppCategories":["addons"]}"#).unwrap();
        // the manifest's folder is gone, LauncherInstalled.dat knows where the game is now
        std::fs::write(
            data.join("Manifests").join("D.item"),
            format!(r#"{{"AppName":"gamma","DisplayName":"Gamma","InstallLocation":{}}}"#, js(&root.join("gone"))),
        )
        .unwrap();
        std::fs::write(data.join("Manifests").join("E.item"), "").unwrap();
        let plugin_dir = root.join("UE_5.4").join("Plugins").join("Foo");
        std::fs::create_dir_all(&plugin_dir).unwrap();
        std::fs::write(data.join("Manifests").join("F.item"), r#"{"AppName":"foo","DisplayName":"Foo","AppCategories":["plugins","plugins/engine"]}"#).unwrap();
        let dat = serde_json::json!({"InstallationList": [
            // a DLC listed before its game, in the game's (new) folder; a plugin in a folder of its own
            {"InstallLocation": c.to_string_lossy(), "AppName": "dlc1"},
            {"InstallLocation": plugin_dir.to_string_lossy(), "AppName": "foo"},
            {"InstallLocation": c.to_string_lossy(), "AppName": "gamma", "NamespaceId": "n", "ItemId": "i"},
            {"InstallLocation": d.to_string_lossy(), "AppName": "delta"},
            {"InstallLocation": a.to_string_lossy(), "AppName": "alpha-dlc"},
            {"InstallLocation": root.join("nope"), "AppName": "gone"},
            {"InstallLocation": "C:\\UE", "AppName": "UE_5.4"}
        ]});
        std::fs::write(data.join("LauncherInstalled.dat"), dat.to_string()).unwrap();
        report::begin();
        let s = EpicSource::with_roots(&data, root.join("no-user"));
        let games = s.scan().unwrap();
        let inst: Vec<&str> = games.iter().filter(|g| g.installed).map(|g| g.native_id.as_str()).collect();
        assert_eq!(inst, ["alpha", "beta", "delta", "gamma"], "{games:?}");
        assert_eq!(games.iter().find(|g| g.native_id == "gamma").unwrap().install_dir.as_deref(), Some(c.as_path()));
        assert_eq!(games.iter().find(|g| g.native_id == "delta").unwrap().title, "Delta");
        assert!(!games.iter().any(|g| ["dlc1", "alpha-dlc", "foo"].contains(&g.native_id.as_str()) || g.native_id.starts_with("UE_")));
        report::finish(Source::Epic, &LauncherInfo::default(), &Ok(games));
        let _ = std::fs::remove_dir_all(root);
    }

    /// `.item` files and LauncherInstalled.dat that disagree: a removal that stopped half way, a game moved by hand, a stale list.
    #[test]
    fn manifests_and_the_launchers_list_disagree() {
        let root = tmp("disagree");
        let data = root.join("Data");
        std::fs::create_dir_all(data.join("Manifests")).unwrap();
        let dir = |n: &str, file: &str| {
            let d = root.join(n);
            std::fs::create_dir_all(d.join(".egstore")).unwrap();
            if !file.is_empty() {
                std::fs::write(d.join(file), b"x").unwrap();
            }
            d.to_string_lossy().into_owned()
        };
        let (half, old, new, both) = (dir("Half", ""), dir("Old", ""), dir("New", "g.exe"), dir("Both", "g.exe"));
        let item = |app: &str, d: &str| {
            let v = serde_json::json!({"AppName": app, "DisplayName": app.to_uppercase(), "InstallLocation": d, "AppCategories": ["games"], "FutureField": {"x": 1}});
            std::fs::write(data.join("Manifests").join(format!("{app}.item")), v.to_string()).unwrap();
        };
        item("half", &half);
        item("moved", &old);
        item("both", &both);
        let dat = serde_json::json!({"InstallationList": [
            {"InstallLocation": half, "AppName": "half"}, {"InstallLocation": new, "AppName": "moved"}, {"InstallLocation": old, "AppName": "both"}
        ]});
        std::fs::write(data.join("LauncherInstalled.dat"), dat.to_string()).unwrap();
        let s = EpicSource::with_roots(&data, root.join("none"));
        let at = |app: &str| s.scan().unwrap().into_iter().find(|g| g.native_id == app).unwrap().install_dir;
        assert_eq!(at("half"), None, "nothing left but .egstore: not installed, still known");
        assert_eq!(at("moved").as_deref(), Some(Path::new(&new)));
        assert_eq!(at("both").as_deref(), Some(Path::new(&both)));
        // the list is cut off while Epic writes it: the manifests still count
        std::fs::write(data.join("LauncherInstalled.dat"), &dat.to_string()[..60]).unwrap();
        assert_eq!(at("both").as_deref(), Some(Path::new(&both)));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn commands() {
        let s = EpicSource::new();
        let g = Game::merge(ScannedGame::new(Source::Epic, "Sugar", "Fortnite", true), &UserState::default());
        assert_eq!(s.launch_cmd(&g).unwrap(), LaunchCmd::uri("com.epicgames.launcher://apps/Sugar?action=launch&silent=true"));
        // on a computer with Heroic and without Epic's client the question goes to Heroic
        if !crate::heroic::stands_in(Source::Epic) {
            assert_eq!(s.install_cmd(&g).unwrap(), LaunchCmd::uri("com.epicgames.launcher://apps/Sugar?action=install"));
        }
    }
}
