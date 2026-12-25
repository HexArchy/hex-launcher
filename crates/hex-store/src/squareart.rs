//! Square art for the home-row tiles (PS5 look): key art that fills the square with the game logo readable.
//!
//! Chain per game (title group), cached next to the other art in `covers/<game>/` and never fetched twice:
//! 1. **Composed** (`art-sq-c3.jpg`, local, instant): a square crop of the key art around its most detailed part, with the
//!    transparent game logo centred in the lower third over a soft shadow and a dark gradient. Needs a hero and a logo.
//! 2. **Xbox / Microsoft Store box art** (`art-sq-xbox.jpg`, real key art with the title in it) from the public
//!    `displaycatalog.mp.microsoft.com` endpoints (no key, no account). Only a product of type `Game` with exactly our normalised
//!    title counts; editions, sequels, DLC and bundles never match. An installed Xbox game is found by its package first. A definite miss is remembered for 30 days (`sqx:<title>`);
//!    a dead network ends the pass without remembering anything.
//! 3. **PlayStation Store** square art, the second choice after Xbox.
//! 4. **Fitted cover**: the whole cover inside the square over a blurred copy of itself.
//!
//! The store picture wins when present; the composed one is the instant first answer. Polite: one worker, a pause after every
//! request. The store lock is only held to read the plan and to write the result.

use crate::images::{dir_name, Limited};
use crate::steamart::{art_dir, http_agent, pct, FetchError, Manners, News};
use crate::store::SharedStore;
use image::{imageops::FilterType, DynamicImage, GrayImage, RgbImage, RgbaImage};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

pub const SIZE: u32 = 720;
pub const COMPOSED: &str = "art-sq-c3.jpg";
/// Composed square of a base-cover game (see `overrides`): store page background and the logo without its update subtitle.
pub const COMPOSED_BASE: &str = "art-sq-c4.jpg";
/// Same, composed from the library hero until the store page background is on disk.
pub const COMPOSED_BASE_HERO: &str = "art-sq-c4h.jpg";
pub const XBOX: &str = "art-sq-xbox.jpg";
/// PlayStation Store square (1024x1024) key art, the second choice after Xbox.
pub const PSN: &str = "art-sq-psn.jpg";
/// Last resort: the whole cover (or key art) fitted inside the square over a blurred copy of itself.
pub const FALLBACK: &str = "art-sq-fb.jpg";
/// The same from a picture large enough to be sharp. It has a name of its own because tiles are told of a new square by its path.
pub const FITTED: &str = "art-sq-fit.jpg";
/// Shorter side of such a picture.
const SHARP: u32 = 600;
const RETRY_AFTER_SECS: i64 = 30 * 24 * 3600;
const MAX_BYTES: u64 = 12 * 1024 * 1024;

pub trait Net: Send + Sync {
    /// GET an absolute https URL on an allowed store host (see [`url_ok`]).
    fn get(&self, url: &str) -> Result<Vec<u8>, FetchError>;
}

/// Only the Microsoft and PlayStation store hosts, and itch.io's pictures, are ever contacted.
pub fn url_ok(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    matches!(
        host,
        "displaycatalog.mp.microsoft.com"
            | "store-images.s-microsoft.com"
            | "store.playstation.com"
            | "apollo2.dl.playstation.net"
            | "vulcan.dl.playstation.net"
            | "image.api.playstation.com"
            | "img.itch.zone"
    )
}

pub struct HttpNet {
    agent: ureq::Agent,
}

impl HttpNet {
    pub fn new() -> Result<Self, String> {
        Ok(Self { agent: http_agent(30)? })
    }
}

impl Net for HttpNet {
    fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        if !url_ok(url) {
            return Err(FetchError::NotFound);
        }
        match self.agent.get(url).call() {
            // ureq 2 returns a 3xx as Ok with `redirects(0)`; redirects are never followed here
            Ok(r) if (300..400).contains(&r.status()) => Err(FetchError::NotFound),
            Ok(r) => {
                let mut buf = Vec::new();
                r.into_reader().take(MAX_BYTES).read_to_end(&mut buf).map_err(|e| FetchError::Net(e.to_string()))?;
                Ok(buf)
            }
            Err(ureq::Error::Status(301 | 302 | 303 | 307 | 308 | 400 | 403 | 404 | 410, _)) => Err(FetchError::NotFound),
            Err(ureq::Error::Status(code, _)) => Err(FetchError::Net(format!("http {code}"))),
            Err(e) => Err(FetchError::Net(e.to_string())),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggest {
    pub title: String,
    pub id: String,
    pub kind: String,
}

fn norm(t: &str) -> String {
    crate::normalize_title(t)
}

/// Products of a catalogue autosuggest answer.
pub fn parse_suggest(body: &[u8]) -> Vec<Suggest> {
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(body) else { return Vec::new() };
    let mut out = Vec::new();
    for fam in v["Results"].as_array().into_iter().flatten() {
        for p in fam["Products"].as_array().into_iter().flatten() {
            if let (Some(title), Some(id)) = (p["Title"].as_str(), p["ProductId"].as_str()) {
                out.push(Suggest { title: title.into(), id: id.into(), kind: p["Type"].as_str().unwrap_or("").into() });
            }
        }
    }
    out
}

/// Words that mark an edition of a game; its art carries a banner ours would lack.
const EDITION_WORDS: [&str; 14] = [
    "edition",
    "deluxe",
    "ultimate",
    "definitive",
    "complete",
    "premium",
    "goty",
    "gold",
    "collector",
    "collectors",
    "bundle",
    "pack",
    "anniversary",
    "enhanced",
];

fn edition_words(t: &str) -> Vec<String> {
    let mut v: Vec<String> = t.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| EDITION_WORDS.contains(w)).map(String::from).collect();
    v.sort();
    v.dedup();
    v
}

/// Same game, and the store title carries no edition words ours lacks ("Deluxe Edition" art has a banner on it).
fn title_ok(store_title: &str, ours: &str) -> bool {
    let want = norm(ours);
    if want.is_empty() || norm(store_title) != want {
        return false;
    }
    let have = edition_words(ours);
    edition_words(store_title).iter().all(|w| have.contains(w)) && extra_words(store_title).iter().all(|w| extra_words(ours).contains(w))
}

/// Launcher-group games ("Minecraft" through any launcher) stand for the family: the store's "Minecraft: Java & Bedrock Edition
/// for PC" is that game. Only "Name: subtitle" of exactly our name counts, never a sequel, spin-off or add-on.
fn family_ok(store_title: &str, ours: &str) -> bool {
    let clean = |t: &str| t.replace(['\u{2122}', '\u{00AE}', '\u{00A9}'], "").trim().to_lowercase();
    let (s, o) = (clean(store_title), clean(ours));
    !o.is_empty() && s.strip_prefix(&o).is_some_and(|r| r.starts_with(": ")) && extra_words(store_title).is_empty()
}

fn title_match(store_title: &str, ours: &str, family: bool) -> bool {
    title_ok(store_title, ours) || (family && family_ok(store_title, ours))
}

/// Words of add-ons: art of a season pass, expansion or soundtrack is never the base game's art.
const EXTRA_WORDS: [&str; 7] = ["season", "expansion", "dlc", "soundtrack", "addon", "booster", "upgrade"];

fn extra_words(t: &str) -> Vec<String> {
    t.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| EXTRA_WORDS.contains(w)).map(String::from).collect()
}

/// The one product that is this game: type `Game` and the same normalised title, never an edition (unless ours is one).
/// Sequels, DLC, bundles and similar names are rejected; among equals the plainest title (fewest words) wins.
pub fn pick_match<'a>(title: &str, list: &'a [Suggest], family: bool) -> Option<&'a Suggest> {
    list.iter()
        .enumerate()
        .filter(|(_, s)| s.kind == "Game" && title_match(&s.title, title, family))
        .min_by_key(|(i, s)| (s.title.split_whitespace().count(), *i))
        .map(|(_, s)| s)
}

/// The `Images` of a product answer, provided its product is a game and `ours` agrees with it.
fn images_of(body: &[u8], ours: impl Fn(&serde_json::Value) -> bool) -> Option<Vec<serde_json::Value>> {
    let v: serde_json::Value = serde_json::from_slice(body).ok()?;
    let p = &v["Products"][0];
    if p["ProductType"].as_str() != Some("Game") || !ours(p) {
        return None;
    }
    p["LocalizedProperties"][0]["Images"].as_array().cloned()
}

fn game_images(body: &[u8], title: &str, family: bool) -> Option<Vec<serde_json::Value>> {
    images_of(body, |p| p["LocalizedProperties"][0]["ProductTitle"].as_str().is_some_and(|t| title_match(t, title, family)))
}

/// The same for an installed package: its family name is the proof, whatever the title says.
fn images_for_family(body: &[u8], family_name: &str) -> Option<Vec<serde_json::Value>> {
    images_of(body, |p| p["Properties"]["PackageFamilyName"].as_str().is_some_and(|f| f.eq_ignore_ascii_case(family_name)))
}

/// URL of the biggest square `BoxArt` of a product answer for this game.
pub fn parse_box_art_for(body: &[u8], title: &str, family: bool) -> Option<String> {
    box_art(&game_images(body, title, family)?)
}

fn box_art(images: &[serde_json::Value]) -> Option<String> {
    let mut best: Option<(u64, String)> = None;
    for i in images {
        let (Some(w), Some(h), Some(u)) = (i["Width"].as_u64(), i["Height"].as_u64(), i["Uri"].as_str()) else { continue };
        if i["ImagePurpose"].as_str() != Some("BoxArt") || w != h || w < 500 {
            continue;
        }
        let url = abs_url(u);
        if url_ok(&url) && best.as_ref().is_none_or(|(bw, _)| w > *bw) {
            best = Some((w, url));
        }
    }
    best.map(|b| b.1)
}

pub fn suggest_url(title: &str) -> String {
    let t: String = title.chars().filter(|c| !matches!(c, '\u{2122}' | '\u{00AE}' | '\u{00A9}')).collect();
    format!(
        "https://displaycatalog.mp.microsoft.com/v7.0/productFamilies/autosuggest?market=US&languages=en-US&productFamilyNames=Games&query={}",
        pct(t.trim())
    )
}

pub fn product_url(id: &str) -> String {
    format!("https://displaycatalog.mp.microsoft.com/v7.0/products?bigIds={}&market=US&languages=en-US&MS-CV=DGU1mcuYo0WMMp%2BF.1", pct(id))
}

/// Which product an installed package is. The answer lacks what the product answer is checked by, so it gives only the id.
pub fn family_url(family_name: &str) -> String {
    format!("https://displaycatalog.mp.microsoft.com/v7.0/products/lookup?alternateId=PackageFamilyName&value={}&market=US&languages=en-US", pct(family_name))
}

/// The product id of a [`family_url`] answer; an unknown package has no products.
pub fn parse_product_id(body: &[u8]) -> Option<String> {
    let v: serde_json::Value = serde_json::from_slice(body).ok()?;
    let id = v["Products"][0]["ProductId"].as_str()?;
    (id.len() == 12 && id.bytes().all(|b| b.is_ascii_alphanumeric())).then(|| id.to_ascii_uppercase())
}

fn image_url(u: &str) -> String {
    let base = u.split('?').next().unwrap_or(u);
    format!("{base}?w=800&h=800&q=90")
}

/// Why a lookup chain ended without a picture.
enum Stop {
    /// The store has nothing for this title: worth remembering.
    Miss,
    /// Network trouble: says nothing about the title.
    Net,
}

/// One polite request: pauses afterwards, whatever the answer.
fn step(net: &dyn Net, url: &str, delay: Duration) -> Result<Vec<u8>, Stop> {
    let r = net.get(url);
    std::thread::sleep(delay);
    match r {
        // data and pictures are asked for: a web page is the answer of somebody else (a proxy, a hotel)
        Ok(b) if b.trim_ascii_start().starts_with(b"<") => Err(Stop::Net),
        Ok(b) => Ok(b),
        Err(FetchError::NotFound) => Err(Stop::Miss),
        Err(FetchError::Net(_)) => Err(Stop::Net),
    }
}

/// The picture bytes when they decode as a near-square picture at least 400 px wide.
fn near_square(bytes: Vec<u8>) -> Result<Vec<u8>, Stop> {
    match crate::images::decode_bytes(&bytes) {
        Ok(img) if img.width() >= 400 && img.width().abs_diff(img.height()) * 50 <= img.width() => Ok(bytes),
        _ => Err(Stop::Miss),
    }
}

/// How a game is found in Microsoft's catalogue.
#[derive(Clone, Copy)]
enum By<'a> {
    /// The family name of its package.
    Package(&'a str),
    Title(&'a str, bool),
}

/// The pictures of a game's product.
fn xbox_images(net: &dyn Net, by: By, delay: Duration) -> Result<Vec<serde_json::Value>, Stop> {
    let images = match by {
        By::Package(name) => {
            let id = parse_product_id(&step(net, &family_url(name), delay)?).ok_or(Stop::Miss)?;
            images_for_family(&step(net, &product_url(&id), delay)?, name)
        }
        By::Title(title, family) => {
            let sug = parse_suggest(&step(net, &suggest_url(title), delay)?);
            let hit = pick_match(title, &sug, family).ok_or(Stop::Miss)?;
            game_images(&step(net, &product_url(&hit.id), delay)?, title, family)
        }
    };
    images.ok_or(Stop::Miss)
}

fn lookup_xbox(net: &dyn Net, by: By, delay: Duration) -> Result<Vec<u8>, Stop> {
    let art = box_art(&xbox_images(net, by, delay)?).ok_or(Stop::Miss)?;
    near_square(step(net, &image_url(&art), delay)?)
}

/// The store title without console tags ("HELLDIVERS PS3", "Hades PS Vita"): the same game, so its square art counts.
fn strip_platform(t: &str) -> String {
    let words: Vec<&str> = t.split_whitespace().collect();
    let mut out = Vec::new();
    for (i, w) in words.iter().enumerate() {
        let lw = w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        let ps_then_vita = lw == "ps" && words.get(i + 1).is_some_and(|n| n.eq_ignore_ascii_case("vita"));
        if matches!(lw.as_str(), "ps3" | "ps4" | "ps5" | "vita") || ps_then_vita {
            continue;
        }
        out.push(*w);
    }
    out.join(" ")
}

/// The value `pick` extracts from the one full-game product of a PlayStation Store search answer that is this game. Bundles,
/// add-ons, themes and titles that differ (or carry edition / season words ours lacks) are rejected; the plainest title wins.
fn best_psn_product(body: &[u8], title: &str, pick: fn(&serde_json::Value) -> Option<&str>) -> Option<String> {
    let v: serde_json::Value = serde_json::from_slice(body).ok()?;
    v["links"]
        .as_array()?
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            l["container_type"].as_str() == Some("product")
                && l["top_category"].as_str() == Some("downloadable_game")
                && l["game_contentType"].as_str() == Some("Full Game")
        })
        .filter_map(|(i, l)| {
            let name = l["name"].as_str()?;
            title_ok(&strip_platform(name), title).then_some(())?;
            Some(((name.split_whitespace().count(), i), pick(l)?))
        })
        .min_by_key(|(key, _)| *key)
        .map(|(_, v)| v.to_string())
}

/// Square (type 10, 1024x1024) art URL of the PlayStation product that is this game.
pub fn parse_psn(body: &[u8], title: &str) -> Option<String> {
    best_psn_product(body, title, |l| {
        l["images"].as_array().into_iter().flatten().find(|im| im["type"].as_u64() == Some(10)).and_then(|im| im["url"].as_str()).filter(|u| url_ok(u))
    })
}

/// The title a store is asked for, without a trailing bracketed launcher / region tag ("Minecraft (TLauncher)").
pub fn store_query(title: &str) -> String {
    let t = title.trim();
    match t.rfind('(') {
        Some(i) if i > 0 && t.ends_with(')') => t[..i].trim().to_string(),
        _ => t.to_string(),
    }
}

pub fn psn_search_url(title: &str) -> String {
    let t: String = title.chars().filter(|c| !matches!(c, '\u{2122}' | '\u{00AE}' | '\u{00A9}' | '/' | '?' | '#')).collect();
    format!("https://store.playstation.com/store/api/chihiro/00_09_000/tumbler/US/en/999/{}?suggested_size=10&mode=game", pct(t.trim()))
}

/// Search -> square image.
fn lookup_psn(net: &dyn Net, title: &str, delay: Duration) -> Result<Vec<u8>, Stop> {
    let url = parse_psn(&step(net, &psn_search_url(title), delay)?, title).ok_or(Stop::Miss)?;
    near_square(step(net, &url, delay)?)
}

// ---- wide store art (backgrounds)

/// Wide backgrounds are shrunk to this width.
const HERO_MAX_W: u32 = 2560;

fn abs_url(u: &str) -> String {
    u.strip_prefix("//").map_or_else(|| u.to_string(), |r| format!("https://{r}"))
}

/// URL of the best wide picture of an Xbox product answer: `SuperHeroArt` (no lettering), then `TitledHeroArt`, then the widest
/// screenshot; 16:9-ish and at least 1600 px wide. The product must be this game (same rules as the square).
pub fn parse_hero_art(body: &[u8], title: &str, family: bool) -> Option<String> {
    hero_art(&game_images(body, title, family)?)
}

fn hero_art(images: &[serde_json::Value]) -> Option<String> {
    for purpose in ["SuperHeroArt", "TitledHeroArt", "Screenshot"] {
        let best = images
            .iter()
            .filter(|i| i["ImagePurpose"].as_str() == Some(purpose))
            .filter_map(|i| Some((i["Width"].as_u64()?, i["Height"].as_u64()?, abs_url(i["Uri"].as_str()?))))
            .filter(|(w, h, u)| *w >= 1600 && *h > 0 && (16..=24).contains(&(*w * 10 / *h)) && url_ok(u))
            .max_by_key(|(w, _, _)| *w);
        if let Some((_, _, u)) = best {
            return Some(u);
        }
    }
    None
}

/// Container id of the PlayStation product that is this game (see [`parse_psn`]).
pub fn parse_psn_id(body: &[u8], title: &str) -> Option<String> {
    best_psn_product(body, title, |l| l["id"].as_str())
}

/// Wide background of a PlayStation Store product: image type 12 (1920x1080 key art), else the first screenshot.
pub fn parse_psn_hero(body: &[u8]) -> Option<String> {
    let v: serde_json::Value = serde_json::from_slice(body).ok()?;
    let by_type = v["images"].as_array().into_iter().flatten().find(|im| im["type"].as_u64() == Some(12)).and_then(|im| im["url"].as_str());
    let shot = || v["mediaList"]["screenshots"].as_array().into_iter().flatten().find_map(|s| s["url"].as_str());
    by_type.or_else(shot).map(str::to_string).filter(|u| url_ok(u))
}

pub fn psn_container_url(id: &str) -> String {
    format!("https://store.playstation.com/store/api/chihiro/00_09_000/container/US/en/999/{}", pct(id))
}

/// A decoded picture that may serve as a background: wide enough, landscape, and not a logo / wordmark.
pub fn usable_hero(bytes: &[u8]) -> Option<RgbImage> {
    let img = crate::images::decode_bytes(bytes).ok()?;
    let (w, h) = (img.width(), img.height());
    if w < 1280 || w * 10 < h * 15 || crate::logo::looks_like_logo(&img) {
        return None;
    }
    let img = if w > HERO_MAX_W { img.resize(HERO_MAX_W, HERO_MAX_W * h / w, FilterType::CatmullRom) } else { img };
    Some(img.to_rgb8())
}

fn lookup_xbox_hero(net: &dyn Net, by: By, delay: Duration) -> Result<RgbImage, Stop> {
    let url = hero_art(&xbox_images(net, by, delay)?).ok_or(Stop::Miss)?;
    usable_hero(&step(net, &url, delay)?).ok_or(Stop::Miss)
}

/// PlayStation Store: search -> product container -> the wide picture.
fn lookup_psn_hero(net: &dyn Net, title: &str, delay: Duration) -> Result<RgbImage, Stop> {
    let id = parse_psn_id(&step(net, &psn_search_url(title), delay)?, title).ok_or(Stop::Miss)?;
    let url = parse_psn_hero(&step(net, &psn_container_url(&id), delay)?).ok_or(Stop::Miss)?;
    usable_hero(&step(net, &url, delay)?).ok_or(Stop::Miss)
}

/// Start of the `win`-long window over `profile` with the most detail, biased to the middle (like `focusPos` in art.js).
fn best_start(profile: &[f32], win: usize) -> usize {
    let n = profile.len();
    if win >= n {
        return 0;
    }
    let (mut best, mut best_s) = (0usize, f32::MIN);
    for s in 0..=(n - win) {
        let sum: f32 = profile[s..s + win].iter().sum();
        let off = ((s as f32 + win as f32 / 2.0) - n as f32 / 2.0).abs() / (n as f32 / 2.0);
        let score = sum * (1.0 - 0.45 * off);
        if score > best_s {
            best_s = score;
            best = s;
        }
    }
    best
}

fn edge_profiles(g: &GrayImage) -> (Vec<f32>, Vec<f32>) {
    let (w, h) = g.dimensions();
    let (mut cols, mut rows) = (vec![0f32; w as usize], vec![0f32; h as usize]);
    for y in 1..h {
        for x in 1..w {
            let p = g.get_pixel(x, y)[0] as f32;
            let e = (p - g.get_pixel(x - 1, y)[0] as f32).abs() + (p - g.get_pixel(x, y - 1)[0] as f32).abs();
            cols[x as usize] += e;
            rows[y as usize] += e;
        }
    }
    (cols, rows)
}

/// Crop of the picture to the aspect of `tw` x `th` around its most detailed part (biased a little to the top for a tall crop),
/// scaled to that size.
pub fn rect_crop(hero: &DynamicImage, tw: u32, th: u32) -> RgbImage {
    let (w, h) = (hero.width().max(1), hero.height().max(1));
    let a = tw as f32 / th.max(1) as f32;
    let (cw, ch) = if w as f32 / h as f32 > a { (((h as f32 * a).round() as u32).clamp(1, w), h) } else { (w, ((w as f32 / a).round() as u32).clamp(1, h)) };
    let (mut x0, mut y0) = (0u32, 0u32);
    if cw < w || ch < h {
        const SMALL: u32 = 96;
        let sc = SMALL as f32 / w.min(h) as f32;
        let (sw, sh) = (((w as f32 * sc).round() as u32).max(1), ((h as f32 * sc).round() as u32).max(1));
        let g = hero.resize_exact(sw, sh, FilterType::Triangle).to_luma8();
        let (cols, rows) = edge_profiles(&g);
        if cw < w {
            let win = ((cw as f32 * sc).round() as usize).clamp(1, sw as usize);
            x0 = ((best_start(&cols, win) as f32 / sc).round() as u32).min(w - cw);
        } else {
            let win = ((ch as f32 * sc).round() as usize).clamp(1, sh as usize);
            let top: Vec<f32> = rows.iter().enumerate().map(|(i, r)| r * (1.0 - 0.25 * i as f32 / rows.len() as f32)).collect();
            y0 = ((best_start(&top, win) as f32 / sc).round() as u32).min(h - ch);
        }
    }
    hero.crop_imm(x0, y0, cw, ch).resize_exact(tw, th, FilterType::CatmullRom).to_rgb8()
}

/// The logo cut to its visible part.
fn trim_logo(logo: &RgbaImage) -> Option<RgbaImage> {
    let (w, h) = logo.dimensions();
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0u32, 0u32);
    let mut any = false;
    for (x, y, p) in logo.enumerate_pixels() {
        if p[3] > 24 {
            any = true;
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    if !any {
        return None;
    }
    let t = image::imageops::crop_imm(logo, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image();
    // a logo without alpha (or a big solid plate) would be drawn as a rectangle over the art
    let solid = t.pixels().filter(|p| p[3] > 200).count() as f32 / (t.width() * t.height()) as f32;
    (solid <= MAX_SOLID_LOGO).then_some(t)
}

/// Largest share of the visible logo box that may be opaque; real logos are letters with holes around them.
const MAX_SOLID_LOGO: f32 = 0.82;

fn blend(dst: &mut image::Rgb<u8>, c: [u8; 3], a: f32) {
    for i in 0..3 {
        dst[i] = (dst[i] as f32 * (1.0 - a) + c[i] as f32 * a).round().clamp(0.0, 255.0) as u8;
    }
}

/// A very dark crop gets a gamma lift (mean luma towards ~70) so the art and the logo shadow stay readable.
fn lift_dark(img: &mut RgbImage) {
    let n = (img.width() * img.height()).max(1) as f32;
    let mean = img.pixels().map(|p| 0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32).sum::<f32>() / n;
    if mean >= 62.0 {
        return;
    }
    let g = ((72.0f32 / 255.0).ln() / (mean.max(8.0) / 255.0).ln()).clamp(0.5, 1.0);
    let lut: Vec<u8> = (0..256).map(|v| (255.0 * (v as f32 / 255.0).powf(g)).round() as u8).collect();
    for p in img.pixels_mut() {
        for c in 0..3 {
            p[c] = lut[p[c] as usize];
        }
    }
}

/// The PS5-style square: key art crop, dark gradient at the bottom, the logo centred in the lower third over a soft shadow
/// (a light glow for a dark logo). `None` when the logo is empty.
pub fn compose_square(hero: &DynamicImage, logo: &DynamicImage, size: u32) -> Option<RgbImage> {
    compose_rect(hero, logo, size, size)
}

/// [`compose_square`] for any size, e.g. a 2:3 library cover.
pub fn compose_rect(hero: &DynamicImage, logo: &DynamicImage, w: u32, h: u32) -> Option<RgbImage> {
    let mut out = rect_crop(hero, w, h);
    lift_dark(&mut out);
    let (wf, s) = (w as f32, h as f32);
    // bottom gradient: nothing above 45 %, 72 % black at the very bottom
    for y in 0..h {
        let t = ((y as f32 / s - 0.45) / 0.55).clamp(0.0, 1.0);
        let a = 0.72 * t * t * (3.0 - 2.0 * t);
        if a > 0.0 {
            for x in 0..w {
                blend(out.get_pixel_mut(x, y), [0, 0, 0], a);
            }
        }
    }
    let logo = trim_logo(&logo.to_rgba8())?;
    let (lw, lh) = logo.dimensions();
    // 80 % of the width at most, a third of the height, never enlarged more than 4x
    let k = ((wf * 0.80) / lw as f32).min((s * 0.33) / lh as f32).min(4.0);
    let (nw, nh) = (((lw as f32 * k).round() as u32).max(1), ((lh as f32 * k).round() as u32).max(1));
    let logo = image::imageops::resize(&logo, nw, nh, FilterType::Lanczos3);
    // dark logos get a light glow, light ones a dark shadow
    let (mut lum, mut cnt) = (0f32, 0f32);
    for p in logo.pixels().filter(|p| p[3] > 128) {
        lum += 0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32;
        cnt += 1.0;
    }
    let dark_logo = cnt > 0.0 && lum / cnt < 70.0;
    let glow: [u8; 3] = if dark_logo { [255, 255, 255] } else { [0, 0, 0] };
    let sigma = (wf.min(s) * 0.012).max(1.5);
    let pad = (sigma * 3.0).ceil() as u32;
    let mut mask = GrayImage::new(nw + 2 * pad, nh + 2 * pad);
    for (x, y, p) in logo.enumerate_pixels() {
        mask.put_pixel(x + pad, y + pad, image::Luma([p[3]]));
    }
    let mask = image::imageops::blur(&mask, sigma);
    let left = (w.saturating_sub(nw) / 2) as i64;
    let top = ((s * 0.80 - nh as f32 / 2.0).round() as i64).min(h as i64 - nh as i64 - (s * 0.05) as i64).max(0);
    let off_y = (s * 0.008).round() as i64;
    for (mx, my, m) in mask.enumerate_pixels() {
        let (x, y) = (left + mx as i64 - pad as i64, top + my as i64 - pad as i64 + off_y);
        if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 {
            continue;
        }
        let a = (m[0] as f32 / 255.0 * if dark_logo { 1.2 } else { 1.7 }).min(0.85);
        if a > 0.0 {
            blend(out.get_pixel_mut(x as u32, y as u32), glow, a);
        }
    }
    for (lx, ly, p) in logo.enumerate_pixels() {
        let (x, y) = (left + lx as i64, top + ly as i64);
        if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 || p[3] == 0 {
            continue;
        }
        blend(out.get_pixel_mut(x as u32, y as u32), [p[0], p[1], p[2]], p[3] as f32 / 255.0);
    }
    Some(out)
}

pub(crate) fn save_jpeg(img: &RgbImage, dest: &Path) -> std::io::Result<()> {
    crate::images::save_jpeg(img, dest, 90)
}

fn decode(p: &Path) -> Option<DynamicImage> {
    image::ImageReader::open(p).ok()?.with_guessed_format().ok()?.lim().decode().ok()
}

/// File name of the composed 2:3 library cover of a game on the `overrides` base-cover list.
pub const BASE_COVER: &str = "art-cover-c4.jpg";
/// Same, composed from the library hero until the store page background is on disk.
pub const BASE_COVER_HERO: &str = "art-cover-c4h.jpg";

/// Composes (once) a portrait library cover from hero and logo in `dir`; `None` when either is missing.
/// `logo_keep` below 1 keeps only that top share of the trimmed logo (drops an update subtitle).
pub fn compose_base_cover(dir: &Path, hero: Option<&Path>, logo: Option<&Path>, logo_keep: f32, from_bg: bool) -> Option<PathBuf> {
    let dest = dir.join(if from_bg { BASE_COVER } else { BASE_COVER_HERO });
    if dest.is_file() {
        return Some(dest);
    }
    let (hi, li) = (decode(hero?)?, decode(logo?)?);
    let li = crop_logo(li, logo_keep)?;
    let img = compose_rect(&hi, &li, 800, 1200)?;
    save_jpeg(&img, &dest).ok()?;
    Some(dest)
}

/// The whole picture fitted inside a square (92 %, centred) over a blurred, darkened copy of itself. A nearly square picture fills the tile.
pub fn compose_fit(src: &DynamicImage, size: u32) -> RgbImage {
    compose_fit_rect(src, size, size)
}

/// [`compose_fit`] for a tile of any shape.
pub fn compose_fit_rect(src: &DynamicImage, tw: u32, th: u32) -> RgbImage {
    let (w, h) = (src.width().max(1), src.height().max(1));
    let ratio = (w as f32 / h as f32) / (tw as f32 / th as f32);
    if (0.92..=1.08).contains(&ratio) {
        return src.resize_exact(tw, th, FilterType::CatmullRom).to_rgb8();
    }
    // blurred on a small copy: fast and smooth
    let small = 96u32;
    let bg = src.resize_to_fill((small * tw / th).max(1), small, FilterType::Triangle);
    let bg = image::imageops::blur(&bg.to_rgb8(), 5.0);
    let mut out = image::imageops::resize(&bg, tw, th, FilterType::CatmullRom);
    for p in out.pixels_mut() {
        for c in &mut p.0 {
            *c = (*c as f32 * 0.5) as u8;
        }
    }
    let inner = |side: u32| (side as f32 * 0.92) as u32;
    let fg = src.resize(inner(tw), inner(th), FilterType::CatmullRom).to_rgba8();
    let (ox, oy) = ((tw - fg.width()) / 2, (th - fg.height()) / 2);
    // shadow under the picture
    for y in 0..fg.height() + 24 {
        for x in 0..fg.width() + 24 {
            let (px, py) = (ox + x, oy + y);
            if x >= 6 && y >= 14 && px < tw && py < th {
                let p = out.get_pixel_mut(px, py);
                for c in &mut p.0 {
                    *c = (*c as f32 * 0.7) as u8;
                }
            }
        }
    }
    for (x, y, p) in fg.enumerate_pixels() {
        blend(out.get_pixel_mut(ox + x, oy + y), [p[0], p[1], p[2]], p[3] as f32 / 255.0);
    }
    out
}

#[derive(Debug, Clone)]
pub struct Options {
    /// Pause after each request.
    pub delay: Duration,
    /// Ask the stores (otherwise only compose locally).
    pub network: bool,
    /// Forget remembered misses, so every game without a store square is asked again.
    pub refresh: bool,
    /// Also look for a wide background of games that have none.
    pub heroes: bool,
    /// Only the background lookup, and only for installed or ever-played games (the early pass beside the Steam art pass).
    pub heroes_only: bool,
    pub manners: Manners,
}

impl Default for Options {
    fn default() -> Self {
        Options { delay: Duration::from_millis(350), network: true, refresh: false, heroes: true, heroes_only: false, manners: Manners::default() }
    }
}

#[derive(Debug, Default, Clone)]
pub struct Report {
    pub games: u32,
    pub composed: u32,
    pub xbox: u32,
    pub xbox_misses: u32,
    pub psn: u32,
    pub fitted: u32,
    /// Wide backgrounds fetched from the Xbox / PlayStation store.
    pub heroes: u32,
    pub aborted_offline: bool,
}

struct Job {
    key: String,
    title: String,
    ids: Vec<String>,
    installed: bool,
    dir: PathBuf,
    hero: Option<PathBuf>,
    logo: Option<PathBuf>,
    /// On the override list: composed square only, never store art.
    composed_only: bool,
    /// Base-cover game: composed from the base background, keeping this top share of the logo.
    base_keep: Option<f32>,
    /// The base background is on disk (else the hero stands in and the file has another name).
    base_bg: bool,
    /// Cover (else hero) for the fitted fallback.
    cover: Option<PathBuf>,
    /// A launcher-group game (Minecraft): the store flagship "Name: subtitle" counts.
    family: bool,
    /// Family name of the package, for a game of the Xbox app.
    package: Option<String>,
    /// Latest play or arrival among the copies; recent games come first in the network phase.
    recent: i64,
    /// Only copies the user added by hand: their name goes out once, not again every month.
    own: bool,
    /// No usable wide background (none, or a small one): a store lookup is due.
    needs_hero: bool,
    /// A console game run by an emulator: only pictures that are here already.
    emulated: bool,
}

impl Job {
    fn composed_name(&self) -> &'static str {
        match (self.base_keep.is_some(), self.base_bg) {
            (true, true) => COMPOSED_BASE,
            (true, false) => COMPOSED_BASE_HERO,
            _ => COMPOSED,
        }
    }
}

/// Keeps the top share `keep` of the trimmed logo (1.0: the logo as it is).
fn crop_logo(li: DynamicImage, keep: f32) -> Option<DynamicImage> {
    if keep >= 1.0 {
        return Some(li);
    }
    let t = trim_logo(&li.to_rgba8())?;
    let h = ((t.height() as f32 * keep.max(0.1)).round() as u32).clamp(1, t.height());
    Some(DynamicImage::ImageRgba8(image::imageops::crop_imm(&t, 0, 0, t.width(), h).to_image()))
}

/// The best original key art of a game (not an upscaled copy, not a screenshot).
fn pick_hero(g: &hex_core::Game) -> Option<PathBuf> {
    let rank = |k: &str| match k {
        crate::heroes::KIND_HERO => Some(0),
        crate::heroes::KIND_PLAYNITE => Some(1),
        crate::heroes::KIND_BG => Some(2),
        crate::heroes::KIND_STORE => Some(3),
        _ => None,
    };
    let best = g.heroes.iter().filter_map(|h| rank(&h.kind).map(|r| (r, std::cmp::Reverse(h.width), h))).min_by_key(|(r, w, _)| (*r, *w));
    match best {
        Some((_, _, h)) => Some(h.path.clone()),
        None if g.heroes.is_empty() => g.hero.clone(),
        None => None,
    }
}

fn plan(store: &SharedStore) -> Vec<Job> {
    plan_of(store, |_| true)
}

/// The jobs of the games whose normalised title is `wanted`.
fn plan_of(store: &SharedStore, wanted: impl Fn(&str) -> bool) -> Vec<Job> {
    // copies in id order, taken under the lock; everything that asks the disk comes after it
    let (covers, copies) = {
        let Ok(st) = store.lock() else { return Vec::new() };
        let copies: Vec<(String, hex_core::Game, bool)> = st
            .copy_ids()
            .into_iter()
            .filter(|id| wanted(&norm(&st.title_of(id).unwrap_or_default())))
            .filter_map(|id| {
                let (g, installed) = (st.game(&id)?, st.is_installed(&id));
                Some((id, g, installed))
            })
            .collect();
        (st.paths().covers(), copies)
    };
    let mut by: BTreeMap<String, Job> = BTreeMap::new();
    for (id, g, installed) in copies {
        let emulated = crate::group::own_tile(&id);
        // a set of thousands would fill the disk with squares: only what can stand on Home gets one
        if emulated && g.last_played.is_none() && !g.favorite {
            continue;
        }
        let key = if emulated { format!("\u{1}{id}") } else { norm(&g.title) };
        if key.is_empty() {
            continue;
        }
        let steam_dir = id.strip_prefix("steam:").and_then(|n| n.parse::<u32>().ok()).filter(|n| *n > 0).map(|n| art_dir(&covers, n));
        let j = by.entry(key.clone()).or_insert_with(|| Job {
            key,
            title: g.title.clone(),
            ids: Vec::new(),
            installed: false,
            dir: covers.join(dir_name(&id)),
            hero: None,
            logo: None,
            composed_only: false,
            base_keep: None,
            base_bg: false,
            cover: None,
            family: false,
            package: None,
            recent: 0,
            own: true,
            needs_hero: true,
            emulated,
        });
        if let Some(d) = steam_dir {
            if !j.ids.iter().any(|i| i.starts_with("steam:")) {
                j.dir = d;
            }
        }
        j.family |= id.starts_with("thirdparty:");
        if j.package.is_none() {
            j.package = id.strip_prefix("xbox:").filter(|f| hex_platform::packages::valid_family(f)).map(String::from);
        }
        j.installed |= installed;
        j.own &= g.source == hex_core::Source::Custom;
        j.recent = j.recent.max(g.last_played.unwrap_or(0)).max(g.added_at.unwrap_or(0));
        let wide = g.heroes.iter().any(|h| h.kind != crate::heroes::KIND_SHOT && h.width >= 1280)
            || (g.heroes.is_empty() && g.hero.as_deref().and_then(|p| image::image_dimensions(p).ok()).is_some_and(|(w, _)| w >= 1280));
        j.needs_hero &= !wide;
        if j.hero.is_none() {
            j.hero = pick_hero(&g);
        }
        if j.logo.is_none() {
            j.logo = g.logo;
        }
        if j.cover.is_none() {
            j.cover = g.cover.filter(|c| c.is_file()).or_else(|| j.hero.clone());
        }
        j.ids.push(id);
    }
    let mut v: Vec<Job> = by.into_values().collect();
    for j in &mut v {
        let appid = crate::overrides::appid_of(&j.ids);
        j.composed_only = crate::overrides::composed_square_only(appid, &j.title);
        if let Some(a) = appid.filter(|a| crate::overrides::base_cover(*a, &j.title)) {
            let bg = j.dir.join("art-base-bg.jpg");
            j.base_keep = Some(crate::overrides::logo_keep(a, &j.title));
            j.composed_only = true;
            if bg.is_file() {
                j.hero = Some(bg);
                j.base_bg = true;
            }
        }
    }
    v.sort_by(|a, b| b.installed.cmp(&a.installed).then(b.recent.cmp(&a.recent)).then(a.key.cmp(&b.key)));
    v
}

fn best_on_disk(dir: &Path, composed_only: bool, composed: &str) -> Option<PathBuf> {
    let names: &[&str] = if composed_only { &[composed] } else { &[XBOX, PSN, composed, FITTED, FALLBACK] };
    names.iter().map(|n| dir.join(n)).find(|p| p.is_file())
}

/// Points every copy's `ArtSet.square` at the best file on disk. Returns whether anything changed.
fn apply(store: &SharedStore, job: &Job) -> bool {
    apply_best(store, job, best_on_disk(&job.dir, job.composed_only, job.composed_name()))
}

fn apply_best(store: &SharedStore, job: &Job, best: Option<PathBuf>) -> bool {
    let Ok(mut st) = store.lock() else { return false };
    let mut changed = false;
    let Some(best) = best else {
        // nothing usable any more: drop a stale composed square, the tile falls back to the cover / hero
        for id in &job.ids {
            let mut a = st.art(id).cloned().unwrap_or_default();
            let stale = a
                .square
                .as_deref()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .is_some_and(|n| (n.starts_with("art-sq-c") && n != job.composed_name()) || (job.composed_only && (n == XBOX || n == PSN)));
            if stale {
                a.square = None;
                st.set_art(id, a);
                changed = true;
            }
        }
        return changed;
    };
    for id in &job.ids {
        let mut a = st.art(id).cloned().unwrap_or_default();
        if a.square.as_deref() != Some(best.as_path()) {
            a.square = Some(best.clone());
            st.set_art(id, a);
            changed = true;
        }
    }
    changed
}

/// Registers the store backgrounds on disk in every copy's `ArtSet`. Returns whether anything changed.
fn apply_heroes(store: &SharedStore, job: &Job) -> bool {
    let Ok(mut st) = store.lock() else { return false };
    let mut changed = false;
    for id in &job.ids {
        let mut a = st.art(id).cloned().unwrap_or_default();
        let before = a.clone();
        crate::heroes::apply(&mut a, &job.dir, None);
        if a != before {
            st.set_art(id, a);
            changed = true;
        }
    }
    changed
}

fn has_store_hero(dir: &Path) -> bool {
    crate::heroes::STORE_HERO_FILES.iter().any(|s| ["jpg", "png"].iter().any(|e| dir.join(format!("{s}.{e}")).is_file()))
}

/// One question to a store about a game.
#[derive(Clone, Copy)]
enum Way<'a> {
    Xbox(By<'a>),
    Psn(&'a str),
}

/// The questions in their order, each with the key its miss is remembered under: the package, which cannot be mistaken, then the title.
fn ways<'a>(j: &'a Job, title: &'a str, [package, xbox, psn]: [&str; 3]) -> Vec<(String, Way<'a>)> {
    let by_package = j.package.as_deref().map(|p| (format!("{package}:{p}"), Way::Xbox(By::Package(p))));
    let by_title = [(format!("{xbox}:{}", j.key), Way::Xbox(By::Title(title, j.family))), (format!("{psn}:{}", j.key), Way::Psn(title))];
    by_package.into_iter().chain(by_title).collect()
}

/// The game's name may go to a store now (see [`crate::Store::may_send_title`]).
fn may_ask(store: &SharedStore, j: &Job) -> bool {
    store.lock().is_ok_and(|st| st.may_send_title(&j.ids))
}

/// A title miss remembered under `key`: not asked again for a while, for a game added by hand never again.
fn asked(store: &SharedStore, j: &Job, key: &str, opts: &Options) -> bool {
    recently_failed(store, key, opts) || (j.own && !opts.refresh && store.lock().is_ok_and(|st| st.art_failed_at(key).is_some()))
}

/// A miss remembered under `key` that is not old enough to ask again (always false on a refresh).
fn recently_failed(store: &SharedStore, key: &str, opts: &Options) -> bool {
    !opts.refresh && store.lock().ok().and_then(|st| st.art_failed_at(key)).is_some_and(|t| hex_core::age_secs(crate::store::now_unix(), t) < RETRY_AFTER_SECS)
}

fn composed_for(j: &Job) -> Option<RgbImage> {
    let hero = decode(j.hero.as_deref()?)?;
    let logo = crop_logo(decode(j.logo.as_deref()?)?, j.base_keep.unwrap_or(1.0))?;
    compose_square(&hero, &logo, SIZE)
}

/// Registers a game whose square is already there, from one look at its folder; None: [`compose_local`] has something to do.
fn register_ready(store: &SharedStore, j: &Job) -> Option<bool> {
    let files: Vec<_> = std::fs::read_dir(&j.dir).ok()?.flatten().map(|e| e.file_name()).collect();
    let has = |n: &str| files.iter().any(|f| f.eq_ignore_ascii_case(n));
    let names: &[&str] = match j {
        _ if j.composed_only => &[j.composed_name()],
        // with a logo there may be more to make than the fitted one
        Job { hero: Some(_), logo: Some(_), .. } => &[XBOX, PSN, j.composed_name()],
        _ => &[XBOX, PSN, j.composed_name(), FITTED],
    };
    let best = names.iter().find(|n| has(n)).map(|n| j.dir.join(n)).filter(|p| p.is_file())?;
    let hero = crate::heroes::STORE_HERO_FILES.iter().any(|s| ["jpg", "png"].iter().any(|e| has(&format!("{s}.{e}"))));
    Some(apply_best(store, j, Some(best)) | (hero && apply_heroes(store, j)))
}

/// Phase A for one game: the composed square, else the fitted cover. Local and fast.
fn compose_local(j: &Job, rep: &mut Report) {
    let composed = j.dir.join(j.composed_name());
    let has_store_square = j.dir.join(XBOX).is_file() || j.dir.join(PSN).is_file();
    if !composed.is_file() && (j.composed_only || !has_store_square) {
        if let Some(img) = composed_for(j) {
            if save_jpeg(&img, &composed).is_ok() {
                rep.composed += 1;
            }
        }
    }
    // no store square and nothing composable (no hero or logo): fit the whole cover in the square, never crop it
    if j.composed_only || [XBOX, PSN, j.composed_name(), FITTED].iter().any(|n| j.dir.join(n).is_file()) {
        return;
    }
    let Some(cover) = j.cover.as_deref() else { return };
    // a cover from itch.io is a fitted picture already, its square was made from the original
    let sharp = !cover.ends_with(crate::itchart::COVER) && image::image_dimensions(cover).is_ok_and(|(w, h)| w.min(h) >= SHARP);
    let fallback = j.dir.join(FALLBACK);
    let dest = if sharp { j.dir.join(FITTED) } else { fallback.clone() };
    if dest.is_file() {
        return;
    }
    if decode(cover).is_some_and(|i| save_jpeg(&compose_fit(&i, SIZE), &dest).is_ok()) {
        rep.fitted += 1;
        if sharp {
            let _ = std::fs::remove_file(fallback);
        }
    }
}

/// Phase A: the squares that need no network, a few games at a time.
fn local_phase(store: &SharedStore, jobs: &[Job], manners: &Manners, rep: &mut Report, news: &News) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Mutex, PoisonError};
    // most games are ready after the first start: not worth a thread, and shown first
    let mut changed = false;
    let mut todo: Vec<&Job> = Vec::new();
    for j in jobs {
        match register_ready(store, j) {
            Some(c) => changed |= c,
            None => todo.push(j),
        }
    }
    if changed {
        news.art();
        news.tell();
    }
    if todo.is_empty() {
        return;
    }
    // a decoded hero is tens of megabytes and the user is looking at the home screen: a quarter of the cores, four at most
    let threads = std::thread::available_parallelism().map_or(1, |n| (n.get() / 4).clamp(1, 4)).min(todo.len());
    let next = AtomicUsize::new(0);
    let shared = Mutex::new(std::mem::take(rep));
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| {
                while let Some(j) = todo.get(next.fetch_add(1, Ordering::Relaxed)) {
                    manners.wait(|| news.all());
                    let mut mine = Report::default();
                    manners.calm(|| compose_local(j, &mut mine));
                    if apply(store, j) | (has_store_hero(&j.dir) && apply_heroes(store, j)) {
                        news.art();
                    }
                    news.tell();
                    let mut s = shared.lock().unwrap_or_else(PoisonError::into_inner);
                    s.composed += mine.composed;
                    s.fitted += mine.fitted;
                }
            });
        }
    });
    *rep = shared.into_inner().unwrap_or_else(PoisonError::into_inner);
}

/// Makes the square of these copies again at once, from what is on disk: the picture it was made from has changed, and the tile
/// should not wait for the pass over the whole library. Returns whether the store has a new one.
pub(crate) fn make_again(store: &SharedStore, ids: &[String]) -> bool {
    let titles: Vec<String> = store.lock().map(|st| ids.iter().filter_map(|i| st.title_of(i)).map(|t| norm(&t)).collect()).unwrap_or_default();
    let mut changed = false;
    for j in plan_of(store, |t| titles.iter().any(|x| x == t)).iter().filter(|j| j.ids.iter().any(|i| ids.contains(i))) {
        compose_local(j, &mut Report::default());
        changed |= apply(store, j);
    }
    changed
}

/// One pass over the library. Blocks; the app uses [`spawn_pass`]. `on_change` is called for the first new picture, then
/// every few seconds while more arrive, and at the end; never when nothing changed.
pub fn run_pass(store: &SharedStore, net: Option<Arc<dyn Net>>, opts: &Options, on_change: &(dyn Fn() + Sync)) -> Report {
    let mut jobs = plan(store);
    let mut rep = Report { games: jobs.len() as u32, ..Default::default() };
    let news = News::new(store, on_change);
    let ours = |j: &Job| !j.emulated;
    if opts.heroes_only {
        jobs.retain(ours);
        if let Some(net) = net.filter(|_| opts.network) {
            hero_phase(store, net.as_ref(), &jobs, opts, &mut rep, &news);
        }
        news.all();
        return rep;
    }
    local_phase(store, &jobs, &opts.manners, &mut rep, &news);
    // today's stores sell remakes under the names of console games: their art would be the wrong one
    jobs.retain(ours);
    if let Some(net) = net.filter(|_| opts.network) {
        itch_phase(store, net.as_ref(), &jobs, opts, &news);
        square_phase(store, net.as_ref(), &jobs, opts, &mut rep, &news);
        if opts.heroes {
            hero_phase(store, net.as_ref(), &jobs, opts, &mut rep, &news);
        }
    }
    news.all();
    rep
}

/// Phase B: genuinely square store art, Xbox first and the PlayStation Store second.
fn square_phase(store: &SharedStore, net: &dyn Net, jobs: &[Job], opts: &Options, rep: &mut Report, news: &News) {
    let mut consecutive_net = 0u32;
    'jobs: for j in jobs {
        news.tell();
        if j.composed_only {
            continue;
        }
        opts.manners.wait(|| news.all());
        if !may_ask(store, j) {
            continue;
        }
        let q = store_query(&j.title);
        let mut xbox_down = false;
        for (fkey, way) in ways(j, &q, ["sqxp", "sqx", "sqp"]) {
            let file = if matches!(way, Way::Xbox(_)) { XBOX } else { PSN };
            // a better source already has a picture (Xbox beats PSN)
            if j.dir.join(XBOX).is_file() || j.dir.join(file).is_file() {
                continue 'jobs;
            }
            if (xbox_down && file == XBOX) || asked(store, j, &fkey, opts) {
                continue;
            }
            let found = match way {
                Way::Xbox(by) => lookup_xbox(net, by, opts.delay),
                Way::Psn(title) => lookup_psn(net, title, opts.delay),
            };
            match found {
                Ok(bytes) => {
                    consecutive_net = 0;
                    let ok = opts.manners.calm(|| {
                        crate::images::decode_bytes(&bytes)
                            .ok()
                            .map(|i| i.resize_exact(800.min(i.width()), 800.min(i.width()), FilterType::CatmullRom).to_rgb8())
                            .is_some_and(|img| save_jpeg(&img, &j.dir.join(file)).is_ok())
                    });
                    if ok {
                        if file == XBOX {
                            rep.xbox += 1;
                        } else {
                            rep.psn += 1;
                        }
                        if apply(store, j) {
                            news.art();
                        }
                        continue 'jobs;
                    }
                }
                Err(Stop::Miss) => {
                    consecutive_net = 0;
                    if matches!(way, Way::Xbox(By::Title(..))) {
                        rep.xbox_misses += 1;
                    }
                    news.note();
                    if let Ok(mut st) = store.lock() {
                        st.mark_art_failed(&fkey);
                    }
                }
                Err(Stop::Net) => {
                    xbox_down |= file == XBOX;
                    consecutive_net += 1;
                    if consecutive_net >= 3 {
                        rep.aborted_offline = true;
                        break 'jobs;
                    }
                }
            }
        }
    }
}

/// Covers of itch.io games (installed, or owned by the account signed in to Hex) that have none from another store (see `itchart`).
fn itch_phase(store: &SharedStore, net: &dyn Net, jobs: &[Job], opts: &Options, news: &News) {
    let due: Vec<(&Job, &str)> =
        jobs.iter().filter(|j| j.cover.is_none()).filter_map(|j| Some((j, j.ids.iter().find_map(|i| i.strip_prefix("itch:"))?))).collect();
    if due.is_empty() {
        return;
    }
    let mut urls = hex_sources::itch::cover_urls();
    if let Some(root) = store.lock().ok().map(|s| s.paths().root.clone()) {
        urls.extend(hex_sources::itch::HexLibrary::read(&root.join("itch").join("library.json")).covers());
    }
    for (j, native) in due {
        news.tell();
        opts.manners.wait(|| news.all());
        let Some(url) = urls.get(native).filter(|_| store.lock().is_ok_and(|st| st.may_fetch_art(&j.ids))) else { continue };
        // the picture's address is part of the key: a new cover is tried at once
        let fkey = format!("itch:{url}");
        if recently_failed(store, &fkey, opts) {
            continue;
        }
        let found = crate::itchart::cover(net, url, &j.dir);
        std::thread::sleep(opts.delay);
        match found {
            Ok(cover) => {
                if let Ok(mut st) = store.lock() {
                    let id = format!("itch:{native}");
                    let mut a = st.art(&id).cloned().unwrap_or_default();
                    a.cover = Some(cover);
                    st.set_art(&id, a);
                }
                apply(store, j);
                news.art();
            }
            Err(true) => {
                if let Ok(mut st) = store.lock() {
                    st.mark_art_failed(&fkey);
                }
                news.note();
            }
            Err(false) => break,
        }
    }
}

/// Phase C: a wide background from the Xbox / PlayStation store for games that have none (Riot, EA, GOG, ... have no art API).
/// With `heroes_only` limited to installed or ever-played games (the early pass).
fn hero_phase(store: &SharedStore, net: &dyn Net, jobs: &[Job], opts: &Options, rep: &mut Report, news: &News) {
    let mut consecutive_net = 0u32;
    'hero: for j in jobs.iter().filter(|j| {
        j.needs_hero && !j.composed_only && (!opts.heroes_only || ((j.installed || j.recent > 0) && !j.ids.iter().any(|i| i.starts_with("steam:"))))
    }) {
        news.tell();
        if has_store_hero(&j.dir) {
            continue;
        }
        opts.manners.wait(|| news.all());
        if !may_ask(store, j) {
            continue;
        }
        let q = store_query(&j.title);
        let mut xbox_down = false;
        for (fkey, way) in ways(j, &q, ["hxp", "hx", "hp"]) {
            let xbox = matches!(way, Way::Xbox(_));
            let stem = crate::heroes::STORE_HERO_FILES[usize::from(!xbox)];
            if (xbox_down && xbox) || asked(store, j, &fkey, opts) {
                continue;
            }
            let found = opts.manners.calm(|| match way {
                Way::Xbox(by) => lookup_xbox_hero(net, by, opts.delay),
                Way::Psn(title) => lookup_psn_hero(net, title, opts.delay),
            });
            match found {
                Ok(img) => {
                    consecutive_net = 0;
                    if save_jpeg(&img, &j.dir.join(format!("{stem}.jpg"))).is_ok() {
                        rep.heroes += 1;
                        if apply_heroes(store, j) {
                            news.art();
                        }
                        continue 'hero;
                    }
                }
                Err(Stop::Miss) => {
                    consecutive_net = 0;
                    news.note();
                    if let Ok(mut st) = store.lock() {
                        st.mark_art_failed(&fkey);
                    }
                }
                Err(Stop::Net) => {
                    xbox_down |= xbox;
                    consecutive_net += 1;
                    if consecutive_net >= 3 {
                        rep.aborted_offline = true;
                        break 'hero;
                    }
                }
            }
        }
    }
}

fn http_net() -> Option<Arc<dyn Net>> {
    HttpNet::new().ok().map(|n| Arc::new(n) as Arc<dyn Net>)
}

/// [`run_pass`] where a panic becomes an empty report, so the background thread never takes the app down.
fn run_guarded(store: &SharedStore, net: Option<Arc<dyn Net>>, opts: &Options, on_change: &(dyn Fn() + Sync)) -> Report {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_pass(store, net, opts, on_change))).unwrap_or_default()
}

/// [`run_pass`] on a background thread. `network` false: only the local composition.
pub fn spawn_pass(store: SharedStore, network: bool, on_change: impl Fn() + Send + Sync + 'static) -> std::thread::JoinHandle<Report> {
    spawn_pass_with(store, network, true, Manners::default(), on_change)
}

/// [`spawn_pass`]; `heroes` false skips the wide-background lookup (the early pass beside the Steam art pass: Steam games need none).
pub fn spawn_pass_with(
    store: SharedStore,
    network: bool,
    heroes: bool,
    manners: Manners,
    on_change: impl Fn() + Send + Sync + 'static,
) -> std::thread::JoinHandle<Report> {
    std::thread::spawn(move || {
        let net = if network { http_net() } else { None };
        let opts = Options { network: network && net.is_some(), heroes, manners, ..Options::default() };
        run_guarded(&store, net, &opts, &on_change)
    })
}

/// Early pass beside the Steam art pass: only the wide store background of installed and ever-played games that have none.
pub fn spawn_hero_pass(store: SharedStore, manners: Manners, on_change: impl Fn() + Send + Sync + 'static) -> std::thread::JoinHandle<Report> {
    std::thread::spawn(move || {
        let net = http_net();
        let opts = Options { network: net.is_some(), heroes: true, heroes_only: true, manners, ..Options::default() };
        run_guarded(&store, net, &opts, &on_change)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Paths, Store};
    use hex_core::{ScannedGame, Source};
    use image::Rgba;
    use std::sync::Mutex;

    fn pick_exact<'a>(title: &str, list: &'a [Suggest]) -> Option<&'a Suggest> {
        pick_match(title, list, false)
    }

    fn parse_box_art(body: &[u8], title: &str) -> Option<String> {
        parse_box_art_for(body, title, false)
    }

    fn square_crop(hero: &DynamicImage, size: u32) -> RgbImage {
        rect_crop(hero, size, size)
    }

    #[test]
    fn xbox_wide_art_prefers_super_hero_then_titled_then_screenshots_and_checks_the_title() {
        let body = |imgs: &str, title: &str| {
            format!(r#"{{"Products":[{{"ProductType":"Game","LocalizedProperties":[{{"ProductTitle":"{title}","Images":[{imgs}]}}]}}]}}"#)
        };
        let img =
            |p: &str, w: u32, h: u32, n: &str| format!(r#"{{"ImagePurpose":"{p}","Width":{w},"Height":{h},"Uri":"//store-images.s-microsoft.com/image/{n}"}}"#);
        let all = [
            img("Screenshot", 3840, 2160, "shot"),
            img("TitledHeroArt", 1920, 1080, "titled"),
            img("SuperHeroArt", 3840, 2160, "super"),
            img("BoxArt", 2160, 2160, "box"),
        ]
        .join(",");
        let u = parse_hero_art(body(&all, "Apex Legends\u{2122}").as_bytes(), "Apex Legends", false).unwrap();
        assert!(u.ends_with("/super") && u.starts_with("https://"));
        let no_super = [img("Screenshot", 1920, 1080, "shot"), img("TitledHeroArt", 1920, 1080, "titled")].join(",");
        assert!(parse_hero_art(body(&no_super, "Apex Legends").as_bytes(), "Apex Legends", false).unwrap().ends_with("/titled"));
        let only_small = [img("SuperHeroArt", 1280, 720, "small"), img("Screenshot", 1920, 1920, "square")].join(",");
        assert!(parse_hero_art(body(&only_small, "Apex Legends").as_bytes(), "Apex Legends", false).is_none(), "too small / not wide");
        assert!(parse_hero_art(body(&all, "Apex Legends - Lifeline Edition").as_bytes(), "Apex Legends", false).is_none(), "an edition is another product");
        assert!(parse_hero_art(body(&all, "Other Game").as_bytes(), "Apex Legends", false).is_none());
    }

    #[test]
    fn psn_wide_art_comes_from_the_matching_full_game_only() {
        let search = r#"{"links":[
          {"container_type":"product","top_category":"downloadable_game","game_contentType":"Full Game","name":"Hades Bundle","id":"B"},
          {"container_type":"product","top_category":"downloadable_game","game_contentType":"Full Game","name":"Hades PS4","id":"A"},
          {"container_type":"product","top_category":"add_on","game_contentType":"Weapons","name":"Hades","id":"C"}]}"#;
        assert_eq!(parse_psn_id(search.as_bytes(), "Hades").as_deref(), Some("A"));
        assert_eq!(parse_psn_id(search.as_bytes(), "Nothing"), None);
        let c = r#"{"images":[{"type":10,"url":"https://vulcan.dl.playstation.net/sq.png"},{"type":12,"url":"https://vulcan.dl.playstation.net/bg.png"}],
                   "mediaList":{"screenshots":[{"url":"https://vulcan.dl.playstation.net/s1.jpg"}]}}"#;
        assert_eq!(parse_psn_hero(c.as_bytes()).as_deref(), Some("https://vulcan.dl.playstation.net/bg.png"));
        let c2 = r#"{"images":[{"type":10,"url":"https://vulcan.dl.playstation.net/sq.png"}],"mediaList":{"screenshots":[{"url":"https://vulcan.dl.playstation.net/s1.jpg"}]}}"#;
        assert_eq!(parse_psn_hero(c2.as_bytes()).as_deref(), Some("https://vulcan.dl.playstation.net/s1.jpg"));
        let evil = r#"{"images":[{"type":12,"url":"https://evil.example/x.png"}]}"#;
        assert_eq!(parse_psn_hero(evil.as_bytes()), None);
    }

    #[test]
    fn logo_pictures_and_portraits_are_no_store_background() {
        let enc = |im: DynamicImage| {
            let mut o = Vec::new();
            im.write_to(&mut std::io::Cursor::new(&mut o), image::ImageFormat::Png).unwrap();
            o
        };
        let art = RgbImage::from_fn(1920, 1080, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8]));
        assert!(usable_hero(&enc(DynamicImage::ImageRgb8(art))).is_some());
        let logo = RgbImage::from_fn(1920, 1080, |x, _| if (x / 40) % 2 == 0 { image::Rgb([255, 255, 255]) } else { image::Rgb([0, 0, 0]) });
        assert!(usable_hero(&enc(DynamicImage::ImageRgb8(logo))).is_none(), "black-and-white lettering is rejected");
        let tall = RgbImage::from_fn(1080, 1920, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, 90]));
        assert!(usable_hero(&enc(DynamicImage::ImageRgb8(tall))).is_none());
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-test-sq-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn sug(title: &str, id: &str, kind: &str) -> Suggest {
        Suggest { title: title.into(), id: id.into(), kind: kind.into() }
    }

    #[test]
    fn title_match_is_strict() {
        assert!(!title_ok("Hades Season Pass", "Hades") && !title_ok("Hades Expansion", "Hades") && title_ok("Hades Season 2", "Hades Season 2"));
        let c = compose_rect(&hero(), &logo([255, 255, 255]), 200, 300).unwrap();
        assert_eq!(c.dimensions(), (200, 300));
        let l = vec![sug("Hades II", "B", "Game"), sug("Hades Soundtrack", "S", "Durable"), sug("Hades", "A", "Game"), sug("Hades\u{2122}", "A2", "Game")];
        assert_eq!(pick_exact("Hades", &l).map(|s| s.id.as_str()), Some("A"));
        assert_eq!(pick_exact("HADES II", &l).map(|s| s.id.as_str()), Some("B"));
        assert!(pick_exact("Hades III", &l).is_none());
        assert!(pick_exact("Hade", &l).is_none());
        // a DLC / bundle / add-on with the very same title is never taken
        assert!(pick_exact("Hades Soundtrack", &l).is_none());
        // an edition is not the base game (its art carries a banner), a sequel number is not either
        let e = vec![sug("Tomb Raider: Definitive Edition", "T", "Game"), sug("Rise of the Tomb Raider", "R", "Game")];
        assert!(pick_exact("Tomb Raider", &e).is_none());
        assert_eq!(pick_exact("Tomb Raider Definitive Edition", &e).map(|s| s.id.as_str()), Some("T"));
        assert!(pick_exact("Tomb Raider II", &e).is_none());
        assert!(pick_exact("", &e).is_none());
        // editions never stand in for the base game; the plain title wins over them
        let b = vec![sug("Back 4 Blood: Deluxe Edition", "D", "Game"), sug("Back 4 Blood: Ultimate Edition", "U", "Game"), sug("Back 4 Blood", "P", "Game")];
        assert_eq!(pick_exact("Back 4 Blood", &b).map(|s| s.id.as_str()), Some("P"));
        assert!(pick_exact("Back 4 Blood", &b[..2]).is_none());
        assert_eq!(pick_exact("Back 4 Blood Deluxe Edition", &b[..1]).map(|s| s.id.as_str()), Some("D"));
        let s = parse_suggest(
            br#"{"Results":[{"Products":[{"Title":"Hades","ProductId":"9P8","Type":"Game"}]},{"Products":[{"Title":"X","ProductId":"2","Type":"Durable"}]}]}"#,
        );
        assert_eq!(s.len(), 2);
        assert_eq!(s[0], sug("Hades", "9P8", "Game"));
        assert!(parse_suggest(b"not json").is_empty());
    }

    #[test]
    fn box_art_is_the_biggest_real_square() {
        let body = |ty: &str, title: &str| {
            format!(
                r#"{{"Products":[{{"ProductType":"{ty}","LocalizedProperties":[{{"ProductTitle":"{title}","Images":[
                {{"ImagePurpose":"Logo","Width":300,"Height":300,"Uri":"//store-images.s-microsoft.com/image/logo"}},
                {{"ImagePurpose":"BoxArt","Width":1080,"Height":1080,"Uri":"//store-images.s-microsoft.com/image/small"}},
                {{"ImagePurpose":"Poster","Width":1440,"Height":2160,"Uri":"//store-images.s-microsoft.com/image/poster"}},
                {{"ImagePurpose":"BoxArt","Width":2160,"Height":2160,"Uri":"//store-images.s-microsoft.com/image/big"}},
                {{"ImagePurpose":"BoxArt","Width":3000,"Height":2160,"Uri":"//store-images.s-microsoft.com/image/wide"}},
                {{"ImagePurpose":"BoxArt","Width":4000,"Height":4000,"Uri":"//evil.example/image/x"}}]}}]}}]}}"#
            )
        };
        assert_eq!(parse_box_art(body("Game", "Hades").as_bytes(), "Hades").as_deref(), Some("https://store-images.s-microsoft.com/image/big"));
        assert!(parse_box_art(body("Durable", "Hades").as_bytes(), "Hades").is_none(), "not a game");
        assert!(parse_box_art(body("Game", "Hades II").as_bytes(), "Hades").is_none(), "the product answer is checked again");
        assert!(image_url("https://store-images.s-microsoft.com/image/big?x=1").ends_with("/image/big?w=800&h=800&q=90"));
        assert!(url_ok("https://store-images.s-microsoft.com/a"));
        assert!(!url_ok("http://store-images.s-microsoft.com/a"));
        assert!(!url_ok("https://store-images.s-microsoft.com@evil.example/a"));
        assert!(!url_ok("https://evil.example/store-images.s-microsoft.com"));
        assert_eq!(pct("Hades II: A&B"), "Hades%20II%3A%20A%26B");
    }

    /// 1920x620 key art: flat dark, with a busy bright block around x in 1300..1700.
    fn hero() -> DynamicImage {
        let mut im = RgbImage::from_pixel(1920, 620, image::Rgb([20, 30, 60]));
        for y in 0..620u32 {
            for x in 1300..1700u32 {
                if (x / 8 + y / 8) % 2 == 0 {
                    im.put_pixel(x, y, image::Rgb([240, 200, 40]));
                }
            }
        }
        DynamicImage::ImageRgb8(im)
    }

    /// 1280x720 transparent canvas with a white 600x160 logo plate in the middle.
    fn logo(rgb: [u8; 3]) -> DynamicImage {
        let mut im = RgbaImage::new(1280, 720);
        for y in 280..440u32 {
            for x in 340..940u32 {
                if x % 4 != 3 {
                    im.put_pixel(x, y, Rgba([rgb[0], rgb[1], rgb[2], 255]));
                }
            }
        }
        DynamicImage::ImageRgba8(im)
    }

    #[test]
    fn a_logo_without_alpha_is_not_drawn() {
        let solid = DynamicImage::ImageRgba8(RgbaImage::from_pixel(1280, 720, Rgba([128, 128, 128, 255])));
        assert!(compose_square(&hero(), &solid, 256).is_none());
        let mut plate = RgbaImage::new(1280, 720);
        for y in 200..520u32 {
            for x in 100..1180u32 {
                plate.put_pixel(x, y, Rgba([90, 90, 90, 255]));
            }
        }
        assert!(compose_square(&hero(), &DynamicImage::ImageRgba8(plate), 256).is_none());
    }

    #[test]
    fn crop_follows_the_detail_and_is_square() {
        let c = square_crop(&hero(), 300);
        assert_eq!(c.dimensions(), (300, 300));
        let mut busy = 0;
        for y in 0..300u32 {
            for x in 0..300u32 {
                if c.get_pixel(x, y)[0] > 200 {
                    busy += 1;
                }
            }
        }
        assert!(busy > 15_000, "the detailed block is inside the crop ({busy})");
        // a portrait picture is cropped to a square as well
        let tall = DynamicImage::ImageRgb8(RgbImage::from_pixel(600, 900, image::Rgb([5, 5, 5])));
        assert_eq!(square_crop(&tall, 128).dimensions(), (128, 128));
        let sq = DynamicImage::ImageRgb8(RgbImage::from_pixel(64, 64, image::Rgb([5, 5, 5])));
        assert_eq!(square_crop(&sq, 128).dimensions(), (128, 128));
    }

    #[test]
    fn logo_sits_in_the_lower_third_centred_and_stays_readable() {
        let out = compose_square(&hero(), &logo([255, 255, 255]), 720).unwrap();
        assert_eq!(out.dimensions(), (720, 720));
        let bright = |x0: u32, x1: u32, y0: u32, y1: u32| {
            (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).filter(|&(x, y)| out.get_pixel(x, y)[0] > 235 && out.get_pixel(x, y)[2] > 235).count()
        };
        assert!(bright(80, 640, 480, 700) > 30_000, "white logo in the lower third");
        assert_eq!(bright(0, 720, 0, 300), 0, "nothing white up top");
        // horizontally centred
        let (mut lo, mut hi) = (720u32, 0u32);
        for y in 480..700 {
            for x in 0..720 {
                if out.get_pixel(x, y)[0] > 235 && out.get_pixel(x, y)[2] > 235 {
                    lo = lo.min(x);
                    hi = hi.max(x);
                }
            }
        }
        assert!((lo + hi).abs_diff(720) <= 4, "centred: {lo}..{hi}");
        // the bottom is darkened
        assert!(out.get_pixel(5, 715)[2] < 30);
        // a dark logo gets a light glow around it so it is not lost in the dark gradient
        let dark = compose_square(&hero(), &logo([0, 0, 0]), 720).unwrap();
        let halo = (0..720u32).any(|x| dark.get_pixel(x, 560)[0] > 90) || (480..700u32).any(|y| dark.get_pixel(360, y)[0] > 90);
        assert!(halo, "glow behind a black logo");
        // an empty logo is no logo
        let empty = DynamicImage::ImageRgba8(RgbaImage::new(64, 64));
        assert!(compose_square(&hero(), &empty, 256).is_none());
    }

    #[test]
    fn dark_art_is_lifted_and_a_small_logo_stays_wide() {
        let dark = DynamicImage::ImageRgb8(RgbImage::from_pixel(1600, 600, image::Rgb([6, 8, 10])));
        // a 300x80 logo is scaled up to at least 55 % of the tile
        let mut small = RgbaImage::new(400, 200);
        for y in 60..140u32 {
            for x in 50..350u32 {
                if x % 4 != 3 {
                    small.put_pixel(x, y, Rgba([255, 255, 255, 255]));
                }
            }
        }
        let out = compose_square(&dark, &DynamicImage::ImageRgba8(small), 720).unwrap();
        let (mut lo, mut hi) = (720u32, 0u32);
        for y in 400..720 {
            for x in 0..720 {
                if out.get_pixel(x, y)[0] > 240 {
                    lo = lo.min(x);
                    hi = hi.max(x);
                }
            }
        }
        assert!(hi > lo && (hi - lo) as f32 >= 720.0 * 0.55, "logo width {}", hi.saturating_sub(lo));
        assert!(out.get_pixel(360, 100)[0] > 20, "very dark art is lifted, got {}", out.get_pixel(360, 100)[0]);
    }

    struct Fake {
        calls: Mutex<Vec<String>>,
        answers: BTreeMap<String, Vec<u8>>,
        down: bool,
    }
    impl Net for Fake {
        fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
            self.calls.lock().unwrap().push(url.to_string());
            if self.down {
                return Err(FetchError::Net("down".into()));
            }
            self.answers.iter().find(|(k, _)| url.contains(k.as_str())).map(|(_, v)| v.clone()).ok_or(FetchError::NotFound)
        }
    }

    fn jpeg(w: u32, h: u32) -> Vec<u8> {
        let mut o = Vec::new();
        DynamicImage::ImageRgb8(RgbImage::from_pixel(w, h, image::Rgb([90, 20, 20])))
            .write_to(&mut std::io::Cursor::new(&mut o), image::ImageFormat::Jpeg)
            .unwrap();
        o
    }

    fn setup(name: &str) -> (PathBuf, SharedStore) {
        let d = tmp(name);
        let mut st = Store::open(Paths::new(d.join("data"))).unwrap();
        let art = d.join("src");
        std::fs::create_dir_all(&art).unwrap();
        hero().save(art.join("h.png")).unwrap();
        logo([255, 255, 255]).save(art.join("l.png")).unwrap();
        let mut a = ScannedGame::new(Source::Steam, "10", "Hades", true);
        a.hero = Some(art.join("h.png"));
        a.logo = Some(art.join("l.png"));
        st.set_imported(vec![a, ScannedGame::new(Source::Epic, "hades", "Hades", false), ScannedGame::new(Source::Steam, "20", "Nameless Thing", true)]);
        (d, Arc::new(Mutex::new(st)))
    }

    #[test]
    fn pass_composes_then_upgrades_from_xbox_and_never_refetches() {
        let (d, store) = setup("pass");
        let mut answers = BTreeMap::new();
        answers.insert(
            "autosuggest".to_string(),
            br#"{"Results":[{"Products":[{"Title":"Hades II","ProductId":"BAD","Type":"Game"},{"Title":"Hades","ProductId":"GOOD","Type":"Game"}]}]}"#.to_vec(),
        );
        answers.insert("bigIds=GOOD".to_string(), br#"{"Products":[{"ProductType":"Game","LocalizedProperties":[{"ProductTitle":"Hades","Images":[{"ImagePurpose":"BoxArt","Width":1080,"Height":1080,"Uri":"//store-images.s-microsoft.com/image/sq"}]}]}]}"#.to_vec());
        answers.insert("/image/sq".to_string(), jpeg(800, 800));
        let net = Arc::new(Fake { calls: Mutex::new(vec![]), answers, down: false });
        let opts = Options { delay: Duration::ZERO, network: true, refresh: false, heroes: false, heroes_only: false, manners: Manners::default() };

        // local only: Hades (hero + logo) is composed, the nameless one has no art and gets nothing
        let rep = run_pass(&store, None, &opts, &|| {});
        assert_eq!((rep.games, rep.composed, rep.xbox), (2, 1, 0));
        let g = store.lock().unwrap().game("steam:10").unwrap();
        let sq = g.square.clone().unwrap();
        assert!(sq.ends_with(COMPOSED) && image::image_dimensions(&sq).unwrap() == (SIZE, SIZE));
        assert!(store.lock().unwrap().game("steam:20").unwrap().square.is_none());
        assert!(store.lock().unwrap().is_image_allowed(&sq));

        // with the network: Hades gets the exact-title Xbox art (not "Hades II"), both copies share it; the nameless title is a remembered miss
        let rep = run_pass(&store, Some(net.clone()), &opts, &|| {});
        assert_eq!((rep.xbox, rep.xbox_misses, rep.composed), (1, 1, 0));
        let st = store.lock().unwrap();
        let x = st.game("steam:10").unwrap().square.unwrap();
        assert!(x.ends_with(XBOX));
        assert_eq!(st.game("epic:hades").unwrap().square.as_deref(), Some(x.as_path()), "same title, same square");
        assert!(st.art_failed_at("sqx:nameless thing").is_some());
        drop(st);

        // second run: everything cached or remembered, no request, and the store survives a reload
        let n = net.calls.lock().unwrap().len();
        run_pass(&store, Some(net.clone()), &opts, &|| {});
        assert_eq!(net.calls.lock().unwrap().len(), n);
        let st2 = Store::open(Paths::new(d.join("data"))).unwrap();
        assert!(st2.art("steam:10").unwrap().square.as_deref().is_some_and(|p| p.ends_with(XBOX)));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn squares_wait_for_the_end_of_a_game() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let (d, store) = setup("still");
        let playing = Arc::new(AtomicBool::new(true));
        let (p2, s2) = (playing.clone(), store.clone());
        let net = Arc::new(Fake { calls: Mutex::new(vec![]), answers: BTreeMap::new(), down: false });
        let n2 = net.clone();
        let pass = std::thread::spawn(move || {
            let manners = Manners::quick(move || p2.load(Ordering::SeqCst), Duration::from_secs(600));
            run_pass(&s2, Some(n2), &Options { delay: Duration::ZERO, manners, ..Options::default() }, &|| {})
        });
        std::thread::sleep(Duration::from_millis(200));
        assert!(store.lock().unwrap().game("steam:10").unwrap().square.is_none() && net.calls.lock().unwrap().is_empty());
        playing.store(false, Ordering::SeqCst);
        assert_eq!(pass.join().unwrap().composed, 1);
        assert!(!net.calls.lock().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn hidden_games_and_switched_off_titles_are_composed_here_and_asked_nowhere() {
        let (d, store) = setup("hidden");
        let net = Arc::new(Fake { calls: Mutex::new(vec![]), answers: BTreeMap::new(), down: false });
        let opts = Options { delay: Duration::ZERO, network: true, refresh: false, heroes: true, heroes_only: false, manners: Manners::default() };
        let asked = || std::mem::take(&mut *net.calls.lock().unwrap());
        store.lock().unwrap().set_hidden("steam:10", true).unwrap();
        run_pass(&store, Some(net.clone()), &opts, &|| {});
        let urls = asked();
        assert!(urls.iter().any(|u| u.contains("Nameless")) && !urls.iter().any(|u| u.contains("Hades")), "{urls:?}");
        assert!(store.lock().unwrap().game("steam:10").unwrap().square.is_some(), "still composed from what is on disk");
        // the switch for titles, with the game shown again
        let set = |f: &dyn Fn(&mut hex_core::Settings)| {
            let mut st = store.lock().unwrap();
            let mut s = st.settings();
            f(&mut s);
            st.set_settings(s).unwrap();
        };
        store.lock().unwrap().set_hidden("steam:10", false).unwrap();
        set(&|s| s.art_by_title = false);
        run_pass(&store, Some(net.clone()), &opts, &|| {});
        run_pass(&store, Some(net.clone()), &Options { heroes_only: true, ..opts.clone() }, &|| {});
        assert!(asked().is_empty());
        set(&|s| s.art_by_title = true);
        run_pass(&store, Some(net.clone()), &opts, &|| {});
        assert!(asked().iter().any(|u| u.contains("Hades")));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn outlast_never_shows_the_xbox_banner_even_after_the_cache_is_cleared() {
        let d = tmp("outlast");
        let mut st = Store::open(Paths::new(d.join("data"))).unwrap();
        let art = d.join("src");
        std::fs::create_dir_all(&art).unwrap();
        hero().save(art.join("h.png")).unwrap();
        logo([255, 255, 255]).save(art.join("l.png")).unwrap();
        let mut a = ScannedGame::new(Source::Steam, "1304930", "The Outlast Trials", true);
        a.hero = Some(art.join("h.png"));
        a.logo = Some(art.join("l.png"));
        st.set_imported(vec![a]);
        let dir = art_dir(&st.paths().covers(), 1304930);
        std::fs::create_dir_all(&dir).unwrap();
        // an old Xbox banner is on disk and in the art set (from before the override existed)
        std::fs::write(dir.join(XBOX), jpeg(800, 800)).unwrap();
        let mut set = st.art("steam:1304930").cloned().unwrap_or_default();
        set.square = Some(dir.join(XBOX));
        st.set_art("steam:1304930", set);
        let store: SharedStore = Arc::new(Mutex::new(st));
        let opts = Options { delay: Duration::ZERO, network: false, refresh: false, heroes: false, heroes_only: false, manners: Manners::default() };
        run_pass(&store, None, &opts, &|| {});
        let sq = store.lock().unwrap().game("steam:1304930").unwrap().square.unwrap();
        assert!(sq.ends_with(COMPOSED), "composed square, not {sq:?}");
        // cache cleared: no composed file; the Xbox file is gone too and nothing points to it
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(XBOX), jpeg(800, 800)).unwrap();
        run_pass(&store, None, &opts, &|| {});
        let sq = store.lock().unwrap().game("steam:1304930").unwrap().square.unwrap();
        assert!(sq.ends_with(COMPOSED), "recomposed after the clear, never the banner");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn offline_stops_quietly_and_remembers_nothing() {
        // nothing answers, or the sign-in page of a hotel answers everything
        let hotel = BTreeMap::from([("https://".to_string(), b"<!DOCTYPE html><title>Hotel Wi-Fi</title>".to_vec())]);
        for (name, answers, down) in [("offline", BTreeMap::new(), true), ("hotel", hotel, false)] {
            let (d, store) = setup(name);
            let net = Arc::new(Fake { calls: Mutex::new(vec![]), answers, down });
            let rep = run_pass(
                &store,
                Some(net.clone()),
                &Options { delay: Duration::ZERO, network: true, refresh: false, heroes: false, heroes_only: false, manners: Manners::default() },
                &|| {},
            );
            assert!(!net.calls.lock().unwrap().is_empty(), "{name}");
            assert_eq!(rep.xbox_misses, 0, "{name}");
            assert!(store.lock().unwrap().art_failed_at("sqx:hades").is_none(), "{name}");
            assert_eq!(rep.composed, 1, "{name}: the local square exists anyway");
            let _ = std::fs::remove_dir_all(&d);
        }
    }

    const FAMILY: &str = "Contoso.Racer_8wekyb3d8bbwe";

    /// A game of the Xbox app and what Microsoft's catalogue says about it; the title there is another one.
    fn xbox_game(name: &str, id: &str, family_there: &str) -> (PathBuf, SharedStore, BTreeMap<String, Vec<u8>>) {
        let d = tmp(name);
        let mut st = Store::open(Paths::new(d.join("data"))).unwrap();
        st.set_imported(vec![ScannedGame::new(Source::Xbox, FAMILY, "Racer", true)]);
        let product = format!(
            r#"{{"Products":[{{"ProductType":"Game","Properties":{{"PackageFamilyName":"{family_there}"}},"LocalizedProperties":[{{"ProductTitle":"Racer (Game Preview)","Images":[
                {{"ImagePurpose":"BoxArt","Width":1080,"Height":1080,"Uri":"//store-images.s-microsoft.com/image/sq"}},
                {{"ImagePurpose":"SuperHeroArt","Width":1920,"Height":1080,"Uri":"//store-images.s-microsoft.com/image/wide"}}]}}]}}]}}"#
        );
        let wide = DynamicImage::ImageRgb8(RgbImage::from_fn(1920, 1080, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, ((x + y) % 256) as u8])));
        let mut bytes = Vec::new();
        wide.write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Jpeg).unwrap();
        let answers = BTreeMap::from([
            ("products/lookup".to_string(), format!(r#"{{"Products":[{{"ProductId":"{id}"}}]}}"#).into_bytes()),
            ("bigIds=9NABCDEF1234".to_string(), product.into_bytes()),
            ("/image/sq".to_string(), jpeg(800, 800)),
            ("/image/wide".to_string(), bytes),
        ]);
        (d, Arc::new(Mutex::new(st)), answers)
    }

    #[test]
    fn an_xbox_game_is_found_by_its_package() {
        let (d, store, answers) = xbox_game("package", "9nabcdef1234", &FAMILY.to_uppercase());
        let net = Arc::new(Fake { calls: Mutex::new(vec![]), answers, down: false });
        let rep = run_pass(&store, Some(net.clone()), &Options { delay: Duration::ZERO, ..Options::default() }, &|| {});
        assert_eq!((rep.xbox, rep.heroes), (1, 1));
        let calls = net.calls.lock().unwrap().clone();
        assert!(calls[0].contains(FAMILY) && !calls.iter().any(|c| c.contains("autosuggest")), "{calls:?}");
        assert!(calls.iter().all(|c| url_ok(c)));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_package_the_catalogue_does_not_know_is_looked_up_by_title() {
        for (n, id, family_there) in [(1, "9NABCDEF/234", FAMILY), (2, "9NABCDEF123", FAMILY), (3, "9NABCDEF1234", "Contoso.Other_8wekyb3d8bbwe")] {
            let (d, store, answers) = xbox_game(&format!("package-{n}"), id, family_there);
            let net = Arc::new(Fake { calls: Mutex::new(vec![]), answers, down: false });
            let opts = Options { delay: Duration::ZERO, ..Options::default() };
            let rep = run_pass(&store, Some(net.clone()), &opts, &|| {});
            assert_eq!((rep.xbox, rep.heroes), (0, 0), "{id}");
            assert!(std::mem::take(&mut *net.calls.lock().unwrap()).iter().any(|c| c.contains("autosuggest")));
            for key in [format!("sqxp:{FAMILY}"), format!("hxp:{FAMILY}"), "sqx:racer".into(), "hx:racer".into()] {
                assert!(store.lock().unwrap().art_failed_at(&key).is_some(), "{key}");
            }
            run_pass(&store, Some(net.clone()), &opts, &|| {});
            assert!(net.calls.lock().unwrap().is_empty(), "remembered");
            let _ = std::fs::remove_dir_all(&d);
        }
        assert_eq!(parse_product_id(br#"{"BigIds":[],"Products":[]}"#), None);
    }

    #[test]
    fn no_network_is_no_miss_of_a_package() {
        let (d, store, answers) = xbox_game("package-down", "9NABCDEF1234", FAMILY);
        let net = Arc::new(Fake { calls: Mutex::new(vec![]), answers, down: true });
        run_pass(&store, Some(net.clone()), &Options { delay: Duration::ZERO, heroes: false, ..Options::default() }, &|| {});
        assert!(!net.calls.lock().unwrap().iter().any(|c| c.contains("autosuggest")), "the title is for games without a package there");
        assert!(store.lock().unwrap().art_failed_at(&format!("sqxp:{FAMILY}")).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_fitted_square_is_made_again_from_a_sharp_cover() {
        let d = tmp("fit");
        let mut st = Store::open(Paths::new(d.join("data"))).unwrap();
        st.set_imported(vec![ScannedGame::new(Source::Steam, "10", "Hades", true)]);
        let dir = art_dir(&st.paths().covers(), 10);
        std::fs::create_dir_all(&dir).unwrap();
        let store: SharedStore = Arc::new(Mutex::new(st));
        let opts = Options { delay: Duration::ZERO, network: false, heroes: false, ..Options::default() };
        let told = std::sync::atomic::AtomicUsize::new(0);
        let with = |change: &dyn Fn(&mut crate::store::ArtSet)| {
            let mut st = store.lock().unwrap();
            let mut a = st.art("steam:10").cloned().unwrap_or_default();
            change(&mut a);
            st.set_art("steam:10", a);
            drop(st);
            let count = || {
                let _ = told.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            };
            let rep = run_pass(&store, None, &opts, &count);
            (rep, store.lock().unwrap().art("steam:10").unwrap().square.clone().unwrap())
        };
        let cover = dir.join("art-cover.jpg");
        std::fs::write(&cover, jpeg(300, 450)).unwrap();
        assert_eq!(with(&|a| a.cover = Some(cover.clone())).1, dir.join(FALLBACK));
        std::fs::write(&cover, jpeg(600, 900)).unwrap();
        let (rep, square) = with(&|_| {});
        assert_eq!((rep.fitted, square), (1, dir.join(FITTED)));
        assert!(!dir.join(FALLBACK).exists());
        told.store(0, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(with(&|_| {}).0.fitted, 0);
        assert_eq!(told.load(std::sync::atomic::Ordering::SeqCst), 0, "nothing left to do");
        // a cover from itch.io, itself fitted, is no better source
        std::fs::remove_file(dir.join(FITTED)).unwrap();
        let itch = dir.join(crate::itchart::COVER);
        std::fs::write(&itch, jpeg(600, 900)).unwrap();
        assert_eq!(with(&|a| a.cover = Some(itch.clone())).1, dir.join(FALLBACK));
        with(&|a| a.cover = Some(cover.clone()));
        hero().save(dir.join("h.png")).unwrap();
        logo([255, 255, 255]).save(dir.join("l.png")).unwrap();
        let (rep, square) = with(&|a| (a.hero, a.logo) = (Some(dir.join("h.png")), Some(dir.join("l.png"))));
        assert_eq!((rep.composed, square), (1, dir.join(COMPOSED)));
        let _ = std::fs::remove_dir_all(&d);
    }

    fn psn_fixture() -> Vec<u8> {
        let img = |t: u32, u: &str| format!(r#"{{"type":{t},"url":"https://{u}"}}"#);
        let link = |name: &str, kind: &str, id: &str| {
            format!(
                r#"{{"name":"{name}","container_type":"product","top_category":"downloadable_game","game_contentType":"{kind}","images":[{},{}]}}"#,
                img(12, "apollo2.dl.playstation.net/wide.jpg"),
                img(10, &format!("apollo2.dl.playstation.net/{id}.png"))
            )
        };
        let theme = r#"{"name":"Hades","container_type":"product","top_category":"downloadable_theme","game_contentType":"Theme","images":[{"type":10,"url":"https://apollo2.dl.playstation.net/theme.png"}]}"#;
        let evil = r#"{"name":"Hades","container_type":"product","top_category":"downloadable_game","game_contentType":"Full Game","images":[{"type":10,"url":"https://evil.example/x.png"}]}"#;
        let links = [
            link("Hades Uprising", "Full Game", "up"),
            link("Hades II", "Full Game", "two"),
            link("Hades Deluxe Edition", "Full Game", "dlx"),
            link("Hades Bundle", "Bundle", "bundle"),
            theme.to_string(),
            evil.to_string(),
            link("Hades\u{2122} PS Vita", "Full Game", "vita"),
            link("Hades", "Full Game", "plain"),
        ];
        format!(r#"{{"links":[{}]}}"#, links.join(",")).into_bytes()
    }

    #[test]
    fn psn_matcher_takes_only_the_same_full_game() {
        let b = psn_fixture();
        // plainest exact title wins; console tags and trademark signs do not matter; theme / bundle / edition / sequel / foreign host never
        assert_eq!(parse_psn(&b, "Hades").as_deref(), Some("https://apollo2.dl.playstation.net/plain.png"));
        assert_eq!(parse_psn(&b, "HADES II").as_deref(), Some("https://apollo2.dl.playstation.net/two.png"));
        assert!(parse_psn(&b, "Hades Deluxe Edition").is_some());
        assert!(parse_psn(&b, "Hades III").is_none() && parse_psn(&b, "Had").is_none() && parse_psn(&b, "Hades Bundle").is_none());
        assert!(parse_psn(b"not json", "Hades").is_none());
        assert_eq!(store_query("Minecraft (TLauncher)"), "Minecraft");
        assert_eq!(store_query("(Untitled)"), "(Untitled)");
        assert_eq!(strip_platform("HELLDIVERS\u{2122} PS3\u{2122}"), "HELLDIVERS\u{2122}");
        assert_eq!(strip_platform("Hades PS Vita"), "Hades");
        assert!(url_ok("https://image.api.playstation.com/a.png") && !url_ok("http://store.playstation.com/") && !url_ok("https://evil.example/"));
    }

    #[test]
    fn fit_shows_the_whole_picture_inside_a_square() {
        // a red 200x300 portrait: the centre is red, the sides are a darkened blur of it (not red 255), the size is the tile size
        let src = DynamicImage::ImageRgb8(RgbImage::from_pixel(200, 300, image::Rgb([200, 0, 0])));
        let out = compose_fit(&src, 400);
        assert_eq!(out.dimensions(), (400, 400));
        assert_eq!(out.get_pixel(200, 200).0, [200, 0, 0]);
        assert!(out.get_pixel(5, 200).0[0] < 120, "side bars are darkened");
        // nearly square art simply fills
        let sq = DynamicImage::ImageRgb8(RgbImage::from_pixel(300, 290, image::Rgb([0, 90, 0])));
        assert_eq!(compose_fit(&sq, 400).get_pixel(2, 2).0, [0, 90, 0]);
    }
}
