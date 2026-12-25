//! Game page facts for Riot's own games (VALORANT, League of Legends): they are not on Steam, so the details come from
//! the official game site. The site is a Next.js page: its `__NEXT_DATA__` JSON carries the description, the promo blocks
//! (text, pictures, videos). Only https pictures and videos of Riot's CDN are kept. The page part is cached for 3 days.
//!
//! Their update notes come from the same sites: a list of posts, and a page for each. A post is read only when somebody opens it, and only one
//! the list has named.

use crate::details::{html_to_paragraphs, read_cache, write_cache, GameDetails, Movie, Shot};
use hex_core::Lang;
use hex_shop::cache::Cache;
use hex_shop::markup::{parse_with, plain_line, Block, Pictures};
use hex_shop::net::{Http, UreqHttp};
use hex_shop::news::{self, Answer, Post, Site};
use hex_shop::providers::epic::parse_iso;
use serde_json::Value;
use std::path::Path;

const TTL: i64 = 3 * 24 * 3600;
const CDN: &str = "https://cmsassets.rgpub.io/";

struct Product {
    /// Riot product id (the part of `riot:<product>.<patchline>` before the dot)
    id: &'static str,
    /// site with `{loc}` for `ru-ru` / `en-us`
    site: &'static str,
    released: (&'static str, &'static str),
    genres: (&'static [&'static str], &'static [&'static str]),
}

const PRODUCTS: [Product; 2] = [
    Product {
        id: "valorant",
        site: "https://playvalorant.com/{loc}/",
        released: ("2 июн. 2020 г.", "Jun 2, 2020"),
        genres: (&["Шутер", "Тактика", "Бесплатная игра"], &["Shooter", "Tactical", "Free to Play"]),
    },
    Product {
        id: "league_of_legends",
        site: "https://www.leagueoflegends.com/{loc}/",
        released: ("27 окт. 2009 г.", "Oct 27, 2009"),
        genres: (&["MOBA", "Стратегия", "Бесплатная игра"], &["MOBA", "Strategy", "Free to Play"]),
    },
];

fn product_of(id: &str) -> Option<&'static Product> {
    let native = id.strip_prefix("riot:")?;
    let p = native.split('.').next()?;
    PRODUCTS.iter().find(|x| x.id == p)
}

/// Whether the game page facts of this game come from Riot (and not from Steam).
pub(crate) fn handles(id: &str) -> bool {
    product_of(id).is_some()
}

/// Riot's name of a game, by its id or, when another store lists it, by its title.
pub(crate) fn product(app: &tauri::AppHandle, id: &str) -> Option<&'static str> {
    product_of(id).map(|p| p.id).or_else(|| crate::details::game_title(app, id).as_deref().and_then(hex_sources::riot::product_for_title))
}

/// A page of one of these games' own sites, the way a post names it (`url`): it may be opened in the browser.
pub(crate) fn on_site(url: &str) -> bool {
    PRODUCTS.iter().any(|p| url.starts_with(p.site.trim_end_matches("{loc}/")))
}

/// The `page` object of the site's `__NEXT_DATA__`.
pub(crate) fn page_of(html: &str) -> Option<Value> {
    let start = html.find(r#"<script id="__NEXT_DATA__" type="application/json">"#)?;
    let rest = &html[start..];
    let body = &rest[rest.find('>')? + 1..];
    let body = &body[..body.find("</script>")?];
    let v: Value = serde_json::from_str(body).ok()?;
    let page = v.get("props")?.get("pageProps")?.get("page")?;
    page.get("blades")?.as_array()?;
    Some(page.clone())
}

fn cdn_url(v: Option<&Value>) -> Option<String> {
    let u = v?.as_str()?;
    (u.starts_with(CDN) && !u.chars().any(|c| c.is_whitespace() || c == '"' || c == '\'' || c == '\\')).then(|| u.to_string())
}

/// Width or height of a media object (0 when the site does not give it).
fn dim(m: &Value, key: &str) -> u64 {
    m.get("dimensions").and_then(|d| d.get(key)).and_then(Value::as_u64).unwrap_or(0)
}

/// Media object `{type: image, url}` or `{type: video, sources: [{src, type}]}`.
fn collect_media(m: &Value, name: &str, shots: &mut Vec<Shot>, movies: &mut Vec<Movie>) {
    match m.get("type").and_then(Value::as_str) {
        Some("image") => {
            let (w, h) = (dim(m, "width"), dim(m, "height"));
            // the very wide PNG strips behind the site's sections are pale decoration panels, not pictures of the game
            let strip = h > 0 && w > h * 29 / 10 && m.get("url").and_then(Value::as_str).is_some_and(|u| u.contains(".png"));
            if let Some(full) = cdn_url(m.get("url")).filter(|_| (w == 0 || w >= 600) && !strip) {
                if shots.iter().all(|s| s.full != full) {
                    let sep = if full.contains('?') { '&' } else { '?' };
                    shots.push(Shot { thumb: format!("{full}{sep}w=640"), full });
                }
            }
        }
        Some("video") => {
            let srcs = m.get("sources").and_then(Value::as_array).cloned().unwrap_or_default();
            let pick = |kind: &str| srcs.iter().filter(|s| s.get("type").and_then(Value::as_str) == Some(kind)).find_map(|s| cdn_url(s.get("src")));
            let (mp4, webm) = (pick("video/mp4"), pick("video/webm"));
            if (mp4.is_some() || webm.is_some()) && movies.iter().all(|x| x.mp4 != mp4 || x.webm != webm) {
                movies.push(Movie { id: movies.len() as u64 + 1, name: name.to_string(), thumbnail: None, mp4, webm, hls: None, dash: None });
            }
        }
        _ => {}
    }
}

/// Site page -> game details. `ru`: interface language (for the facts the site does not give).
pub(crate) fn parse(id: &str, page: &Value, ru: bool) -> GameDetails {
    let Some(p) = product_of(id) else { return GameDetails::default() };
    let text = |v: Option<&Value>| v.and_then(Value::as_str).unwrap_or("").trim().to_string();
    let mut about = Vec::new();
    let (mut shots, mut movies) = (Vec::new(), Vec::new());
    // key art of the latest posts (trailers, seasons, events): 16:9 and big, so good backdrops; texts and titles are not taken
    let mut news = Vec::new();
    for b in page.get("blades").and_then(Value::as_array).into_iter().flatten() {
        let kind = b.get("type").and_then(Value::as_str).unwrap_or("");
        if kind == "articleCardCarousel" {
            for it in b.get("items").and_then(Value::as_array).into_iter().flatten() {
                let Some(m) = it.get("media").filter(|m| m.get("type").and_then(Value::as_str) == Some("image")) else { continue };
                let (w, h) = (dim(m, "width"), dim(m, "height"));
                if w >= 1600 && h > 0 && (16..=19).contains(&(w * 10 / h)) {
                    news.push(m.clone());
                }
            }
            continue;
        }
        if !matches!(kind, "gameSimpleMasthead" | "mediaPromo" | "centeredPromotion") {
            continue; // news, champion lists, sign-up bars
        }
        let item = b.get("item");
        let title = text(item.and_then(|i| i.get("title")));
        if let Some(body) = item.and_then(|i| i.get("description")).and_then(|d| d.get("body")).and_then(Value::as_str) {
            let paras = html_to_paragraphs(body);
            if !paras.is_empty() && !title.is_empty() {
                about.push(title.clone());
            }
            about.extend(paras);
        }
        if let Some(m) = item.and_then(|i| i.get("media")) {
            collect_media(m, &title, &mut shots, &mut movies);
        }
        if let Some(m) = b.get("backdrop").and_then(|d| d.get("background")) {
            collect_media(m, &title, &mut shots, &mut movies);
        }
    }
    for m in news.iter().take(4) {
        collect_media(m, "", &mut shots, &mut movies);
    }
    // the videos have no poster of their own: the first pictures stand in
    for (i, m) in movies.iter_mut().enumerate() {
        m.thumbnail = shots.get(i % shots.len().max(1)).map(|s| s.thumb.clone());
    }
    let short = text(page.get("description"));
    let has_data = !short.is_empty() || !about.is_empty();
    GameDetails {
        has_data,
        short_description: short,
        about: about.into_iter().take(40).collect(),
        developers: vec!["Riot Games".into()],
        publishers: vec!["Riot Games".into()],
        release_date: if ru { p.released.0 } else { p.released.1 }.to_string(),
        genres: if ru { p.genres.0 } else { p.genres.1 }.iter().map(|s| s.to_string()).collect(),
        movies: movies.into_iter().take(8).collect(),
        screenshots: shots.into_iter().take(12).collect(),
        source: "riot".into(),
        ..Default::default()
    }
}

pub(crate) fn fetch(http: &dyn Http, url: &str) -> Option<Value> {
    let body = http.get(url).ok()?;
    page_of(&String::from_utf8_lossy(&body))
}

/// The language part of an address on Riot's sites.
fn loc(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "en-us",
        Lang::Ru => "ru-ru",
        Lang::De => "de-de",
        Lang::Fr => "fr-fr",
        Lang::Es => "es-es",
        Lang::PtBr => "pt-br",
        Lang::Pl => "pl-pl",
        Lang::Tr => "tr-tr",
        Lang::Uk => "en-us",
        Lang::ZhCn => "zh-tw", // Riot has no page in simplified Chinese
        Lang::Ja => "ja-jp",
        Lang::Ko => "ko-kr",
    }
}

/// The posts a list page names as update notes, without their text.
fn posts_of(page: &Value, p: &Product, loc: &str) -> Vec<Post> {
    let host = p.site.trim_end_matches("/{loc}/");
    let text = |v: Option<&Value>, max| plain_line(v.and_then(Value::as_str).unwrap_or(""), max);
    let post = |i: &Value| {
        let marked = i.get("tags")?.as_array()?.iter().any(|t| t.get("machineName").and_then(Value::as_str) == Some("patch_notes"));
        let link = i.pointer("/action/payload/url")?.as_str()?;
        // a path below the news of this very language: never another host, not even as "//host"
        let path = link.strip_prefix('/')?.strip_prefix(loc)?.strip_prefix("/news/")?;
        let clean = link.len() <= 200 && path.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'/' | b'_' | b'-'));
        let id = path.trim_end_matches('/').rsplit('/').next().filter(|id| !id.is_empty())?;
        let title = text(i.get("title"), 160);
        (marked && clean && !title.is_empty()).then_some(())?;
        // the words under the title, which are HTML at times
        let about = parse_with(i.pointer("/description/body").and_then(Value::as_str).unwrap_or(""), Pictures::Riot).blocks;
        let lead = about.iter().filter_map(|b| if let Block::P { t } = b { Some(t.as_str()) } else { None }).collect::<Vec<_>>().join(" ");
        Some(Post {
            id: id.into(),
            at: i.get("publishedAt")?.as_str().and_then(parse_iso)?,
            title,
            lead: plain_line(&lead, news::LEAD),
            url: format!("{host}{link}"),
            more: true,
            from: Site::Riot,
            ..Post::default()
        })
    };
    let grids = page.get("blades").and_then(Value::as_array).into_iter().flatten().filter(|b| b.get("type").and_then(Value::as_str) == Some("articleCardGrid"));
    let mut v: Vec<Post> = grids.filter_map(|b| b.get("items")?.as_array()).flatten().filter_map(post).collect();
    news::tidy(&mut v);
    v
}

/// The text of one post: its parts stand in several blades, between videos and cards to other posts.
fn read_post(page: &Value, known: &Post) -> Option<Post> {
    let of = |b: &&Value| matches!(b.get("type").and_then(Value::as_str), Some("articleRichText" | "patchNotesRichText"));
    let parts = page.get("blades")?.as_array()?.iter().filter(of).filter_map(|b| b.pointer("/richText/body")?.as_str());
    let text = parse_with(&parts.collect::<Vec<_>>().join("\n"), Pictures::Riot);
    (!text.blocks.is_empty()).then(|| Post { blocks: text.blocks, cut: text.cut, more: false, ..known.clone() })
}

const POST_TTL: i64 = 30 * 24 * 3600;

/// A post with its text: from the disk, or from its page. `None`: neither has it.
fn full_post(http: Option<&dyn Http>, cache: &Cache, key: &str, known: &Post, now: i64) -> Option<Post> {
    let key = format!("{key}/{}", known.id);
    let c = cache.get::<Post>(&key, POST_TTL, now);
    let Some(http) = http.filter(|_| c.value.is_none() || c.stale) else { return c.value };
    let Some(p) = fetch(http, &known.url).and_then(|page| read_post(&page, known)) else { return c.value };
    cache.put(&key, &p, now);
    cache.prune("riotnews", 200);
    Some(p)
}

fn news_key(p: &Product, lang: Lang) -> String {
    format!("riotnews/{}-{}", p.id, loc(lang))
}

/// The update notes of a Riot game, newest first: the newest with its text, the others with it only when they were read before (`more` = not
/// yet). At most two requests, none within six hours; without an answer the disk's own list, however old. `None`: not a game with such a site.
pub(crate) fn updates(http: Option<&dyn Http>, cache: &Cache, id: &str, lang: Lang, now: i64) -> Option<Answer> {
    let p = product_of(id)?;
    let key = news_key(p, lang);
    let c = cache.get::<Vec<Post>>(&key, news::TTL, now);
    let (mut posts, mut failed) = (c.value, false);
    if let Some(http) = http.filter(|_| posts.is_none() || c.stale) {
        let url = format!("{}news/tags/patch-notes/", p.site.replace("{loc}", loc(lang)));
        match fetch(http, &url).map(|page| posts_of(&page, p, loc(lang))) {
            Some(new) => {
                cache.put(&key, &new, now);
                posts = Some(new);
            }
            None => failed = true,
        }
    }
    for (i, post) in posts.iter_mut().flatten().enumerate() {
        if let Some(full) = full_post(http.filter(|_| i == 0 && !failed), cache, &key, post, now) {
            *post = full;
        }
    }
    Some(Answer { posts, failed })
}

/// One post with its text, only by the number of one the list on disk has.
pub(crate) fn post(http: Option<&dyn Http>, cache: &Cache, id: &str, post: &str, lang: Lang, now: i64) -> Option<Post> {
    let key = news_key(product_of(id)?, lang);
    let known = cache.get::<Vec<Post>>(&key, news::TTL, now).value?.into_iter().find(|p| p.id == post)?;
    full_post(http, cache, &key, &known, now)
}

/// Details of a Riot game from its site (cache first; a failed fetch falls back to a stale copy).
pub(crate) fn details(dir: &Path, id: &str, lang: &str) -> Result<GameDetails, String> {
    let p = product_of(id).ok_or("not a Riot game with a site")?;
    let lang = Lang::from_tag(lang).unwrap_or_default();
    let ru = lang == Lang::Ru;
    let loc = loc(lang);
    let path = dir.join(format!("riot-{}-{loc}.json", p.id));
    if let Some(v) = read_cache(&path, TTL, false) {
        return Ok(parse(id, &v, ru));
    }
    let fetched = UreqHttp::new().ok().and_then(|h| fetch(&h, &p.site.replace("{loc}", loc)));
    match fetched {
        Some(v) => {
            write_cache(&path, &v);
            Ok(parse(id, &v, ru))
        }
        None => read_cache(&path, TTL, true).map(|v| parse(id, &v, ru)).ok_or_else(|| "riot site unavailable".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_shop::net::FakeHttp;

    const PAGE: &str = r#"<html><head></head><body><script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{"page":{
      "description":"Тактический шутер 5 на 5.",
      "blades":[
        {"type":"riotbar"},
        {"type":"gameSimpleMasthead","header":{"title":"VALORANT"},"backdrop":{"background":{"type":"video","sources":[{"src":"https://cmsassets.rgpub.io/sanity/files/a.mp4?accountingTag=VAL","type":"video/mp4"}]}}},
        {"type":"articleCardCarousel","items":[{"title":"news","media":{"type":"image","url":"https://cmsassets.rgpub.io/news.jpg"}},
          {"title":"trailer","media":{"type":"image","url":"https://cmsassets.rgpub.io/trailer.jpg","dimensions":{"width":1920,"height":1080}}},
          {"title":"square","media":{"type":"image","url":"https://cmsassets.rgpub.io/sq.jpg","dimensions":{"width":2000,"height":2000}}}]},
        {"type":"mediaPromo","item":{"title":"Strip"},"backdrop":{"background":{"type":"image","url":"https://cmsassets.rgpub.io/strip.png","dimensions":{"width":5120,"height":1616}}}},
        {"type":"mediaPromo","item":{"title":"АГЕНТЫ","description":{"type":"html","body":"<p>Умения агентов.</p><p>Второй абзац.</p>"},
          "media":{"type":"image","url":"https://cmsassets.rgpub.io/sanity/images/agents.png?accountingTag=VAL","dimensions":{"width":1232,"height":1232}}}},
        {"type":"mediaPromo","item":{"title":"Evil","media":{"type":"image","url":"https://evil.example/x.png","dimensions":{"width":2000}}},
          "backdrop":{"background":{"type":"image","url":"https://cmsassets.rgpub.io/tiny.png","dimensions":{"width":128}}}}
      ]}}}}</script></body></html>"#;

    #[test]
    fn site_page_becomes_details() {
        let page = page_of(PAGE).expect("next data");
        let d = parse("riot:valorant.live", &page, true);
        assert!(d.has_data);
        assert_eq!(d.short_description, "Тактический шутер 5 на 5.");
        assert_eq!(d.about, ["АГЕНТЫ", "Умения агентов.", "Второй абзац."]);
        assert_eq!(d.developers, ["Riot Games"]);
        assert_eq!(d.genres[0], "Шутер");
        assert_eq!(d.screenshots.len(), 2, "foreign hosts, tiny pictures, pale strips and news pictures that are not big 16:9 are left out");
        assert_eq!(d.screenshots[1].full, "https://cmsassets.rgpub.io/trailer.jpg", "big 16:9 news art comes after the game's own");
        assert_eq!(d.screenshots[0].thumb, "https://cmsassets.rgpub.io/sanity/images/agents.png?accountingTag=VAL&w=640");
        assert_eq!(d.movies.len(), 1);
        assert_eq!(d.movies[0].mp4.as_deref(), Some("https://cmsassets.rgpub.io/sanity/files/a.mp4?accountingTag=VAL"));
        assert_eq!(d.movies[0].thumbnail.as_deref(), Some(d.screenshots[0].thumb.as_str()), "poster from the pictures");
        let en = parse("riot:valorant.live", &page, false);
        assert_eq!(en.release_date, "Jun 2, 2020");
    }

    fn next(blades: Value) -> String {
        let data = serde_json::json!({ "props": { "pageProps": { "page": { "title": "x", "blades": blades } } } });
        format!(r#"<html><script id="__NEXT_DATA__" type="application/json">{data}</script></html>"#)
    }

    /// An entry of a list, in the shape of the real pages.
    fn card(title: &str, link: &str, day: u32, tag: &str) -> Value {
        serde_json::json!({ "title": title, "publishedAt": format!("2026-11-{day:02}T14:00:00.000Z"), "description": { "type": "html", "body": "Что <b>нового</b>" },
            "action": { "type": "weblink", "payload": { "url": link } }, "category": { "machineName": "game_updates" }, "tags": [{ "machineName": tag, "title": "x" }] })
    }

    #[test]
    fn update_notes_from_the_games_own_site() {
        let mut cards = vec![
            card("Обновление 13.10", "/ru-ru/news/game-updates/notes-13-10", 10, "patch_notes"),
            card("Обновление 13.11", "/ru-ru/news/game-updates/notes-13-11/", 24, "patch_notes"),
            card("Турнир", "/ru-ru/news/esports/cup", 25, "esports"),
        ];
        let foreign =
            ["https://evil.example/ru-ru/news/x", "//evil.example/ru-ru/news/x", "/en-us/news/x", "/ru-ru/news/../../x", "/ru-ru/news/", "/ru-ru/news/x?y=1"];
        cards.extend(foreign.iter().map(|l| card("Чужое", l, 26, "patch_notes")));
        cards.extend((1..=9).map(|d| card("Старое", &format!("/ru-ru/news/game-updates/old-{d}"), d, "patch_notes")));
        let list = next(serde_json::json!([{ "type": "riotbar" }, { "type": "textMasthead" }, { "type": "articleCardGrid", "items": cards }]));
        // VALORANT: several parts with videos between them; League of Legends: one long part
        let valorant = next(
            serde_json::json!([{ "type": "articleMasthead" }, { "type": "articleRichText", "richText": { "type": "html", "body": "<p>Всем привет!</p><h2>АГЕНТЫ</h2>" } },
            { "type": "separator" }, { "type": "articleMediaEmbed" }, { "type": "articleRichText", "richText": { "body": "<ul><li><p>Урон 10</p></li></ul>" } },
            { "type": "articleCardCarousel", "items": [] }]),
        );
        let league = next(serde_json::json!([{ "type": "patchNotesRichText", "richText": { "body":
            "<div><blockquote>Привет</blockquote><h3><span><img src=\"https://cmsassets.rgpub.io/sanity/images/a-143x148.png\"></span>Кассадин</h3><img src=\"https://cmsassets.rgpub.io/sanity/images/b-1920x1080.png?x=1\"></div>" } }]));
        let (val, lol) = ("https://playvalorant.com/ru-ru/news/", "https://www.leagueoflegends.com/ru-ru/news/");
        let http = FakeHttp::new()
            .with(&format!("{val}tags/patch-notes/"), list.clone())
            .with(&format!("{val}game-updates/notes-13-11/"), valorant)
            .with(&format!("{val}game-updates/notes-13-10"), league.clone())
            .with(&format!("{lol}tags/patch-notes/"), list)
            .with(&format!("{lol}game-updates/notes-13-11/"), league);
        let dir = std::env::temp_dir().join(format!("hex-riot-news-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let c = Cache::new(&dir);
        let (id, now) = ("riot:valorant.live", 1000);
        let read = |http: Option<&dyn Http>, now| updates(http, &c, id, Lang::Ru, now).unwrap();

        let v = read(Some(&http), now).posts.unwrap();
        assert_eq!((v.len(), http.count()), (10, 2), "the list and the newest post");
        assert!(v.iter().all(|p| crate::shop::external_allowed(&p.url)), "\"Open on the game's site\" opens it");
        for bad in ["https://playvalorant.com.evil.example/ru-ru/", "http://playvalorant.com/ru-ru/", "https://evil.example/https://playvalorant.com/"] {
            assert!(!crate::shop::external_allowed(bad), "{bad}");
        }
        assert_eq!(
            [&*v[0].title, &*v[1].title, &*v[2].title],
            ["Обновление 13.11", "Обновление 13.10", "Старое"],
            "no tournament and no link that leads elsewhere"
        );
        assert_eq!((&*v[0].id, &*v[0].url, v[0].more, v[0].from), ("notes-13-11", &*format!("{val}game-updates/notes-13-11/"), false, Site::Riot));
        let text = serde_json::to_value(&v[0].blocks).unwrap();
        assert_eq!(
            text,
            serde_json::json!([{ "k": "p", "t": "Всем привет!" }, { "k": "h", "l": 1, "t": "АГЕНТЫ" }, { "k": "li", "d": 0, "n": null, "t": "Урон 10" }])
        );
        assert_eq!((&*v[1].lead, v[1].more, v[1].blocks.len()), ("Что нового", true, 0));

        assert_eq!(read(Some(&http), now + 1).posts.unwrap(), v);
        assert_eq!(http.count(), 2, "the second time asks nothing");
        let one = post(Some(&http), &c, id, "notes-13-10", Lang::Ru, now).unwrap();
        assert_eq!((one.more, one.blocks.len(), http.count()), (false, 3, 3), "the portrait is gone, the picture stays: {:?}", one.blocks);
        assert!(matches!(&one.blocks[2], Block::Img { src } if src.ends_with("/b-1920x1080.png")));
        for bad in ["cup", "x", "../x", "https://evil.example/x", ""] {
            assert!(post(Some(&http), &c, id, bad, Lang::Ru, now).is_none(), "{bad}");
        }
        assert_eq!(http.count(), 3, "a post the list does not have is not asked for");

        // without the site: what was read before is there, the rest keeps its first words
        let late = now + 90 * 86400;
        let old = read(Some(&FakeHttp::new()), late);
        assert!(old.failed && old.posts.as_ref().is_some_and(|p| !p[0].more && !p[1].more && p[2].more));
        assert_eq!(read(None, late).posts, old.posts);
        assert!(post(None, &c, id, "old-9", Lang::Ru, now).is_none() && post(None, &c, id, "notes-13-10", Lang::Ru, late).is_some());
        let none = updates(Some(&FakeHttp::new()), &c, id, Lang::De, now).unwrap();
        assert!(none.failed && none.posts.is_none());
        assert!(updates(Some(&http), &c, "riot:league_of_legends.live", Lang::Ru, now).unwrap().posts.is_some_and(|p| !p[0].more));
        assert!(updates(None, &c, "steam:1", Lang::Ru, now).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_known_products_and_real_pages() {
        assert!(handles("riot:valorant.live"));
        assert!(handles("riot:league_of_legends.live"));
        assert!(!handles("riot:bacon.live"));
        assert!(!handles("steam:1"));
        assert!(page_of("<html>no data</html>").is_none());
        assert!(page_of(r#"<script id="__NEXT_DATA__" type="application/json">{"props":{}}</script>"#).is_none());
        let http = FakeHttp::new().with("https://playvalorant.com/ru-ru/", PAGE);
        assert!(fetch(&http, "https://playvalorant.com/ru-ru/").is_some());
        assert!(fetch(&http, "https://playvalorant.com/en-us/").is_none());
    }
}
