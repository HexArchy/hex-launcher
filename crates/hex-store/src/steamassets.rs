//! Where Steam keeps the library pictures of a game. Newer games have them only under `<hash>/name`, so the plain names of the past
//! are not enough. Steam's own app list on this PC names them without a request; for the games it does not know, or without Steam,
//! the public store service is asked by app number.

use crate::steamart::pct;
use hex_platform::vdf::{art_path_ok, library_art, LibraryArt};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

pub(crate) const ITEMS_URL: &str = "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?";
/// Apps in one request.
pub(crate) const BATCH: usize = 100;

/// `art-src.json` beside the pictures of an app: Steam's address of each when it was fetched. Another address is another picture.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Origins {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hero: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logo: Option<String>,
    /// When this was written.
    pub at: i64,
}

impl Origins {
    pub const FILE: &str = "art-src.json";

    pub fn read(dir: &Path) -> Origins {
        std::fs::read(dir.join(Self::FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn write(&self, dir: &Path) {
        if let Ok(text) = serde_json::to_vec(self) {
            let _ = std::fs::create_dir_all(dir).and_then(|()| crate::steamart::write_atomic(&dir.join(Self::FILE), &text));
        }
    }
    pub fn of(&mut self, kind: &str) -> &mut Option<String> {
        match kind {
            "hero" => &mut self.hero,
            "logo" => &mut self.logo,
            _ => &mut self.cover,
        }
    }
}

/// The pictures the app list of the Steam in `root` names for the apps in `want`. Unreadable or missing: none.
pub(crate) fn from_app_list(root: Option<&Path>, mut want: HashSet<u32>) -> BTreeMap<u32, LibraryArt> {
    let mut out = BTreeMap::new();
    // one file at a time: together they can be hundreds of megabytes
    for file in root.map(hex_platform::steam::app_info_files).unwrap_or_default() {
        if want.is_empty() {
            break;
        }
        let found = std::fs::read(file).ok().and_then(|data| library_art(&data, &want).ok()).unwrap_or_default();
        for (id, art) in found {
            want.remove(&id);
            out.insert(id, art);
        }
    }
    out
}

pub(crate) fn items_url(ids: &[u32]) -> String {
    let ids: Vec<_> = ids.iter().map(|id| serde_json::json!({ "appid": id })).collect();
    let q = serde_json::json!({
        "ids": ids,
        "context": { "language": "english", "country_code": "US" },
        "data_request": { "include_assets": true }
    });
    format!("{ITEMS_URL}input_json={}", pct(&q.to_string()))
}

/// Cover and hero (the answer has no logo) of the apps in `asked`.
pub(crate) fn parse_items(body: &[u8], asked: &[u32]) -> Vec<(u32, LibraryArt)> {
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(body) else { return Vec::new() };
    let one = |item: &serde_json::Value| {
        let id = item["appid"].as_u64().or_else(|| item["id"].as_u64()).and_then(|n| u32::try_from(n).ok()).filter(|n| asked.contains(n))?;
        let assets = &item["assets"];
        let format = assets["asset_url_format"].as_str()?;
        if item["visible"].as_bool() == Some(false) || !format.starts_with(&format!("steam/apps/{id}/")) || !format.contains("${FILENAME}") {
            return None;
        }
        let files = |names: [&str; 2]| names.iter().filter_map(|n| assets[*n].as_str()).filter(|p| art_path_ok(p)).map(String::from).collect();
        let art = LibraryArt { cover: files(["library_capsule_2x", "library_capsule"]), hero: files(["library_hero_2x", "library_hero"]), logo: Vec::new() };
        Some((id, art))
    };
    v["response"]["store_items"].as_array().into_iter().flatten().filter_map(one).collect()
}

/// Takes from `new` what `art` lacks.
pub(crate) fn fill(art: &mut LibraryArt, new: LibraryArt) {
    if art.cover.is_empty() {
        art.cover = new.cover;
    }
    if art.hero.is_empty() {
        art.hero = new.hero;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: &str = "0123456789abcdef0123456789abcdef01234567";

    #[test]
    fn an_answer_is_believed_only_about_the_apps_asked_for() {
        let item = |id: u32, rest: &str| format!(r#"{{"id":{id},"appid":{id},{rest}}}"#);
        let assets = |id: u32, cover: &str| {
            format!(
                r#""visible":true,"assets":{{"asset_url_format":"steam/apps/{id}/${{FILENAME}}?t=1","library_capsule":"{H}/c.jpg","library_capsule_2x":"{cover}","library_hero":"library_hero.jpg"}}"#
            )
        };
        let items = [
            item(1, &assets(1, &format!("{H}/c2.jpg"))),
            item(2, &assets(2, "../../c2.jpg")),
            item(3, &assets(9, "c2.jpg")),
            item(4, r#""visible":false"#),
            item(5, &assets(5, "c2.jpg").replace("true", "false")),
            item(6, &assets(6, "c2.jpg")),
        ];
        let body = format!(r#"{{"response":{{"store_items":[{}]}}}}"#, items.join(","));
        let got: BTreeMap<u32, LibraryArt> = parse_items(body.as_bytes(), &[1, 2, 3, 4, 5]).into_iter().collect();
        assert_eq!(got.keys().copied().collect::<Vec<_>>(), [1, 2]);
        assert_eq!(got[&1].cover, [format!("{H}/c2.jpg"), format!("{H}/c.jpg")]);
        assert_eq!((got[&2].cover.len(), got[&2].hero.clone()), (1, vec!["library_hero.jpg".to_string()]));
        assert!(parse_items(b"nonsense", &[1]).is_empty() && parse_items(b"{}", &[1]).is_empty());
        assert!(crate::steamart::url_allowed(&items_url(&[1, 2])));
    }
}
