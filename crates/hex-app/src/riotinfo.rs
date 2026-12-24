//! Game page facts for Riot's own games (VALORANT, League of Legends): they are not on Steam, so the details come from
//! the official game site. The site is a Next.js page: its `__NEXT_DATA__` JSON carries the description, the promo blocks
//! (text, pictures, videos). Only https pictures and videos of Riot's CDN are kept. The page part is cached for 3 days.

use crate::details::{html_to_paragraphs, read_cache, write_cache, GameDetails, Movie, Shot};
use hex_core::Lang;
use hex_shop::net::{Http, UreqHttp};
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

fn fetch(http: &dyn Http, url: &str) -> Option<Value> {
    let body = http.get(url).ok()?;
    page_of(&String::from_utf8_lossy(&body))
}

/// Details of a Riot game from its site (cache first; a failed fetch falls back to a stale copy).
pub(crate) fn details(dir: &Path, id: &str, lang: &str) -> Result<GameDetails, String> {
    let p = product_of(id).ok_or("not a Riot game with a site")?;
    let lang = Lang::from_tag(lang).unwrap_or_default();
    let ru = lang == Lang::Ru;
    let loc = match lang {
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
    };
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
