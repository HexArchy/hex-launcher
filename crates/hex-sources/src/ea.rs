//! EA app adapter, built from local evidence only (EA keeps no readable library file):
//!
//! * install folders: `Uninstall` registry entries published by Electronic Arts that own a `__Installer\installerdata.xml`,
//!   the game folders under `machine.ini` -> `machine.downloadinplacedir`, and the registry references inside installerdata;
//! * `__Installer\installerdata.xml`: game title, content id, launcher exe and the main exe;
//! * offer id (`Origin.OFR.50.0002694`) needed by the `origin2://` protocol: taken from the EA app logs
//!   (`"offer_id":"...","slug":"apex-legends"` pairs, matched to the title by slug) and remembered in a cache file next to the library.
//!
//! Nothing is executed and no EA account data is read.

use crate::reg::{self, Hive, Uninstall};
use crate::util::{exe_from_command, program_data, read_tail_lossy, read_text, slugify, win_path};
use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use std::collections::BTreeMap;
use std::path::PathBuf;

const LOG_TAIL: u64 = 24 * 1024 * 1024;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct InstallerData {
    pub title: Option<String>,
    pub content_id: Option<String>,
    /// First `<include>` ending with `.exe` (the game's real executable).
    pub main_exe: Option<String>,
    /// First launcher `<filePath>`, possibly with a `[HKEY_...\Value]` prefix.
    pub launcher_path: Option<String>,
}

fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// All `(attrs, inner text)` of `<tag ...>inner</tag>` occurrences (flat, non-nested use only).
fn elements<'a>(xml: &'a str, tag: &str) -> Vec<(&'a str, &'a str)> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(i) = xml[pos..].find(&open) {
        let start = pos + i + open.len();
        let Some(next) = xml[start..].chars().next() else { break };
        if !(next == '>' || next == ' ' || next == '/' || next == '\t' || next == '\r' || next == '\n') {
            pos = start;
            continue;
        }
        let Some(gt) = xml[start..].find('>') else { break };
        let attrs = &xml[start..start + gt];
        if attrs.ends_with('/') {
            pos = start + gt + 1;
            continue;
        }
        let inner_start = start + gt + 1;
        let Some(end) = xml[inner_start..].find(&close) else { break };
        out.push((attrs, &xml[inner_start..inner_start + end]));
        pos = inner_start + end + close.len();
    }
    out
}

pub fn parse_installerdata(xml: &str) -> InstallerData {
    let titles = elements(xml, "gameTitle");
    let title = titles
        .iter()
        .find(|(a, _)| a.contains("\"en_US\""))
        .or_else(|| titles.first())
        .map(|(_, t)| xml_unescape(t.trim()))
        .filter(|t| !t.is_empty());
    let content_id = elements(xml, "contentID").first().map(|(_, t)| t.trim().to_string()).filter(|t| !t.is_empty());
    let main_exe = elements(xml, "include")
        .into_iter()
        .map(|(_, t)| xml_unescape(t.trim()))
        .find(|t| t.to_ascii_lowercase().ends_with(".exe") && !t.contains('/') && !t.contains('\\'));
    let launcher_path = elements(xml, "filePath").first().map(|(_, t)| xml_unescape(t.trim())).filter(|t| !t.is_empty());
    InstallerData { title, content_id, main_exe, launcher_path }
}

/// `(offer_id, slug)` pairs found in EA app log text (JSON fragments such as `"offer_id":"X","slug":"y"`).
pub fn find_offers_in_log(text: &str) -> Vec<(String, String)> {
    const KEY: &str = "\"offer_id\":\"";
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(i) = text[pos..].find(KEY) {
        let s = pos + i + KEY.len();
        let Some(e) = text[s..].find('"') else { break };
        let offer = &text[s..s + e];
        pos = s + e;
        if !offer.starts_with("Origin.OFR.") || offer.len() > 40 {
            continue;
        }
        let window_end = (pos + 200).min(text.len());
        let window = text.get(pos..window_end).unwrap_or("");
        const SLUG: &str = "\"slug\":\"";
        if let Some(j) = window.find(SLUG) {
            let ss = j + SLUG.len();
            if let Some(k) = window[ss..].find('"') {
                out.push((offer.to_string(), window[ss..ss + k].to_string()));
            }
        }
    }
    out
}

/// Pick the offer id for a title from local evidence (log pairs `(offer, slug)`: current logs and the remembered cache).
/// No built-in table: the id of a game on a friend's PC comes from that PC.
pub fn offer_for_title(title: &str, offers: &[(String, String)]) -> Option<String> {
    let slug = slugify(title);
    offers.iter().find(|(_, s)| *s == slug).map(|(o, _)| o.clone())
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct OfferCache {
    /// `[offer id, slug]` pairs seen in EA logs on this PC.
    offers: Vec<(String, String)>,
}

fn read_cache(path: &std::path::Path) -> Vec<(String, String)> {
    let Ok(t) = std::fs::read_to_string(path) else { return Vec::new() };
    let c: OfferCache = serde_json::from_str(t.trim_start_matches('\u{feff}')).unwrap_or_default();
    c.offers
        .into_iter()
        .filter(|(o, s)| o.starts_with("Origin.OFR.") && o.len() <= 40 && !s.is_empty() && s.len() <= 120)
        .collect()
}

/// Merge `(offer id, slug)` pairs into the cache file (`<data root>\ea-offers.json`): remembered evidence survives log rotation, so a
/// game's id never changes just because the EA app trimmed its logs. Best effort, errors are ignored.
pub fn remember_offers(path: &std::path::Path, pairs: &[(String, String)]) {
    let mut all = read_cache(path);
    let before = all.len();
    for p in pairs {
        if !all.contains(p) {
            all.push(p.clone());
        }
    }
    if all.len() == before && path.is_file() {
        return;
    }
    all.sort();
    all.dedup();
    if let Ok(json) = serde_json::to_string_pretty(&OfferCache { offers: all }) {
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, json).is_ok() && std::fs::rename(&tmp, path).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

#[derive(Debug, Clone)]
struct Found {
    game: ScannedGame,
    launcher_exe: Option<PathBuf>,
    /// `contentID` from installerdata: the id the EA app looks a URL launch up by.
    content_id: Option<String>,
}

#[derive(Debug, Default, Clone)]
pub struct EaSource {
    program_data: Option<PathBuf>,
    offer_cache: Option<PathBuf>,
}

impl EaSource {
    pub fn new() -> Self {
        Self { program_data: None, offer_cache: None }
    }
    /// Test override of `%ProgramData%` (registry is still read).
    pub fn with_program_data(p: impl Into<PathBuf>) -> Self {
        Self { program_data: Some(p.into()), offer_cache: None }
    }
    /// Remember offer ids found in the logs in this file and use what it already holds.
    pub fn with_offer_cache(mut self, path: impl Into<PathBuf>) -> Self {
        self.offer_cache = Some(path.into());
        self
    }
    fn ea_dir(&self) -> Option<PathBuf> {
        self.program_data.clone().or_else(program_data).map(|p| p.join("EA Desktop"))
    }

    fn app_exe(&self) -> Option<PathBuf> {
        let handler = reg::protocol_command("origin2").and_then(|c| exe_from_command(&c));
        let sibling = handler.as_ref().and_then(|h| h.parent().map(|d| d.join("EADesktop.exe")));
        let defaults: Vec<PathBuf> = crate::util::program_files()
            .into_iter()
            .flat_map(|pf| {
                let dir = pf.join("Electronic Arts").join("EA Desktop").join("EA Desktop");
                [dir.join("EADesktop.exe"), dir.join("EALauncher.exe")]
            })
            .collect();
        sibling.into_iter().chain(handler).chain(defaults).find(|p| p.is_file())
    }

    fn candidate_dirs(&self, uninstall: &[Uninstall]) -> Vec<PathBuf> {
        let mut dirs: Vec<PathBuf> = Vec::new();
        for u in uninstall {
            let ea_pub = u.publisher.as_deref().is_some_and(|p| p.contains("Electronic Arts"));
            let ea_cmd = u.uninstall.as_deref().is_some_and(|c| c.to_ascii_lowercase().contains("eainstaller"));
            if ea_pub || ea_cmd {
                if let Some(l) = u.location.as_deref().filter(|l| !l.trim().is_empty()) {
                    dirs.push(win_path(l));
                }
            }
        }
        // machine.ini: machine.downloadinplacedir=C:\Program Files\EA Games\
        let mut roots: Vec<PathBuf> = crate::util::program_files().map(|p| p.join("EA Games")).into_iter().collect();
        if let Some(Ok(ini)) = self.ea_dir().map(|d| read_text(&d.join("machine.ini"))) {
            for line in ini.lines() {
                if let Some(v) = line.trim().strip_prefix("machine.downloadinplacedir=") {
                    roots.push(win_path(v));
                }
            }
        }
        for r in roots {
            if let Ok(rd) = std::fs::read_dir(&r) {
                dirs.extend(rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()));
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        dirs.retain(|d| d.join("__Installer").join("installerdata.xml").is_file() && seen.insert(d.to_string_lossy().to_ascii_lowercase()));
        dirs
    }

    fn find_all(&self) -> Vec<Found> {
        let uninstall = reg::uninstall_entries();
        let offers = self.read_offers();
        let mut out = Vec::new();
        for dir in self.candidate_dirs(&uninstall) {
            let Ok(xml) = read_text(&dir.join("__Installer").join("installerdata.xml")) else { continue };
            let data = parse_installerdata(&xml);
            let Some(title) = data.title.clone() else { continue };
            let size = uninstall
                .iter()
                .find(|u| u.location.as_deref().is_some_and(|l| win_path(l).to_string_lossy().eq_ignore_ascii_case(&dir.to_string_lossy())))
                .and_then(|u| u.size_kb)
                .map(|k| k * 1024);
            let offer = offer_for_title(&title, &offers);
            let native = offer.clone().or_else(|| data.content_id.as_ref().map(|c| format!("content-{c}"))).unwrap_or_else(|| slugify(&title));
            let mut g = ScannedGame::new(Source::Ea, native, title, true);
            g.install_dir = Some(dir.clone());
            g.size_bytes = size;
            g.exe_hint = data.main_exe.clone();
            let launcher_exe = data
                .launcher_path
                .as_deref()
                .and_then(|p| reg::resolve_reference(p).or_else(|| Some(p.to_string())))
                .map(|p| win_path(&p))
                .filter(|p| p.is_file());
            out.push(Found { game: g, launcher_exe, content_id: data.content_id.clone() });
        }
        out
    }

    fn read_offers(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        if let Some(Ok(rd)) = self.ea_dir().map(|d| std::fs::read_dir(d.join("Logs"))) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("log")) {
                    if let Some(t) = read_tail_lossy(&p, LOG_TAIL) {
                        out.extend(find_offers_in_log(&t));
                    }
                }
            }
        }
        out.sort();
        out.dedup();
        if let Some(c) = &self.offer_cache {
            if !out.is_empty() {
                remember_offers(c, &out);
            }
            out.extend(read_cache(c));
            out.sort();
            out.dedup();
        }
        out
    }
}

impl LibrarySource for EaSource {
    fn id(&self) -> Source {
        Source::Ea
    }
    fn detect(&self) -> LauncherInfo {
        let exe = self.app_exe();
        LauncherInfo { installed: exe.is_some(), exe }
    }
    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        let mut by_id: BTreeMap<String, ScannedGame> = BTreeMap::new();
        for f in self.find_all() {
            by_id.insert(f.game.native_id.clone(), f.game);
        }
        Ok(by_id.into_values().collect())
    }
    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        // The EA app matches the ids of an `origin2://game/launch` URL against content ids. An offer id there
        // fails with EntitlementNotFound ("downloaded by another user") when the game is owned through a linked
        // account, while the installed copy's content id resolves. So an installed game is launched by its
        // content id, and the offer id is only the fallback.
        let found = self.find_all().into_iter().find(|f| f.game.id() == game.id);
        if let Some(c) = found.as_ref().and_then(|f| f.content_id.as_deref()).filter(|c| safe_uri_id(c)) {
            return Ok(launch_uri(c));
        }
        let id = game.native_id();
        if id.starts_with("Origin.OFR.") && safe_uri_id(id) {
            return Ok(launch_uri(id));
        }
        // No id the EA app knows: start the game's own launcher through its installer manifest.
        match found {
            Some(Found { launcher_exe: Some(exe), game: g, .. }) => Ok(LaunchCmd::Exe {
                exe: exe.to_string_lossy().into_owned(),
                args: vec![],
                cwd: g.install_dir.map(|d| d.to_string_lossy().into_owned()),
            }),
            _ => Err(SourceError::Unsupported(format!("no EA offer id or launcher for {}", game.id))),
        }
    }
    fn install_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        let id = game.native_id();
        if id.starts_with("Origin.OFR.") {
            Ok(LaunchCmd::uri(format!("origin2://game/download?offerId={id}")))
        } else {
            self.open_launcher_cmd()
        }
    }
    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        match self.app_exe() {
            Some(e) => Ok(LaunchCmd::exe(e.to_string_lossy(), vec![])),
            None => Err(SourceError::NotInstalled),
        }
    }
}

/// Ids that go into an `origin2://` URL come from files and logs: only plain id characters are let through.
fn safe_uri_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn launch_uri(id: &str) -> LaunchCmd {
    LaunchCmd::uri(format!("origin2://game/launch/?offerIds={id}&autoDownload=1"))
}

/// Registry value helper used by diagnostics: the install dir a vendor key points at.
pub fn registry_install_dir(vendor_key: &str) -> Option<PathBuf> {
    [
        format!(r"SOFTWARE\{vendor_key}"),
        format!(r"SOFTWARE\WOW6432Node\{vendor_key}"),
    ]
    .iter()
    .find_map(|k| reg::string(Hive::Lm, k, "Install Dir"))
    .map(|s| win_path(&s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_core::UserState;

    const XML: &str = r#"<?xml version='1.0' encoding='utf-8'?>
<DiPManifest version="4.0">
  <contentIDs><contentID>194908</contentID></contentIDs>
  <gameTitles>
    <gameTitle locale="zh_TW">Apex 英雄</gameTitle>
    <gameTitle locale="en_US">Apex Legends</gameTitle>
  </gameTitles>
  <runtime>
    <launcher uid="1-2">
      <name locale="en_US">Apex Legends (English) en_US</name>
      <filePath>[HKEY_LOCAL_MACHINE\SOFTWARE\Respawn\Apex\Install Dir]EAAntiCheat.GameServiceLauncher.exe</filePath>
      <parameters />
    </launcher>
  </runtime>
  <installMetaData><progressive><chunk index="0" name="0" required="required">
    <include>r5apex_dx12.exe</include><include>__Installer/</include></chunk></progressive></installMetaData>
</DiPManifest>"#;

    #[test]
    fn installerdata() {
        let d = parse_installerdata(XML);
        assert_eq!(d.title.as_deref(), Some("Apex Legends"));
        assert_eq!(d.content_id.as_deref(), Some("194908"));
        assert_eq!(d.main_exe.as_deref(), Some("r5apex_dx12.exe"));
        assert_eq!(
            d.launcher_path.as_deref(),
            Some(r"[HKEY_LOCAL_MACHINE\SOFTWARE\Respawn\Apex\Install Dir]EAAntiCheat.GameServiceLauncher.exe")
        );
        assert_eq!(parse_installerdata("<x/>"), InstallerData::default());
    }

    #[test]
    fn offers_from_logs() {
        let log = r#"junk "params":{"dlc_count":0,"id_list":"Origin.OFR.50.0002694","offer_id":"Origin.OFR.50.0002694","slug":"apex-legends","trigger":"x"},"systemUptime":1
            "offer_id":"Origin.OFR.50.0001234","other":1,"slug":"battlefield-2042" "offer_id":"bad""#;
        let o = find_offers_in_log(log);
        assert_eq!(o.len(), 2);
        assert_eq!(offer_for_title("Apex Legends", &o).as_deref(), Some("Origin.OFR.50.0002694"));
        assert_eq!(offer_for_title("Battlefield 2042", &o).as_deref(), Some("Origin.OFR.50.0001234"));
        // no built-in table: without evidence there is no offer id
        assert_eq!(offer_for_title("Apex Legends", &[]), None);
        assert_eq!(offer_for_title("Unknown Game", &o), None);
    }

    #[test]
    fn commands() {
        let s = EaSource::new();
        let g = Game::merge(ScannedGame::new(Source::Ea, "Origin.OFR.50.9999999", "Hex Not Installed", true), &UserState::default());
        assert_eq!(
            s.launch_cmd(&g).unwrap(),
            LaunchCmd::uri("origin2://game/launch/?offerIds=Origin.OFR.50.9999999&autoDownload=1")
        );
        assert_eq!(s.install_cmd(&g).unwrap(), LaunchCmd::uri("origin2://game/download?offerId=Origin.OFR.50.9999999"));
        let no_offer = Game::merge(ScannedGame::new(Source::Ea, "zzz-not-installed", "Z", true), &UserState::default());
        assert!(s.launch_cmd(&no_offer).is_err());
    }
}

#[cfg(test)]
mod content_id_launch {
    use super::*;
    use hex_core::UserState;

    #[test]
    fn installed_game_launches_by_content_id() {
        let root = std::env::temp_dir().join(format!("hex-test-ea-cid-{}", std::process::id()));
        let pd = root.join("pd");
        let games = root.join("games");
        let inst = games.join("Hex Test Game").join("__Installer");
        std::fs::create_dir_all(pd.join("EA Desktop")).unwrap();
        std::fs::create_dir_all(&inst).unwrap();
        std::fs::write(pd.join("EA Desktop").join("machine.ini"), format!("machine.downloadinplacedir={}\n", games.display())).unwrap();
        std::fs::write(
            inst.join("installerdata.xml"),
            "<DiPManifest><contentIDs><contentID>194908</contentID></contentIDs><gameTitles><gameTitle locale=\"en_US\">Hex Test Game</gameTitle></gameTitles></DiPManifest>",
        )
        .unwrap();
        let s = EaSource::with_program_data(&pd);
        let found = s.find_all().into_iter().find(|f| f.game.title == "Hex Test Game").expect("scanned");
        let g = Game::merge(found.game.clone(), &UserState::default());
        assert_eq!(s.launch_cmd(&g).unwrap(), LaunchCmd::uri("origin2://game/launch/?offerIds=194908&autoDownload=1"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn unsafe_content_id_never_reaches_the_uri() {
        assert!(safe_uri_id("194908") && safe_uri_id("Origin.OFR.50.0002694") && safe_uri_id("a_b-c.1"));
        for bad in ["", "1&autoDownload=0", "1/..", "a b", "1?x=y", "1#", "а1"] {
            assert!(!safe_uri_id(bad), "{bad}");
        }
        let root = std::env::temp_dir().join(format!("hex-test-ea-badcid-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let pd = root.join("pd");
        let games = root.join("games");
        let inst = games.join("Hex Evil Game").join("__Installer");
        std::fs::create_dir_all(pd.join("EA Desktop")).unwrap();
        std::fs::create_dir_all(&inst).unwrap();
        std::fs::write(pd.join("EA Desktop").join("machine.ini"), format!("machine.downloadinplacedir={}\n", games.display())).unwrap();
        std::fs::write(
            inst.join("installerdata.xml"),
            "<DiPManifest><contentIDs><contentID>1&amp;evil=1</contentID></contentIDs><gameTitles><gameTitle locale=\"en_US\">Hex Evil Game</gameTitle></gameTitles></DiPManifest>",
        )
        .unwrap();
        let s = EaSource::with_program_data(&pd);
        let found = s.find_all().into_iter().find(|f| f.game.title == "Hex Evil Game").expect("scanned");
        let g = Game::merge(found.game.clone(), &UserState::default());
        match s.launch_cmd(&g) {
            Ok(LaunchCmd::Uri { uri }) => panic!("a URI was built from an unsafe content id: {uri}"),
            _ => {}
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;

    #[test]
    fn offers_survive_log_rotation() {
        let d = std::env::temp_dir().join(format!("hex-test-ea-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("EA Desktop").join("Logs")).unwrap();
        let cache = d.join("ea-offers.json");
        let log = d.join("EA Desktop").join("Logs").join("a.log");
        std::fs::write(&log, r#""offer_id":"Origin.OFR.50.0000001","slug":"some-game","x":1"#).unwrap();
        let s = EaSource::with_program_data(&d).with_offer_cache(&cache);
        assert_eq!(offer_for_title("Some Game", &s.read_offers()).as_deref(), Some("Origin.OFR.50.0000001"));
        std::fs::remove_file(&log).unwrap(); // logs rotated away
        assert_eq!(offer_for_title("Some Game", &s.read_offers()).as_deref(), Some("Origin.OFR.50.0000001"));
        // seeding from ids the library already knows
        remember_offers(&cache, &[("Origin.OFR.50.0000002".into(), "other-game".into())]);
        assert_eq!(offer_for_title("Other Game", &s.read_offers()).as_deref(), Some("Origin.OFR.50.0000002"));
        // junk in the cache is ignored
        std::fs::write(&cache, r#"{"offers":[["evil","x"],["Origin.OFR.1","ok"]]}"#).unwrap();
        assert_eq!(read_cache(&cache), vec![("Origin.OFR.1".to_string(), "ok".to_string())]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
