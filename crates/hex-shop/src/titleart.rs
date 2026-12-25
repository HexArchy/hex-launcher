//! Art for a title from the Xbox and PlayStation stores: the last fallback of a store tile before the generated placeholder.
//! Lookups, matcher and host allow-list come from `hex_store::squareart`; this module asks for a wide picture, paces the
//! requests and caches hits and misses on disk. The picture goes to the page as a `data:` address because the page's CSP does
//! not list the Microsoft / Sony image hosts.

use crate::cache::{hash_key, TTL_META};
use crate::net::enc;
use crate::service::ShopService;
use hex_store::squareart::{parse_psn, parse_suggest, pick_match, url_ok, HttpNet, Net};
use hex_store::steamart::FetchError;
use serde_json::Value;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MAX_IMAGE: usize = 700 * 1024;
const GAP: Duration = Duration::from_millis(700);
static LAST: Mutex<Option<Instant>> = Mutex::new(None);

/// One request at a time (never one inside another: the lock would wait for itself), at least `GAP` after the previous one (all callers together).
fn polite<T>(f: impl FnOnce() -> T) -> T {
    let mut last = LAST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(t) = *last {
        if let Some(wait) = GAP.checked_sub(t.elapsed()) {
            std::thread::sleep(wait);
        }
    }
    let r = f();
    *last = Some(Instant::now());
    r
}

fn clean(title: &str) -> String {
    title.chars().filter(|c| !matches!(c, '\u{2122}' | '\u{00AE}' | '\u{00A9}' | '/' | '?' | '#')).collect::<String>().trim().to_string()
}

fn b64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        o.push(T[(n >> 18) as usize & 63] as char);
        o.push(T[(n >> 12) as usize & 63] as char);
        o.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        o.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    o
}

fn mime(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if b.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("image/png")
    } else if b.len() > 12 && &b[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// Wide key art of an Xbox product answer: the widest `SuperHeroArt` / hero / key-art picture at least 1.5:1, as (url, aspect height per width).
pub fn wide_art(body: &[u8]) -> Option<(String, f64)> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let p = &v["Products"][0];
    if p["ProductType"].as_str() != Some("Game") {
        return None;
    }
    let mut best: Option<(u64, String, f64)> = None;
    for i in p["LocalizedProperties"][0]["Images"].as_array()? {
        let (Some(w), Some(h), Some(u)) = (i["Width"].as_u64(), i["Height"].as_u64(), i["Uri"].as_str()) else { continue };
        let purpose = i["ImagePurpose"].as_str().unwrap_or("");
        if h == 0 || (w as f64) < h as f64 * 1.5 || w < 800 || !matches!(purpose, "SuperHeroArt" | "TitledHeroArt" | "BrandedKeyArt" | "Poster") {
            continue;
        }
        let url = if let Some(r) = u.strip_prefix("//") { format!("https://{r}") } else { u.to_string() };
        if url_ok(&url) && best.as_ref().is_none_or(|b| w > b.0) {
            best = Some((w, url, h as f64 / w as f64));
        }
    }
    best.map(|b| (b.1, b.2))
}

fn sized(url: &str, w: u32, h: Option<u32>) -> String {
    let base = url.split('?').next().unwrap_or(url);
    match h {
        Some(h) => format!("{base}?w={w}&h={h}&q=80"),
        None => format!("{base}?w={w}"),
    }
}

/// The body of an answer; `None` for "there is no such thing", `Err` when nobody answered.
fn body(r: Result<Vec<u8>, FetchError>) -> Result<Option<Vec<u8>>, ()> {
    match r {
        Ok(b) => Ok(Some(b)),
        Err(FetchError::NotFound) => Ok(None),
        Err(FetchError::Net(_)) => Err(()),
    }
}

/// `body` of a question that is answered in JSON: anything else is no answer.
fn json_body(r: Result<Vec<u8>, FetchError>) -> Result<Option<Vec<u8>>, ()> {
    match body(r)? {
        Some(b) if serde_json::from_slice::<Value>(&b).is_err() => Err(()),
        b => Ok(b),
    }
}

/// `Ok(None)`: the store does not have the game. `Err`: it could not be asked.
fn from_xbox(net: &dyn Net, title: &str) -> Result<Option<Vec<u8>>, ()> {
    let q = clean(title);
    let sug = json_body(polite(|| {
        net.get(&format!(
            "https://displaycatalog.mp.microsoft.com/v7.0/productFamilies/autosuggest?market=US&languages=en-US&productFamilyNames=Games&query={}",
            enc(&q)
        ))
    }))?;
    let sug = parse_suggest(&sug.unwrap_or_default());
    let Some(hit) = pick_match(title, &sug, false) else { return Ok(None) };
    let prod = json_body(polite(|| {
        net.get(&format!("https://displaycatalog.mp.microsoft.com/v7.0/products?bigIds={}&market=US&languages=en-US&MS-CV=DGU1mcuYo0WMMp%2BF.1", enc(&hit.id)))
    }))?;
    let Some((url, ratio)) = prod.and_then(|p| wide_art(&p)) else { return Ok(None) };
    let h = (616.0 * ratio).round() as u32;
    body(polite(|| net.get(&sized(&url, 616, Some(h)))))
}

fn from_psn(net: &dyn Net, title: &str) -> Result<Option<Vec<u8>>, ()> {
    let list = json_body(polite(|| {
        net.get(&format!("https://store.playstation.com/store/api/chihiro/00_09_000/tumbler/US/en/999/{}?suggested_size=10&mode=game", enc(&clean(title))))
    }))?;
    let Some(url) = list.and_then(|l| parse_psn(&l, title)) else { return Ok(None) };
    body(polite(|| net.get(&sized(&url, 616, None))))
}

/// The picture as a `data:` address. `Ok(None)`: neither store has one. `Err`: one of them could not be asked, so nobody knows.
fn find(net: &dyn Net, title: &str) -> Result<Option<String>, ()> {
    let uri = |b: Vec<u8>| mime(&b).filter(|_| b.len() <= MAX_IMAGE).map(|m| format!("data:{m};base64,{}", b64(&b)));
    let xbox = from_xbox(net, title);
    if let Some(u) = xbox.clone().ok().flatten().and_then(uri) {
        return Ok(Some(u));
    }
    let psn = from_psn(net, title)?.and_then(uri);
    if psn.is_none() {
        xbox?;
    }
    Ok(psn)
}

impl ShopService {
    /// A picture for `title` from the Xbox, then the PlayStation Store (exact normalised title only), as a `data:` address. Cached on disk,
    /// misses too, but not when a store could not be asked: an evening without a network would leave the tile bare for weeks.
    pub fn title_art(&self, title: &str) -> Option<String> {
        let t = title.trim();
        if t.len() < 3 || t.len() > 120 {
            return None;
        }
        let key = format!("titleart/{}", hash_key(&hex_store::normalize_title(t)));
        self.with_ctx(false, |ctx| {
            let c: crate::cache::Cached<String> = ctx.cache.get(&key, 14 * 86400 + TTL_META, ctx.now);
            if let Some(v) = c.value.filter(|_| !c.stale) {
                return Some(v).filter(|v| !v.is_empty());
            }
            let uri = find(&HttpNet::new().ok()?, t).ok()?;
            ctx.cache.put(&key, &uri.clone().unwrap_or_default(), ctx.now);
            ctx.cache.prune("titleart", 150);
            uri
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(b64(b""), "");
        assert_eq!(b64(b"f"), "Zg==");
        assert_eq!(b64(b"fo"), "Zm8=");
        assert_eq!(b64(b"foo"), "Zm9v");
    }

    #[test]
    fn a_store_that_cannot_be_asked_is_no_miss() {
        struct Answers(fn(&str) -> Result<Vec<u8>, FetchError>);
        impl Net for Answers {
            fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
                (self.0)(url)
            }
        }
        let nothing = |url: &str| Ok(if url.contains("displaycatalog") { b"{}".to_vec() } else { br#"{"links":[]}"#.to_vec() });
        assert_eq!(find(&Answers(nothing), "Some Game"), Ok(None), "both answered: a miss to remember");
        assert_eq!(find(&Answers(|_| Err(FetchError::NotFound)), "Some Game"), Ok(None));
        assert_eq!(find(&Answers(|_| Err(FetchError::Net("down".into()))), "Some Game"), Err(()));
        assert_eq!(find(&Answers(|_| Ok(b"<html>Hotel</html>".to_vec())), "Some Game"), Err(()));
        let one_down = |url: &str| if url.contains("displaycatalog") { Err(FetchError::Net("down".into())) } else { Ok(br#"{"links":[]}"#.to_vec()) };
        assert_eq!(find(&Answers(one_down), "Some Game"), Err(()), "the other one may have it");
        // found: three requests one after the other (this never came back while one was made inside the turn of another)
        let hit = |url: &str| {
            Ok(match url {
                u if u.contains("autosuggest") => {
                    br#"{"Results":[{"Products":[{"Title":"Some Game","ProductId":"9ABC","Type":"Game"}]}],"ResultSets":[{"Suggests":[{"Title":"Some Game","Source":"Games","Metas":[{"Key":"BigCatalogId","Value":"9ABC"}]}]}]}"#.to_vec()
                }
                u if u.contains("bigIds") => {
                    br#"{"Products":[{"ProductType":"Game","LocalizedProperties":[{"Images":[{"ImagePurpose":"SuperHeroArt","Width":1920,"Height":1080,"Uri":"//store-images.s-microsoft.com/b"}]}]}]}"#.to_vec()
                }
                _ => vec![0xFF, 0xD8, 0xFF, 0],
            })
        };
        assert_eq!(find(&Answers(hit), "Some Game"), Ok(Some("data:image/jpeg;base64,/9j/AA==".into())));
    }

    #[test]
    fn wide_art_takes_the_widest_hero_of_a_game() {
        let j = br#"{"Products":[{"ProductType":"Game","LocalizedProperties":[{"Images":[
          {"ImagePurpose":"BoxArt","Width":1080,"Height":1080,"Uri":"//store-images.s-microsoft.com/a"},
          {"ImagePurpose":"SuperHeroArt","Width":1920,"Height":1080,"Uri":"//store-images.s-microsoft.com/b"},
          {"ImagePurpose":"SuperHeroArt","Width":3840,"Height":2160,"Uri":"https://evil.example/c"}]}]}]}"#;
        let (u, r) = wide_art(j).unwrap();
        assert_eq!(u, "https://store-images.s-microsoft.com/b");
        assert!((r - 0.5625).abs() < 1e-6);
        assert!(wide_art(br#"{"Products":[{"ProductType":"DurableGame"}]}"#).is_none());
    }
}
