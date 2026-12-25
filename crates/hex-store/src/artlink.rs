//! Art for games without a Steam id (custom games, Hydra games from other shops): the game is linked to the Steam app found
//! by its title, and the normal Steam art pass does the rest.
//!
//! The lookup uses Steam's public store search (no key): one request per game with only the title, a pause after each, at most
//! once per 30 days per game, and only once for a game the user added. Hidden games are never looked up. A result named exactly like the title (see `normalize_title`) is linked at once; anything else is
//! only offered to the user as a candidate. Candidate pictures are cached under `covers/candidates`.

use crate::steamart::{pct, FetchError, Fetcher};
use crate::store::SharedStore;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub appid: u32,
    pub name: String,
    /// Small picture of the app on a Steam CDN host; downloaded into the cache, the UI only gets the file path.
    #[serde(skip)]
    pub image_url: Option<String>,
    /// The cached picture, once fetched.
    pub image: Option<PathBuf>,
}

pub fn search_url(title: &str) -> String {
    format!("https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=us", pct(title.trim()))
}

/// `{"items":[{"type":"app","id":1145360,"name":"Hades","tiny_image":"https://..."}]}` -> candidates (apps only, at most 10).
pub fn parse_search(body: &[u8]) -> Vec<Candidate> {
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(body) else { return Vec::new() };
    let Some(items) = v.get("items").and_then(|i| i.as_array()) else { return Vec::new() };
    items
        .iter()
        .filter(|i| i.get("type").and_then(|t| t.as_str()).is_none_or(|t| t == "app"))
        .filter_map(|i| {
            let appid = i.get("id")?.as_u64().filter(|n| *n > 0 && *n <= u32::MAX as u64)? as u32;
            let name = i.get("name")?.as_str()?.trim().to_string();
            (!name.is_empty()).then(|| Candidate {
                appid,
                name,
                image_url: i.get("tiny_image").and_then(|u| u.as_str()).filter(|u| crate::steamart::url_allowed(u)).map(str::to_string),
                image: None,
            })
        })
        .take(10)
        .collect()
}

/// The result whose name is the title (ignoring case and marks).
pub fn pick_exact<'a>(title: &str, list: &'a [Candidate]) -> Option<&'a Candidate> {
    let key = hex_sources::normalize_title(title);
    if key.is_empty() {
        return None;
    }
    list.iter().find(|c| hex_sources::normalize_title(&c.name) == key)
}

/// Words a store adds to the same game for an edition ("Grand Theft Auto V Enhanced", "Disco Elysium - The Final Cut").
/// Any other word, number or roman numeral means another game (sequel, soundtrack, DLC).
const EDITION_WORDS: [&str; 24] = [
    "the",
    "final",
    "cut",
    "enhanced",
    "legacy",
    "remastered",
    "remaster",
    "definitive",
    "edition",
    "director",
    "directors",
    "s",
    "anniversary",
    "complete",
    "goty",
    "game",
    "of",
    "year",
    "ultimate",
    "deluxe",
    "standard",
    "redux",
    "hd",
    "classic",
];

/// The exact name, else the first result (Steam's relevance order) that is the title plus edition words only.
pub fn pick_link<'a>(title: &str, list: &'a [Candidate]) -> Option<&'a Candidate> {
    if let Some(c) = pick_exact(title, list) {
        return Some(c);
    }
    let key = hex_sources::normalize_title(title);
    if key.is_empty() {
        return None;
    }
    let prefix = format!("{key} ");
    list.iter().find(|c| {
        let n = hex_sources::normalize_title(&c.name);
        n.strip_prefix(&prefix).is_some_and(|rest| {
            let words: Vec<&str> = rest.split_whitespace().collect();
            !words.is_empty() && words.iter().all(|w| EDITION_WORDS.contains(w)) && words.iter().any(|w| *w != "the" && *w != "of" && *w != "s")
        })
    })
}

/// Words Steam adds to the later release of a console game: "METAL GEAR SOLID 2 ... - Master Collection Version", "Persona 4 Golden".
const RELEASE_WORDS: [&str; 12] =
    ["master", "collection", "version", "zodiac", "age", "golden", "reunion", "scholarship", "dx", "special", "remix", "original"];

/// [`pick_link`] for a game of a console emulator: also a later release of the same game. Only its pictures are used.
pub fn pick_console<'a>(title: &str, list: &'a [Candidate]) -> Option<&'a Candidate> {
    pick_link(title, list).or_else(|| {
        let prefix = format!("{} ", hex_sources::normalize_title(title));
        list.iter().filter(|_| prefix.len() > 1).find(|c| {
            let n = hex_sources::normalize_title(&c.name);
            // "Original Soundtrack" and the like hold a word of neither list
            n.strip_prefix(&prefix).is_some_and(|rest| rest.split(' ').all(|w| EDITION_WORDS.contains(&w) || RELEASE_WORDS.contains(&w)))
        })
    })
}

/// Searches the Steam store for `title`.
pub fn search(f: &dyn Fetcher, title: &str) -> Result<Vec<Candidate>, FetchError> {
    if hex_sources::normalize_title(title).is_empty() {
        return Ok(Vec::new());
    }
    Ok(parse_search(&f.get_url(&search_url(title))?))
}

/// Downloads the small pictures of the candidates into `dir` (`<appid>.jpg`), skipping the ones already there.
pub fn cache_images(f: &dyn Fetcher, dir: &Path, list: &mut [Candidate]) {
    let _ = std::fs::create_dir_all(dir);
    for c in list.iter_mut() {
        let dest = dir.join(format!("{}.jpg", c.appid));
        if dest.is_file() {
            c.image = Some(dest);
            continue;
        }
        let Some(url) = c.image_url.as_deref() else { continue };
        if let Ok(bytes) = f.get_url(url) {
            if image::guess_format(&bytes).is_ok() && std::fs::write(&dest, &bytes).is_ok() {
                c.image = Some(dest);
            }
        }
    }
}

/// Looks up every game that needs a link: an exact name match is linked, anything else is marked as tried.
/// Stops when the network is down. Returns how many games got a link.
pub fn auto_link_pass(store: &SharedStore, f: &dyn Fetcher, delay: Duration) -> u32 {
    let todo = store.lock().map_or_else(|_| Vec::new(), |s| s.needs_art_link());
    let mut linked = 0;
    for (id, title) in todo {
        // hidden, or switched off, since the list was made
        if !store.lock().is_ok_and(|s| s.may_send_title(std::slice::from_ref(&id))) {
            continue;
        }
        match search(f, &title) {
            Ok(list) => {
                let Ok(mut st) = store.lock() else { break };
                let console = id.starts_with("emulators:");
                match if console { pick_console(&title, &list) } else { pick_link(&title, &list) } {
                    Some(c) => {
                        // the link does not drop an own cover (Hydra); the layered art does that
                        if st.set_art_link(&id, Some(c.appid)).is_ok() {
                            linked += 1;
                        }
                    }
                    None => st.mark_link_tried(&id),
                }
            }
            Err(FetchError::NotFound) => {
                if let Ok(mut st) = store.lock() {
                    st.mark_link_tried(&id);
                }
            }
            Err(FetchError::Net(_)) => break,
        }
        std::thread::sleep(delay);
    }
    linked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_console_game_takes_the_pictures_of_its_later_release() {
        let pick = |t: &str, names: &[&str]| {
            let l: Vec<Candidate> = names.iter().map(|n| Candidate { appid: 1, name: n.to_string(), image_url: None, image: None }).collect();
            pick_console(t, &l).map(|c| c.name.clone())
        };
        let mgs = "METAL GEAR SOLID 2: Sons of Liberty - Master Collection Version";
        assert_eq!(pick("Metal Gear Solid 2: Sons of Liberty", &[mgs]).as_deref(), Some(mgs));
        assert_eq!(pick("Persona 4", &["Persona 4 Revival", "Persona 4 Golden"]).as_deref(), Some("Persona 4 Golden"));
        assert_eq!(pick("Crisis Core: Final Fantasy VII", &["CRISIS CORE –FINAL FANTASY VII– REUNION Digital Contents"]), None);
        assert_eq!(pick("Final Fantasy XII", &["FINAL FANTASY XII THE ZODIAC AGE ORIGINAL SOUNDTRACK", "FINAL FANTASY® XIII"]), None);
        assert_eq!(pick("Soulcalibur", &["SOULCALIBUR VI"]), None);
        assert_eq!(pick("ポケ!", &[]), None);
    }
    use crate::{Paths, Store};

    use std::sync::{Arc, Mutex};

    const BODY: &str = r#"{"total":3,"items":[
      {"type":"app","id":1145350,"name":"Hades II","tiny_image":"https://shared.cloudflare.steamstatic.com/store_item_assets/steam/apps/1145350/capsule_231x87.jpg"},
      {"type":"app","id":1145360,"name":"Hades","tiny_image":"https://evil.example.com/x.jpg"},
      {"type":"bundle","id":9,"name":"Hades Bundle"}]}"#;

    struct Fake;
    impl Fetcher for Fake {
        fn get(&self, _: &str, _: u32, _: &str) -> Result<Vec<u8>, FetchError> {
            Err(FetchError::NotFound)
        }
        fn get_url(&self, url: &str) -> Result<Vec<u8>, FetchError> {
            if url.contains("storesearch") {
                let t = url.split("term=").nth(1).unwrap_or("");
                Ok(if t.starts_with("Hades&") {
                    BODY.as_bytes().to_vec()
                } else if t.starts_with("Zzz") {
                    br#"{"total":0,"items":[]}"#.to_vec()
                } else {
                    BODY.replace("\"Hades\"", "\"Hades Remix\"").into_bytes()
                })
            } else {
                Err(FetchError::NotFound)
            }
        }
    }

    fn cand(appid: u32, name: &str) -> Candidate {
        Candidate { appid, name: name.into(), image_url: None, image: None }
    }

    #[test]
    fn editions_link_but_sequels_soundtracks_and_bundles_do_not() {
        let gta = [cand(1546990, "Grand Theft Auto: Vice City – The Definitive Edition"), cand(3240220, "Grand Theft Auto V Enhanced")];
        assert_eq!(pick_link("Grand Theft Auto V", &gta).map(|c| c.appid), Some(3240220));
        let disco = [cand(1173140, "Disco Elysium - Soundtrack and Artbooklet"), cand(632470, "Disco Elysium - The Final Cut")];
        assert_eq!(pick_link("Disco Elysium", &disco).map(|c| c.appid), Some(632470));
        assert_eq!(pick_link("Hades", &[cand(1145350, "Hades II")]), None);
        assert_eq!(pick_link("Overwatch", &[cand(5296590, "Overwatch® Starter Pack 2026: Season 6")]), None);
        assert_eq!(pick_link("Doom", &[cand(1, "DOOM: The Dark Ages")]), None);
        assert_eq!(pick_link("Portal", &[cand(2, "Portal 2")]), None);
        assert_eq!(pick_link("Mafia", &[cand(3, "Mafia: Definitive Edition")]).map(|c| c.appid), Some(3));
        assert_eq!(
            pick_link("Overwatch", &[cand(9, "Overwatch® - Invasion Bundle"), cand(2357570, "Overwatch®")]).map(|c| c.appid),
            Some(2357570),
            "exact wins over order"
        );
    }

    #[test]
    fn parsing_and_exact_pick() {
        let c = parse_search(BODY.as_bytes());
        assert_eq!(c.iter().map(|c| c.appid).collect::<Vec<_>>(), vec![1145350, 1145360], "bundles are not apps");
        assert!(c[0].image_url.is_some() && c[1].image_url.is_none(), "only Steam hosts are ever fetched");
        assert_eq!(pick_exact("HADES™", &c).unwrap().appid, 1145360);
        assert_eq!(pick_exact("Hades II", &c).unwrap().appid, 1145350);
        assert!(pick_exact("Hade", &c).is_none());
        assert!(pick_exact("", &c).is_none());
        assert!(parse_search(b"nonsense").is_empty());
        assert_eq!(search_url("Dead Cells & Co"), "https://store.steampowered.com/api/storesearch/?term=Dead%20Cells%20%26%20Co&l=english&cc=us");
    }

    #[test]
    fn hidden_games_and_switched_off_searches_send_no_title() {
        struct Never;
        impl Fetcher for Never {
            fn get(&self, _: &str, _: u32, _: &str) -> Result<Vec<u8>, FetchError> {
                panic!("asked");
            }
            fn get_url(&self, url: &str) -> Result<Vec<u8>, FetchError> {
                panic!("asked {url}");
            }
        }
        let d = std::env::temp_dir().join(format!("hex-artlink-hidden-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let r = crate::custom::Resolved {
            def: crate::custom::CustomDef { kind: "uri".into(), target: "steam://rungameid/1".into(), ..Default::default() },
            name_hint: "x".into(),
        };
        let (a, _) = st.add_custom(&r, "Something private").unwrap();
        st.set_hidden(&a, true).unwrap();
        assert!(st.needs_art_link().is_empty());
        let store: SharedStore = Arc::new(Mutex::new(st));
        assert_eq!(auto_link_pass(&store, &Never, Duration::ZERO), 0);
        let mut s = store.lock().unwrap();
        s.set_hidden(&a, false).unwrap();
        for (art, title, n) in [(true, false, 0), (false, true, 0), (true, true, 1)] {
            let mut set = s.settings();
            (set.download_art, set.art_by_title) = (art, title);
            s.set_settings(set).unwrap();
            assert_eq!(s.needs_art_link().len(), n, "{art} {title}");
            assert_eq!(s.may_search_art(), n == 1, "{art} {title}");
        }
        // a game added by hand is asked about once, not again every month
        s.mark_link_tried(&a);
        s.age_link_tried(&a, 90);
        assert!(s.needs_art_link().is_empty());
        drop(s);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn auto_pass_links_exact_matches_only_and_does_not_repeat() {
        let d = std::env::temp_dir().join(format!("hex-artlink-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let r = crate::custom::Resolved {
            def: crate::custom::CustomDef { kind: "uri".into(), target: "steam://rungameid/1".into(), ..Default::default() },
            name_hint: "x".into(),
        };
        let (a, _) = st.add_custom(&r, "Hades").unwrap();
        let r2 = crate::custom::Resolved {
            def: crate::custom::CustomDef { kind: "uri".into(), target: "steam://rungameid/2".into(), ..Default::default() },
            name_hint: "x".into(),
        };
        let (b, _) = st.add_custom(&r2, "Hades Fan Edit").unwrap();
        let r3 = crate::custom::Resolved {
            def: crate::custom::CustomDef { kind: "uri".into(), target: "steam://rungameid/3".into(), ..Default::default() },
            name_hint: "x".into(),
        };
        let (c, _) = st.add_custom(&r3, "Zzz Unknown").unwrap();
        assert_eq!(st.needs_art_link().len(), 3);
        let store: SharedStore = Arc::new(Mutex::new(st));
        assert_eq!(auto_link_pass(&store, &Fake, Duration::ZERO), 1);
        {
            let s = store.lock().unwrap();
            assert_eq!(s.art_link(&a), Some(1145360));
            assert_eq!((s.art_link(&b), s.art_link(&c)), (None, None));
            assert!(s.needs_art_link().is_empty(), "tried games are not searched again");
            let m = crate::steamart::steam_titles(&s);
            assert_eq!(crate::steamart::appid_for(&a, "Hades", &m), Some(1145360));
            assert_eq!(crate::steamart::appid_for(&b, "Hades Fan Edit", &m), None);
        }
        // the user picks one by hand, and can clear it
        store.lock().unwrap().set_art_link(&b, Some(1145350)).unwrap();
        let m = crate::steamart::steam_titles(&store.lock().unwrap());
        assert_eq!(crate::steamart::appid_for(&b, "Hades Fan Edit", &m), Some(1145350));
        store.lock().unwrap().set_art_link(&b, None).unwrap();
        assert_eq!(store.lock().unwrap().art_link(&b), None);
        // links survive a restart
        store.lock().unwrap().save().unwrap();
        let again = Store::open(Paths::new(&d)).unwrap();
        assert_eq!(again.art_link(&a), Some(1145360));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn hydra_steam_games_use_their_own_app_id() {
        let m = std::collections::BTreeMap::new();
        assert_eq!(crate::steamart::appid_for("hydra:steam:1145360", "Hades", &m), Some(1145360));
        assert_eq!(crate::steamart::appid_for("hydra:epic:abc", "Hades", &m), None);
    }

    #[test]
    fn candidate_pictures_are_cached_once() {
        struct Img(std::sync::atomic::AtomicUsize);
        impl Fetcher for Img {
            fn get(&self, _: &str, _: u32, _: &str) -> Result<Vec<u8>, FetchError> {
                Err(FetchError::NotFound)
            }
            fn get_url(&self, _: &str) -> Result<Vec<u8>, FetchError> {
                self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let mut b = Vec::new();
                image::DynamicImage::new_rgb8(2, 2).write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Png).unwrap();
                Ok(b)
            }
        }
        let d = std::env::temp_dir().join(format!("hex-artlink-img-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut list = parse_search(BODY.as_bytes());
        let f = Img(Default::default());
        cache_images(&f, &d, &mut list);
        cache_images(&f, &d, &mut list);
        assert!(list[0].image.as_ref().is_some_and(|p| p.is_file()));
        assert!(list[1].image.is_none(), "no allowed picture URL: nothing fetched");
        assert_eq!(f.0.load(std::sync::atomic::Ordering::SeqCst), 1);
        let _ = std::fs::remove_dir_all(&d);
    }
}
