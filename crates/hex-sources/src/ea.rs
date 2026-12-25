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
use crate::report;
use crate::util::{exe_from_command, is_away, kept, program_data, read_tail_lossy, read_text, slugify, there, unseen, win_path};
use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const LOG_TAIL: u64 = 24 * 1024 * 1024;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct InstallerData {
    pub title: Option<String>,
    pub content_id: Option<String>,
    /// All of them: one per edition or region of the game, the account may own any.
    pub content_ids: Vec<String>,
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
        if !matches!(next, '>' | ' ' | '/' | '\t' | '\r' | '\n') {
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
    let title = titles.iter().find(|(a, _)| a.contains("\"en_US\"")).or_else(|| titles.first()).map(|(_, t)| xml_unescape(t.trim())).filter(|t| !t.is_empty());
    let content_ids: Vec<String> = elements(xml, "contentID").iter().map(|(_, t)| t.trim().to_string()).filter(|t| !t.is_empty()).collect();
    let content_id = content_ids.first().cloned();
    let main_exe = elements(xml, "include")
        .into_iter()
        .map(|(_, t)| xml_unescape(t.trim()))
        .find(|t| t.to_ascii_lowercase().ends_with(".exe") && !t.contains('/') && !t.contains('\\'));
    let launcher_path = elements(xml, "filePath").first().map(|(_, t)| xml_unescape(t.trim())).filter(|t| !t.is_empty());
    InstallerData { title, content_id, content_ids, main_exe, launcher_path }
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

fn read_cache(path: &Path) -> Vec<(String, String)> {
    let Ok(t) = std::fs::read_to_string(path) else { return Vec::new() };
    let c: OfferCache = serde_json::from_str(t.trim_start_matches('\u{feff}')).unwrap_or_default();
    c.offers.into_iter().filter(|(o, s)| o.starts_with("Origin.OFR.") && o.len() <= 40 && !s.is_empty() && s.len() <= 120).collect()
}

/// Merge `(offer id, slug)` pairs into the cache file (`<data root>\ea-offers.json`): remembered evidence survives log rotation, so a
/// game's id never changes just because the EA app trimmed its logs. Best effort, errors are ignored.
pub fn remember_offers(path: &Path, pairs: &[(String, String)]) {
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

/// What is in a folder; one that is there and cannot be listed is a problem.
fn entries(dir: &Path, what: &str) -> Option<std::fs::ReadDir> {
    std::fs::read_dir(dir)
        .map_err(|e| {
            if e.kind() != std::io::ErrorKind::NotFound {
                report::unreadable(what, &e);
            }
        })
        .ok()
}

/// A folder that may hold an EA game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub dir: PathBuf,
    /// Title known before reading the folder (the uninstall entry's name).
    pub title: Option<String>,
    /// Registered by EA's own installer (its uninstall entry runs `EAInstaller\...\Cleanup.exe`): a game even without an
    /// `__Installer\installerdata.xml`.
    pub strong: bool,
}

/// `machine.downloadinplacedir=` / `user.downloadinplacedir=` lines of the EA app's ini files.
pub fn download_dirs(ini: &str) -> Vec<PathBuf> {
    ini.lines()
        .filter_map(|l| {
            let (k, v) = l.trim().split_once('=')?;
            let k = k.trim().to_ascii_lowercase();
            (k.ends_with(".downloadinplacedir") && !v.trim().is_empty()).then(|| win_path(v))
        })
        .collect()
}

/// One legacy Origin `.mfst` (a URL query string): the install folder and whether it is a Steam copy (`id=...@steam`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mfst {
    pub dir: String,
    pub steam: bool,
}

pub fn parse_mfst(text: &str) -> Option<Mfst> {
    let mut id: Option<String> = None;
    let mut dir: Option<String> = None;
    for pair in text.trim().trim_start_matches('?').split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let v = percent_decode(v);
        match k.to_ascii_lowercase().as_str() {
            "id" if id.is_none() => id = Some(v),
            // duplicates happen: the longest path is the full one (GameFinder does the same)
            "dipinstallpath" if !v.trim().is_empty() && dir.as_ref().is_none_or(|d| v.len() > d.len()) => dir = Some(v),
            _ => {}
        }
    }
    Some(Mfst { dir: dir?, steam: id.is_some_and(|i| i.to_ascii_lowercase().ends_with("@steam")) })
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => match std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                Some(x) => {
                    out.push(x);
                    i += 3;
                }
                None => {
                    out.push(b'%');
                    i += 1;
                }
            },
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The EA games of the Windows uninstall list: published by Electronic Arts or removed by EA's installer. The EA app itself and
/// Origin are not games. A missing `InstallLocation` is taken from the entry's icon (`...\Game\game.exe`).
pub fn uninstall_candidates(uninstall: &[Uninstall]) -> Vec<Candidate> {
    let mut out = Vec::new();
    for u in uninstall {
        let ea_pub = u.publisher.as_deref().is_some_and(|p| p.to_ascii_lowercase().contains("electronic arts"));
        let ea_cmd = u.uninstall.as_deref().is_some_and(|c| c.to_ascii_lowercase().contains("eainstaller"));
        let name = u.name.trim().to_ascii_lowercase();
        if !(ea_pub || ea_cmd) || name == "ea app" || name.starts_with("origin") || name.contains("ea desktop") {
            continue;
        }
        let from_icon = || {
            let exe = u
                .icon
                .as_deref()
                .map(|i| i.split(',').next().unwrap_or(i))
                .and_then(|i| exe_from_command(i).or_else(|| Some(PathBuf::from(i.trim().trim_matches('"')))))?;
            // the icon may sit in a sub folder of the game: the nearest parent with EA's installer data, else the exe's folder
            let parent = exe.parent()?.to_path_buf();
            parent.ancestors().take(3).find(|a| a.join("__Installer").is_dir()).map(Path::to_path_buf).or(Some(parent))
        };
        let dir = u.location.as_deref().filter(|l| !l.trim().is_empty()).map(win_path).or_else(from_icon);
        if let Some(dir) = dir {
            out.push(Candidate { dir, title: Some(u.name.trim().to_string()), strong: ea_cmd });
        }
    }
    out
}

/// Keep the folders that are EA games: existing, not a Steam library's copy, with EA's installer data (or registered by EA's
/// installer); each folder once, the first candidate (which may carry a title) wins.
pub fn accept_candidates(cands: Vec<Candidate>) -> Vec<Candidate> {
    let mut seen = std::collections::BTreeSet::new();
    let mut out: Vec<Candidate> = Vec::new();
    for c in cands {
        let key = c.dir.to_string_lossy().trim_end_matches(['\\', '/']).to_lowercase();
        let label = c.title.clone().unwrap_or_else(|| c.dir.display().to_string());
        if let Some(prev) = out.iter_mut().find(|o| o.dir.to_string_lossy().trim_end_matches(['\\', '/']).to_lowercase() == key) {
            prev.strong |= c.strong;
            if prev.title.is_none() {
                prev.title = c.title;
            }
            continue;
        }
        if !seen.insert(key.clone()) {
            continue;
        }
        if !kept(&c.dir) {
            if c.title.is_some() {
                report::dropped(&label, "install folder missing");
            }
            continue;
        }
        if let Some(store) = crate::util::copy_of_other_store(&c.dir, kept) {
            report::dropped(&label, &format!("the {store} copy: listed there"));
            continue;
        }
        out.push(c);
    }
    let before = out.len();
    out.retain(|c| {
        let ok = c.strong || is_away(&c.dir) || c.dir.join("__Installer").join("installerdata.xml").is_file();
        if !ok && c.title.is_some() {
            report::dropped(c.title.as_deref().unwrap_or_default(), "no __Installer\\installerdata.xml");
        }
        ok
    });
    report::read(before);
    out
}

#[derive(Debug, Clone)]
struct Found {
    game: ScannedGame,
    launcher_exe: Option<PathBuf>,
    /// `contentID`s from installerdata: the ids the EA app looks a URL launch up by.
    content_ids: Vec<String>,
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

    fn app_exe() -> Option<PathBuf> {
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

    /// Folders EA games are installed into by default: the EA app's machine-wide and per-user download folders
    /// (`machine.ini` / `user_<id>.ini` -> `*.downloadinplacedir`), `Program Files\EA Games` and Origin's `Origin Games`.
    fn roots(&self) -> Vec<PathBuf> {
        let mut roots: Vec<PathBuf> = Vec::new();
        roots.extend(crate::util::program_files().map(|p| p.join("EA Games")));
        roots.extend(crate::util::program_files_x86().map(|p| p.join("Origin Games")));
        if let Some(ini) = self.ea_dir().map(|d| d.join("machine.ini")) {
            if report::path("EA app settings (machine.ini)", &ini) {
                match read_text(&ini) {
                    Ok(t) => roots.extend(download_dirs(&t)),
                    Err(e) => report::unreadable("machine.ini (EA app)", &e),
                }
            }
        }
        // the per-user settings of every EA account used on this PC (the file name carries an account id: never written out)
        let user_dir = match &self.program_data {
            Some(pd) => Some(pd.join("LocalAppData").join("Electronic Arts").join("EA Desktop")),
            None => std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("Electronic Arts").join("EA Desktop")),
        };
        const USER_INI: &str = "user_*.ini (EA app)";
        if let Some(rd) = user_dir.as_deref().and_then(|d| entries(d, USER_INI)) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_lowercase();
                if n.starts_with("user_") && n.ends_with(".ini") {
                    let found = read_text(&e.path()).map(|t| download_dirs(&t)).unwrap_or_else(|e| {
                        report::unreadable(USER_INI, &e);
                        Vec::new()
                    });
                    report::note(format!("EA app user settings (user_*.ini): {} download folder(s)", found.len()));
                    roots.extend(found);
                }
            }
        }
        roots
    }

    fn candidate_dirs(&self, uninstall: &[Uninstall]) -> Vec<Candidate> {
        let mut cands: Vec<Candidate> = uninstall_candidates(uninstall);
        report::note(format!("EA entries in the Windows uninstall list: {}", cands.len()));
        for r in self.roots() {
            if report::path("install folder", &r) {
                if let Some(rd) = entries(&r, "install folder of EA games") {
                    cands.extend(rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).map(|dir| Candidate { dir, title: None, strong: false }));
                }
            } else if is_away(&r) {
                cands.push(Candidate { dir: r, title: None, strong: false });
            }
        }
        // vendor keys: HKLM\SOFTWARE\(WOW6432Node\)Electronic Arts\<game> and ...\EA Games\<game> with an install folder value
        if self.program_data.is_none() {
            for base in [r"SOFTWARE\WOW6432Node\Electronic Arts", r"SOFTWARE\Electronic Arts", r"SOFTWARE\WOW6432Node\EA Games", r"SOFTWARE\EA Games"] {
                let subs = reg::subkeys(Hive::Lm, base);
                report::key("registry", &format!(r"HKLM\{base} ({} subkeys)", subs.len()), !subs.is_empty());
                for s in subs {
                    let k = format!(r"{base}\{s}");
                    if let Some(d) = ["Install Dir", "InstallDir", "Install Location", "InstallLocation"].iter().find_map(|v| reg::string(Hive::Lm, &k, v)) {
                        cands.push(Candidate { dir: win_path(&d), title: None, strong: false });
                    }
                }
            }
        }
        // legacy Origin: %ProgramData%\Origin\LocalContent\<game>\*.mfst (`dipinstallpath=` in a URL query string)
        let local = self.program_data.clone().or_else(program_data).map(|p| p.join("Origin").join("LocalContent"));
        if let Some(lc) = local.filter(|p| report::path("Origin manifests", p)) {
            for game in std::fs::read_dir(&lc).into_iter().flatten().flatten() {
                for f in std::fs::read_dir(game.path()).into_iter().flatten().flatten() {
                    if !f.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("mfst")) {
                        continue;
                    }
                    report::read(1);
                    let text = read_text(&f.path()).map_err(|e| report::unreadable("Origin/LocalContent/*/*.mfst", &e));
                    match text.ok().and_then(|t| parse_mfst(&t)) {
                        Some(m) if m.steam => report::dropped(&m.dir, "Origin manifest of a Steam copy"),
                        Some(m) => cands.push(Candidate { dir: win_path(&m.dir), title: None, strong: false }),
                        None => report::dropped(&f.file_name().to_string_lossy(), "Origin manifest without an install folder"),
                    }
                }
            }
        }
        accept_candidates(cands)
    }

    fn find_all(&self) -> Vec<Found> {
        let uninstall = reg::uninstall_entries();
        let offers = self.read_offers();
        let mut out = Vec::new();
        let cands = self.candidate_dirs(&uninstall);
        if offers.is_empty() && !cands.is_empty() {
            report::problem("EA Desktop/Logs/*.log (ids of EA games)", "no id found: the games open in the EA app without a direct start");
        }
        for c in cands {
            let dir = c.dir;
            // what tells which game it is lies on the drive that is not connected
            if is_away(&dir) && !c.strong {
                out.push(Found { game: unseen(Source::Ea, &dir), launcher_exe: None, content_ids: Vec::new() });
                continue;
            }
            let xml = read_text(&dir.join("__Installer").join("installerdata.xml"));
            let data = parse_installerdata(xml.as_deref().unwrap_or_default());
            if xml.is_ok() && data.title.is_none() && data.content_id.is_none() {
                report::problem("__Installer/installerdata.xml of an EA game", "unknown format");
            }
            let Some(title) = data.title.or(c.title).or_else(|| dir.file_name().map(|n| n.to_string_lossy().into_owned())) else { continue };
            let size = uninstall
                .iter()
                .find(|u| u.location.as_deref().is_some_and(|l| win_path(l).to_string_lossy().eq_ignore_ascii_case(&dir.to_string_lossy())))
                .and_then(|u| u.size_kb)
                .map(|k| k * 1024);
            let native =
                offer_for_title(&title, &offers).or_else(|| data.content_id.as_ref().map(|c| format!("content-{c}"))).unwrap_or_else(|| slugify(&title));
            let mut g = ScannedGame::new(Source::Ea, native, title, true);
            g.install_dir = Some(dir);
            g.size_bytes = size;
            g.exe_hint = data.main_exe;
            let launcher_exe =
                data.launcher_path.as_deref().map(|p| win_path(&reg::resolve_reference(p).unwrap_or_else(|| p.to_string()))).filter(|p| there(p));
            out.push(Found { game: g, launcher_exe, content_ids: data.content_ids });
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
        let exe = Self::app_exe();
        LauncherInfo { installed: exe.is_some() || crate::util::client_app(hex_platform::StoreId::Ea).is_some(), exe }
    }
    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        let mut by_id: BTreeMap<String, ScannedGame> = BTreeMap::new();
        for f in self.find_all() {
            by_id.insert(f.game.native_id.clone(), f.game);
        }
        Ok(by_id.into_values().collect())
    }
    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        // Prefer the content id: an offer id in `origin2://game/launch` fails with EntitlementNotFound ("downloaded by
        // another user") when the game is owned through a linked account, while the installed copy's content id resolves.
        let found = self.find_all().into_iter().find(|f| f.game.id() == game.id);
        // All of them, comma separated, as Lutris does (lutris/services/ea_app.py, get_launch_arguments).
        if let Some(ids) = found.as_ref().and_then(|f| join_ids(&f.content_ids)) {
            return Ok(launch_uri(&ids));
        }
        let id = game.native_id();
        if id.starts_with("Origin.OFR.") && safe_uri_id(id) {
            return Ok(launch_uri(id));
        }
        // No id the EA app knows: start the game's own launcher through its installer manifest.
        match found {
            Some(Found { launcher_exe: Some(exe), game: g, .. }) => {
                Ok(LaunchCmd::Exe { exe: exe.to_string_lossy().into_owned(), args: vec![], cwd: g.install_dir.map(|d| d.to_string_lossy().into_owned()) })
            }
            _ => Err(SourceError::Unsupported(format!("no EA offer id or launcher for {}", game.id))),
        }
    }
    fn install_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        // The same link as the start: for a game that is not there the EA app offers its download. Origin's `game/download` is
        // not known to the EA app (Lutris, ea_app.py).
        let id = game.native_id();
        let id = id.strip_prefix("content-").filter(|c| c.chars().all(|c| c.is_ascii_digit())).unwrap_or(id);
        if safe_uri_id(id) && (id.starts_with("Origin.OFR.") || id.chars().all(|c| c.is_ascii_digit())) {
            Ok(launch_uri(id))
        } else {
            self.open_launcher_cmd()
        }
    }
    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        if let Some(app) = crate::util::client_app(hex_platform::StoreId::Ea) {
            return Ok(crate::util::open_app(&app));
        }
        let exe = Self::app_exe().ok_or(SourceError::NotInstalled)?;
        Ok(LaunchCmd::exe(exe.to_string_lossy(), vec![]))
    }
}

/// EA's own uninstaller of the game in this folder.
pub fn uninstall_cmd(dir: &Path) -> Option<LaunchCmd> {
    let common: Vec<PathBuf> = [crate::util::program_files(), crate::util::program_files_x86()].into_iter().flatten().map(|p| p.join("Common Files")).collect();
    crate::removal::ea(dir, &common, &reg::uninstall_entries())
}

/// Ids that go into an `origin2://` URL come from files and logs: only plain id characters are let through.
fn safe_uri_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn join_ids(ids: &[String]) -> Option<String> {
    let ok: Vec<&str> = ids.iter().map(String::as_str).filter(|c| safe_uri_id(c)).take(20).collect();
    (!ok.is_empty()).then(|| ok.join(","))
}

fn launch_uri(id: &str) -> LaunchCmd {
    LaunchCmd::uri(format!("origin2://game/launch/?offerIds={id}&autoDownload=1"))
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
        assert_eq!(d.launcher_path.as_deref(), Some(r"[HKEY_LOCAL_MACHINE\SOFTWARE\Respawn\Apex\Install Dir]EAAntiCheat.GameServiceLauncher.exe"));
        assert_eq!(parse_installerdata("<x/>"), InstallerData::default());
    }

    #[test]
    fn every_content_id_goes_into_the_link() {
        let d = parse_installerdata("<contentIDs><contentID>1026482</contentID><contentID> 1026484 </contentID><contentID>a&amp;b</contentID></contentIDs>");
        assert_eq!(d.content_id.as_deref(), Some("1026482"));
        assert_eq!(join_ids(&d.content_ids).as_deref(), Some("1026482,1026484"));
        assert_eq!(join_ids(&[]), None);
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
        assert_eq!(s.launch_cmd(&g).unwrap(), LaunchCmd::uri("origin2://game/launch/?offerIds=Origin.OFR.50.9999999&autoDownload=1"));
        assert_eq!(s.install_cmd(&g).unwrap(), launch_uri("Origin.OFR.50.9999999"));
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
        let _ = std::fs::remove_dir_all(&root);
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
        let g = Game::merge(found.game, &UserState::default());
        assert_eq!(s.launch_cmd(&g).unwrap(), LaunchCmd::uri("origin2://game/launch/?offerIds=194908&autoDownload=1"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn install_layouts() {
        assert_eq!(download_dirs("machine.x=1\nuser.downloadinplacedir=D:\\Games\\Other\\\r\nuser.downloadinplacedir=\n"), vec![win_path(r"D:\Games\Other\")]);
        let m = parse_mfst("?currentstate=kReadyToStart&dipinstallpath=D%3a%5cOrigin%20Games%5cTitanfall2%5c&id=Origin.OFR.50.0001452&dipInstallPath=D%3a%5c")
            .unwrap();
        assert_eq!((m.dir.as_str(), m.steam), (r"D:\Origin Games\Titanfall2\", false));
        assert!(parse_mfst("id=OFB-EAST%3a1%40steam&dipinstallpath=C%3a%5cSteam%5cx").unwrap().steam);
        assert!(parse_mfst("id=1&currentstate=x").is_none());

        let root = std::env::temp_dir().join(format!("hex-test-ea-layouts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mk = |p: &Path, data: bool| {
            std::fs::create_dir_all(p).unwrap();
            if data {
                std::fs::create_dir_all(p.join("__Installer")).unwrap();
                std::fs::write(p.join("__Installer").join("installerdata.xml"), "<DiPManifest/>").unwrap();
            }
        };
        let (with_data, cleanup_only, plain, steam) = (
            root.join("Jeux EA").join("Апекс"),
            root.join("Battlefield"),
            root.join("Random"),
            root.join("SteamLibrary").join("steamapps").join("common").join("Apex"),
        );
        let epic = root.join("Epic Games").join("Fallen Order");
        mk(&epic, true);
        std::fs::create_dir_all(epic.join(".egstore")).unwrap();
        mk(&with_data, true);
        mk(&cleanup_only, false);
        mk(&plain, false);
        mk(&steam, true);
        std::fs::write(cleanup_only.join("bf.exe"), b"MZ").unwrap();
        let un = vec![
            // no InstallLocation: the folder comes from the icon; EA's cleanup tool makes it a game even without installer data
            Uninstall {
                key: "{X}".into(),
                name: "Battlefield".into(),
                publisher: Some("Electronic Arts".into()),
                uninstall: Some(r#""C:\Program Files\Common Files\EAInstaller\BF\Cleanup.exe" uninstall_game"#.into()),
                icon: Some(format!("{},0", cleanup_only.join("bf.exe").display())),
                ..Default::default()
            },
            Uninstall { key: "{E}".into(), name: "EA app".into(), publisher: Some("Electronic Arts".into()), ..Default::default() },
            Uninstall {
                key: "{S}".into(),
                name: "Apex".into(),
                publisher: Some("Electronic Arts, Inc.".into()),
                location: Some(steam.to_string_lossy().into()),
                ..Default::default()
            },
        ];
        let mut cands = uninstall_candidates(&un);
        assert_eq!(cands.len(), 2, "{cands:?}");
        assert!(cands[0].strong && cands[0].dir == cleanup_only);
        cands.extend([&with_data, &plain, &epic].iter().map(|d| Candidate { dir: (*d).clone(), title: None, strong: false }));
        cands.push(Candidate { dir: with_data.clone(), title: Some("Apex Legends".into()), strong: false });
        let ok = accept_candidates(cands);
        let dirs: Vec<&Path> = ok.iter().map(|c| c.dir.as_path()).collect();
        assert_eq!(dirs, [cleanup_only.as_path(), with_data.as_path()]);
        assert_eq!(ok[1].title.as_deref(), Some("Apex Legends"), "a later candidate's title fills in");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn user_download_folder_from_the_user_ini() {
        let root = std::env::temp_dir().join(format!("hex-test-ea-userini-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let pd = root.join("pd");
        let user = pd.join("LocalAppData").join("Electronic Arts").join("EA Desktop");
        let games = root.join("D").join("EA");
        let inst = games.join("Mass Effect").join("__Installer");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::create_dir_all(&inst).unwrap();
        std::fs::write(user.join("user_123.ini"), format!("user.downloadinplacedir={}{}\n", games.display(), std::path::MAIN_SEPARATOR)).unwrap();
        // UTF-16 installer data without a title: the folder name is the title
        let xml: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain("<DiPManifest><contentIDs><contentID>77</contentID></contentIDs></DiPManifest>".encode_utf16().flat_map(|u| u.to_le_bytes()))
            .collect();
        std::fs::write(inst.join("installerdata.xml"), xml).unwrap();
        let s = EaSource::with_program_data(&pd);
        let g = s.scan().unwrap().into_iter().find(|g| g.title == "Mass Effect").expect("found through user_*.ini");
        assert_eq!(g.native_id, "content-77");
        assert!(g.installed);
        let told = || report::problems_of(|| drop(s.roots()));
        assert!(told().is_empty());
        std::fs::create_dir_all(user.join("user_456.ini")).unwrap();
        let p = told();
        assert!(p.len() == 1 && p[0].starts_with("user_*.ini (EA app): cannot be read"), "no account id in it: {p:?}");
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
        let g = Game::merge(found.game, &UserState::default());
        if let Ok(LaunchCmd::Uri { uri }) = s.launch_cmd(&g) {
            panic!("a URI was built from an unsafe content id: {uri}")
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
