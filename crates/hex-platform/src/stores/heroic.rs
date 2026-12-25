//! Heroic Games Launcher library reader (Linux, Steam Deck, macOS). Read-only, never touches tokens.
//!
//! Files under the Heroic config folder (`~/.config/heroic`, Flatpak `~/.var/app/com.heroicgameslauncher.hgl/config/heroic`,
//! macOS `~/Library/Application Support/heroic`):
//! - Epic (legendary): `legendaryConfig/legendary/installed.json`, a map appName -> { title, install_path, platform, install_size, is_dlc }
//! - GOG (gogdl): `gog_store/installed.json` { installed: [{ appName, install_path, platform, is_dlc }] }; titles in
//!   `store_cache/gog_library.json` or the older `gog_store/library.json` ({ games: [{ app_name, title }] })
//! - Amazon (nile): `nile_config/nile/installed.json` [{ id, path, size }]; titles in `store_cache/nile_library.json`
//! - Play time Heroic counted: `store/timestamp.json`, appName -> { firstPlayed, lastPlayed (ISO, UTC), totalPlayed (minutes) }
//! - Sideloaded apps: `sideload_apps/library.json` { games: [{ app_name, title, is_installed, folder_name, install: { platform } }] }
//!
//! Games start through Heroic's own URI: `heroic://launch?appName=<id>&runner=<legendary|gog|nile|sideload>&gui=false`. Heroic 2.22.0 and
//! later start the game without showing their window then; older ones do not know the word and ignore it. The same link for a game that is
//! not installed makes Heroic ask whether to install it, and its own dialog follows: it has no way to install without that.
//!
//! What it downloads (2.22.4): `store/download-manager.json` { queue: [{ type: install|update, startTime, params: { appName, runner, path,
//! size, gameInfo: { title } } }] }, the first one is at work; how far that is stands only in the log of the install, where legendary and
//! gogdl write `Progress: 5.02 `, `Downloaded: 202.32 MiB` and `Download\t- 16.86 MiB/s`.

use super::{now, played_at, uri_component, ExternalGame, StoreId};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Hears of a file that is there and cannot be used: its name and why.
type Problem<'a> = &'a mut dyn FnMut(&str, &str);

const UNKNOWN: &str = "unknown format";

/// A file Heroic has not written yet (nobody signed in to that store) is no problem.
fn read_json(root: &Path, file: &str, problem: Problem) -> Option<Value> {
    match std::fs::read(root.join(file)) {
        Ok(b) => serde_json::from_slice(&b).map_err(|_| problem(file, UNKNOWN)).ok(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            problem(file, &format!("cannot be read ({:?})", e.kind()));
            None
        }
    }
}

/// The list `key` of a settings file; Heroic writes the file without it as long as there is nothing to list.
fn list<'v>(v: &'v Value, key: &str, file: &str, problem: Problem) -> &'v [Value] {
    match v.get(key) {
        Some(Value::Array(a)) => a,
        None if v.is_object() => &[],
        _ => {
            problem(file, UNKNOWN);
            &[]
        }
    }
}

fn s(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(Value::as_str).map(str::trim).filter(|x| !x.is_empty()).map(String::from)
}

fn launch(id: &str, runner: &str) -> String {
    format!("heroic://launch?appName={}&runner={runner}&gui=false", uri_component(id))
}

fn platform(v: &Value) -> Option<String> {
    s(v, "platform").map(|p| match p.to_ascii_lowercase().as_str() {
        "windows" | "win32" => "windows".to_string(),
        "mac" | "osx" | "darwin" => "mac".to_string(),
        "linux" => "linux".to_string(),
        other => other.to_string(),
    })
}

/// `{ games: [...] }` or `{ library: [...] }` -> app_name -> title.
fn titles(root: &Path, files: &[&str], problem: Problem) -> HashMap<String, String> {
    let mut m = HashMap::new();
    for f in files {
        let Some(v) = read_json(root, f, problem) else { continue };
        for key in ["games", "library"] {
            for g in v.get(key).and_then(Value::as_array).into_iter().flatten() {
                if let (Some(id), Some(t)) = (s(g, "app_name").or_else(|| s(g, "appName")), s(g, "title")) {
                    m.entry(id).or_insert(t);
                }
            }
        }
    }
    m
}

/// The record of a game in `timestamp.json`. The settings library splits keys at dots, so `amzn1.adg.x` is nested three levels deep.
fn times_of<'v>(times: &'v Value, id: &str) -> Option<&'v Value> {
    times.get(id).or_else(|| id.split('.').try_fold(times, |v, k| v.get(k)))
}

pub fn read_epic(root: &Path, problem: Problem) -> Vec<ExternalGame> {
    const FILE: &str = "legendaryConfig/legendary/installed.json";
    let Some(v) = read_json(root, FILE, problem) else { return Vec::new() };
    let Value::Object(map) = v else {
        problem(FILE, UNKNOWN);
        return Vec::new();
    };
    map.iter()
        .filter(|(_, g)| !g.get("is_dlc").and_then(Value::as_bool).unwrap_or(false))
        .map(|(key, g)| {
            let id = s(g, "app_name").unwrap_or_else(|| key.clone());
            ExternalGame {
                store: StoreId::Heroic,
                origin: "epic".into(),
                title: s(g, "title").unwrap_or_else(|| id.clone()),
                install_dir: s(g, "install_path").map(PathBuf::from),
                platform: platform(g),
                size_bytes: g.get("install_size").and_then(Value::as_u64),
                playtime_secs: 0,
                last_played: None,
                cover: None,
                launch_uri: launch(&id, "legendary"),
                id,
            }
        })
        .collect()
}

pub fn read_gog(root: &Path, problem: Problem) -> Vec<ExternalGame> {
    const FILE: &str = "gog_store/installed.json";
    let Some(v) = read_json(root, FILE, problem) else { return Vec::new() };
    let names = titles(root, &["store_cache/gog_library.json", "gog_store/library.json"], problem);
    list(&v, "installed", FILE, problem)
        .iter()
        .filter(|g| !g.get("is_dlc").and_then(Value::as_bool).unwrap_or(false))
        .filter_map(|g| {
            let id = s(g, "appName")?;
            Some(ExternalGame {
                store: StoreId::Heroic,
                origin: "gog".into(),
                title: names.get(&id).cloned().unwrap_or_else(|| id.clone()),
                install_dir: s(g, "install_path").map(PathBuf::from),
                platform: platform(g),
                size_bytes: None,
                playtime_secs: 0,
                last_played: None,
                cover: None,
                launch_uri: launch(&id, "gog"),
                id,
            })
        })
        .collect()
}

pub fn read_amazon(root: &Path, problem: Problem) -> Vec<ExternalGame> {
    const FILE: &str = "nile_config/nile/installed.json";
    let Some(v) = read_json(root, FILE, problem) else { return Vec::new() };
    let Value::Array(list) = v else {
        problem(FILE, UNKNOWN);
        return Vec::new();
    };
    let names = titles(root, &["store_cache/nile_library.json"], problem);
    list.iter()
        .filter_map(|g| {
            let id = s(g, "id")?;
            Some(ExternalGame {
                store: StoreId::Heroic,
                origin: "amazon".into(),
                title: names.get(&id).cloned().unwrap_or_else(|| id.clone()),
                install_dir: s(g, "path").map(PathBuf::from),
                platform: Some("windows".into()),
                size_bytes: g.get("size").and_then(Value::as_u64),
                playtime_secs: 0,
                last_played: None,
                cover: None,
                launch_uri: launch(&id, "nile"),
                id,
            })
        })
        .collect()
}

pub fn read_sideload(root: &Path, problem: Problem) -> Vec<ExternalGame> {
    const FILE: &str = "sideload_apps/library.json";
    let Some(v) = read_json(root, FILE, problem) else { return Vec::new() };
    list(&v, "games", FILE, problem)
        .iter()
        .filter(|g| g.get("is_installed").and_then(Value::as_bool).unwrap_or(true))
        .filter_map(|g| {
            let id = s(g, "app_name")?;
            Some(ExternalGame {
                store: StoreId::Heroic,
                origin: "sideload".into(),
                title: s(g, "title").unwrap_or_else(|| id.clone()),
                install_dir: s(g, "folder_name").map(PathBuf::from),
                platform: g.get("install").and_then(platform),
                size_bytes: None,
                playtime_secs: 0,
                last_played: None,
                cover: None,
                launch_uri: launch(&id, "sideload"),
                id,
            })
        })
        .collect()
}

/// Every installed Heroic game, sorted by title. Missing or damaged files just give fewer games; `problem` hears of the damaged ones.
pub fn read_library(root: &Path, problem: Problem) -> Vec<ExternalGame> {
    let mut all = read_epic(root, problem);
    all.extend(read_gog(root, problem));
    all.extend(read_amazon(root, problem));
    all.extend(read_sideload(root, problem));
    let times = read_json(root, "store/timestamp.json", problem).unwrap_or_default();
    let now = now();
    for g in &mut all {
        let Some(e) = times_of(&times, &g.id) else { continue };
        g.playtime_secs = e.get("totalPlayed").and_then(Value::as_f64).map_or(0, |m| (m.max(0.0) * 60.0) as u64);
        g.last_played = played_at(e.get("lastPlayed"), 0, now);
    }
    all.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()).then(a.id.cmp(&b.id)));
    all
}

/// The link that makes Heroic offer to install the game.
pub fn install_uri(id: &str, runner: &str) -> String {
    format!("heroic://launch?appName={}&runner={runner}", uri_component(id))
}

/// Heroic has this game in the library of an account that is signed in there: it answers a link about any other one with silence.
pub fn has_in_library(root: &Path, runner: &str, id: &str) -> bool {
    let files: &[&str] = match runner {
        "legendary" => &["store_cache/legendary_library.json"],
        "gog" => &["store_cache/gog_library.json", "gog_store/library.json"],
        "nile" => &["store_cache/nile_library.json"],
        _ => return false,
    };
    titles(root, files, &mut |_, _| {}).contains_key(id)
}

/// The games of the account that is signed in to Heroic, installed or not: id and title. Add-ons are left out.
pub fn owned(root: &Path, runner: &str) -> Vec<(String, String)> {
    let file = match runner {
        "legendary" => "store_cache/legendary_library.json",
        "gog" => "store_cache/gog_library.json",
        _ => return Vec::new(),
    };
    let v = read_json(root, file, &mut |_, _| {}).unwrap_or_default();
    let all = ["library", "games"].iter().find_map(|k| v.get(k).and_then(Value::as_array));
    let dlc = |g: &Value| g.get("install").and_then(|i| i.get("is_dlc")).and_then(Value::as_bool).unwrap_or(false);
    // Heroic lists GOG's shared libraries like a game
    let game = |g: &&Value| !dlc(g) && s(g, "app_name").is_some_and(|id| id != "gog-redist");
    all.into_iter().flatten().filter(game).filter_map(|g| Some((s(g, "app_name")?, s(g, "title")?))).collect()
}

/// legendary, the tool Heroic installs Epic's games with: the program inside of Heroic, and the folder with the sign-in made there. Hex
/// starts the tool with that folder and reads no key in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Legendary {
    pub exe: PathBuf,
    pub config: PathBuf,
}

/// `app`: `Heroic.app`. `None`: it is not there, or nobody is signed in to Epic.
pub fn legendary(app: &Path, root: &Path) -> Option<Legendary> {
    let arch = if std::env::consts::ARCH == "aarch64" { "arm64" } else { "x64" };
    let exe = app.join("Contents/Resources/app.asar.unpacked/build/bin").join(arch).join("darwin/legendary");
    let config = root.join("legendaryConfig/legendary");
    (exe.is_file() && config.join("user.json").is_file()).then_some(Legendary { exe, config })
}

/// The folder an Epic game with a version for the Mac gets, by the library of Heroic. `None`: there is no such version.
pub fn mac_folder(root: &Path, id: &str) -> Option<String> {
    let v = read_json(root, "store_cache/legendary_library.json", &mut |_, _| {})?;
    let g = v.get("library")?.as_array()?.iter().find(|g| s(g, "app_name").as_deref() == Some(id))?;
    let folder = s(g, "folder_name").filter(|f| !f.contains(['/', '\\']) && f != "." && f != "..")?;
    g.get("is_mac_native")?.as_bool()?.then_some(folder)
}

/// Where Heroic puts new games.
pub fn default_folder(root: &Path) -> Option<PathBuf> {
    let v = read_json(root, "config.json", &mut |_, _| {})?;
    s(v.get("defaultSettings")?, "defaultInstallPath").map(PathBuf::from).filter(|p| p.is_absolute())
}

/// `Download size: 569.37 MiB` in the log of legendary: what is still to come, bytes.
pub fn to_come(log: &str) -> Option<u64> {
    let rest = &log[log.rfind("Download size: ")? + 15..];
    let line = rest.lines().next()?;
    size(line.split(" (").next()?)
}

/// One entry of Heroic's queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Queued {
    pub id: String,
    pub runner: String,
    pub title: Option<String>,
    pub update: bool,
    /// When Heroic began with it (unix ms). Only the first one is at work.
    pub started: Option<u64>,
    pub path: Option<PathBuf>,
    /// The download, as Heroic rounded it.
    pub size: Option<u64>,
}

/// `1.25 GiB`, `700 MB`; `?? MB` is nothing.
fn size(text: &str) -> Option<u64> {
    let (n, unit) = text.trim().split_once(char::is_whitespace)?;
    let n: f64 = n.replace(',', "").parse().ok()?;
    let step: f64 = if unit.contains('i') { 1024.0 } else { 1000.0 };
    let power = ["b", "k", "m", "g", "t"].iter().position(|u| unit.to_ascii_lowercase().starts_with(u))?;
    (n > 0.0).then(|| (n * step.powi(power as i32)) as u64)
}

/// Heroic's downloads, the one at work first. `None`: the file is there and cannot be read now.
pub fn queue(root: &Path) -> Option<Vec<Queued>> {
    let mut bad = false;
    let v = read_json(root, "store/download-manager.json", &mut |_, _| bad = true);
    if bad {
        return None;
    }
    let one = |e: &Value| {
        let p = e.get("params")?;
        Some(Queued {
            id: s(p, "appName")?,
            runner: s(p, "runner")?,
            title: p.get("gameInfo").and_then(|g| s(g, "title")),
            update: s(e, "type").as_deref() == Some("update"),
            started: e.get("startTime").and_then(Value::as_u64).filter(|t| *t > 0),
            path: s(p, "path").map(PathBuf::from),
            size: s(p, "size").as_deref().and_then(size),
        })
    };
    Some(v.as_ref().and_then(|v| v.get("queue")).and_then(Value::as_array).into_iter().flatten().filter_map(one).collect())
}

/// Where Heroic keeps its logs; `root` is its config folder.
fn logs(root: &Path) -> Option<PathBuf> {
    // `~/Library/Application Support/heroic`, `~/.config/heroic`, Flatpak `~/.var/app/<id>/config/heroic`
    let up = root.parent()?;
    if up.ends_with("Library/Application Support") {
        return Some(up.parent()?.join("Logs/Heroic Games Launcher"));
    }
    Some(up.parent()?.join(".local/state/Heroic/logs"))
}

/// The log of the install or update that is at work.
pub fn progress_log(root: &Path, q: &Queued) -> Option<PathBuf> {
    // the names come out of a file: they stay inside of the folder
    let plain = |t: &str| !t.is_empty() && !t.contains(['/', '\\']) && t != "..";
    let kind = if q.update { "update" } else { "install" };
    (plain(&q.id) && plain(&q.runner)).then(|| Some(logs(root)?.join("games").join(format!("{}_{}", q.id, q.runner)).join(format!("{kind}.log"))))?
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Progress {
    pub percent: f64,
    pub done: Option<u64>,
    pub speed: Option<u64>,
}

/// The last word of such a log (its end is enough). `None`: it has not begun to count.
pub fn progress(log: &str) -> Option<Progress> {
    let last = |mark: &str| {
        let rest = &log[log.rfind(mark)? + mark.len()..];
        rest.trim_start().split(|c: char| !(c.is_ascii_digit() || c == '.')).next()?.parse::<f64>().ok()
    };
    let mib = |n: f64| (n * 1024.0 * 1024.0) as u64;
    let percent = last("Progress: ")?.clamp(0.0, 100.0);
    Some(Progress { percent, done: last("Downloaded: ").map(mib), speed: last("Download\t- ").map(mib) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_queue_and_how_far_it_is() {
        let r = std::env::temp_dir().join(format!("hexplat-heroicq-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        std::fs::create_dir_all(r.join("store")).unwrap();
        assert_eq!(queue(&r), Some(vec![]), "nothing was ever downloaded");
        let f = r.join("store/download-manager.json");
        std::fs::write(
            &f,
            r#"{"queue":[{"type":"install","addToQueueTime":1,"startTime":1798220000000,"endTime":0,"params":{"appName":"Sugar","runner":"legendary","path":"/Users/x/Games/Heroic","size":"1.5 GiB","gameInfo":{"title":"Rocket League"}}},
                {"type":"update","startTime":0,"params":{"appName":"1207","runner":"gog","size":"?? MB"}},{"params":{}}],"finished":[]}"#,
        )
        .unwrap();
        let q = queue(&r).unwrap();
        assert_eq!((q.len(), q[0].title.as_deref(), q[0].size, q[0].update), (2, Some("Rocket League"), Some(1_610_612_736), false));
        assert_eq!((q[1].started, q[1].size, q[1].update), (None, None, true));
        std::fs::write(&f, "{ half").unwrap();
        assert_eq!(queue(&r), None);
        let _ = std::fs::remove_dir_all(&r);

        let mac = Path::new("/Users/x/Library/Application Support/heroic");
        assert_eq!(progress_log(mac, &q[0]), Some("/Users/x/Library/Logs/Heroic Games Launcher/games/Sugar_legendary/install.log".into()));
        assert_eq!(progress_log(Path::new("/home/x/.config/heroic"), &q[1]), Some("/home/x/.local/state/Heroic/logs/games/1207_gog/update.log".into()));
        assert_eq!(progress_log(mac, &Queued { id: "../x".into(), ..q[0].clone() }), None);
    }

    #[test]
    fn the_last_numbers_of_the_log_count() {
        let log = "[DLManager] INFO: = Progress: 5.02% (204/4064), Running for 00:00:12, ETA: 00:03:49\n[DLManager] INFO:  - Downloaded: 202.00 MiB, Written: 465.41 MiB\n\
                   [DLManager] INFO:  + Download\t- 16.50 MiB/s (raw) / 38.07 MiB/s (decompressed)\n\
                   [PROGRESS] INFO: = Progress: 6.50 1/2, Running for: 00:00:14, ETA: 00:03:00\n";
        assert_eq!(progress(log), Some(Progress { percent: 6.5, done: Some(202 << 20), speed: Some(17_301_504) }));
        assert_eq!(progress("Preparing download"), None);
        assert_eq!((size("700 MB"), size("?? MB"), size("12"), size("512 KiB")), (Some(700_000_000), None, None, Some(524_288)));
    }

    #[test]
    fn a_link_is_only_for_a_game_of_the_account() {
        let r = fixture();
        assert!(has_in_library(&r, "gog", "1423049311") && !has_in_library(&r, "gog", "1") && !has_in_library(&r, "legendary", "Fortnite"));
        std::fs::write(
            r.join("store_cache/legendary_library.json"),
            r#"{"library":[{"app_name":"8f","title":"Pathway","install":{"is_dlc":false}},{"app_name":"d","title":"Pathway Skin","install":{"is_dlc":true}},{"title":"x"}],"__timestamp":{}}"#,
        )
        .unwrap();
        assert_eq!(owned(&r, "legendary"), [("8f".to_string(), "Pathway".to_string())]);
        assert_eq!((owned(&r, "gog").len(), owned(&r, "sideload").len()), (1, 0));
        assert_eq!(install_uri("a b", "gog"), "heroic://launch?appName=a%20b&runner=gog");
    }

    fn fixture() -> PathBuf {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let r = std::env::temp_dir().join(format!("hexplat-heroic-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        let w = |rel: &str, body: &str| {
            let p = r.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        };
        w(
            "legendaryConfig/legendary/installed.json",
            r#"{"Fortnite":{"app_name":"Fortnite","title":"Fortnite","install_path":"/home/u/Games/Heroic/Fortnite","platform":"Windows","install_size":31000000000,"is_dlc":false},
                "DLC1":{"app_name":"DLC1","title":"Some DLC","is_dlc":true}}"#,
        );
        w(
            "gog_store/installed.json",
            r#"{"installed":[{"appName":"1423049311","install_path":"/home/u/Games/Heroic/Cyberpunk 2077","platform":"linux","is_dlc":false},{"appName":"999","platform":"windows"}]}"#,
        );
        w("store_cache/gog_library.json", r#"{"games":[{"app_name":"1423049311","title":"Cyberpunk 2077"}]}"#);
        w("nile_config/nile/installed.json", r#"[{"id":"amzn1.adg.product.x","path":"/home/u/Games/Heroic/Amz","size":1000}]"#);
        w("store_cache/nile_library.json", r#"{"library":[{"app_name":"amzn1.adg.product.x","title":"Amazon Game"}]}"#);
        w(
            "sideload_apps/library.json",
            r#"{"games":[{"app_name":"abc","title":"My Emulator","folder_name":"/opt/emu","is_installed":true,"install":{"platform":"linux"}},{"app_name":"gone","title":"Removed","is_installed":false}]}"#,
        );
        w(
            "store/timestamp.json",
            r#"{"Fortnite":{"firstPlayed":"2026-01-01T00:00:00.000Z","lastPlayed":"2026-01-02T00:00:01.250Z","totalPlayed":90},
                "amzn1":{"adg":{"product":{"x":{"lastPlayed":"2026-01-01T00:00:00.000Z","totalPlayed":2}}}},"abc":{"lastPlayed":"2999-01-01T00:00:00.000Z"}}"#,
        );
        r
    }

    #[test]
    fn reads_all_four_libraries() {
        let r = fixture();
        let games = read_library(&r, &mut |f, why| panic!("{f}: {why}"));
        let ids: Vec<_> = games.iter().map(|g| (g.origin.as_str(), g.id.as_str(), g.title.as_str())).collect();
        assert_eq!(
            ids,
            vec![
                ("gog", "999", "999"),
                ("amazon", "amzn1.adg.product.x", "Amazon Game"),
                ("gog", "1423049311", "Cyberpunk 2077"),
                ("epic", "Fortnite", "Fortnite"),
                ("sideload", "abc", "My Emulator"),
            ]
        );
        let fort = games.iter().find(|g| g.id == "Fortnite").unwrap();
        assert_eq!(fort.launch_uri, "heroic://launch?appName=Fortnite&runner=legendary&gui=false");
        assert_eq!(fort.platform.as_deref(), Some("windows"));
        assert_eq!(fort.size_bytes, Some(31_000_000_000));
        let secs = |id: &str| games.iter().find(|g| g.id == id).unwrap().playtime_secs;
        assert_eq!((secs("Fortnite"), secs("amzn1.adg.product.x"), secs("abc"), secs("1423049311")), (5400, 120, 0, 0));
        let last = |id: &str| games.iter().find(|g| g.id == id).unwrap().last_played;
        assert_eq!((last("Fortnite"), last("amzn1.adg.product.x")), (Some(1_767_312_001), Some(1_767_225_600)));
        assert_eq!((last("abc"), last("999")), (None, None), "a clock that was wrong, and no record");
        let cp = games.iter().find(|g| g.id == "1423049311").unwrap();
        assert_eq!(cp.install_dir.as_deref(), Some(Path::new("/home/u/Games/Heroic/Cyberpunk 2077")));
        assert_eq!(cp.platform.as_deref(), Some("linux"));
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn missing_or_broken_files_give_nothing() {
        let r = std::env::temp_dir().join(format!("hexplat-heroic-empty-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        let read = || {
            let mut bad = Vec::new();
            assert!(read_library(&r, &mut |f, why| bad.push(format!("{f}: {why}"))).is_empty());
            bad
        };
        assert!(read().is_empty(), "never used is no problem");
        for d in ["gog_store", "sideload_apps", "nile_config/nile", "legendaryConfig/legendary/installed.json"] {
            std::fs::create_dir_all(r.join(d)).unwrap();
        }
        std::fs::write(r.join("gog_store/installed.json"), "{}").unwrap();
        std::fs::write(r.join("nile_config/nile/installed.json"), "[]").unwrap();
        std::fs::write(r.join("sideload_apps/library.json"), r#"{"games":{}}"#).unwrap();
        let bad = read();
        assert!(bad[0].starts_with("legendaryConfig/legendary/installed.json: cannot be read ("), "{bad:?}");
        assert_eq!(bad[1..], ["sideload_apps/library.json: unknown format"]);
        std::fs::write(r.join("gog_store/installed.json"), "{not json").unwrap();
        assert!(read().contains(&"gog_store/installed.json: unknown format".to_string()));
        let _ = std::fs::remove_dir_all(&r);
    }
}
