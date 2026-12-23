//! "What changed": the official update notes of a game, from Steam's public news service (`ISteamNews/GetNewsForApp`, no key).
//! Only the developer's own announcements are asked for, never the press feeds, and of those only the ones that tell about an update.

use crate::cache::{Cache, Cached};
use crate::markup::{self, plain_line, Block};
use crate::net::Http;
use crate::providers::steam::num;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const TTL: i64 = 6 * 3600;
const FEED: &str = "steam_community_announcements";
const MAX_POSTS: usize = 10;
/// Fewer updates than this among the latest posts: Steam is asked once more, for the marked ones only.
const ENOUGH: usize = 3;
const LEAD: usize = 240;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Post {
    pub id: String,
    pub at: i64,
    pub title: String,
    /// The first lines, for the entry on the game's second screen.
    pub lead: String,
    pub blocks: Vec<Block>,
    pub cut: bool,
    pub url: String,
}

fn url(appid: u32, count: u32, marked: bool) -> String {
    let tags = if marked { "&tags=patchnotes" } else { "" };
    format!("https://api.steampowered.com/ISteamNews/GetNewsForApp/v2/?appid={appid}&count={count}&maxlength=0&feeds={FEED}{tags}")
}

/// Lines that say what was done: "Fixed ...", "Добавлен ...".
fn changes(blocks: &[Block]) -> usize {
    const STEMS: [&str; 24] = [
        "fix",
        "add",
        "improv",
        "adjust",
        "remov",
        "reduc",
        "increas",
        "chang",
        "updat",
        "tweak",
        "rebalanc",
        "resolv",
        "correct",
        "исправ",
        "добав",
        "улучш",
        "измен",
        "удал",
        "убра",
        "уменьш",
        "увелич",
        "обновл",
        "устран",
        "теперь",
    ];
    let hit = |t: &String| t.split_whitespace().take(3).any(|w| STEMS.iter().any(|s| w.to_lowercase().starts_with(s)));
    blocks.iter().filter(|b| matches!(b, Block::Li { t, .. } | Block::P { t } if hit(t))).count()
}

fn has_version(title: &str) -> bool {
    title.split_whitespace().any(|w| {
        let w = w.trim_start_matches(['v', 'V', '(', '#']);
        w.starts_with(|c: char| c.is_ascii_digit())
            && w.trim_end_matches(|c: char| !c.is_ascii_digit()).split('.').filter(|p| p.bytes().all(|b| b.is_ascii_digit()) && !p.is_empty()).count() >= 2
    })
}

/// Studios mark update notes themselves (`patchnotes`), but many forget. An unmarked post counts when its title says so and its text
/// lists changes, or when it is a long list of changes whatever the title. Trailers, sales, votes and plans never do.
fn tells_of_an_update(title: &str, tags: &[&str], blocks: &[Block]) -> bool {
    if tags.iter().any(|t| t.starts_with("steam_award") || *t == "auto_migrated") {
        return false;
    }
    if tags.contains(&"patchnotes") {
        return true;
    }
    let low = title.to_lowercase();
    let any = |l: &[&str]| l.iter().any(|w| low.contains(w));
    if any(&[
        "roadmap",
        "state of the game",
        "stress test",
        "beta",
        "trailer",
        "coming",
        "sneak peek",
        "delay",
        "anti-cheat",
        "anti cheat",
        "скоро",
        "трейлер",
        "бета",
    ]) {
        return false;
    }
    let n = changes(blocks);
    if any(&["patch note", "hotfix", "changelog", "change log", "release note", "latest update", "список изменений", "хотфикс"]) {
        return n >= 1;
    }
    if has_version(title) || any(&["patch", "update", "version", "обновлени", "патч"]) {
        return n >= 3;
    }
    n >= 8
}

fn lead(blocks: &[Block]) -> String {
    let mut out = String::new();
    for b in blocks {
        let (Block::P { t } | Block::Li { t, .. }) = b else { continue };
        if !out.is_empty() {
            out.push_str(if out.ends_with(['.', '!', '?', ':', '\u{2026}']) { " " } else { ". " });
        }
        out.push_str(t);
        if out.chars().count() >= LEAD {
            break;
        }
    }
    plain_line(&out, LEAD)
}

/// `None` = not an answer of the service.
pub fn parse(bytes: &[u8], appid: u32) -> Option<Vec<Post>> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    let news = v.get("appnews")?;
    let Some(items) = news.get("newsitems").and_then(Value::as_array) else { return Some(vec![]) };
    let mut out: Vec<Post> = items
        .iter()
        .filter_map(|i| {
            let s = |k: &str| i.get(k).and_then(Value::as_str).unwrap_or("");
            if s("feedname") != FEED || i.get("appid").and_then(num).is_some_and(|a| a != i64::from(appid)) {
                return None;
            }
            let id = s("gid");
            if id.is_empty() || id.len() > 24 || !id.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let at = i.get("date").and_then(num).filter(|t| (946_684_800..4_102_444_800).contains(t))?;
            let title = plain_line(s("title"), 160);
            let text = markup::parse(s("contents"));
            let tags: Vec<&str> = i.get("tags").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
            if title.is_empty() || text.blocks.is_empty() || !tells_of_an_update(&title, &tags, &text.blocks) {
                return None;
            }
            Some(Post {
                url: format!("https://store.steampowered.com/news/externalpost/{FEED}/{id}"),
                lead: lead(&text.blocks),
                id: id.into(),
                at,
                title,
                blocks: text.blocks,
                cut: text.cut,
            })
        })
        .collect();
    tidy(&mut out);
    Some(out)
}

fn tidy(v: &mut Vec<Post>) {
    v.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| b.id.cmp(&a.id)));
    v.dedup_by(|a, b| a.id == b.id);
    v.truncate(MAX_POSTS);
}

pub struct Answer {
    /// `None` = never asked and not reachable now.
    pub posts: Option<Vec<Post>>,
    /// Steam was asked and did not answer.
    pub failed: bool,
}

/// The latest update notes of a Steam app, newest first. The disk answers for 6 hours, and for as long as Steam cannot be reached
/// (or must not be asked: `http` is `None`).
pub fn updates(http: Option<&dyn Http>, cache: &Cache, appid: u32, now: i64) -> Answer {
    let key = format!("news/{appid}");
    let c: Cached<Vec<Post>> = cache.get(&key, TTL, now);
    let Some(http) = http.filter(|_| c.value.is_none() || c.stale) else { return Answer { posts: c.value, failed: false } };
    let ask = |count, marked| http.get(&url(appid, count, marked)).ok().and_then(|b| parse(&b, appid));
    // thirty long posts can be more than one answer may weigh: then a few of them do
    let Some(mut posts) = ask(30, false).or_else(|| ask(5, false)) else { return Answer { posts: c.value, failed: true } };
    if posts.len() < ENOUGH {
        posts.extend(ask(MAX_POSTS as u32, true).unwrap_or_default());
        tidy(&mut posts);
    }
    cache.put(&key, &posts, now);
    cache.prune("news", 200);
    Answer { posts: Some(posts), failed: false }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::temp_cache;
    use crate::net::FakeHttp;

    const CS2: &[u8] = include_bytes!("../tests/fixtures/news_cs2.json");
    const MIXED: &[u8] = include_bytes!("../tests/fixtures/news_mixed.json");

    fn titles(v: &[Post]) -> Vec<&str> {
        v.iter().map(|p| p.title.as_str()).collect()
    }

    #[test]
    fn real_posts() {
        let v = parse(CS2, 730).unwrap();
        assert!(v.iter().all(|p| p.title == "Counter-Strike 2 Update"), "{:?}", titles(&v));
        assert!(v.windows(2).all(|w| w[0].at >= w[1].at));
        assert!(matches!(&v[0].blocks[0], Block::H { t, .. } if t == "SINGAPORE 2026 MAJOR"), "{:?}", v[0].blocks[0]);
        assert!(v[0].lead.starts_with("Champions Autograph Stickers"));
        assert_eq!(v[0].url, format!("https://store.steampowered.com/news/externalpost/{FEED}/{}", v[0].id));
        assert!(parse(CS2, 570).unwrap().is_empty(), "posts of another app");
    }

    #[test]
    fn unmarked_updates_are_found_and_the_rest_is_not() {
        let v = parse(MIXED, 1).unwrap();
        let t = titles(&v);
        for want in
            ["Terraria 1.4.5.7 - Out Now for PC! (Console/Mobile Soon)", "Patch 2.51 hits Cyberpunk 2077!", "Patch Notes Version 1.17", "Update 2.63.0.32"]
        {
            assert!(t.contains(&want), "{want} missing in {t:?}");
        }
        assert_eq!(v.len(), 4, "{t:?}");
        for p in &v {
            assert!(!p.lead.is_empty() && p.lead.chars().count() <= LEAD);
            let text = serde_json::to_string(&p.blocks).unwrap();
            for mark in ["[/", "[b]", "[p]", "[*]", "[url", "STEAM_CLAN", "imgur"] {
                assert!(!text.contains(mark), "{mark} left in {}", p.title);
            }
        }
    }

    #[test]
    fn titles_with_versions() {
        for (t, yes) in
            [("1.6.9 Update", true), ("Patch v2.0", true), ("(Ver.1.043)", false), ("Half-Life 2", false), ("5. Birthday", false), ("Now 1.17!", true)]
        {
            assert_eq!(has_version(t), yes, "{t}");
        }
    }

    #[test]
    fn asks_twice_at_most_then_the_disk_answers() {
        let c = temp_cache("news");
        let http = FakeHttp::new().with_contains("appid=730&count=30", CS2).with_contains("tags=patchnotes", CS2);
        let updates = |h: &FakeHttp, id, now| updates(Some(h), &c, id, now).posts;
        let v = updates(&http, 730, 1000).unwrap();
        assert_eq!(http.count(), 1);
        assert_eq!(updates(&http, 730, 1000 + TTL - 1).unwrap(), v);
        assert_eq!(http.count(), 1);
        // offline later: the old answer, however old
        assert_eq!(updates(&FakeHttp::new(), 730, 1000 + 90 * 86400).unwrap(), v);
        assert_eq!(updates(&FakeHttp::new(), 731, 1000), None);
        // a game with nothing to tell is remembered too
        let none = FakeHttp::new().with_contains("appid=5&", br#"{"appnews":{"appid":5,"newsitems":[],"count":0}}"#.as_slice());
        assert_eq!(updates(&none, 5, 1000), Some(vec![]));
        assert_eq!(updates(&none, 5, 1001), Some(vec![]));
        assert_eq!(none.count(), 2);
        let quiet = super::updates(None, &c, 731, 1000);
        assert!(quiet.posts.is_none() && !quiet.failed);
        assert!(super::updates(Some(&FakeHttp::new()), &c, 731, 1000).failed);
    }
}
