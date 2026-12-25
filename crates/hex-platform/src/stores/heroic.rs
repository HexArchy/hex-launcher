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
//! later start the game without showing their window then; older ones do not know the word and ignore it.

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

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> PathBuf {
        let r = std::env::temp_dir().join(format!("hexplat-heroic-{}", std::process::id()));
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
