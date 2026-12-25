//! Steam adapter: read-only. `libraryfolders.vdf`, `appmanifest_*.acf`, `appcache/appinfo.vdf` (names and
//! types), `userdata/*/config/localconfig.vdf` (playtime), `appcache/librarycache` (art).
//! Owned-but-not-installed games are those Steam has library art or playtime for locally and whose
//! `appinfo` type is `Game`. Nothing here talks to the network or reads credentials.

use crate::reg::{self, Hive};
use crate::report;
use crate::util::{entry_is_dir, entry_is_file, is_away, par_map, win_path};
use crate::vdf::{self, AppMeta, Vdf};
use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// `%ProgramFiles(x86)%\Steam` (Windows only).
fn default_root() -> Option<PathBuf> {
    crate::util::program_files_x86().map(|p| p.join("Steam"))
}

/// The Steam client on Linux / macOS: the program or app bundle hex-platform knows for this OS (Windows uses `steam.exe` in the root).
fn unix_client() -> Option<PathBuf> {
    let home = crate::util::unix_home()?;
    hex_platform::stores::clients(hex_platform::StoreId::Steam, hex_platform::Os::current(), &home).into_iter().map(|(p, _)| p).find(|p| p.exists())
}

/// Never shown: Steamworks redistributables, runtimes and other non-games that have manifests.
const NON_GAME_IDS: [u32; 13] = [
    228980,  // Steamworks Common Redistributables
    221410,  // Steam for Linux
    1070560, // Steam Linux Runtime 1.0 (scout)
    1391110, // Steam Linux Runtime 2.0 (soldier)
    1628350, // Steam Linux Runtime 3.0 (sniper)
    1493710, // Proton Experimental
    2180100, // Proton Hotfix
    1113280, // Proton 4.11
    1245040, // Proton 5.0
    1420170, // Proton 5.13
    1580130, // Proton 6.3
    250820,  // SteamVR
    480,     // Spacewar (Steamworks SDK test app)
];

/// Runtimes, servers, tools: nothing anybody plays, installed or not.
fn is_helper_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    // Valve's Proton only: there are games whose name starts with the word
    let proton = n.strip_prefix("proton ").is_some_and(|rest| {
        rest.starts_with(|c: char| c.is_ascii_digit()) || ["experimental", "hotfix", "next", "easyanticheat", "battleye"].iter().any(|w| rest.starts_with(w))
    });
    proton
        || n == "proton"
        || n.starts_with("steamworks common")
        || n.starts_with("steam linux runtime")
        || n.starts_with("steam controller configs")
        || n.starts_with("steamvr")
        || n.ends_with(" dedicated server")
        || n.contains("experimental server")
        || n.ends_with(" sdk")
        || n.starts_with("source sdk")
        || n.starts_with("directx")
        || n.starts_with("wallpaper engine")
}

/// A public test version or a playtest: it is played while it is installed, and only fills the list otherwise.
fn is_test_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.contains("public test") || n.contains("test server") || n.ends_with(" - test") || n.ends_with(" playtest")
}

pub fn is_non_game_name(name: &str) -> bool {
    is_helper_name(name) || is_test_name(name)
}

#[derive(Debug, Default, Clone)]
pub struct SteamSource {
    /// Test/diagnostic override of the Steam folder.
    root: Option<PathBuf>,
}

impl SteamSource {
    pub fn new() -> Self {
        Self { root: None }
    }
    pub fn with_root(root: impl Into<PathBuf>) -> Self {
        Self { root: Some(root.into()) }
    }

    fn root(&self) -> Option<PathBuf> {
        if let Some(r) = &self.root {
            return Some(r.clone());
        }
        // Linux / macOS: native, Flatpak or Snap folder that holds `steamapps` (hex-platform lists them, Steam Deck included)
        if !cfg!(windows) {
            return crate::util::unix_store_root(hex_platform::StoreId::Steam);
        }
        let mut cands = Vec::new();
        if let Some(p) = reg::string(Hive::Cu, r"Software\Valve\Steam", "SteamPath") {
            cands.push(win_path(&p));
        }
        for k in [r"SOFTWARE\WOW6432Node\Valve\Steam", r"SOFTWARE\Valve\Steam"] {
            if let Some(p) = reg::string(Hive::Lm, k, "InstallPath") {
                cands.push(win_path(&p));
            }
        }
        cands.extend(default_root());
        cands.into_iter().find(|p| p.join("steam.exe").is_file() || p.join("steamapps").is_dir())
    }
}

/// Library folders from `libraryfolders.vdf` (new object format and the old `"1" "path"` format).
pub fn parse_library_folders(text: &str) -> Vec<PathBuf> {
    let Ok(v) = vdf::parse_text(text) else { return Vec::new() };
    let Some(lf) = v.get("libraryfolders") else { return Vec::new() };
    let mut out = Vec::new();
    for (k, child) in lf.children() {
        if !k.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let p = match child {
            Vdf::Str(s) => Some(s.as_str()),
            Vdf::Obj(_) => child.get_str("path"),
        };
        if let Some(p) = p {
            out.push(win_path(p));
        }
    }
    out
}

/// Steam's own list of what is installed in each library, `(library, [(appid, bytes)])`. Lists of older clients have none.
pub fn parse_library_apps(text: &str) -> Vec<(PathBuf, Vec<(u32, u64)>)> {
    let Ok(v) = vdf::parse_text(text) else { return Vec::new() };
    let libs = v.get("libraryfolders").into_iter().flat_map(|l| l.children());
    libs.filter_map(|(_, lib)| {
        let apps = lib.get("apps")?.children().iter().filter_map(|(id, size)| {
            let size = if let Vdf::Str(s) = size { s.parse().unwrap_or(0) } else { 0 };
            Some((id.parse().ok()?, size))
        });
        Some((win_path(lib.get_str("path")?), apps.collect()))
    })
    .collect()
}

/// The library folders of the Steam in `root`, `root` first, each once and as this computer sees them.
pub fn libraries(root: &Path) -> Vec<PathBuf> {
    let mut v = vec![root.to_path_buf()];
    // Steam keeps the list twice; one of them can be missing, old or cut off
    for part in ["steamapps", "config"] {
        if let Ok(t) = crate::util::read_text(&root.join(part).join("libraryfolders.vdf")) {
            v.extend(parse_library_folders(&t).into_iter().map(|p| out_of_flatpak(root, p)));
        }
    }
    let mut seen = BTreeSet::new();
    v.retain(|p| {
        seen.insert(if cfg!(windows) {
            p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase()
        } else {
            // `~/.steam/steam` is a link to `~/.local/share/Steam`; an unplugged drive has only its name
            std::fs::canonicalize(p).unwrap_or_else(|_| p.clone()).to_string_lossy().into_owned()
        })
    });
    v
}

/// Steam in Flatpak sees its private folder as the home folder and writes `/home/u/.local/share/Steam`: on this computer that is
/// the other, native Steam or nothing at all.
fn out_of_flatpak(root: &Path, p: PathBuf) -> PathBuf {
    let Some(app) = root.ancestors().find(|a| a.ends_with(".var/app/com.valvesoftware.Steam")) else { return p };
    let Some(rel) = app.ancestors().nth(3).filter(|_| !p.starts_with(app)).and_then(|home| p.strip_prefix(home).ok()) else { return p };
    let inside = app.join(rel);
    if inside == root || inside.join("steamapps").is_dir() {
        inside
    } else {
        p
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub appid: u32,
    pub name: String,
    pub state_flags: u32,
    pub install_dir: String,
    pub size_on_disk: u64,
    pub last_played: i64,
}

pub fn parse_manifest(text: &str) -> Option<Manifest> {
    let v = vdf::parse_text(text).ok()?;
    let s = v.get("AppState")?;
    Some(Manifest {
        appid: s.get_u64("appid")?.try_into().ok()?,
        name: s.get_str("name").unwrap_or("").to_string(),
        state_flags: s.get_u64("StateFlags").unwrap_or(0) as u32,
        install_dir: s.get_str("installdir").unwrap_or("").to_string(),
        size_on_disk: s.get_u64("SizeOnDisk").unwrap_or(0),
        last_played: s.get_u64("LastPlayed").unwrap_or(0) as i64,
    })
}

/// `appid -> (playtime minutes, last played)` from one `localconfig.vdf`.
pub fn parse_localconfig(text: &str) -> HashMap<u32, (u64, i64)> {
    let mut out = HashMap::new();
    let Ok(v) = vdf::parse_text(text) else { return out };
    let root = v.children().first().map(|(_, n)| n);
    let Some(apps) = root.and_then(|r| r.path(&["Software", "Valve", "Steam", "apps"])) else { return out };
    for (k, a) in apps.children() {
        let Ok(id) = k.parse::<u32>() else { continue };
        let play = a.get_u64("Playtime").unwrap_or(0);
        let last = a.get_u64("LastPlayed").unwrap_or(0) as i64;
        if play > 0 || last > 0 {
            out.insert(id, (play, last));
        }
    }
    out
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Art {
    pub cover: Option<PathBuf>,
    pub hero: Option<PathBuf>,
    pub logo: Option<PathBuf>,
    pub icon: Option<PathBuf>,
}

/// Find art of one app in `appcache/librarycache/<appid>`. Steam uses two layouts: flat files
/// (`library_600x900.jpg`) and one hash-named sub folder per image kind.
pub fn find_art(dir: &Path) -> Art {
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    let mut flat_hash_jpg = None;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            if entry_is_dir(&e) {
                if let Ok(sub) = std::fs::read_dir(&p) {
                    for s in sub.flatten() {
                        if entry_is_file(&s) {
                            files.push((s.file_name().to_string_lossy().to_ascii_lowercase(), s.path()));
                        }
                    }
                }
            } else {
                let stem_is_hash = name.strip_suffix(".jpg").is_some_and(|s| s.len() == 40 && s.chars().all(|c| c.is_ascii_hexdigit()));
                if stem_is_hash {
                    flat_hash_jpg = Some(p.clone());
                }
                files.push((name, p));
            }
        }
    }
    let pick = |names: &[&str]| -> Option<PathBuf> { names.iter().find_map(|n| files.iter().find(|(f, _)| f == n).map(|(_, p)| p.clone())) };
    Art {
        cover: pick(&["library_600x900.jpg", "library_capsule.jpg", "library_600x900_2x.jpg", "library_capsule.png"]),
        hero: pick(&["library_hero.jpg", "library_hero.png", "library_header.jpg", "header.jpg"]),
        logo: pick(&["logo.png", "logo.jpg"]),
        icon: flat_hash_jpg,
    }
}

/// Everything read from disk, kept apart from decisions so the merge is testable.
#[derive(Debug, Default)]
pub struct SteamData {
    pub root: PathBuf,
    /// `(library path, manifest)`
    pub manifests: Vec<(PathBuf, Manifest)>,
    /// Libraries on drives that are not connected, with what Steam says is installed there.
    pub away: Vec<(PathBuf, Vec<(u32, u64)>)>,
    pub meta: HashMap<u32, AppMeta>,
    /// Steam's list of apps could not be read in full: an app that is not in `meta` may be a game all the same.
    pub meta_broken: bool,
    /// appid -> (playtime minutes, last played), maximum over all local Steam accounts.
    pub local: HashMap<u32, (u64, i64)>,
    /// Numeric folder names of `appcache/librarycache`.
    pub art_ids: BTreeSet<u32>,
}

/// Without the list of library folders only the games beside Steam itself are found.
fn check_library_list(root: &Path) {
    let files = ["steamapps", "config"].map(|part| crate::util::read_text(&root.join(part).join("libraryfolders.vdf")));
    if files.iter().flatten().any(|t| !parse_library_folders(t).is_empty()) {
        return;
    }
    const FILE: &str = "libraryfolders.vdf (Steam's library folders)";
    match files.into_iter().next() {
        Some(Err(e)) => report::unreadable(FILE, &e),
        _ => report::problem(FILE, "no folder in it was understood"),
    }
}

/// Threads for the many small reads of a scan (manifests, art folders): they wait on the disk and the antivirus, not on the CPU.
const DISK_THREADS: usize = 6;

pub fn load(root: &Path) -> SteamData {
    let mut d = SteamData { root: root.to_path_buf(), ..Default::default() };

    check_library_list(root);
    for lib in libraries(root) {
        if is_away(&lib) {
            report::note(format!("library folder {}: its drive is not connected", lib.display()));
            let lists = ["steamapps", "config"].iter().filter_map(|part| crate::util::read_text(&root.join(part).join("libraryfolders.vdf")).ok());
            let apps = lists.flat_map(|t| parse_library_apps(&t)).find(|(p, apps)| out_of_flatpak(root, p.clone()) == lib && !apps.is_empty());
            d.away.push((lib, apps.map(|a| a.1).unwrap_or_default()));
            continue;
        }
        let rd = match std::fs::read_dir(lib.join("steamapps")) {
            Ok(rd) => rd,
            Err(e) => {
                // a library on a disk that is not connected is no fault of a file
                report::note(format!("library folder {} cannot be read ({:?})", lib.display(), e.kind()));
                continue;
            }
        };
        let files: Vec<PathBuf> = rd
            .flatten()
            .filter(|e| {
                let n = e.file_name();
                let n = n.to_string_lossy();
                n.starts_with("appmanifest_") && n.ends_with(".acf")
            })
            .map(|e| e.path())
            .collect();
        let read = par_map(&files, DISK_THREADS, |p| crate::util::read_text(p).ok().and_then(|t| parse_manifest(&t)));
        report::not_understood("steamapps/appmanifest_*.acf", read.iter().filter(|m| m.is_none()).count(), read.len());
        d.manifests.extend(read.into_iter().flatten().map(|m| (lib.clone(), m)));
    }

    // without it the games that are not installed have no names: the library then keeps those it knew
    const MISSING: &str = "missing";
    let info = par_map(&hex_platform::steam::app_info_files(root), DISK_THREADS, |p| {
        let b = std::fs::read(p).map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { MISSING.into() } else { format!("{:?}", e.kind()) })?;
        vdf::parse_appinfo(&b)
    });
    const LIST: &str = "appcache/appinfo (Steam's list of apps)";
    let all = info.len();
    let bad: Vec<String> = info.iter().filter_map(|r| r.as_ref().err().cloned()).collect();
    if let Some(first) = bad.first() {
        report::problem(LIST, format!("{} of {all} files: {first}", bad.len()));
    }
    d.meta = info.into_iter().flatten().flatten().collect();
    let nothing = bad.len() < all && d.meta.is_empty();
    if nothing {
        report::problem(LIST, "no app in it was understood");
    }
    // a list that is not there at all (Steam just installed) is no fault
    d.meta_broken = nothing || bad.iter().any(|e| e != MISSING);

    const TIMES: &str = "userdata/*/config/localconfig.vdf (play time)";
    if let Ok(rd) = std::fs::read_dir(root.join("userdata")) {
        for e in rd.flatten() {
            if e.file_name() == "0" {
                continue;
            }
            let t = match crate::util::read_text(&e.path().join("config").join("localconfig.vdf")) {
                Ok(t) => t,
                // an account that was only started once has none
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => {
                    report::unreadable(TIMES, &e);
                    continue;
                }
            };
            if vdf::parse_text(&t).is_err() {
                report::problem(TIMES, "unknown format");
            }
            for (id, (pt, lp)) in parse_localconfig(&t) {
                let ent = d.local.entry(id).or_insert((0, 0));
                ent.0 = ent.0.max(pt);
                ent.1 = ent.1.max(lp);
            }
        }
    }

    if let Ok(rd) = std::fs::read_dir(root.join("appcache").join("librarycache")) {
        for e in rd.flatten() {
            if entry_is_dir(&e) {
                if let Ok(id) = e.file_name().to_string_lossy().parse::<u32>() {
                    d.art_ids.insert(id);
                }
            }
        }
    }
    d
}

fn is_game(kind: Option<&str>) -> bool {
    kind.is_some_and(|k| k.eq_ignore_ascii_case("game"))
}

/// An installed demo, beta or mod is played like a game; those not installed only fill the list.
fn is_playable(kind: &str) -> bool {
    ["game", "demo", "beta", "mod"].iter().any(|k| kind.eq_ignore_ascii_case(k))
}

/// Decide what is shown. Pure over `SteamData` (art lookup only touches the cache folder).
pub fn build_games(d: &SteamData) -> Vec<ScannedGame> {
    let mut out: BTreeMap<u32, ScannedGame> = BTreeMap::new();

    for (lib, m) in &d.manifests {
        if NON_GAME_IDS.contains(&m.appid) {
            continue;
        }
        let meta = d.meta.get(&m.appid);
        let name = if m.name.is_empty() { meta.and_then(|x| x.name.clone()).unwrap_or_default() } else { m.name.clone() };
        if name.is_empty() || is_helper_name(&name) {
            continue;
        }
        // appinfo is authoritative when it knows the app: only what is played
        if meta.and_then(|x| x.kind.as_deref()).is_some_and(|k| !is_playable(k)) {
            continue;
        }
        let dir = lib.join("steamapps").join("common").join(&m.install_dir);
        let installed = m.state_flags & 4 != 0 && !m.install_dir.is_empty() && dir.is_dir();
        if !installed && is_test_name(&name) {
            continue;
        }
        let mut g = ScannedGame::new(Source::Steam, m.appid.to_string(), name, installed);
        if installed {
            g.install_dir = Some(dir);
            g.size_bytes = (m.size_on_disk > 0).then_some(m.size_on_disk);
        }
        if !installed && meta.and_then(|x| x.kind.as_deref()).is_some_and(|k| !is_game(Some(k))) {
            continue;
        }
        if m.last_played > 0 {
            g.last_played = Some(m.last_played);
        }
        // A duplicate manifest (same app in two libraries): keep the installed one.
        match out.get(&m.appid) {
            Some(old) if old.installed && !g.installed => {}
            _ => {
                out.insert(m.appid, g);
            }
        }
    }

    // the manifests are out of reach with the drive. An app without a name, or that is no game, is still listed: the library then
    // knows that Steam's list is complete, and takes the name from what it knew before
    for (lib, apps) in &d.away {
        for (id, size) in apps {
            if out.get(id).is_some_and(|g| g.installed) {
                continue;
            }
            let meta = d.meta.get(id);
            let playable = meta.and_then(|m| m.kind.as_deref()).is_none_or(is_playable) && !NON_GAME_IDS.contains(id);
            let name = meta.and_then(|m| m.name.clone()).filter(|n| playable && !is_helper_name(n)).unwrap_or_default();
            let mut g = ScannedGame::new(Source::Steam, id.to_string(), name, true);
            g.install_dir = Some(lib.join("steamapps").join("common"));
            g.size_bytes = Some(*size).filter(|s| *s > 0);
            out.insert(*id, g);
        }
    }

    // Not installed but played on this PC (playtime in localconfig). The art cache alone is no sign of ownership: Steam
    // also keeps art of games only seen in the store. A signed-in account replaces this guess (see the store).
    let candidates: BTreeSet<u32> = d.local.iter().filter(|(_, (p, l))| *p > 0 || *l > 0).map(|(id, _)| *id).collect();
    for id in candidates {
        if out.contains_key(&id) || NON_GAME_IDS.contains(&id) {
            continue;
        }
        let Some(meta) = d.meta.get(&id) else {
            // seen, but nobody can say what it is: the library knows the name from before, or leaves it out
            if d.meta_broken {
                out.insert(id, ScannedGame::new(Source::Steam, id.to_string(), "", false));
            }
            continue;
        };
        let (true, Some(name)) = (is_game(meta.kind.as_deref()), meta.name.clone()) else { continue };
        if is_non_game_name(&name) {
            continue;
        }
        out.insert(id, ScannedGame::new(Source::Steam, id.to_string(), name, false));
    }

    let art_root = d.root.join("appcache").join("librarycache");
    let ids: Vec<u32> = out.keys().copied().collect();
    let arts = par_map(&ids, DISK_THREADS, |id| find_art(&art_root.join(id.to_string())));
    for ((id, g), art) in out.iter_mut().zip(arts) {
        if let Some(&(pt, lp)) = d.local.get(id) {
            g.playtime_secs = pt * 60;
            if lp > 0 {
                g.last_played = Some(g.last_played.map_or(lp, |x| x.max(lp)));
            }
        }
        g.cover = art.cover;
        g.hero = art.hero;
        g.logo = art.logo;
        g.icon = art.icon;
    }

    let mut v: Vec<ScannedGame> = out.into_values().collect();
    v.sort_by_key(|g| g.title.to_lowercase());
    v
}

impl LibrarySource for SteamSource {
    fn id(&self) -> Source {
        Source::Steam
    }
    fn detect(&self) -> LauncherInfo {
        match self.root() {
            Some(r) if cfg!(windows) => {
                let exe = r.join("steam.exe");
                LauncherInfo { installed: exe.is_file(), exe: exe.is_file().then_some(exe) }
            }
            // the folder with `steamapps` is the proof; the client program is only a nicety
            Some(_) => LauncherInfo { installed: true, exe: unix_client() },
            None => LauncherInfo::default(),
        }
    }
    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        let Some(root) = self.root() else { return Ok(Vec::new()) };
        Ok(build_games(&load(&root)))
    }
    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        Ok(LaunchCmd::uri(format!("steam://rungameid/{}", appid(game)?)))
    }
    fn install_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        Ok(LaunchCmd::uri(format!("steam://install/{}", appid(game)?)))
    }
    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        Ok(LaunchCmd::uri("steam://open/games"))
    }
}

fn appid(game: &Game) -> Result<u32, SourceError> {
    game.native_id().parse::<u32>().map_err(|_| SourceError::Other(format!("not a steam app id: {}", game.id)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_core::UserState;

    const LIBS: &str = r#""libraryfolders"
{
	"0" { "path" "C:\\Program Files (x86)\\Steam" "apps" { "228980" "1" } }
	"1" { "path" "D:\\SteamLibrary" "apps" { "924970" "2" } }
}"#;

    #[test]
    fn libraries() {
        assert_eq!(parse_library_folders(LIBS), vec![PathBuf::from(r"C:\Program Files (x86)\Steam"), PathBuf::from(r"D:\SteamLibrary")]);
        let old = "\"LibraryFolders\" { \"TimeNextStatsReport\" \"1\" \"1\" \"E:\\\\Games\" }";
        assert_eq!(parse_library_folders(old), vec![PathBuf::from(r"E:\Games")]);
        assert!(parse_library_folders("garbage {").is_empty());
    }

    /// What Hex cannot read is named in the report, by its kind only.
    #[test]
    fn broken_files_are_problems() {
        let d = std::env::temp_dir().join(format!("hex-steam-broken-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let put = |p: &str, t: &str| {
            std::fs::create_dir_all(d.join(p).parent().unwrap()).unwrap();
            std::fs::write(d.join(p), t).unwrap();
        };
        put("steamapps/appmanifest_10.acf", "\"AppState\" { \"appid\" \"10\" \"name\" \"Secret Game\" \"StateFlags\" \"4\" }");
        put("steamapps/appmanifest_20.acf", "{\"new\": \"format\"}");
        put("steamapps/libraryfolders.vdf", "{}");
        put("appcache/appinfo.vdf", "not the list of apps");
        put("userdata/12345678/config/localconfig.vdf", "\"a\" {");
        let p = report::problems_of(|| drop(load(&d))).join("\n");
        for part in ["1 of 2 unreadable", "libraryfolders.vdf", "appinfo", "localconfig.vdf"] {
            assert!(p.contains(part), "{part}: {p}");
        }
        assert!(!p.contains("Secret") && !p.contains("12345678"), "{p}");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Played games stay in the scan without a name while Steam's list of apps is unreadable, and only then.
    #[test]
    fn played_games_are_seen_without_steams_list_of_apps() {
        let d = std::env::temp_dir().join(format!("hex-steam-nolist-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let put = |p: &str, t: &[u8]| {
            std::fs::create_dir_all(d.join(p).parent().unwrap()).unwrap();
            std::fs::write(d.join(p), t).unwrap();
        };
        let apps: String = [11, 12, 13, 480].map(|id| format!("\"{id}\" {{ \"LastPlayed\" \"1790000000\" \"Playtime\" \"5\" }} ")).concat();
        let config = format!("\"UserLocalConfigStore\" {{ \"Software\" {{ \"Valve\" {{ \"Steam\" {{ \"apps\" {{ {apps} }} }} }} }} }}");
        put("userdata/7/config/localconfig.vdf", config.as_bytes());
        let seen = |s: &SteamData| build_games(s).into_iter().map(|g| (g.native_id, g.title, g.playtime_secs)).collect::<Vec<_>>();
        assert!(seen(&load(&d)).is_empty(), "no list at all: a client that was only just installed");
        put("appcache/appinfo.vdf", b"not the list of apps");
        let mut s = load(&d);
        assert_eq!(seen(&s), ["11", "12", "13"].map(|id| (id.to_string(), String::new(), 300)), "Spacewar is never a game");
        // a healthy list that does not know an app: it is none
        s.meta_broken = false;
        s.meta.insert(11, AppMeta { name: Some("Eleven".into()), kind: Some("Game".into()) });
        assert_eq!(seen(&s), [("11".to_string(), "Eleven".to_string(), 300)]);
        // one of several files is damaged: what the others say still counts
        s.meta_broken = true;
        s.meta.insert(12, AppMeta { name: Some("A tool".into()), kind: Some("Tool".into()) });
        assert_eq!(seen(&s).iter().map(|g| g.1.as_str()).collect::<Vec<_>>(), ["", "Eleven"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_flatpak_library_is_not_the_native_one() {
        let root = Path::new("/home/u/.var/app/com.valvesoftware.Steam/.local/share/Steam");
        let see = |p: &str| out_of_flatpak(root, PathBuf::from(p));
        assert_eq!(see("/home/u/.local/share/Steam"), root);
        assert_eq!(see("/run/media/u/SD"), Path::new("/run/media/u/SD"));
        assert_eq!(see("/home/u/Games/lib"), Path::new("/home/u/Games/lib"), "shared with the sandbox by the user");
        assert_eq!(out_of_flatpak(Path::new("/home/u/.local/share/Steam"), "/home/u/.local/share/Steam".into()), Path::new("/home/u/.local/share/Steam"));
    }

    #[cfg(unix)]
    #[test]
    fn a_library_behind_a_link_counts_once() {
        let d = std::env::temp_dir().join(format!("hex-steam-libs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let real = d.join("share/Steam");
        std::fs::create_dir_all(real.join("steamapps")).unwrap();
        std::fs::write(
            real.join("steamapps/libraryfolders.vdf"),
            format!(
                "\"libraryfolders\" {{ \"0\" {{ \"path\" \"{}\" }} \"1\" {{ \"path\" \"/mnt/Games\" }} \"2\" {{ \"path\" \"/mnt/games\" }} }}",
                real.display()
            ),
        )
        .unwrap();
        std::os::unix::fs::symlink(&real, d.join("steam")).unwrap();
        assert_eq!(super::libraries(&d.join("steam")), [d.join("steam"), "/mnt/Games".into(), "/mnt/games".into()]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn manifest() {
        let m = parse_manifest(
            "\"AppState\" { \"appid\" \"924970\" \"name\" \"Dying Light\" \"StateFlags\" \"4\" \"installdir\" \"DL\" \"LastPlayed\" \"1796000000\" \"SizeOnDisk\" \"49599168453\" }",
        )
        .unwrap();
        assert_eq!((m.appid, m.state_flags, m.size_on_disk), (924970, 4, 49599168453));
        assert_eq!(m.install_dir, "DL");
        assert!(parse_manifest("\"Other\" { }").is_none());
    }

    #[test]
    fn localconfig() {
        let t = r#""UserLocalConfigStore" { "Software" { "Valve" { "Steam" { "apps" {
            "480" { "LastPlayed" "1790617625" "Playtime" "12467" }
            "760" { "cloud" { "used_files" "22" } }
        } } } } }"#;
        let m = parse_localconfig(t);
        assert_eq!(m.len(), 1);
        assert_eq!(m[&480], (12467, 1790617625));
    }

    fn data() -> SteamData {
        let mut d = SteamData { root: PathBuf::from(r"Z:\nonexistent-steam"), ..Default::default() };
        let lib = PathBuf::from(r"Z:\nonexistent-lib");
        let mk =
            |id, name: &str, flags| Manifest { appid: id, name: name.into(), state_flags: flags, install_dir: "x".into(), size_on_disk: 10, last_played: 5 };
        d.manifests.push((lib.clone(), mk(228980, "Steamworks Common Redistributables", 4)));
        d.manifests.push((lib.clone(), mk(1493710, "Proton Experimental", 4)));
        d.manifests.push((lib.clone(), mk(431960, "Wallpaper Engine", 4)));
        d.manifests.push((lib, mk(10, "Counter-Strike", 4)));
        d.meta.insert(431960, AppMeta { name: Some("Wallpaper Engine".into()), kind: Some("Application".into()) });
        d.meta.insert(1172470, AppMeta { name: Some("Apex Legends".into()), kind: Some("Game".into()) });
        d.meta.insert(1234, AppMeta { name: Some("Some Tool".into()), kind: Some("Tool".into()) });
        d.meta.insert(99, AppMeta { name: Some("Not Owned".into()), kind: Some("Game".into()) });
        d.art_ids.extend([1172470, 1234]);
        d.local.insert(1172470, (60, 100));
        d.local.insert(10, (2, 9));
        d
    }

    #[test]
    fn filters_and_merges() {
        let g = build_games(&data());
        let ids: Vec<_> = g.iter().map(|x| x.native_id.as_str()).collect();
        assert_eq!(ids, vec!["1172470", "10"]); // sorted by title
    }

    #[test]
    fn details() {
        let g = build_games(&data());
        let apex = g.iter().find(|x| x.native_id == "1172470").unwrap();
        assert!(!apex.installed && apex.install_dir.is_none());
        assert_eq!(apex.playtime_secs, 3600);
        assert_eq!(apex.last_played, Some(100));
        let cs = g.iter().find(|x| x.native_id == "10").unwrap();
        // install dir does not exist on this fake path, so it is not "installed"
        assert!(!cs.installed);
        assert_eq!(cs.last_played, Some(9));
        assert_eq!(cs.id(), "steam:10");
    }

    /// A whole Steam folder: two libraries of which one is named only in `config`, a third on a drive that is not there, a demo, a tool,
    /// a soundtrack, a beta branch, a manifest cut off while it is written and one of a newer Steam.
    #[test]
    fn a_steam_folder_with_everything_in_it() {
        let root = std::env::temp_dir().join(format!("hex-steam-all-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (steam, two) = (root.join("Steam"), root.join("Вторая библиотека"));
        let write = |p: PathBuf, t: &str| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        };
        let esc = |p: &Path| p.to_string_lossy().replace('\\', "\\\\");
        write(steam.join("steamapps/libraryfolders.vdf"), &format!("\"libraryfolders\" {{ \"0\" {{ \"path\" \"{}\" }}", esc(&steam)));
        write(
            steam.join("config/libraryfolders.vdf"),
            &format!(
                "\"libraryfolders\" {{ \"0\" {{ \"path\" \"{}\" }} \"1\" {{ \"path\" \"{}\" }} \"2\" {{ \"path\" \"Q:\\\\Gone\" }} }}",
                esc(&steam),
                esc(&two)
            ),
        );
        let app = |lib: &Path, id: u32, name: &str, dir: &str, flags: u32, more: &str| {
            std::fs::create_dir_all(lib.join("steamapps/common").join(dir)).unwrap();
            write(
                lib.join(format!("steamapps/appmanifest_{id}.acf")),
                &format!(
                    "\"AppState\" {{ \"appid\" \"{id}\" \"name\" \"{name}\" \"StateFlags\" \"{flags}\" \"installdir\" \"{dir}\" \"SizeOnDisk\" \"7\" {more} }}"
                ),
            );
        };
        app(&steam, 1091500, "Cyberpunk 2077", "Cyberpunk 2077", 4, "\"LastOwner\" \"76561190000000000\"");
        app(&two, 10, "Игра", "Игра", 6, "\"UserConfig\" { \"BetaKey\" \"public_beta\" } \"NewIn2030\" { \"a\" { \"b\" \"c\" } }");
        app(&two, 20, "Some Game Demo", "demo", 4, "");
        app(&two, 30, "Tool", "tool", 4, "");
        app(&two, 40, "Soundtrack", "ost", 4, "");
        app(&two, 50, "Removed Demo", "gone", 4, "");
        app(&two, 70, "Some Game - Public Test", "pts", 4, "");
        app(&two, 80, "Some Game Playtest", "playtest", 4, "");
        app(&two, 90, "Tool - Public Test", "tooltest", 4, "");
        app(&two, 100, "Other Playtest", "loading", 2, "");
        app(&two, 110, "Proton 9.0", "Proton 9.0", 4, "");
        std::fs::remove_dir_all(two.join("steamapps/common/gone")).unwrap();
        write(two.join("steamapps/appmanifest_60.acf"), "\"AppState\" { \"appid\" \"60\" \"name\" \"Ha");
        let mut d = load(&steam);
        for (id, k) in [(1091500, "game"), (20, "Demo"), (30, "Tool"), (40, "Music"), (50, "demo"), (70, "Beta"), (90, "Tool")] {
            d.meta.insert(id, AppMeta { name: None, kind: Some(k.into()) });
        }
        let g = build_games(&d);
        let mut ids: Vec<&str> = g.iter().filter(|g| g.installed).map(|g| g.native_id.as_str()).collect();
        ids.sort_unstable();
        assert_eq!(ids, ["10", "1091500", "20", "70", "80"], "{g:?}");
        assert!(g.iter().all(|g| g.installed), "a demo that was removed is not offered, a playtest that is not there yet neither");
        assert!(g.iter().all(|g| g.exe_hint.is_none()), "any program of the folder is the game");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn non_game_names() {
        for n in [
            "Wallpaper Engine",
            "Proton 9.0",
            "Proton Experimental",
            "Proton EasyAntiCheat Runtime",
            "Some Game Playtest",
            "Steam Linux Runtime 3.0 (sniper)",
            "PUBG: Test Server",
            "Dune: Awakening Public Test Client",
            "SMITE - Public Test",
            "Foo Dedicated Server",
        ] {
            assert!(is_non_game_name(n), "{n}");
        }
        for n in ["Counter-Strike 2", "Back 4 Blood Beta", "Test Drive Unlimited", "Protonwood", "Proton Pulse"] {
            assert!(!is_non_game_name(n), "{n}");
        }
    }

    #[test]
    fn commands() {
        let s = SteamSource::new();
        let game = Game::merge(ScannedGame::new(Source::Steam, "578080", "PUBG", true), &UserState::default());
        assert_eq!(s.launch_cmd(&game).unwrap(), LaunchCmd::uri("steam://rungameid/578080"));
        assert_eq!(s.install_cmd(&game).unwrap(), LaunchCmd::uri("steam://install/578080"));
        assert_eq!(s.open_launcher_cmd().unwrap(), LaunchCmd::uri("steam://open/games"));
        let bad = Game::merge(ScannedGame::new(Source::Steam, "abc", "x", true), &UserState::default());
        assert!(s.launch_cmd(&bad).is_err());
    }

    #[test]
    fn art_layouts() {
        let base = std::env::temp_dir().join(format!("hex-steam-art-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let flat = base.join("1");
        std::fs::create_dir_all(&flat).unwrap();
        for f in ["library_600x900.jpg", "library_hero.jpg", "logo.png", "d866cae7ea1e471fdbc206287111f1b642373bd9.jpg"] {
            std::fs::write(flat.join(f), b"x").unwrap();
        }
        let a = find_art(&flat);
        assert!(a.cover.unwrap().ends_with("library_600x900.jpg"));
        assert!(a.hero.is_some() && a.logo.is_some() && a.icon.is_some());

        let nested = base.join("2");
        for (d, f) in [("aa", "library_capsule.jpg"), ("bb", "library_hero.jpg"), ("cc", "logo.png")] {
            std::fs::create_dir_all(nested.join(d)).unwrap();
            std::fs::write(nested.join(d).join(f), b"x").unwrap();
        }
        let a = find_art(&nested);
        assert!(a.cover.unwrap().ends_with("library_capsule.jpg"));
        assert!(a.hero.is_some() && a.logo.is_some() && a.icon.is_none());
        assert_eq!(find_art(&base.join("missing")), Art::default());
        let _ = std::fs::remove_dir_all(&base);
    }
}
