//! What a store itself says about a game's saves: the folders its own cloud carries, and whether it has one for this game. More exact
//! than the wiki, but outside data as well: a text only counts when it begins with a start known here, and what comes out goes through
//! `resolve` and the guard like every other place.
//!
//! GOG is asked for the game's public client number (no account, no cookies). That address is Galaxy's own and not documented by GOG;
//! Heroic reads it too. Epic's folder comes with the catalogue the library is read with, so nothing more is asked.
//! Xbox needs no question either: it keeps the saves in the game's package.

use super::Ctx;
use crate::details::{cache_dir, read_cache, write_cache};
use crate::extras::{mark_failed, recently_failed};
use crate::state::AppState;
use hex_core::Source;
use hex_platform::Os;
use hex_shop::net::NetError;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::Read;
use std::path::Path;
use std::time::Duration;
use tauri::{AppHandle, Manager};

const MAX_TEXT: usize = 260;

/// A folder in the words of the wiki (`%APPDATA%\Game\`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Named {
    pub path: String,
    pub by: &'static str,
    /// The store names it for this game; false: where it would be if the game uses the store's usual folder.
    pub expected: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Said {
    /// The store's cloud carries this game's saves. `None`: the store says nothing.
    pub cloud: Option<bool>,
    pub places: Vec<Named>,
}

/// Which build of the game is here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Build {
    /// On Windows, or in a Wine prefix.
    Windows,
    Mac,
    Other,
}

fn build_of(c: &Ctx) -> Build {
    match Os::current() {
        _ if c.windows => Build::Windows,
        Os::Macos => Build::Mac,
        _ => Build::Other,
    }
}

/// `ask` false: nothing is sent, only what is known already counts.
pub(super) fn said(app: &AppHandle, c: &Ctx, ask: bool) -> Said {
    match c.game.source {
        Source::Gog => {
            let client = c.folder.as_deref().and_then(|d| hex_sources::gog::info(d, c.game.native_id())).and_then(|i| i.client_id);
            let (Some(client), Some(dir)) = (client, cache_dir(app)) else { return Said::default() };
            let fetch: &Fetch = &gog_fetch;
            gog_answer(&dir, &client, ask.then_some(fetch)).map(|a| gog(&a, &client, build_of(c))).unwrap_or_default()
        }
        Source::Epic => {
            let accounts = &app.state::<AppState>().accounts;
            let user = accounts.credential(Source::Epic).and_then(|k| k.user_id);
            accounts.epic_saves(c.game.native_id()).map(|(win, mac)| epic(win.as_deref(), mac.as_deref(), user.as_deref(), build_of(c))).unwrap_or_default()
        }
        Source::Xbox => Said { cloud: xbox_keeps(c).then_some(true), places: vec![] },
        _ => Said::default(),
    }
}

// ------------------------------------------------------------------ Xbox

/// Xbox's own save store inside a package (`wgs`, older games `xgs`): files under numbers with an index, one folder per account, kept in
/// step by Windows. A copy put back there would be undone or damage the index, so it is never a place.
pub(super) fn is_xbox_store(path: &str) -> bool {
    let p = format!("{}\\", path.replace('/', "\\").to_lowercase());
    [r"\systemappdata\wgs\", r"\systemappdata\xgs\"].iter().any(|s| p.contains(s))
}

/// Such a store lies in this folder: a package, or its `SystemAppData`.
pub(super) fn holds_xbox_store(dir: &Path) -> bool {
    let of_system = dir.file_name().is_some_and(|n| n.eq_ignore_ascii_case("SystemAppData"));
    has_store(&if of_system { dir.to_path_buf() } else { dir.join("SystemAppData") })
}

fn has_store(system: &Path) -> bool {
    system.join("wgs").is_dir() || system.join("xgs").is_dir()
}

/// The package of this game has such a store. Only whether it is there: the folders in it carry account numbers.
pub(super) fn xbox_keeps(c: &Ctx) -> bool {
    let family = c.game.native_id();
    if c.game.source != Source::Xbox || !hex_platform::packages::valid_family(family) {
        return false;
    }
    let local = c.folders.starts.iter().filter(|(s, _)| s == "%localappdata%").flat_map(|(_, d)| d);
    local.map(|d| d.join("Packages").join(family).join("SystemAppData")).any(|d| has_store(&d))
}

// ------------------------------------------------------------------ from a store's text to a place

/// `start` and what follows it, when that is a plain folder below it. A bare start ("all of Documents") is nobody's save folder.
fn below(start: &str, rest: &str) -> Option<String> {
    let rest = rest.strip_prefix('\\')?;
    let segs: Vec<&str> = rest.split('\\').filter(|s| !s.is_empty()).collect();
    let odd = |s: &&str| matches!(*s, "." | "..") || s.contains([':', '<', '>', '{', '}', '*', '?', '"', '|']);
    (!segs.is_empty() && !segs.iter().any(odd)).then(|| format!("{start}\\{}\\", segs.join("\\")))
}

/// One line of reasonable length, with one kind of separator.
fn plain(text: &str) -> Option<String> {
    let t = text.trim();
    (!t.is_empty() && t.chars().count() <= MAX_TEXT && !t.chars().any(char::is_control)).then(|| t.replace('/', "\\"))
}

// ------------------------------------------------------------------ GOG

const GOG_HOST: &str = "https://remote-config.gog.com/components/galaxy_client/clients/";
/// The version of Galaxy the question is asked for.
const GOG_VERSION: &str = "2.0.45";
const GOG_TTL: i64 = 30 * 86_400;
/// "Not known" is asked again sooner.
const GOG_NONE_TTL: i64 = 86_400;
const GOG_MAX: u64 = 256 * 1024;
const GOG_PLACES: usize = 16;

const GOG_TOKENS: [(&str, &str, Build); 8] = [
    ("<?SAVED_GAMES?>", r"%USERPROFILE%\Saved Games", Build::Windows),
    ("<?DOCUMENTS?>", r"%USERPROFILE%\Documents", Build::Windows),
    ("<?APPLICATION_DATA_LOCAL?>", "%LOCALAPPDATA%", Build::Windows),
    ("<?APPLICATION_DATA_LOCAL_LOW?>", r"%USERPROFILE%\AppData\LocalLow", Build::Windows),
    ("<?APPLICATION_DATA_ROAMING?>", "%APPDATA%", Build::Windows),
    ("<?APPLICATION_SUPPORT?>", r"<osxhome>\Library\Application Support", Build::Mac),
    ("<?HOME?>", "<osxhome>", Build::Mac),
    ("<?INSTALL?>", "<game folder>", Build::Other), // the one that means the same everywhere
];

// ------------------------------------------------------------------ Epic

const EPIC_WINDOWS: [(&str, &str); 5] = [
    ("{appdata}", "%LOCALAPPDATA%"), // Epic's name for the local one
    ("{userdir}", r"%USERPROFILE%\Documents"),
    ("{userprofile}", "%USERPROFILE%"),
    ("{usersavedgames}", r"%USERPROFILE%\Saved Games"),
    ("{installdir}", "<game folder>"),
];
const EPIC_MAC: [(&str, &str); 4] = [
    ("{appdata}", r"<osxhome>\Library\Application Support"),
    ("{userdir}", r"<osxhome>\Documents"),
    ("{userlibrary}", r"<osxhome>\Library"),
    ("{installdir}", "<game folder>"),
];

/// `user`: the Epic account signed in here. Its number is put into the path on this PC and goes nowhere.
fn epic_place(text: &str, user: Option<&str>, tokens: &[(&str, &str)]) -> Option<String> {
    const ID: &str = "{epicid}";
    let mut t = plain(text)?;
    while let Some(i) = t.to_ascii_lowercase().find(ID) {
        let id = user.filter(|u| !u.is_empty() && u.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))?;
        t.replace_range(i..i + ID.len(), id);
    }
    let low = t.to_ascii_lowercase();
    let (token, start) = tokens.iter().find(|(k, _)| low.starts_with(k))?;
    // "Saves\..\Data" is "Data"; above the start nothing is known
    let mut segs: Vec<&str> = Vec::new();
    for s in t[token.len()..].strip_prefix('\\')?.split('\\') {
        match s {
            "" | "." => {}
            ".." => drop(segs.pop()?),
            s => segs.push(s),
        }
    }
    below(start, &format!("\\{}", segs.join("\\")))
}

fn epic(win: Option<&str>, mac: Option<&str>, user: Option<&str>, build: Build) -> Said {
    let (text, tokens) = if build == Build::Mac { (mac, &EPIC_MAC[..]) } else { (win, &EPIC_WINDOWS[..]) };
    let Some(text) = text else { return Said::default() };
    // without a Wine prefix there is no such folder here, only the cloud
    let place = (build != Build::Other).then(|| epic_place(text, user, tokens)).flatten();
    Said { cloud: Some(true), places: place.into_iter().map(|path| Named { path, by: "epic", expected: true }).collect() }
}

// ------------------------------------------------------------------ asking GOG

type Fetch<'a> = dyn Fn(&str) -> Result<Vec<u8>, NetError> + 'a;

/// The part of GOG's answer that is kept.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct GogAnswer {
    windows: Option<Area>,
    mac: Option<Area>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Area {
    enabled: bool,
    locations: Vec<String>,
}

fn gog_parse(body: &[u8]) -> Option<GogAnswer> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let content = v.get("content").filter(|c| c.is_object())?;
    let area = |os: &str| {
        let s = content.get(os)?.get("cloudStorage")?;
        let list = match s.get("locations") {
            None | Some(Value::Null) => &[][..],
            Some(l) => l.as_array()?.as_slice(),
        };
        let locations = list.iter().take(GOG_PLACES).map(|l| l.get("location").and_then(Value::as_str).unwrap_or_default().to_string()).collect();
        Some(Area { enabled: s.get("enabled")?.as_bool()?, locations })
    };
    Some(GogAnswer { windows: area("Windows"), mac: area("MacOS") })
}

fn gog_place(location: &str, build: Build) -> Option<String> {
    let t = plain(location)?;
    let (token, start, _) = GOG_TOKENS.iter().find(|(k, _, b)| t.starts_with(k) && (*b == build || *b == Build::Other))?;
    below(start, &t[token.len()..])
}

fn gog(a: &GogAnswer, client: &str, build: Build) -> Said {
    let area = match build {
        Build::Windows => a.windows.as_ref(),
        Build::Mac => a.mac.as_ref(),
        Build::Other => None,
    };
    let Some(area) = area else { return Said::default() };
    let mut places: Vec<Named> = Vec::new();
    if area.enabled {
        places.extend(area.locations.iter().filter_map(|l| gog_place(l, build)).map(|path| Named { path, by: "gog", expected: true }));
        if area.locations.is_empty() && build == Build::Windows {
            let path = format!(r"%LOCALAPPDATA%\GOG.com\Galaxy\Applications\{client}\Storage\Shared\Files\");
            places.push(Named { path, by: "gog", expected: false });
        }
    }
    Said { cloud: Some(area.enabled), places }
}

/// Kept for a month, "not known" for a day; what could not be asked is not kept. Without `ask` whatever is on disk.
fn gog_answer(dir: &Path, client: &str, ask: Option<&Fetch<'_>>) -> Option<GogAnswer> {
    let path = dir.join(format!("gog-saves-{client}.json"));
    let kept = |ttl, stale| read_cache(&path, ttl, stale).and_then(|v| serde_json::from_value::<Option<GogAnswer>>(v).ok());
    if let Some(Some(a)) = kept(GOG_TTL, false) {
        return Some(a);
    }
    if kept(GOG_NONE_TTL, false).is_some() {
        return None;
    }
    let old = || kept(0, true).flatten();
    let Some(ask) = ask else { return old() };
    let answer = match ask(&format!("{GOG_HOST}{client}?component_version={GOG_VERSION}")) {
        Ok(b) => gog_parse(&b),
        Err(NetError::NotFound) => None,
        Err(_) => return old(),
    };
    write_cache(&path, &serde_json::to_value(&answer).unwrap_or_default());
    answer
}

/// Exactly this host, no redirects: nobody else learns the number.
fn gog_fetch(url: &str) -> Result<Vec<u8>, NetError> {
    const KEY: &str = "gog-saves";
    if !url.starts_with(GOG_HOST) {
        return Err(NetError::Blocked);
    }
    if recently_failed(KEY) {
        return Err(NetError::Capped);
    }
    let net = |e: String| NetError::Net(e);
    let ask = || {
        let tls = ureq::native_tls::TlsConnector::new().map_err(|e| net(e.to_string()))?;
        let agent = ureq::AgentBuilder::new()
            .tls_connector(std::sync::Arc::new(tls))
            .timeout(Duration::from_secs(5))
            .redirects(0)
            .user_agent(concat!("HexLauncher/", env!("CARGO_PKG_VERSION"), " (+https://github.com/HexArchy/hex-launcher)"))
            .build();
        let r = match agent.get(url).call() {
            Ok(r) if r.status() == 200 => r,
            Ok(r) => return Err(NetError::Status(r.status())),
            Err(ureq::Error::Status(404 | 410, _)) => return Err(NetError::NotFound),
            Err(ureq::Error::Status(s, _)) => return Err(NetError::Status(s)),
            Err(e) => return Err(net(e.to_string())),
        };
        let mut b = Vec::new();
        r.into_reader().take(GOG_MAX).read_to_end(&mut b).map_err(|e| net(e.to_string()))?;
        Ok(b)
    };
    ask().inspect_err(|e| {
        if *e != NetError::NotFound {
            mark_failed(KEY);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// GOG's answer for Cyberpunk 2077, shortened to what is read.
    const CYBERPUNK: &str = r#"{"version":"2.0.45","content":{
        "MacOS":{"overlay":{"supported":false},"cloudStorage":{"enabled":true,"locations":[{"name":"saves","location":"<?APPLICATION_SUPPORT?>/CD Projekt Red/Cyberpunk 2077/saves"}]}},
        "Windows":{"overlay":{"supported":true},"cloudStorage":{"enabled":true,"locations":[{"name":"saves","location":"<?SAVED_GAMES?>/CD Projekt Red/Cyberpunk 2077"}]}}},
        "clientId":"5011"}"#;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("hex-test-named-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn windows(json: &str) -> Said {
        gog(&gog_parse(format!(r#"{{"content":{{"Windows":{{"cloudStorage":{json}}}}}}}"#).as_bytes()).unwrap(), "5011", Build::Windows)
    }

    #[test]
    fn gog_names_the_folder_of_cyberpunk() {
        let a = gog_parse(CYBERPUNK.as_bytes()).unwrap();
        let one = |path: &str| Said { cloud: Some(true), places: vec![Named { path: path.into(), by: "gog", expected: true }] };
        assert_eq!(gog(&a, "5011", Build::Windows), one(r"%USERPROFILE%\Saved Games\CD Projekt Red\Cyberpunk 2077\"));
        assert_eq!(gog(&a, "5011", Build::Mac), one(r"<osxhome>\Library\Application Support\CD Projekt Red\Cyberpunk 2077\saves\"));
        assert_eq!(gog(&a, "5011", Build::Other), Said::default());
    }

    #[test]
    fn every_token_of_gog_and_only_at_the_start() {
        for (t, start) in [
            ("SAVED_GAMES", r"%USERPROFILE%\Saved Games"),
            ("DOCUMENTS", r"%USERPROFILE%\Documents"),
            ("APPLICATION_DATA_LOCAL", "%LOCALAPPDATA%"),
            ("APPLICATION_DATA_LOCAL_LOW", r"%USERPROFILE%\AppData\LocalLow"),
            ("APPLICATION_DATA_ROAMING", "%APPDATA%"),
            ("INSTALL", "<game folder>"),
        ] {
            assert_eq!(gog_place(&format!("<?{t}?>/A b/c\\"), Build::Windows), Some(format!(r"{start}\A b\c\")), "{t}");
            for bare in ["", "/", "\\/", "Saves"] {
                assert_eq!(gog_place(&format!("<?{t}?>{bare}"), Build::Windows), None, "{t}{bare}");
            }
        }
        for bad in [
            "<?DOCUMENTS?>/../AppData/x",
            "<?DOCUMENTS?>/A/..",
            "<?DOCUMENTS?>/./A",
            "<?DOCUMENTS?>/<?INSTALL?>/A",
            "<?DOCUMENTS?>/C:/Windows",
            "<?DOCUMENTS?>/A:stream",
            "<?DOCUMENTS?>/*",
            "<?DOCUMENTS?>/A\nB",
            "<?documents?>/A",
            "<?HOME?>/A",
            "A/<?DOCUMENTS?>/B",
            r"C:\Windows\A",
            r"%APPDATA%\A",
            "",
            "<?APPLICATION_SUPPORT?>/A",
        ] {
            assert_eq!(gog_place(bad, Build::Windows), None, "{bad}");
        }
        assert_eq!(gog_place("<?DOCUMENTS?>/A", Build::Mac), None);
        // the ways GOG writes them: several separators, a hidden folder of the home folder
        assert_eq!(gog_place(r"<?DOCUMENTS?>\\The Witcher 3", Build::Windows).as_deref(), Some(r"%USERPROFILE%\Documents\The Witcher 3\"));
        assert_eq!(gog_place("<?HOME?>/.config/StardewValley", Build::Mac).as_deref(), Some(r"<osxhome>\.config\StardewValley\"));
        assert_eq!(gog_place("<?HOME?>/", Build::Mac), None);
        assert_eq!(gog_place(&format!("<?DOCUMENTS?>/{}", "x".repeat(300)), Build::Windows), None);
    }

    #[test]
    fn every_variable_of_epic_and_only_at_the_start() {
        const ME: Option<&str> = Some("0a1b2c3d");
        let win = |t: &str| epic_place(t, ME, &EPIC_WINDOWS);
        for (t, want) in [
            ("{AppData}/Studio/Game", r"%LOCALAPPDATA%\Studio\Game\"),
            ("{UserDir}/My Games/Game/", r"%USERPROFILE%\Documents\My Games\Game\"),
            (r"{userprofile}\Game", r"%USERPROFILE%\Game\"),
            ("{UserSavedGames}/Game", r"%USERPROFILE%\Saved Games\Game\"),
            ("{InstallDir}/Saves", r"<game folder>\Saves\"),
            ("{AppData}/Game/{EpicID}/Slot", r"%LOCALAPPDATA%\Game\0a1b2c3d\Slot\"),
            ("{AppData}/Game/Save_{epicid}", r"%LOCALAPPDATA%\Game\Save_0a1b2c3d\"),
            ("{AppData}/Game/Bin/../Saved", r"%LOCALAPPDATA%\Game\Saved\"),
        ] {
            assert_eq!(win(t).as_deref(), Some(want), "{t}");
        }
        for bad in [
            "{AppData}",
            "{AppData}/",
            "{AppData}/..",
            "{AppData}/../LocalLow/Game",
            "{AppData}/A/../../B",
            "{AppData}/A/..",
            "{AppData}Game/x",
            "{AppData}/{InstallDir}/x",
            "{AppData}/{Other}/x",
            "{Other}/x",
            "{UserLibrary}/x",
            "{EpicID}/x",
            "C:/Game",
            "Game",
            "{AppData}/C:/Game",
            "{AppData}/*",
            "",
        ] {
            assert_eq!(win(bad), None, "{bad}");
        }
        for nobody in [None, Some(""), Some("../x"), Some("0A1B")] {
            assert_eq!(epic_place("{AppData}/Game/{EpicID}", nobody, &EPIC_WINDOWS), None, "{nobody:?}");
        }
        let mac = |t: &str| epic_place(t, ME, &EPIC_MAC);
        assert_eq!(mac("{AppData}/Game").as_deref(), Some(r"<osxhome>\Library\Application Support\Game\"));
        assert_eq!(mac("{UserDir}/Game").as_deref(), Some(r"<osxhome>\Documents\Game\"));
        assert_eq!(mac("{UserLibrary}/Containers/Game").as_deref(), Some(r"<osxhome>\Library\Containers\Game\"));
        assert_eq!(mac("{UserSavedGames}/Game"), None);
    }

    #[test]
    fn a_folder_in_epics_catalogue_means_a_cloud() {
        let win = Some("{AppData}/Game");
        let s = epic(win, None, None, Build::Windows);
        assert_eq!((s.cloud, s.places[0].by, s.places.len()), (Some(true), "epic", 1));
        assert_eq!(epic(win, None, None, Build::Mac), Said::default());
        let unknown = Said { cloud: Some(true), places: vec![] };
        assert_eq!((epic(win, None, None, Build::Other), epic(Some("{Odd}/x"), None, None, Build::Windows)), (unknown.clone(), unknown));
        assert_eq!(epic(None, None, None, Build::Windows), Said::default());
    }

    #[test]
    fn a_cloud_without_a_folder_and_no_cloud() {
        let files = r"%LOCALAPPDATA%\GOG.com\Galaxy\Applications\5011\Storage\Shared\Files\".to_string();
        let usual = Said { cloud: Some(true), places: vec![Named { path: files, by: "gog", expected: false }] };
        assert_eq!(windows(r#"{"enabled":true,"locations":[]}"#), usual);
        assert_eq!(windows(r#"{"enabled":true}"#), usual);
        assert_eq!(windows(r#"{"enabled":false,"locations":[{"location":"<?DOCUMENTS?>/A"}]}"#), Said { cloud: Some(false), places: vec![] });
        assert_eq!(windows(r#"{"enabled":true,"locations":[{"name":"x"},{"location":"D:/A"}]}"#), Said { cloud: Some(true), places: vec![] });
        for odd in [r#"{"enabled":"yes"}"#, r#"{"enabled":true,"locations":{}}"#, "7"] {
            assert_eq!(windows(odd), Said::default(), "{odd}");
        }
        let many = format!(r#"{{"enabled":true,"locations":[{}]}}"#, vec![r#"{"location":"<?DOCUMENTS?>/A"}"#; 40].join(","));
        assert_eq!(windows(&many).places.len(), GOG_PLACES);
        for bad in ["", "<html>", "[]", r#"{"content":[]}"#, "{}"] {
            assert_eq!(gog_parse(bad.as_bytes()), None, "{bad}");
        }
    }

    #[test]
    fn gog_is_asked_once_a_month_and_never_by_the_quiet_path() {
        let d = tmp("cache");
        let (n, answer) = (Cell::new(0), Cell::new(Ok(CYBERPUNK)));
        let ask = |url: &str| {
            assert_eq!(url, "https://remote-config.gog.com/components/galaxy_client/clients/5011?component_version=2.0.45");
            n.set(n.get() + 1);
            let a: Result<&str, u16> = answer.get();
            a.map(|t| t.as_bytes().to_vec()).map_err(|s| if s == 404 { NetError::NotFound } else { NetError::Net("off".into()) })
        };
        let file = d.join("gog-saves-5011.json");
        let age = |secs: i64| {
            let mut v: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
            v["fetchedAt"] = (crate::details::now() - secs).into();
            std::fs::write(&file, v.to_string()).unwrap();
        };
        assert_eq!(gog_answer(&d, "5011", None), None);
        assert!(!file.exists() && n.get() == 0);
        // a network error leaves nothing behind
        answer.set(Err(0));
        assert_eq!(gog_answer(&d, "5011", Some(&ask)), None);
        assert!(!file.exists());
        answer.set(Ok(CYBERPUNK));
        let good = gog_answer(&d, "5011", Some(&ask));
        assert!(good.is_some() && n.get() == 2);
        age(GOG_TTL - 60);
        assert_eq!((gog_answer(&d, "5011", Some(&ask)), n.get()), (good.clone(), 2));
        // too old: asked again; the quiet path and an offline PC keep what there is
        age(GOG_TTL + 60);
        assert_eq!((gog_answer(&d, "5011", None), n.get()), (good.clone(), 2));
        answer.set(Err(0));
        assert_eq!((gog_answer(&d, "5011", Some(&ask)), n.get()), (good.clone(), 3));
        // not known, or not what was expected: a day
        for a in [Err(404), Ok("<html>")] {
            answer.set(a);
            let before = n.get();
            age(GOG_TTL + 60);
            assert_eq!(gog_answer(&d, "5011", Some(&ask)), None);
            assert_eq!((gog_answer(&d, "5011", Some(&ask)), n.get()), (None, before + 1));
        }
        age(GOG_NONE_TTL + 60);
        answer.set(Ok(CYBERPUNK));
        assert_eq!(gog_answer(&d, "5011", Some(&ask)), good);
        assert_eq!(gog_fetch("https://example.com/5011"), Err(NetError::Blocked));
        let _ = std::fs::remove_dir_all(&d);
    }
}
