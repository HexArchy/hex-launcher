//! Lutris library reader (Linux).
//!
//! The authoritative list is `lutris --list-games --installed --json` (names, ids, runner, folder). Lutris keeps it in
//! SQLite (`pga.db`); asking the CLI avoids a C SQLite dependency. When the CLI is missing or fails, the per-game YAML
//! files (`games/<slug>-<timestamp>.yml`) still give the slugs. Games start with `lutris:rungameid/<id>` or
//! `lutris:rungame/<slug>`.

use super::{ExternalGame, StoreId};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Parses the CLI's JSON array. `None`: it is no such list.
pub fn parse_list_json(text: &str) -> Option<Vec<ExternalGame>> {
    let Ok(Value::Array(list)) = serde_json::from_str::<Value>(text.trim()) else { return None };
    let games = list
        .iter()
        .filter_map(|g| {
            let id = g.get("id").and_then(Value::as_u64)?;
            let slug = g.get("slug").and_then(Value::as_str).unwrap_or_default();
            let name = g.get("name").and_then(Value::as_str).filter(|n| !n.trim().is_empty()).map(str::to_string).unwrap_or_else(|| pretty(slug));
            Some(ExternalGame {
                store: StoreId::Lutris,
                origin: g.get("runner").and_then(Value::as_str).unwrap_or("unknown").to_string(),
                id: id.to_string(),
                title: name,
                install_dir: g.get("directory").and_then(Value::as_str).filter(|d| !d.is_empty()).map(PathBuf::from),
                platform: g.get("platform").and_then(Value::as_str).map(|p| p.to_ascii_lowercase()),
                size_bytes: None,
                playtime_secs: play_secs(g),
                launch_uri: format!("lutris:rungameid/{id}"),
            })
        })
        .collect();
    Some(games)
}

/// `playtimeSeconds`, or on versions without it the `playtime` text: Python's `str(timedelta)`, "[N day[s], ]H:MM:SS[.ffffff]".
fn play_secs(g: &Value) -> u64 {
    if let Some(s) = g.get("playtimeSeconds").and_then(Value::as_f64) {
        return s.max(0.0) as u64;
    }
    let text = g.get("playtime").and_then(Value::as_str).unwrap_or_default();
    let (days, clock) = text.split_once(", ").unwrap_or(("0", text));
    let days = days.split(' ').next().and_then(|d| d.parse::<u64>().ok());
    let mut hms = clock.split(':').map(|p| p.split('.').next().and_then(|n| n.parse::<u64>().ok()));
    match (days, hms.next().flatten(), hms.next().flatten(), hms.next().flatten()) {
        (Some(d), Some(h), Some(m), Some(s)) => {
            d.saturating_mul(86_400).saturating_add(h.saturating_mul(3600)).saturating_add(m.saturating_mul(60)).saturating_add(s)
        }
        _ => 0,
    }
}

/// `the-witcher-3` -> `The Witcher 3`.
pub fn pretty(slug: &str) -> String {
    slug.split(['-', '_'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `the-witcher-3-1712345678.yml` -> `the-witcher-3`.
pub fn slug_from_config_name(file: &str) -> Option<String> {
    let stem = file.strip_suffix(".yml").or_else(|| file.strip_suffix(".yaml"))?;
    let slug = match stem.rsplit_once('-') {
        Some((head, tail)) if !head.is_empty() && tail.len() >= 6 && tail.bytes().all(|b| b.is_ascii_digit()) => head,
        _ => stem,
    };
    (!slug.is_empty()).then(|| slug.to_string())
}

/// Fallback: slugs of `games/*.yml` under a Lutris data or config folder.
pub fn from_config_dir(root: &Path, problem: &mut dyn FnMut(&str, &str)) -> Vec<ExternalGame> {
    let rd = match std::fs::read_dir(root.join("games")) {
        Ok(rd) => rd,
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                problem("games/*.yml", &format!("cannot be read ({:?})", e.kind()));
            }
            return Vec::new();
        }
    };
    let mut out: Vec<ExternalGame> = rd
        .flatten()
        .filter_map(|e| slug_from_config_name(&e.file_name().to_string_lossy()))
        .map(|slug| ExternalGame {
            store: StoreId::Lutris,
            origin: "unknown".into(),
            title: pretty(&slug),
            launch_uri: format!("lutris:rungame/{slug}"),
            id: slug,
            install_dir: None,
            platform: None,
            size_bytes: None,
            playtime_secs: 0,
        })
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out.dedup_by(|a, b| a.id == b.id);
    out
}

/// CLI first (Linux only), then the YAML fallback.
pub fn installed_games(root: Option<&Path>, client: Option<&Path>, problem: &mut dyn FnMut(&str, &str)) -> Vec<ExternalGame> {
    #[cfg(not(target_os = "linux"))]
    let _ = client;
    #[cfg(target_os = "linux")]
    {
        let text = crate::unix::run_capture(
            client.and_then(Path::to_str).unwrap_or("lutris"),
            &["--list-games", "--installed", "--json"],
            std::time::Duration::from_secs(15),
        );
        match text.as_deref().map(parse_list_json) {
            Some(Some(games)) if !games.is_empty() => return games,
            Some(Some(_)) => {}
            Some(None) => problem("lutris --list-games", "unknown format"),
            // only the data folder is left: Lutris is not installed any more
            None if client.is_none() => {}
            None => problem("lutris --list-games", "failed or gave no answer in time"),
        }
    }
    root.map(|r| from_config_dir(r, problem)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn play_time_of_new_and_old_versions() {
        let t = |j: &str| play_secs(&serde_json::from_str(j).unwrap());
        assert_eq!(t(r#"{"playtime":"1 day, 2:00:05","playtimeSeconds":93605.5}"#), 93_605);
        assert_eq!(t(r#"{"playtime":"2 days, 1:30:00.250000"}"#), 2 * 86_400 + 5400);
        assert_eq!(t(r#"{"playtime":"0:12:30"}"#), 750);
        assert_eq!((t(r#"{"playtime":null}"#), t(r#"{"playtime":"12.5 hours"}"#), t("{}")), (0, 0, 0));
    }

    #[test]
    fn cli_json_is_parsed() {
        let text = r#"[{"id": 3, "slug": "the-witcher-3", "name": "The Witcher 3: Wild Hunt", "runner": "wine", "platform": "Windows", "year": 2015,
                        "directory": "/home/u/Games/the-witcher-3", "playtime": "12.5 hours", "lastplayed": "2026-01-01"},
                       {"id": 7, "slug": "supertuxkart", "name": "", "runner": "linux", "platform": "Linux", "directory": ""},
                       {"slug": "no-id"}]"#;
        let g = parse_list_json(text).unwrap();
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].title, "The Witcher 3: Wild Hunt");
        assert_eq!(g[0].launch_uri, "lutris:rungameid/3");
        assert_eq!(g[0].origin, "wine");
        assert_eq!(g[0].platform.as_deref(), Some("windows"));
        assert_eq!(g[1].title, "Supertuxkart");
        assert!(g[1].install_dir.is_none());
        assert_eq!(parse_list_json("[]\n"), Some(vec![]));
        assert_eq!(parse_list_json("lutris: warning\n"), None);
    }

    #[test]
    fn config_names_and_fallback_scan() {
        assert_eq!(slug_from_config_name("the-witcher-3-1712345678.yml").as_deref(), Some("the-witcher-3"));
        assert_eq!(slug_from_config_name("doom-2.yml").as_deref(), Some("doom-2"));
        assert_eq!(slug_from_config_name("notes.txt"), None);
        assert_eq!(pretty("the-witcher-3"), "The Witcher 3");
        let r = std::env::temp_dir().join(format!("hexplat-lutris-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        std::fs::create_dir_all(r.join("games")).unwrap();
        for f in ["the-witcher-3-1712345678.yml", "doom-2-1600000000.yml", "readme.md"] {
            std::fs::write(r.join("games").join(f), "game:\n  exe: x\n").unwrap();
        }
        let g = from_config_dir(&r, &mut |f, why| panic!("{f}: {why}"));
        assert!(from_config_dir(&r.join("never used"), &mut |f, why| panic!("{f}: {why}")).is_empty());
        let ids: Vec<_> = g.iter().map(|g| (g.id.as_str(), g.launch_uri.as_str())).collect();
        assert_eq!(ids, vec![("doom-2", "lutris:rungame/doom-2"), ("the-witcher-3", "lutris:rungame/the-witcher-3")]);
        let _ = std::fs::remove_dir_all(&r);
    }
}
