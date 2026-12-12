//! Lutris library reader (Linux).
//!
//! The authoritative list is `lutris --list-games --installed --json` (names, ids, runner, folder). Lutris keeps it in
//! SQLite (`pga.db`); asking the CLI avoids a C SQLite dependency. When the CLI is missing or fails, the per-game YAML
//! files (`games/<slug>-<timestamp>.yml`) still give the slugs. Games start with `lutris:rungameid/<id>` or
//! `lutris:rungame/<slug>`.

use super::{ExternalGame, StoreId};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Parses the CLI's JSON array.
pub fn parse_list_json(text: &str) -> Vec<ExternalGame> {
    let Ok(Value::Array(list)) = serde_json::from_str::<Value>(text.trim()) else { return Vec::new() };
    list.iter()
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
                launch_uri: format!("lutris:rungameid/{id}"),
            })
        })
        .collect()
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
pub fn from_config_dir(root: &Path) -> Vec<ExternalGame> {
    let Ok(rd) = std::fs::read_dir(root.join("games")) else { return Vec::new() };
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
        })
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out.dedup_by(|a, b| a.id == b.id);
    out
}

/// CLI first (Linux only), then the YAML fallback.
pub fn installed_games(root: Option<&Path>) -> Vec<ExternalGame> {
    #[cfg(target_os = "linux")]
    if let Some(text) = crate::unix::run_capture("lutris", &["--list-games", "--installed", "--json"], std::time::Duration::from_secs(15)) {
        let games = parse_list_json(&text);
        if !games.is_empty() {
            return games;
        }
    }
    root.map(from_config_dir).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_json_is_parsed() {
        let text = r#"[{"id": 3, "slug": "the-witcher-3", "name": "The Witcher 3: Wild Hunt", "runner": "wine", "platform": "Windows", "year": 2015,
                        "directory": "/home/u/Games/the-witcher-3", "playtime": "12.5 hours", "lastplayed": "2026-01-01"},
                       {"id": 7, "slug": "supertuxkart", "name": "", "runner": "linux", "platform": "Linux", "directory": ""},
                       {"slug": "no-id"}]"#;
        let g = parse_list_json(text);
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].title, "The Witcher 3: Wild Hunt");
        assert_eq!(g[0].launch_uri, "lutris:rungameid/3");
        assert_eq!(g[0].origin, "wine");
        assert_eq!(g[0].platform.as_deref(), Some("windows"));
        assert_eq!(g[1].title, "Supertuxkart");
        assert!(g[1].install_dir.is_none());
        assert!(parse_list_json("lutris: warning\n").is_empty());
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
        let g = from_config_dir(&r);
        let ids: Vec<_> = g.iter().map(|g| (g.id.as_str(), g.launch_uri.as_str())).collect();
        assert_eq!(ids, vec![("doom-2", "lutris:rungame/doom-2"), ("the-witcher-3", "lutris:rungame/the-witcher-3")]);
        let _ = std::fs::remove_dir_all(&r);
    }
}
