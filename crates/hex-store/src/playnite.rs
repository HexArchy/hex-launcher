//! Playnite import. Reads an export produced by `tools/export-playnite.ps1` (which works on COPIES of
//! Playnite's LiteDB files); never writes to or starts Playnite.
//!
//! What lands in the store:
//! * the import layer (`Store::set_imported`): every Playnite game as a `ScannedGame`, never "installed"
//!   (install state belongs to the launcher adapters), with its art copied into `covers/<id>/`
//!   (backgrounds and covers larger than screen size are re-encoded as JPEG);
//! * user state: playtime and last played (max with what Hex Launcher already has), favourite / hidden (only ever set).
//!
//! Re-running is idempotent: the layer is replaced, state is merged with `max`, unchanged images are skipped.

use crate::images::{self, Outcome};
use crate::{Store, StoreError};
use hex_core::{ScannedGame, Source};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const PLUGIN_STEAM: &str = "cb91dfc9-b977-43bf-8e70-55f46e410fab";
pub const PLUGIN_EPIC: &str = "00000002-dbd1-46c6-b5d0-b1ba559d10e4";
pub const PLUGIN_GOG: &str = "aebe8b7c-6dc3-4a66-af31-e7375c6b5e9e";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportReport {
    /// Playnite games that a live launcher scan already knows (by id or title).
    pub matched: u32,
    /// Playnite games with no counterpart in the current live library (kept as not-installed entries).
    pub unmatched: u32,
    /// Games written to the import layer.
    pub imported: u32,
    /// Games per source wire name (`steam`, `epic`, ...).
    pub per_source: BTreeMap<String, u32>,
    /// Same id twice in the export: the copy with more playtime was kept.
    pub duplicates: u32,
    pub images_copied: u32,
    pub images_resized: u32,
    pub images_cached: u32,
    /// An image path in the export that could not be read or written.
    pub images_failed: u32,
}

#[derive(Debug, Clone)]
pub struct ImportOptions {
    /// Optional folder with hand-made art named `<slug>-cover.jpg` / `<slug>-background.png` (slug of the game title) for games Playnite has no art for. Default: none.
    pub art_dir: Option<PathBuf>,
    /// Longest side limits (w, h) for backgrounds and covers.
    pub hero_max: (u32, u32),
    pub cover_max: (u32, u32),
}

impl Default for ImportOptions {
    fn default() -> Self {
        ImportOptions { art_dir: None, hero_max: (2560, 1440), cover_max: (1200, 1800) }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Export {
    games: Vec<PGame>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct PGame {
    id: Option<String>,
    title: Option<String>,
    plugin_id: Option<String>,
    game_id: Option<String>,
    playtime_secs: i64,
    last_played: Option<i64>,
    install_dir: Option<String>,
    favorite: bool,
    hidden: bool,
    cover: Option<String>,
    background: Option<String>,
    icon: Option<String>,
}

impl Default for PGame {
    fn default() -> Self {
        PGame {
            id: None,
            title: None,
            plugin_id: None,
            game_id: None,
            playtime_secs: 0,
            last_played: None,
            install_dir: None,
            favorite: false,
            hidden: false,
            cover: None,
            background: None,
            icon: None,
        }
    }
}

fn nz(s: &Option<String>) -> Option<&str> {
    s.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

/// Playnite plugin id (+ heuristics for hand-added games) -> launcher and native id.
fn map_source(g: &PGame) -> (Source, String) {
    let plugin = nz(&g.plugin_id).unwrap_or("").to_ascii_lowercase();
    let gid = nz(&g.game_id).map(str::to_string);
    let title = nz(&g.title).unwrap_or("").to_lowercase();
    let dir = nz(&g.install_dir).unwrap_or("").to_lowercase();
    match (plugin.as_str(), gid) {
        (PLUGIN_STEAM, Some(id)) => (Source::Steam, id),
        (PLUGIN_EPIC, Some(id)) => (Source::Epic, id),
        (PLUGIN_GOG, Some(id)) => (Source::Gog, id),
        // Riot titles live under a "Riot Games" folder and have no Playnite plugin: native id = slug of the title ("valorant")
        _ if dir.contains("riot games") && !title.is_empty() => (Source::Riot, hex_sources::util::slugify(&title)),
        _ => (Source::Custom, nz(&g.id).unwrap_or(nz(&g.title).unwrap_or("unknown")).to_string()),
    }
}

/// Import an export file produced by `tools/export-playnite.ps1`.
pub fn import_export_file(store: &mut Store, export_json: &Path, opts: &ImportOptions) -> Result<ImportReport, StoreError> {
    let bytes = std::fs::read(export_json)?;
    let text = String::from_utf8_lossy(&bytes);
    let export: Export = serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
    import_games(store, export.games, opts)
}

fn import_games(store: &mut Store, games: Vec<PGame>, opts: &ImportOptions) -> Result<ImportReport, StoreError> {
    let mut rep = ImportReport::default();
    let covers = store.paths().covers();

    // one entry per launcher id (most played wins)
    let mut chosen: BTreeMap<String, (Source, String, PGame)> = BTreeMap::new();
    for g in games {
        if nz(&g.title).is_none() {
            continue;
        }
        let (src, native) = map_source(&g);
        let id = src.make_id(&native);
        match chosen.get(&id) {
            Some((_, _, old)) if old.playtime_secs >= g.playtime_secs => rep.duplicates += 1,
            Some(_) => {
                rep.duplicates += 1;
                chosen.insert(id, (src, native, g));
            }
            None => {
                chosen.insert(id, (src, native, g));
            }
        }
    }

    let mut layer = Vec::new();
    let mut states = Vec::new();
    for (id, (src, native, g)) in chosen {
        let mut s = ScannedGame::new(src, native, nz(&g.title).unwrap_or_default(), false);
        let dir = covers.join(images::dir_name(&id));

        let (mut cover, mut hero) = (nz(&g.cover).map(PathBuf::from), nz(&g.background).map(PathBuf::from));
        let icon = nz(&g.icon).map(PathBuf::from);
        if let Some(art) = &opts.art_dir {
            let slug = hex_sources::util::slugify(nz(&g.title).unwrap_or_default());
            let pick = |cur: Option<PathBuf>, name: String| match cur {
                Some(p) if p.is_file() => Some(p),
                other => Some(art.join(name)).filter(|p| p.is_file()).or(other),
            };
            cover = pick(cover, format!("{slug}-cover.jpg"));
            hero = pick(hero, format!("{slug}-background.png"));
        }
        let put = |src_path: Option<PathBuf>, stem: &str, max: (u32, u32), rep: &mut ImportReport| -> Option<PathBuf> {
            let p = src_path?;
            match images::cache_image(&p, &dir, stem, max) {
                Ok((dest, o)) => {
                    match o {
                        Outcome::Copied => rep.images_copied += 1,
                        Outcome::Resized => rep.images_resized += 1,
                        Outcome::Cached => rep.images_cached += 1,
                    }
                    Some(dest)
                }
                Err(_) => {
                    rep.images_failed += 1;
                    None
                }
            }
        };
        s.cover = put(cover, "cover", opts.cover_max, &mut rep);
        s.hero = put(hero, "hero", opts.hero_max, &mut rep);
        s.icon = put(icon, "icon", (256, 256), &mut rep);

        *rep.per_source.entry(src.as_str().to_string()).or_default() += 1;
        states.push((id, g.playtime_secs.max(0) as u64, g.last_played.filter(|t| *t > 0), g.favorite, g.hidden));
        layer.push(s);
    }
    rep.imported = layer.len() as u32;

    store.set_imported(layer);
    for (id, playtime, last, fav, hid) in states {
        if store.is_live(&id) {
            rep.matched += 1;
        } else {
            rep.unmatched += 1;
        }
        let u = store.user_state_mut(&id)?;
        u.playtime_secs = u.playtime_secs.max(playtime);
        u.last_played = match (u.last_played, last) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
        u.favorite |= fav;
        u.hidden |= hid;
    }
    store.save()?;
    Ok(rep)
}

/// Import from `path`: either an export JSON file, or the Playnite install found on this PC, for which
/// `tools/export-playnite.ps1` is run first (it reads copies of the `.db` files). The script is only looked up next to the
/// executable (the installed layout) or, for a development build under a `target` folder, in the repository's `tools`.
pub fn import_playnite(store: &mut Store, playnite_dir: &Path) -> Result<ImportReport, StoreError> {
    if playnite_dir.is_file() {
        return import_export_file(store, playnite_dir, &ImportOptions::default());
    }
    let loc = locate_at(playnite_dir).ok_or_else(|| StoreError::Other("no Playnite library at that path".into()))?;
    let out = run_export(&loc, &store.paths().root.join("tmp"))?;
    let r = import_export_file(store, &out, &ImportOptions::default());
    let _ = std::fs::remove_file(&out);
    r
}

/// A Playnite install: its data folder (has `library\games.db`) and the folder with `LiteDB.dll`.
/// They are the same folder in a portable install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    pub data: PathBuf,
    pub app: PathBuf,
}

fn has_library(dir: &Path) -> bool {
    dir.join("library").join("games.db").is_file()
}

/// Pure part of [`locate`]: `extra_app_dirs` are install folders found elsewhere (override, running Playnite), then the usual ones.
fn locate_in(extra_app_dirs: &[PathBuf], appdata: Option<&Path>, local: Option<&Path>, program_files: &[PathBuf]) -> Option<Location> {
    let mut apps: Vec<PathBuf> = extra_app_dirs.to_vec();
    apps.extend(local.map(|l| l.join("Playnite")));
    apps.extend(program_files.iter().map(|p| p.join("Playnite")));
    let roaming = appdata.map(|a| a.join("Playnite")).filter(|d| has_library(d));
    apps.into_iter().filter(|a| a.join("LiteDB.dll").is_file()).find_map(|app| {
        // portable installs keep `library` next to the executable; normal ones in %APPDATA%
        let data = if has_library(&app) { Some(app.clone()) } else { roaming.clone() };
        data.map(|data| Location { data, app })
    })
}

/// Find Playnite on this PC: `HEX_PLAYNITE_DIR` (install folder), the folder of a running Playnite (covers portable and
/// custom locations), `%LOCALAPPDATA%\Playnite`, `%ProgramFiles%\Playnite`. File checks and one process-name listing only.
pub fn locate() -> Option<Location> {
    let mut extra: Vec<PathBuf> = Vec::new();
    extra.extend(std::env::var_os("HEX_PLAYNITE_DIR").map(PathBuf::from));
    for p in crate::procs::ProcessSource::snapshot(&crate::procs::SystemProcesses) {
        if p.name.to_ascii_lowercase().starts_with("playnite.") {
            if let Some(dir) = p.image.as_deref().and_then(Path::parent) {
                extra.push(dir.to_path_buf());
            }
        }
    }
    let var = |n: &str| std::env::var_os(n).map(PathBuf::from);
    let pf: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"].iter().filter_map(|n| var(n)).collect();
    locate_in(&extra, var("APPDATA").as_deref(), var("LOCALAPPDATA").as_deref(), &pf)
}

/// A folder the user (or a previous detection) gave: either a data folder or an install folder.
fn locate_at(dir: &Path) -> Option<Location> {
    let found = locate();
    match found {
        Some(l) if l.data == dir || l.app == dir => Some(l),
        _ if has_library(dir) && dir.join("LiteDB.dll").is_file() => Some(Location { data: dir.to_path_buf(), app: dir.to_path_buf() }),
        other => other.filter(|_| has_library(dir)).map(|l| Location { data: dir.to_path_buf(), ..l }),
    }
}

/// Can a Playnite library be imported here? `(found, data dir, reason)`; reason is `ok`, `no-playnite`, `no-exporter` or `no-powershell`.
pub fn detect() -> (bool, Option<PathBuf>, &'static str) {
    let (loc, reason) = detect_location();
    (reason == "ok", loc.map(|l| l.data), reason)
}

/// Like [`detect`] but returns the whole [`Location`]. File existence checks only: nothing is started or read.
pub fn detect_location() -> (Option<Location>, &'static str) {
    let Some(loc) = locate() else { return (None, "no-playnite") };
    if find_script().is_none() {
        return (Some(loc), "no-exporter");
    }
    let ps = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("System32")
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe");
    if !ps.is_file() {
        return (Some(loc), "no-powershell");
    }
    (Some(loc), "ok")
}

/// Run `tools/export-playnite.ps1` on a Playnite install (it works on copies of the databases) and return the JSON file it wrote
/// inside `scratch` (the app's own folder, never the shared temp directory; the caller removes the file). Takes no store lock.
pub fn run_export(loc: &Location, scratch: &Path) -> Result<PathBuf, StoreError> {
    let script = find_script().ok_or_else(|| StoreError::Other("tools/export-playnite.ps1 not found".into()))?;
    std::fs::create_dir_all(scratch)?;
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    let out = scratch.join(format!("playnite-export-{}-{nanos}.json", std::process::id()));
    let _ = std::fs::remove_file(&out);
    let mut cmd = std::process::Command::new(crate::sysdir::powershell());
    cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"]).arg(&script);
    cmd.arg("-Out").arg(&out).arg("-PlayniteData").arg(&loc.data).arg("-PlayniteApp").arg(&loc.app);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let o = cmd.output()?;
    if !o.status.success() {
        return Err(StoreError::Other(format!(
            "export script failed: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        )));
    }
    Ok(out)
}

/// Where the bundled script may be, for an executable at `exe`: `<exe dir>\tools` (installed layout) and, when the exe sits in a
/// cargo `target` folder (development), `<repo>\tools`. Never the current directory, never an arbitrary parent.
fn script_candidates(exe: &Path) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(dir) = exe.parent() {
        v.push(dir.join("tools").join("export-playnite.ps1"));
        if let Some(target) = dir.ancestors().find(|a| a.file_name().is_some_and(|n| n == "target")) {
            if let Some(repo) = target.parent() {
                v.push(repo.join("tools").join("export-playnite.ps1"));
            }
        }
    }
    v
}

fn find_script() -> Option<PathBuf> {
    script_candidates(&std::env::current_exe().ok()?).into_iter().find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Paths;
    use hex_core::LauncherInfo;
    use hex_sources::ScanReport;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-test-pn-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn maps_plugins_and_imports_state_and_art() {
        let d = tmp("import");
        let files = d.join("files");
        std::fs::create_dir_all(&files).unwrap();
        image::RgbImage::from_pixel(600, 900, image::Rgb([1, 2, 3])).save(files.join("c.jpg")).unwrap();
        image::RgbImage::from_pixel(3840, 2160, image::Rgb([9, 9, 9])).save(files.join("bg.png")).unwrap();
        std::fs::write(files.join("i.ico"), b"\0\0\x01\0").unwrap();
        let art = d.join("art");
        std::fs::create_dir_all(&art).unwrap();
        image::RgbImage::from_pixel(100, 150, image::Rgb([5, 5, 5])).save(art.join("valorant-cover.jpg")).unwrap();
        image::RgbImage::from_pixel(200, 100, image::Rgb([5, 5, 5])).save(art.join("valorant-background.png")).unwrap();

        let p = |f: &str| files.join(f).to_string_lossy().replace('\\', "\\\\");
        let json = format!(
            "\u{feff}{{\"version\":1,\"games\":[\
             {{\"id\":\"a\",\"title\":\"Rainbow Six Siege\",\"pluginId\":\"{PLUGIN_STEAM}\",\"gameId\":\"359550\",\"playtimeSecs\":698460,\"lastPlayed\":1698697885,\"installed\":true,\"installDir\":\"D:\\\\x\",\"favorite\":false,\"hidden\":false,\"cover\":\"{c}\",\"background\":\"{b}\",\"icon\":\"{i}\"}},\
             {{\"id\":\"a2\",\"title\":\"Rainbow Six Siege\",\"pluginId\":\"{PLUGIN_STEAM}\",\"gameId\":\"359550\",\"playtimeSecs\":5}},\
             {{\"id\":\"b\",\"title\":\"Hades II\",\"pluginId\":\"{PLUGIN_EPIC}\",\"gameId\":\"Sugar\",\"playtimeSecs\":60,\"favorite\":true,\"cover\":\"C:\\\\no\\\\such.jpg\"}},\
             {{\"id\":\"c\",\"title\":\"Witcher\",\"pluginId\":\"{PLUGIN_GOG}\",\"gameId\":\"1207658924\",\"playtimeSecs\":0}},\
             {{\"id\":\"v\",\"title\":\"VALORANT\",\"pluginId\":\"00000000-0000-0000-0000-000000000000\",\"gameId\":\"711d\",\"installDir\":\"C:\\\\Riot Games\",\"playtimeSecs\":0}},\
             {{\"id\":\"m\",\"title\":\"My Tool\",\"pluginId\":\"00000000-0000-0000-0000-000000000000\",\"playtimeSecs\":10,\"lastPlayed\":0,\"hidden\":true}},\
             {{\"id\":\"n\",\"title\":null}}\
             ]}}",
            c = p("c.jpg"),
            b = p("bg.png"),
            i = p("i.ico"),
        );
        let export = d.join("export.json");
        std::fs::write(&export, json).unwrap();

        let mut st = Store::open(Paths::new(d.join("data"))).unwrap();
        // the live Steam scan already knows R6 (installed) and nothing else
        let mut live = ScannedGame::new(Source::Steam, "359550", "Rainbow Six Siege", true);
        live.install_dir = Some(PathBuf::from("D:\\x"));
        st.apply_scan(vec![ScanReport { source: Source::Steam, info: LauncherInfo::default(), result: Ok(vec![live]) }]).unwrap();

        let opts = ImportOptions { art_dir: Some(art.clone()), ..Default::default() };
        let r = import_export_file(&mut st, &export, &opts).unwrap();
        assert_eq!((r.imported, r.duplicates, r.matched, r.unmatched), (5, 1, 1, 4));
        assert_eq!(r.per_source["steam"], 1);
        assert_eq!((r.per_source["epic"], r.per_source["gog"], r.per_source["riot"], r.per_source["custom"]), (1, 1, 1, 1));
        assert_eq!(r.images_resized, 1, "4K background -> screen-sized jpeg");
        assert_eq!(r.images_failed, 1, "missing cover path counted, not fatal");

        let g = st.game("steam:359550").unwrap();
        assert!(g.installed, "install state comes from the live scan, not Playnite");
        assert_eq!((g.playtime_secs, g.last_played), (698460, Some(1698697885)));
        let hero = g.hero.unwrap();
        assert!(hero.starts_with(st.paths().covers()) && hero.extension().unwrap() == "jpg");
        assert_eq!(image::image_dimensions(&hero).unwrap(), (2560, 1440));
        assert!(g.cover.unwrap().is_file() && g.icon.unwrap().is_file());
        assert!(st.is_image_allowed(&hero));

        let h = st.game("epic:Sugar").unwrap();
        assert!(h.favorite && !h.installed && h.cover.is_none());
        let v = st.game("riot:valorant").unwrap();
        assert!(v.cover.unwrap().is_file() && v.hero.unwrap().is_file(), "VALORANT art from the assets folder");
        let m = st.game("custom:m").unwrap();
        assert!(m.hidden && m.last_played.is_none());
        assert_eq!(st.games().len(), 5);

        // play in Hex Launcher, then re-import: nothing is doubled or lost
        st.record_session("steam:359550", hex_core::Session { start: 1_800_000_000, secs: 3600 }).unwrap();
        let r2 = import_export_file(&mut st, &export, &opts).unwrap();
        assert_eq!(r2.images_resized, 0);
        assert!(r2.images_cached >= 4);
        let g = st.game("steam:359550").unwrap();
        assert_eq!(g.playtime_secs, 698460 + 3600);
        assert_eq!(g.last_played, Some(1_800_000_000));

        // survives a restart
        let st2 = Store::open(Paths::new(d.join("data"))).unwrap();
        assert_eq!(st2.games().len(), 5);
        assert_eq!(st2.game("steam:359550").unwrap().playtime_secs, 698460 + 3600);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn same_game_on_two_launchers_is_one_tile() {
        let d = tmp("tile");
        let json = format!(
            "{{\"games\":[\
             {{\"id\":\"1\",\"title\":\"Control\",\"pluginId\":\"{PLUGIN_STEAM}\",\"gameId\":\"870780\",\"playtimeSecs\":100}},\
             {{\"id\":\"2\",\"title\":\"CONTROL\",\"pluginId\":\"{PLUGIN_EPIC}\",\"gameId\":\"Calluna\",\"playtimeSecs\":50}}]}}"
        );
        let export = d.join("e.json");
        std::fs::write(&export, json).unwrap();
        let mut st = Store::open(Paths::new(d.join("data"))).unwrap();
        import_export_file(&mut st, &export, &ImportOptions { art_dir: None, ..Default::default() }).unwrap();
        let games = st.games();
        assert_eq!(games.len(), 1);
        assert_eq!((games[0].id.as_str(), games[0].playtime_secs), ("steam:870780", 150));
        assert_eq!(st.alternatives("steam:870780")[0].id, "epic:Calluna");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn broken_export_is_an_error() {
        let d = tmp("bad");
        let f = d.join("e.json");
        std::fs::write(&f, "[1,2").unwrap();
        let mut st = Store::open(Paths::new(d.join("data"))).unwrap();
        assert!(import_export_file(&mut st, &f, &ImportOptions::default()).is_err());
        assert!(import_export_file(&mut st, &d.join("missing.json"), &ImportOptions::default()).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod locate_tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-test-pnloc-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn lib(dir: &Path) {
        std::fs::create_dir_all(dir.join("library")).unwrap();
        std::fs::write(dir.join("library").join("games.db"), b"x").unwrap();
    }

    #[test]
    fn finds_portable_and_normal_installs() {
        let d = tmp("a");
        // portable: everything in one folder, found through a running process / override
        let port = d.join("Tools").join("PlayniteLite");
        lib(&port);
        std::fs::write(port.join("LiteDB.dll"), b"x").unwrap();
        let l = locate_in(&[port.clone()], None, None, &[]).unwrap();
        assert_eq!((l.data, l.app), (port.clone(), port.clone()));
        // normal: app in LocalAppData, data in Roaming
        let local = d.join("Local");
        let roaming = d.join("Roaming");
        std::fs::create_dir_all(local.join("Playnite")).unwrap();
        std::fs::write(local.join("Playnite").join("LiteDB.dll"), b"x").unwrap();
        lib(&roaming.join("Playnite"));
        let l = locate_in(&[], Some(&roaming), Some(&local), &[]).unwrap();
        assert_eq!((l.data, l.app), (roaming.join("Playnite"), local.join("Playnite")));
        // nothing there
        assert!(locate_in(&[], Some(&d.join("none")), Some(&d.join("none")), &[]).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(windows)] // the Playnite export is a Windows feature: its paths are Windows paths
    #[test]
    fn script_is_only_looked_up_beside_the_exe_or_in_the_dev_repo() {
        let c = script_candidates(Path::new(r"C:\Apps\Hex\hex-launcher.exe"));
        assert_eq!(c, vec![PathBuf::from(r"C:\Apps\Hex\tools\export-playnite.ps1")]);
        let c = script_candidates(Path::new(r"C:\dev\hex\target\release\hex-launcher.exe"));
        assert!(c.contains(&PathBuf::from(r"C:\dev\hex\tools\export-playnite.ps1")));
        assert_eq!(c.len(), 2);
        // a Downloads folder with a foreign tools dir is never searched
        let c = script_candidates(Path::new(r"C:\Users\x\Downloads\Hex\hex-launcher.exe"));
        assert_eq!(c.len(), 1);
    }
}
