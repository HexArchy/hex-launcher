//! Epic Games adapter: read-only. Installed games come from `%ProgramData%\Epic\EpicGamesLauncher\Data\Manifests\*.item`
//! (the classic launcher) and from the per-user launcher (installed under `%LocalAppData%\Epic Games\Launcher`), which keeps
//! its installs in `installations.jsonl` of its data folder (`HKCU\Software\Epic Games\EpicGamesLauncher\AppDataPath`, by
//! default `%LocalAppData%\com.epicgames.eglv2`); owned titles from the classic launcher's catalog cache
//! (`Data\Catalog\catcache.bin`) when it exists. Launching goes through the `com.epicgames.launcher://` protocol; nothing is
//! executed here.

use crate::reg;
use crate::util::{exe_from_command, program_data, read_text, win_path};
use base64::Engine;
use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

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
        self.data_root
            .clone()
            .or_else(|| program_data().map(|p| p.join("Epic").join("EpicGamesLauncher").join("Data")))
            .or_else(|| crate::util::unix_store_root(hex_platform::StoreId::Epic))
    }
    fn exe(&self) -> Option<PathBuf> {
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

fn is_games_category(cats: &[String]) -> bool {
    cats.is_empty() || cats.iter().any(|c| c == "games" || c.starts_with("games/"))
}

/// One `.item` manifest -> an installed game (None for DLC, engines, incomplete installs, malformed files).
pub fn parse_item(text: &str) -> Option<ScannedGame> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let app = v.get("AppName")?.as_str()?.to_string();
    let title = v.get("DisplayName")?.as_str()?.to_string();
    if let Some(main) = v.get("MainGameAppName").and_then(|x| x.as_str()) {
        if !main.is_empty() && main != app {
            return None; // DLC
        }
    }
    let cats: Vec<String> =
        v.get("AppCategories").and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|c| c.as_str().map(str::to_lowercase)).collect()).unwrap_or_default();
    if !is_games_category(&cats) || app.starts_with("UE_") {
        return None;
    }
    let mut g = ScannedGame::new(Source::Epic, app, title, false);
    let incomplete = v.get("bIsIncompleteInstall").and_then(|x| x.as_bool()).unwrap_or(false);
    let loc = v.get("InstallLocation").and_then(|x| x.as_str()).filter(|s| !s.is_empty()).map(win_path);
    if let Some(loc) = loc.filter(|l| l.is_dir()) {
        g.installed = !incomplete;
        g.install_dir = Some(loc);
    }
    g.size_bytes = v.get("InstallSize").and_then(|x| x.as_u64()).filter(|&n| n > 0);
    g.exe_hint =
        v.get("LaunchExecutable").and_then(|x| x.as_str()).filter(|s| !s.is_empty()).map(|s| if cfg!(windows) { s.replace('/', "\\") } else { s.to_string() });
    if !g.installed {
        g.install_dir = None;
        g.size_bytes = None;
    }
    Some(g)
}

/// Owned games from the decoded catalog cache JSON (array of catalog items).
pub fn parse_catalog(json: &str) -> Vec<ScannedGame> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(json) else { return Vec::new() };
    let mut out = Vec::new();
    for it in items {
        let Some(title) = it.get("title").and_then(|x| x.as_str()) else { continue };
        let Some(app) = it.pointer("/releaseInfo/0/appId").and_then(|x| x.as_str()) else { continue };
        if it.get("mainGameItem").map(|m| !m.is_null()).unwrap_or(false) {
            continue; // DLC
        }
        let cats: Vec<String> = it
            .get("categories")
            .and_then(|x| x.as_array())
            .map(|a| a.iter().filter_map(|c| c.get("path").and_then(|p| p.as_str()).map(str::to_lowercase)).collect())
            .unwrap_or_default();
        if cats.is_empty() || !cats.iter().any(|c| c == "games" || c.starts_with("games/")) {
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

/// One install of the per-user launcher (a line of `installations.jsonl`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserInstall {
    pub app: String,
    pub namespace: String,
    pub item: String,
    pub dir: String,
    pub exe: Option<String>,
}

/// `%LocalAppData%\com.epicgames.eglv2` (or where the launcher's registry value points). `None` off Windows.
pub fn user_data_root() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    reg::string(reg::Hive::Cu, r"Software\Epic Games\EpicGamesLauncher", "AppDataPath")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("com.epicgames.eglv2")))
        .filter(|p| p.is_dir())
}

fn json(text: &str) -> Option<Value> {
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

/// `installations.jsonl` is a log: a header line, then one line per write of an install; the last line of an install wins.
/// Incomplete installs and lines without a folder are dropped.
pub fn parse_installations(text: &str) -> Vec<UserInstall> {
    let mut by_id: BTreeMap<String, Option<UserInstall>> = BTreeMap::new();
    for v in text.lines().map(str::trim).filter(|l| !l.is_empty()).filter_map(json) {
        let s = |k: &str| v.get(k).and_then(|x| x.as_str()).map(str::to_string).filter(|x| !x.is_empty());
        let Some(id) = s("installationId") else { continue };
        let gone = v.get("complete").and_then(|x| x.as_bool()) != Some(true) || v.get("removed").and_then(|x| x.as_bool()) == Some(true);
        let one = match (gone, s("artifactId"), s("dir")) {
            (false, Some(app), Some(dir)) => {
                Some(UserInstall { app, namespace: s("namespace").unwrap_or_default(), item: s("itemId").unwrap_or_default(), dir, exe: s("launchExecutable") })
            }
            _ => None,
        };
        by_id.insert(id, one);
    }
    by_id.into_values().flatten().collect()
}

/// The installs of the per-user launcher as games. Titles, sizes and the DLC filter come from the launcher's copy of the
/// classic manifests (`import-scan\v1-items\*.item`) when it has one; otherwise the app name stands in for the title.
pub fn scan_user_data(root: &Path) -> Vec<ScannedGame> {
    let Ok(text) = read_text(&root.join("installations.jsonl")) else { return Vec::new() };
    let mut meta: BTreeMap<String, ScannedGame> = BTreeMap::new();
    let mut skip: Vec<String> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(root.join("import-scan").join("v1-items")) {
        for e in rd.flatten().filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("item"))) {
            let Ok(t) = read_text(&e.path()) else { continue };
            match parse_item(&t) {
                Some(mut g) => {
                    // the size of the copy, whatever its folder says (the install itself is checked below)
                    g.size_bytes = json(&t).and_then(|v| v.get("InstallSize")?.as_u64()).filter(|&n| n > 0);
                    meta.insert(g.native_id.clone(), g);
                }
                // DLC, engines: not games of their own
                None => skip.extend(json(&t).and_then(|v| v.get("AppName")?.as_str().map(str::to_string))),
            }
        }
    }
    let mut out = Vec::new();
    for i in parse_installations(&text) {
        if skip.contains(&i.app) || i.app.starts_with("UE_") {
            continue;
        }
        let dir = win_path(&i.dir);
        let m = meta.remove(&i.app);
        let title = m.as_ref().map(|g| g.title.clone()).unwrap_or_else(|| i.app.clone());
        let mut g = ScannedGame::new(Source::Epic, i.app.clone(), title, false);
        if dir.is_dir() {
            g.installed = true;
            g.install_dir = Some(dir);
            g.size_bytes = m.as_ref().and_then(|g| g.size_bytes);
        }
        g.exe_hint = i.exe.map(|s| if cfg!(windows) { s.replace('/', "\\") } else { s }).or_else(|| m.and_then(|g| g.exe_hint));
        out.push(g);
    }
    out
}

/// The launcher's full app path (`namespace:item:app`) of a game, for the launch link; `None` when unknown.
fn catalog_path(app: &str, data: Option<&Path>, user: Option<&Path>) -> Option<String> {
    let from_user = user
        .and_then(|u| read_text(&u.join("installations.jsonl")).ok())
        .and_then(|t| parse_installations(&t).into_iter().find(|i| i.app == app && !i.namespace.is_empty() && !i.item.is_empty()));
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

pub fn scan_data(data: &Path) -> Vec<ScannedGame> {
    let mut by_id: BTreeMap<String, ScannedGame> = BTreeMap::new();
    if let Ok(rd) = std::fs::read_dir(data.join("Manifests")) {
        for e in rd.flatten() {
            if e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("item")) {
                if let Some(g) = read_text(&e.path()).ok().and_then(|t| parse_item(&t)) {
                    by_id.insert(g.native_id.clone(), g);
                }
            }
        }
    }
    if let Ok(raw) = std::fs::read(data.join("Catalog").join("catcache.bin")) {
        if let Some(json) = decode_catcache(&raw) {
            for g in parse_catalog(&json) {
                by_id.entry(g.native_id.clone()).or_insert(g);
            }
        }
    }
    let mut v: Vec<_> = by_id.into_values().collect();
    v.sort_by_key(|g| g.title.to_lowercase());
    v
}

impl LibrarySource for EpicSource {
    fn id(&self) -> Source {
        Source::Epic
    }
    fn detect(&self) -> LauncherInfo {
        let exe = self.exe();
        // the macOS client is an app bundle, not an exe: its manifests folder is the proof
        let installed = exe.is_some()
            || self.user_data().is_some_and(|u| u.join("installations.jsonl").is_file())
            || (!cfg!(windows) && (self.data().is_some_and(|d| d.join("Manifests").is_dir()) || crate::heroic::installed().is_some()));
        LauncherInfo { installed, exe }
    }
    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        let mut out = self.data().map(|d| scan_data(&d)).unwrap_or_default();
        // the per-user launcher: its installs win over what the classic launcher still lists (a game moved over, or reinstalled)
        if let Some(u) = self.user_data() {
            for g in scan_user_data(&u) {
                match out.iter_mut().find(|o| o.native_id == g.native_id) {
                    Some(o) if g.installed || !o.installed => {
                        let title = if g.title == g.native_id { o.title.clone() } else { g.title.clone() };
                        *o = ScannedGame { title, size_bytes: g.size_bytes.or(o.size_bytes), ..g };
                    }
                    Some(_) => {}
                    None => out.push(g),
                }
            }
            out.sort_by_key(|g| g.title.to_lowercase());
        }
        // Linux / macOS: Heroic's Epic games (nothing on Windows)
        crate::heroic::merge_into(Source::Epic, &mut out);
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
        Ok(LaunchCmd::uri(format!("com.epicgames.launcher://apps/{}?action=install", game.native_id())))
    }
    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        match self.exe() {
            Some(e) => Ok(LaunchCmd::exe(e.to_string_lossy(), vec![])),
            None if !cfg!(windows) && crate::heroic::installed().is_some_and(|p| p.is_file()) => {
                Ok(LaunchCmd::exe(crate::heroic::installed().unwrap_or_default().to_string_lossy(), vec![]))
            }
            None => Ok(LaunchCmd::uri("com.epicgames.launcher://apps")),
        }
    }
}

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
        let item = format!(
            r#"{{"AppName":"Sugar","DisplayName":"Fortnite","InstallLocation":{:?},"LaunchExecutable":"FortniteGame/Binaries/Win64/FortniteClient.exe","InstallSize":1234,"AppCategories":["public","games","applications"],"MainGameAppName":"Sugar","bIsIncompleteInstall":false}}"#,
            dir.to_string_lossy()
        );
        let g = parse_item(&item).unwrap();
        assert!(g.installed);
        assert_eq!(g.native_id, "Sugar");
        assert_eq!(g.size_bytes, Some(1234));
        assert_eq!(
            g.exe_hint.as_deref(),
            Some(if cfg!(windows) { r"FortniteGame\Binaries\Win64\FortniteClient.exe" } else { "FortniteGame/Binaries/Win64/FortniteClient.exe" })
        );
        assert!(parse_item(r#"{"AppName":"dlc","DisplayName":"X","MainGameAppName":"Sugar"}"#).is_none());
        assert!(parse_item(r#"{"AppName":"UE_5.3","DisplayName":"Unreal Engine","AppCategories":["engines"]}"#).is_none());
        assert!(parse_item("not json").is_none());
        // location missing -> known but not installed
        let g = parse_item(r#"{"AppName":"a","DisplayName":"A","InstallLocation":"Z:\\nope"}"#).unwrap();
        assert!(!g.installed && g.install_dir.is_none());
        // incomplete install is not installed
        let inc = format!(r#"{{"AppName":"a","DisplayName":"A","InstallLocation":{:?},"bIsIncompleteInstall":true}}"#, dir.to_string_lossy());
        assert!(!parse_item(&inc).unwrap().installed);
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
            line("C", "NoMeta", true, r#""Z:\\nope""#),
            "garbage".into(),
        ]
        .join("\n");
        std::fs::write(user.join("installations.jsonl"), jsonl).unwrap();
        std::fs::write(
            user.join("import-scan").join("v1-items").join("A.item"),
            r#"{"AppName":"Fortnite","DisplayName":"Fortnite","InstallSize":42,"CatalogNamespace":"fn","CatalogItemId":"4fe7","MainGameAppName":""}"#,
        )
        .unwrap();
        let installs = parse_installations(&std::fs::read_to_string(user.join("installations.jsonl")).unwrap());
        assert_eq!(installs.iter().map(|i| i.app.as_str()).collect::<Vec<_>>(), ["Fortnite", "NoMeta"]);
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
    fn commands() {
        let s = EpicSource::new();
        let g = Game::merge(ScannedGame::new(Source::Epic, "Sugar", "Fortnite", true), &UserState::default());
        assert_eq!(s.launch_cmd(&g).unwrap(), LaunchCmd::uri("com.epicgames.launcher://apps/Sugar?action=launch&silent=true"));
        assert_eq!(s.install_cmd(&g).unwrap(), LaunchCmd::uri("com.epicgames.launcher://apps/Sugar?action=install"));
    }
}
