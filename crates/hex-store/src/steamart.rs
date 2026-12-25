//! High-resolution Steam art for a 4K screen: hero, logo and cover.
//!
//! Each picture comes from the local Steam `appcache/librarycache` when it is big enough, else from the official Steam image CDN
//! (preferring the `_2x` files; where they are: `steamassets`). Results are cached under `covers/steam_<appid>/art-*.{jpg,png}`, recorded in the store
//! (`ArtSet`) and served instead of the Playnite art. The same title on another launcher uses the art of the Steam copy.
//!
//! The pass is polite: one per start, at most 4 requests in flight, a pause after each, misses (404, not an image) remembered
//! for 30 days, and a dead network ends the pass early without remembering anything. Only the app id appears in a URL.

use crate::images::{cache_image, dir_name};
use crate::steamassets::Origins;
use crate::store::{ArtSet, SharedStore};
use hex_core::Source;
use hex_platform::vdf::LibraryArt;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt::Write as _;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

pub const HOSTS: [&str; 2] = ["shared.steamstatic.com", "cdn.cloudflare.steamstatic.com"];
const RETRY_AFTER_SECS: i64 = 30 * 24 * 3600;
/// The store service is not asked again where the pictures of an app are before that.
const ITEMS_AFTER_SECS: i64 = 14 * 24 * 3600;
/// Pictures replaced in one pass because Steam has another one now.
const MAX_RENEWED: usize = 40;
/// Games played this recently are worth a look at a picture of unknown age.
const RECENT_SECS: i64 = 90 * 24 * 3600;
/// Valheim: its cover and square were composed by Hex (`art-*-c4*`) while Steam had only one with the art of an update.
const WAS_COMPOSED: u32 = 892970;
const MAX_BYTES: u64 = 25 * 1024 * 1024;

#[derive(Debug)]
pub enum FetchError {
    /// The CDN has no such file (404 and friends): a definite answer.
    NotFound,
    /// Network trouble or a server error: says nothing about the file.
    Net(String),
}

pub trait Fetcher: Send + Sync {
    /// GET `https://<host>/store_item_assets/steam/apps/<appid>/<file>`; `file` is a plain name or `<hash>/name`.
    fn get(&self, host: &str, appid: u32, file: &str) -> Result<Vec<u8>, FetchError>;
    /// GET an absolute https URL on an official Steam host (see [`url_allowed`]). Default: nothing there.
    fn get_url(&self, _url: &str) -> Result<Vec<u8>, FetchError> {
        Err(FetchError::NotFound)
    }
}

/// Only the Steam store API, the one public service that says where pictures are, and the official Steam image CDNs are ever contacted.
/// Steam's documented address for the reviews of a game: `input_json` follows. No key needed.
pub const REVIEWS_URL: &str = "https://api.steampowered.com/IUserReviewsService/GetAppReviews/v1/?";

pub fn url_allowed(url: &str) -> bool {
    if url.starts_with(crate::steamassets::ITEMS_URL) || url.starts_with(REVIEWS_URL) {
        return true;
    }
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    !host.is_empty()
        && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        && (host == "store.steampowered.com" || host.ends_with(".steamstatic.com") || host == "steamstatic.com" || host == "www.protondb.com")
}

enum Hop {
    Body(Vec<u8>),
    Redirect(String),
}

/// Absolute `Location` as is; a path-only one is resolved against the origin of the current URL.
fn resolve_location(current: &str, loc: &str) -> String {
    if loc.starts_with('/') && !loc.starts_with("//") {
        let origin_end = current.find("//").map(|i| i + 2).and_then(|s| current[s..].find('/').map(|e| s + e)).unwrap_or(current.len());
        return format!("{}{}", &current[..origin_end], loc);
    }
    loc.to_string()
}

pub struct HttpFetcher {
    agent: ureq::Agent,
}

/// An agent that never follows redirects by itself: callers check every hop against their own host list.
pub(crate) fn http_agent(timeout_secs: u64) -> Result<ureq::Agent, String> {
    let tls = hex_sources::tls::connector().map_err(|e| e.to_string())?;
    Ok(ureq::AgentBuilder::new()
        .tls_connector(Arc::new(tls))
        .timeout_connect(Duration::from_secs(10))
        .timeout(Duration::from_secs(timeout_secs))
        .redirects(0)
        .user_agent(hex_core::USER_AGENT)
        .build())
}

/// Percent-encodes everything but unreserved URL characters.
pub(crate) fn pct(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            o.push(b as char);
        } else {
            let _ = write!(o, "%{b:02X}");
        }
    }
    o
}

impl HttpFetcher {
    pub fn new() -> Result<Self, String> {
        Ok(Self { agent: http_agent(45)? })
    }
}

impl Fetcher for HttpFetcher {
    fn get(&self, host: &str, appid: u32, file: &str) -> Result<Vec<u8>, FetchError> {
        self.fetch(&format!("https://{host}/store_item_assets/steam/apps/{appid}/{file}"))
    }
    fn get_url(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        if !url_allowed(url) {
            return Err(FetchError::NotFound);
        }
        self.fetch(url)
    }
}

impl HttpFetcher {
    /// Follows at most 3 redirects by hand; every hop must pass [`url_allowed`], so a CDN answering 302 elsewhere is never contacted.
    fn fetch(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        let mut current = url.to_string();
        for _ in 0..4 {
            match self.fetch_once(&current)? {
                Hop::Body(b) => return Ok(b),
                Hop::Redirect(next) => {
                    if !url_allowed(&next) {
                        return Err(FetchError::NotFound);
                    }
                    current = next;
                }
            }
        }
        Err(FetchError::Net("too many redirects".into()))
    }

    fn fetch_once(&self, url: &str) -> Result<Hop, FetchError> {
        let redirect = |code: u16, location: Option<&str>| {
            location.map(|l| Hop::Redirect(resolve_location(url, l))).ok_or_else(|| FetchError::Net(format!("http {code} without location")))
        };
        match self.agent.get(url).call() {
            // ureq 2 with `redirects(0)` returns a 3xx as Ok: a redirect, not a (broken) picture recorded as a miss
            Ok(r) if (300..400).contains(&r.status()) => redirect(r.status(), r.header("Location")),
            Ok(r) => {
                let mut buf = Vec::new();
                r.into_reader().take(MAX_BYTES).read_to_end(&mut buf).map_err(|e| FetchError::Net(e.to_string()))?;
                Ok(Hop::Body(buf))
            }
            Err(ureq::Error::Status(code, r)) if matches!(code, 301 | 302 | 303 | 307 | 308) => redirect(code, r.header("Location")),
            Err(ureq::Error::Status(400 | 403 | 404 | 410, _)) => Err(FetchError::NotFound),
            Err(ureq::Error::Status(code, _)) => Err(FetchError::Net(format!("http {code}"))),
            Err(e) => Err(FetchError::Net(e.to_string())),
        }
    }
}

/// How an art pass behaves towards the rest: it stands still while a game runs, and its picture work steps back for everything else.
#[derive(Clone)]
pub struct Manners {
    /// True while a game runs.
    playing: Arc<dyn Fn() -> bool + Send + Sync>,
    /// Lowest priority for the calling thread, or its usual one again.
    low: Arc<dyn Fn(bool) + Send + Sync>,
    poll: Duration,
    longest: Duration,
    /// One of the waiting threads looks, the others wait for it. True: a game was "running" for too long, it is not waited for any more.
    turn: Arc<Mutex<bool>>,
}

impl Default for Manners {
    /// Waits for nothing.
    fn default() -> Self {
        Manners::new(|| false, |_| {})
    }
}

impl std::fmt::Debug for Manners {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Manners")
    }
}

impl Manners {
    pub fn new(playing: impl Fn() -> bool + Send + Sync + 'static, low: impl Fn(bool) + Send + Sync + 'static) -> Manners {
        // nobody plays for twelve hours: then a launch was never seen to end
        let longest = Duration::from_secs(12 * 3600);
        Manners { playing: Arc::new(playing), low: Arc::new(low), poll: Duration::from_secs(5), longest, turn: Arc::default() }
    }

    #[cfg(test)]
    pub(crate) fn quick(playing: impl Fn() -> bool + Send + Sync + 'static, longest: Duration) -> Manners {
        Manners { poll: Duration::from_millis(5), longest, ..Manners::new(playing, |_| {}) }
    }

    /// Comes back when no game runs. `first` is called before a wait.
    pub(crate) fn wait(&self, first: impl FnOnce()) {
        if !(self.playing)() {
            if let Ok(mut given_up) = self.turn.try_lock() {
                *given_up = false;
            }
            return;
        }
        first();
        let mut given_up = self.turn.lock().unwrap_or_else(PoisonError::into_inner);
        let since = Instant::now();
        while (self.playing)() {
            if *given_up {
                return;
            }
            *given_up = since.elapsed() >= self.longest;
            std::thread::sleep(self.poll);
        }
        *given_up = false;
    }

    /// Runs picture work at the lowest priority. Never with the store locked: the page would wait for a thread that gets no core.
    pub(crate) fn calm<T>(&self, work: impl FnOnce() -> T) -> T {
        (self.low)(true);
        let r = work();
        (self.low)(false);
        r
    }
}

/// What a pass has found and not yet passed on. The first picture is shown at once, then the page hears of new ones every few seconds
/// (each time it reads and draws the whole library), and the file, for which nobody waits, is written less often still.
pub(crate) struct News<'a> {
    store: &'a SharedStore,
    on_change: &'a (dyn Fn() + Sync),
    state: Mutex<Pending>,
}
struct Pending {
    show: bool,
    save: bool,
    shown: Option<Instant>,
    saved: Instant,
}
const SHOW_EVERY: Duration = Duration::from_secs(4);
const SAVE_EVERY: Duration = Duration::from_secs(15);

impl<'a> News<'a> {
    pub(crate) fn new(store: &'a SharedStore, on_change: &'a (dyn Fn() + Sync)) -> News<'a> {
        News { store, on_change, state: Mutex::new(Pending { show: false, save: false, shown: None, saved: Instant::now() }) }
    }
    /// The store has new art.
    pub(crate) fn art(&self) {
        let mut p = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        (p.show, p.save) = (true, true);
    }
    /// The store remembers something the page does not show.
    pub(crate) fn note(&self) {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).save = true;
    }
    /// Passes on what is due.
    pub(crate) fn tell(&self) {
        self.pass_on(false);
    }
    /// Passes on everything: the pass ends or will stand still.
    pub(crate) fn all(&self) {
        self.pass_on(true);
    }
    fn pass_on(&self, now: bool) {
        let (show, save) = {
            let mut p = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            let show = p.show && (now || p.shown.is_none_or(|t| t.elapsed() >= SHOW_EVERY));
            let save = p.save && (now || p.saved.elapsed() >= SAVE_EVERY);
            if show {
                (p.show, p.shown) = (false, Some(Instant::now()));
            }
            if save {
                (p.save, p.saved) = (false, Instant::now());
            }
            (show, save)
        };
        if show {
            (self.on_change)();
        }
        if save {
            save_unlocked(self.store);
        }
    }
}

#[derive(Debug, Clone)]
pub struct Options {
    pub workers: usize,
    /// Pause after each network request, per worker.
    pub delay: Duration,
    pub manners: Manners,
}

impl Default for Options {
    fn default() -> Self {
        Options { workers: 4, delay: Duration::from_millis(150), manners: Manners::default() }
    }
}

#[derive(Debug, Default, Clone)]
pub struct Report {
    pub apps: u32,
    /// Pictures already on disk in good size.
    pub cached: u32,
    pub from_local: u32,
    pub downloaded: u32,
    /// Pictures that took the place of an older one; also counted in `downloaded`.
    pub renewed: u32,
    /// Pictures that exist only in a lower resolution than wanted (or not at all).
    pub low_or_missing: u32,
    pub new_misses: u32,
    pub aborted_offline: bool,
    /// The last questions got no answer, be it only a few: something may be missing that is there.
    pub cut_short: bool,
}

struct Kind {
    name: &'static str,
    stem: &'static str,
    local: &'static [&'static str],
    remote: &'static [&'static str],
    /// A picture at least this wide is final.
    want_w: u32,
    /// Width of Steam's files without `_2x`: whoever has that much gains nothing from them.
    plain_w: u32,
    /// A changed picture is taken from this width on.
    least_w: u32,
    max: (u32, u32),
}

impl Kind {
    fn known<'a>(&self, art: &'a LibraryArt) -> &'a [String] {
        match self.name {
            "hero" => &art.hero,
            "logo" => &art.logo,
            _ => &art.cover,
        }
    }
    /// Files to try, best first: where Steam says the picture is, then the names every older game has.
    fn files<'a>(&self, art: Option<&'a LibraryArt>) -> Vec<&'a str> {
        let mut v: Vec<&str> = art.map(|a| self.known(a)).unwrap_or_default().iter().map(String::as_str).collect();
        for f in self.remote {
            if !v.contains(f) {
                v.push(f);
            }
        }
        v
    }
}

/// Under which name a miss is remembered. One at an address with a hash says nothing about the plain names or a later address.
fn miss_key(appid: u32, kind: &str, file: &str) -> String {
    match file.split_once('/').and_then(|(hash, _)| hash.get(..8)) {
        Some(h) => format!("{appid}:{kind}@{h}"),
        None => format!("{appid}:{kind}"),
    }
}

/// In the order they are fetched: a tile needs the cover, its square the logo.
const KINDS: [Kind; 3] = [
    COVER,
    Kind {
        name: "logo",
        stem: "art-logo",
        local: &["logo_2x.png", "logo.png", "logo.jpg"],
        remote: &["logo_2x.png", "logo.png"],
        want_w: 1000,
        plain_w: 640,
        least_w: 300,
        max: (4096, 4096),
    },
    Kind {
        name: "hero",
        stem: "art-hero",
        local: &["library_hero_2x.jpg", "library_hero.jpg", "library_hero.png"],
        remote: &["library_hero_2x.jpg", "library_hero.jpg"],
        want_w: 3000,
        plain_w: 1920,
        least_w: 1280,
        max: (3840, 2160),
    },
];

const COVER: Kind = Kind {
    name: "cover",
    stem: "art-cover",
    local: &["library_600x900_2x.jpg", "library_capsule_2x.jpg", "library_600x900.jpg", "library_capsule.jpg"],
    remote: &["library_600x900_2x.jpg", "library_600x900.jpg"],
    want_w: 600,
    plain_w: 300,
    least_w: 300,
    max: (1200, 1800),
};

/// Prefix of the explicit game -> app link keys in the [`steam_titles`] map; normalised titles never contain control characters.
const LINK_PREFIX: char = '\u{1}';

/// Normalised title -> Steam app id for every Steam copy in the store, so copies from other launchers can borrow its art.
/// Games linked to an app by hand or by title lookup (custom and Hydra games) are added as `\u{1}<game id>` entries.
pub fn steam_titles(st: &crate::Store) -> BTreeMap<String, u32> {
    let mut m = BTreeMap::new();
    for id in st.copy_ids() {
        if let Some(n) = id.strip_prefix("steam:").and_then(|n| n.parse::<u32>().ok()).filter(|n| *n > 0) {
            let key = hex_sources::normalize_title(&st.title_of(&id).unwrap_or_default());
            if !key.is_empty() {
                m.entry(key).or_insert(n);
            }
        }
    }
    for (id, a) in st.art_links() {
        m.insert(format!("{LINK_PREFIX}{id}"), *a);
    }
    m
}

/// The Steam app that supplies the art of a library entry, `None` to leave its art alone: its own id for Steam games, the link for
/// linked games, the id inside a Hydra or CrossOver id, else the Steam copy with the same normalised title.
pub fn appid_for(id: &str, title: &str, steam: &BTreeMap<String, u32>) -> Option<u32> {
    if let Some(n) = id.strip_prefix("steam:") {
        return n.parse::<u32>().ok().filter(|n| *n > 0);
    }
    if let Some(a) = steam.get(&format!("{LINK_PREFIX}{id}")) {
        return Some(*a);
    }
    if let Some(n) = id.strip_prefix("hydra:").and_then(hex_sources::hydra::steam_appid) {
        return Some(n);
    }
    if let Some(n) = id.strip_prefix("crossover:").and_then(hex_sources::bottles::steam_appid) {
        return Some(n);
    }
    // the PC version of a console game is another game: only a link gives its art
    if crate::group::own_tile(id) {
        return None;
    }
    steam.get(&hex_sources::normalize_title(title)).copied()
}

pub fn art_dir(covers: &Path, appid: u32) -> PathBuf {
    covers.join(dir_name(&format!("steam:{appid}")))
}

fn width_of(p: &Path) -> Option<u32> {
    image::image_dimensions(p).ok().map(|d| d.0)
}

fn find_dest(dir: &Path, stem: &str) -> Option<PathBuf> {
    ["jpg", "png"].iter().map(|e| dir.join(format!("{stem}.{e}"))).find(|p| p.is_file())
}

/// Files of `librarycache/<appid>` (flat or in hash-named sub folders), lower-case name -> path.
fn local_files(steam_root: Option<&Path>, appid: u32) -> BTreeMap<String, PathBuf> {
    let mut out = BTreeMap::new();
    let Some(root) = steam_root else { return out };
    let base = root.join("appcache").join("librarycache").join(appid.to_string());
    let Ok(rd) = std::fs::read_dir(&base) else { return out };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Ok(sub) = std::fs::read_dir(&p) {
                for s in sub.flatten().filter(|s| s.path().is_file()) {
                    out.entry(s.file_name().to_string_lossy().to_ascii_lowercase()).or_insert_with(|| s.path());
                }
            }
        } else {
            out.insert(e.file_name().to_string_lossy().to_ascii_lowercase(), p);
        }
    }
    out
}

/// Fetches the store page background (`page_bg_raw`) of a base-cover game once into `art-base-bg.jpg`.
/// The flag is true when the CDN definitely has no usable one (the caller remembers that for `RETRY_AFTER_SECS`).
fn base_background(cx: &Ctx, appid: u32, dir: &Path, was_failed: bool) -> (Option<PathBuf>, bool) {
    let dest = dir.join("art-base-bg.jpg");
    if dest.is_file() {
        return (Some(dest), false);
    }
    if was_failed {
        return (None, false);
    }
    let bytes = match fetch_any_host(cx.fetcher, appid, "page_bg_raw.jpg") {
        Ok(b) => b,
        Err(FetchError::NotFound) => return (None, true),
        Err(_) => return (None, false),
    };
    std::thread::sleep(cx.delay);
    let Some((w, ext)) = sniff(&bytes) else { return (None, true) };
    if w < 800 || ext != "jpg" {
        return (None, true);
    }
    let ok = std::fs::create_dir_all(dir).is_ok() && write_atomic(&dest, &bytes).is_ok();
    (ok.then_some(dest), false)
}

fn fetch_any_host(f: &dyn Fetcher, appid: u32, file: &str) -> Result<Vec<u8>, FetchError> {
    let mut last = FetchError::NotFound;
    for h in HOSTS {
        match f.get(h, appid, file) {
            Ok(b) => return Ok(b),
            Err(FetchError::NotFound) => return Err(FetchError::NotFound),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// One picture of a Steam app for the user's own choice, the largest the CDN has. There is no icon there: it is cut from the cover.
pub fn picture_of(f: &dyn Fetcher, field: crate::EditField, appid: u32, steam_root: Option<&Path>) -> Result<Vec<u8>, FetchError> {
    let name = if field == crate::EditField::Icon { "cover" } else { field.as_str() };
    let Some(k) = KINDS.iter().find(|k| k.name == name) else { return Err(FetchError::NotFound) };
    let mut art = crate::steamassets::from_app_list(steam_root, HashSet::from([appid])).remove(&appid).unwrap_or_default();
    if k.known(&art).is_empty() && name != "logo" {
        if let Ok(body) = f.get_url(&crate::steamassets::items_url(&[appid])) {
            crate::steamassets::parse_items(&body, &[appid]).into_iter().for_each(|(_, new)| crate::steamassets::fill(&mut art, new));
        }
    }
    for file in k.files(Some(&art)) {
        match fetch_any_host(f, appid, file) {
            Err(FetchError::NotFound) => {}
            r => return r,
        }
    }
    Err(FetchError::NotFound)
}

/// One colour nearly everywhere (99 %) and nothing to see through. Steam's servers gave such grey sheets, one with a thin frame, as the
/// cover and the logo of Battlefield 6 for some days. They compress to next to nothing, so only a very small file is looked into.
fn is_blank(bytes: &[u8]) -> bool {
    let small = |(w, h): (u32, u32)| (bytes.len() as u64) < u64::from(w) * u64::from(h) / 50;
    let dims = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok().and_then(|r| r.into_dimensions().ok());
    if !dims.is_some_and(small) {
        return false;
    }
    let Ok(img) = image::load_from_memory(bytes) else { return false };
    let img = img.to_rgba8();
    if img.width() < 8 || img.height() < 8 {
        return false;
    }
    let sheet = *img.get_pixel(img.width() / 3, img.height() / 3);
    let same = img.pixels().filter(|p| p[3] > 200 && (0..3).all(|c| p[c].abs_diff(sheet[c]) <= 4)).count() as u64;
    same * 100 >= u64::from(img.width()) * u64::from(img.height()) * 99
}

/// Width and extension of a jpg / png of at least 16x16 with something on it, else `None`.
fn sniff(bytes: &[u8]) -> Option<(u32, &'static str)> {
    let r = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let ext = match r.format()? {
        image::ImageFormat::Jpeg => "jpg",
        image::ImageFormat::Png => "png",
        _ => return None,
    };
    let (w, h) = r.into_dimensions().ok()?;
    (w >= 16 && h >= 16 && !is_blank(bytes)).then_some((w, ext))
}

pub(crate) fn write_atomic(dest: &Path, bytes: &[u8]) -> std::io::Result<()> {
    crate::images::write_whole(dest, bytes)
}

struct Ctx<'a> {
    fetcher: &'a dyn Fetcher,
    steam_root: Option<&'a Path>,
    delay: Duration,
    offline: &'a AtomicU32,
    /// Where the small copies of pictures are.
    thumbs: &'a Path,
}

/// What came of looking for one picture.
#[derive(Default)]
struct Got {
    path: Option<PathBuf>,
    /// The CDN definitely has no better one there: to be remembered.
    misses: BTreeSet<String>,
    /// Network trouble: nothing is remembered.
    net: bool,
    /// The file was written just now.
    fresh: bool,
}

/// Removes the cached `stem` picture in every other format than `new`, so they do not sit next to each other. Only once `new` is
/// written: a full disk must not cost the picture.
fn remove_other(dir: &Path, stem: &str, new: &Path) {
    for p in ["jpg", "png"].map(|e| dir.join(format!("{stem}.{e}"))).iter().filter(|p| *p != new) {
        let _ = std::fs::remove_file(p);
    }
}

/// Removes files made by Hex and their small copies. The answer names those that were there.
fn drop_files(dir: &Path, thumbs: &Path, names: &[&str]) -> Vec<PathBuf> {
    let mut gone = Vec::new();
    for p in names.iter().map(|n| dir.join(n)).filter(|p| p.is_file()) {
        let copies = crate::images::thumbs_of(&p, thumbs);
        if std::fs::remove_file(&p).is_ok() {
            copies.iter().for_each(|c| drop(std::fs::remove_file(c)));
            gone.push(p);
        }
    }
    gone
}

/// What Hex made from the picture of this kind; the square pass and the enhancer, which come after this one, make it again.
fn made_from(kind: &str) -> &'static [&'static str] {
    match kind {
        "hero" => &[crate::enhance::AI_FILE, crate::enhance::LZ_FILE, crate::squareart::COMPOSED],
        "logo" => &[crate::squareart::COMPOSED],
        _ => &[crate::squareart::FALLBACK, crate::squareart::FITTED],
    }
}

/// Puts the picture Steam has now in the place of an older one, also when it is no larger. Without a good new one the old one stays.
/// An open window may go on showing the old picture until the next start: the path is the same, and the page may keep it for a day.
fn renew(cx: &Ctx, appid: u32, dir: &Path, k: &Kind, addresses: &[String], failed: &BTreeSet<String>, rep: &mut Report) -> Got {
    let existing = find_dest(dir, k.stem);
    let mut misses = BTreeSet::new();
    for file in addresses {
        let key = miss_key(appid, k.name, file);
        if failed.contains(&key) {
            continue;
        }
        let r = fetch_any_host(cx.fetcher, appid, file);
        std::thread::sleep(cx.delay);
        if let Err(FetchError::Net(_)) = r {
            cx.offline.fetch_add(1, Ordering::Relaxed);
            return Got { path: existing, net: true, ..Got::default() };
        }
        cx.offline.store(0, Ordering::Relaxed);
        misses.insert(key);
        let Some((bytes, (w, ext))) = r.ok().and_then(|b| sniff(&b).map(|s| (b, s))).filter(|(_, (w, _))| *w >= k.least_w) else { continue };
        let copies = existing.as_deref().map(|p| crate::images::thumbs_of(p, cx.thumbs)).unwrap_or_default();
        let dest = dir.join(format!("{}.{ext}", k.stem));
        // written before the old one goes: a full disk must not cost the picture
        if write_atomic(&dest, &bytes).is_err() {
            return Got { path: existing, net: true, ..Got::default() };
        }
        if let Some(old) = existing.filter(|p| *p != dest) {
            let _ = std::fs::remove_file(old);
        }
        copies.iter().for_each(|c| drop(std::fs::remove_file(c)));
        rep.downloaded += 1;
        rep.renewed += 1;
        if w >= k.want_w {
            misses.clear();
        }
        return Got { path: Some(dest), misses, net: false, fresh: true };
    }
    Got { path: existing, misses, ..Got::default() }
}

/// The widest picture of this kind in Steam's own cache.
fn best_local_file(steam_root: Option<&Path>, appid: u32, k: &Kind) -> Option<(u32, PathBuf)> {
    let files = local_files(steam_root, appid);
    let mut best: Option<(u32, PathBuf)> = None;
    for p in k.local.iter().filter_map(|n| files.get(*n)) {
        if let Some(w) = width_of(p).filter(|w| best.as_ref().is_none_or(|(bw, _)| w > bw)) {
            best = Some((w, p.clone()));
        }
    }
    best
}

fn do_kind(cx: &Ctx, appid: u32, dir: &Path, k: &Kind, art: Option<&LibraryArt>, failed: &BTreeSet<String>, rep: &mut Report) -> Got {
    let mut existing = find_dest(dir, k.stem);
    if existing.as_deref().is_some_and(|p| std::fs::metadata(p).is_ok_and(|m| m.len() < 1 << 16) && std::fs::read(p).is_ok_and(|b| is_blank(&b))) {
        // taken before such sheets were known, and with it goes what was made from it
        drop_files(dir, cx.thumbs, &[&format!("{}.jpg", k.stem), &format!("{}.png", k.stem)]);
        drop_files(dir, cx.thumbs, made_from(k.name));
        existing = None;
    }
    let ex_w = existing.as_deref().and_then(width_of).unwrap_or(0);
    let have = |path: PathBuf| Got { path: Some(path), ..Got::default() };
    if let Some(p) = existing.clone().filter(|_| ex_w >= k.want_w) {
        rep.cached += 1;
        return have(p);
    }
    let best_local = best_local_file(cx.steam_root, appid, k);
    let best_w = best_local.as_ref().map_or(0, |b| b.0);
    let weak = best_w.max(ex_w) < k.want_w;
    let copied = std::cell::Cell::new(false);
    let use_local = |rep: &mut Report, existing: Option<PathBuf>| -> Option<PathBuf> {
        let (w, p) = best_local.as_ref()?;
        if *w <= ex_w && existing.is_some() {
            return existing;
        }
        let next = format!("{}-new", k.stem);
        let made = cache_image(p, dir, &next, k.max).and_then(|(new, _)| {
            let d = dir.join(k.stem).with_extension(new.extension().unwrap_or_default());
            std::fs::rename(new, &d).map(|()| d)
        });
        match made {
            Ok(d) => {
                remove_other(dir, k.stem, &d);
                rep.from_local += 1;
                copied.set(true);
                Some(d)
            }
            Err(_) => {
                remove_other(dir, &next, Path::new(""));
                existing
            }
        }
    };
    if let Some((w, _)) = &best_local {
        if *w >= k.want_w {
            if let Some(d) = use_local(rep, existing.clone()) {
                return Got { fresh: copied.get(), ..have(d) };
            }
        }
    }
    let fallback = |rep: &mut Report| use_local(rep, existing.clone()).or_else(|| existing.clone());
    let has_plain = best_w.max(ex_w) >= k.plain_w;
    let mut files = k.files(art);
    files.retain(|f| !failed.contains(&miss_key(appid, k.name, f)));
    let mut misses: BTreeSet<String> = files.iter().map(|f| miss_key(appid, k.name, f)).collect();
    let mut net = false;
    for file in files.iter().filter(|f| !has_plain || f.contains("_2x")) {
        let r = fetch_any_host(cx.fetcher, appid, file);
        std::thread::sleep(cx.delay);
        match r {
            Ok(bytes) => {
                cx.offline.store(0, Ordering::Relaxed);
                let Some((w, ext)) = sniff(&bytes) else {
                    if bytes.trim_ascii_start().starts_with(b"<") {
                        // a web page where the picture should be comes from somebody else (a proxy, a hotel): not known, not missing
                        net = true;
                        misses.clear();
                        cx.offline.fetch_add(1, Ordering::Relaxed);
                        break;
                    }
                    continue;
                };
                if w <= ex_w.max(best_w) && (existing.is_some() || best_local.is_some()) {
                    continue; // not better than what we have
                }
                let dest = dir.join(format!("{}.{ext}", k.stem));
                if std::fs::create_dir_all(dir).and_then(|()| write_atomic(&dest, &bytes)).is_err() {
                    // it is there, only the disk did not take it: nothing to remember
                    net = true;
                    misses.clear();
                    break;
                }
                remove_other(dir, k.stem, &dest);
                rep.downloaded += 1;
                if w >= k.want_w {
                    misses.clear();
                }
                return Got { path: Some(dest), misses, net: false, fresh: true };
            }
            Err(FetchError::NotFound) => cx.offline.store(0, Ordering::Relaxed),
            Err(FetchError::Net(_)) => {
                net = true;
                misses.clear();
                cx.offline.fetch_add(1, Ordering::Relaxed);
                break;
            }
        }
    }
    let fb = fallback(rep);
    if fb.is_none() || weak {
        rep.low_or_missing += 1;
    }
    Got { path: fb, misses, net, fresh: copied.get() }
}

/// A Steam app with the copies that show its pictures.
struct App {
    id: u32,
    ids: Vec<String>,
    installed: bool,
    /// Last played, or when it came into the library.
    recent: i64,
    played: i64,
}

/// The apps whose pictures are wanted: what is installed first, then what was played or arrived last.
fn planned(st: &crate::Store) -> Vec<App> {
    let mut plan: BTreeMap<u32, App> = BTreeMap::new();
    let titles = steam_titles(st);
    for id in st.copy_ids() {
        let title = st.title_of(&id).unwrap_or_default();
        let Some(a) = appid_for(&id, &title, &titles) else { continue };
        let app = plan.entry(a).or_insert_with(|| App { id: a, ids: Vec::new(), installed: false, recent: 0, played: 0 });
        if let Some(g) = st.any_game(&id) {
            app.installed |= st.is_installed(&id);
            app.played = app.played.max(g.last_played.unwrap_or(0));
            app.recent = app.recent.max(app.played).max(g.added_at.unwrap_or(0));
        }
        app.ids.push(id);
    }
    let mut apps: Vec<App> = plan.into_values().filter(|a| !st.all_hidden(&a.ids)).collect();
    // a higher number is a newer game
    apps.sort_by_key(|a| std::cmp::Reverse((a.installed, a.recent, a.id)));
    apps
}

/// Where the pictures of the planned apps are: from Steam's app list, else from the store service for the apps that still need one.
/// The second value names the apps the service was asked about. Any trouble there: the plain names have to do, as they always did.
fn addresses(
    store: &SharedStore,
    fetcher: &dyn Fetcher,
    steam_root: Option<&Path>,
    covers: &Path,
    apps: &[App],
    opts: &Options,
    news: &News,
) -> (BTreeMap<u32, LibraryArt>, HashSet<u32>) {
    let mut asked = HashSet::new();
    if apps.is_empty() {
        return (BTreeMap::new(), asked);
    }
    opts.manners.wait(|| news.all());
    // a game with a composed cover keeps the plain names
    let titled: Vec<(&App, String)> = match store.lock() {
        Ok(st) => apps.iter().map(|a| (a, a.ids.first().and_then(|i| st.title_of(i)).unwrap_or_default())).collect(),
        Err(_) => return (BTreeMap::new(), asked),
    };
    let apps: Vec<&App> = titled.into_iter().filter(|(a, title)| !crate::overrides::base_cover(a.id, title)).map(|(a, _)| a).collect();
    let (mut art, mut open) = opts.manners.calm(|| {
        let art = crate::steamassets::from_app_list(steam_root, apps.iter().map(|a| a.id).collect());
        let lacks = |id: u32, k: &Kind| {
            art.get(&id).is_none_or(|a| k.known(a).is_empty())
                && find_dest(&art_dir(covers, id), k.stem).and_then(|p| width_of(&p)).unwrap_or(0) < k.want_w
                && best_local_file(steam_root, id, k).is_none_or(|(w, _)| w < k.want_w)
        };
        let open: Vec<&App> = apps.into_iter().filter(|a| KINDS.iter().any(|k| k.name != "logo" && lacks(a.id, k))).collect();
        (art, open)
    });
    let now = crate::store::now_unix();
    if let Ok(st) = store.lock() {
        open.retain(|a| st.art_failed_at(&format!("{}:assets", a.id)).is_none_or(|t| hex_core::age_secs(now, t) >= ITEMS_AFTER_SECS));
    }
    for batch in open.chunks(crate::steamassets::BATCH) {
        opts.manners.wait(|| news.all());
        let ids: Vec<u32> = store.lock().map(|st| batch.iter().filter(|a| st.may_fetch_art(&a.ids)).map(|a| a.id).collect()).unwrap_or_default();
        if ids.is_empty() {
            continue;
        }
        let r = fetcher.get_url(&crate::steamassets::items_url(&ids));
        std::thread::sleep(opts.delay);
        let Ok(body) = r else { break };
        for (id, new) in crate::steamassets::parse_items(&body, &ids) {
            crate::steamassets::fill(art.entry(id).or_default(), new);
        }
        asked.extend(ids);
    }
    (art, asked)
}

/// Screenshots fetched per weak game; few on purpose, key art is preferred anyway.
const MAX_SHOTS: usize = 2;

/// There is key art, but only a weak one, and nothing was added to it yet.
fn wants_extras<'a>(have: impl Iterator<Item = &'a hex_core::HeroArt>) -> bool {
    use crate::heroes::{is_good, KIND_BG, KIND_SHOT};
    let mut any = false;
    for h in have {
        if h.kind == KIND_BG || h.kind == KIND_SHOT || is_good(h.width, h.height) {
            return false;
        }
        any = true;
    }
    any
}

/// When a game's key art is still weak, caches the store background and the first screenshots from Steam's public `appdetails`
/// JSON as extra hero candidates. Returns `true` for a definite miss (to be remembered). Whether it saved any: `rep.downloaded`.
fn fetch_extras(cx: &Ctx, appid: u32, dir: &Path, rep: &mut Report) -> bool {
    if !wants_extras(crate::heroes::inventory(dir, None).iter()) {
        return false;
    }
    let url = format!("https://store.steampowered.com/api/appdetails?appids={appid}");
    let r = cx.fetcher.get_url(&url);
    std::thread::sleep(cx.delay);
    let body = match r {
        Ok(b) => {
            cx.offline.store(0, Ordering::Relaxed);
            b
        }
        Err(FetchError::NotFound) => return true,
        Err(FetchError::Net(_)) => {
            cx.offline.fetch_add(1, Ordering::Relaxed);
            return false;
        }
    };
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(&body) else { return true };
    let data = &v[appid.to_string()];
    if data["success"].as_bool() != Some(true) {
        return true;
    }
    let mut wanted: Vec<(String, String)> = Vec::new();
    if let Some(u) = data["data"]["background_raw"].as_str() {
        wanted.push(("art-bg".into(), u.to_string()));
    }
    if let Some(shots) = data["data"]["screenshots"].as_array() {
        for (i, s) in shots.iter().take(MAX_SHOTS).enumerate() {
            if let Some(u) = s["path_full"].as_str() {
                wanted.push((format!("art-shot-{}", i + 1), u.to_string()));
            }
        }
    }
    let mut saved = 0;
    for (stem, u) in wanted {
        if !url_allowed(&u) {
            continue;
        }
        let r = cx.fetcher.get_url(&u);
        std::thread::sleep(cx.delay);
        match r {
            Ok(bytes) => {
                let Some((_, ext)) = sniff(&bytes) else { continue };
                if std::fs::create_dir_all(dir).is_err() {
                    continue;
                }
                if write_atomic(&dir.join(format!("{stem}.{ext}")), &bytes).is_ok() {
                    rep.downloaded += 1;
                    saved += 1;
                }
            }
            Err(FetchError::NotFound) => {}
            Err(FetchError::Net(_)) => {
                cx.offline.fetch_add(1, Ordering::Relaxed);
                break;
            }
        }
    }
    saved == 0 && cx.offline.load(Ordering::Relaxed) == 0
}

/// Applies the override list to what is on disk, without network: a base-cover game (see `overrides`) gets a cover composed from
/// the store page background (else the hero) and its logo instead of the cached Steam portrait, which follows the latest update art.
/// The stale portrait is removed. Returns whether any game changed.
pub fn apply_local_overrides(store: &SharedStore) -> bool {
    struct Job {
        id: String,
        dir: PathBuf,
        scene: Option<PathBuf>,
        logo: Option<PathBuf>,
        keep: f32,
        from_bg: bool,
    }
    // gather under the lock, compose outside it so the library is not blocked by JPEG work
    let jobs: Vec<Job> = {
        let Ok(st) = store.lock() else { return false };
        let covers = st.paths().covers();
        let titles = steam_titles(&st);
        let mut jobs = Vec::new();
        for id in st.copy_ids() {
            let title = st.title_of(&id).unwrap_or_default();
            let Some(appid) = appid_for(&id, &title, &titles) else { continue };
            if !crate::overrides::base_cover(appid, &title) {
                continue;
            }
            let dir = art_dir(&covers, appid);
            let bg = dir.join("art-base-bg.jpg");
            let from_bg = bg.is_file();
            let prev = st.art(&id).cloned().unwrap_or_default();
            let hero = find_dest(&dir, "art-hero").or_else(|| prev.hero.clone());
            let logo = find_dest(&dir, "art-logo").or_else(|| prev.logo.clone());
            let keep = crate::overrides::logo_keep(appid, &title);
            let scene = if from_bg { Some(bg) } else { hero };
            jobs.push(Job { id, dir, scene, logo, keep, from_bg });
        }
        jobs
    };
    let done: Vec<(Job, PathBuf)> = jobs
        .into_iter()
        .filter_map(|j| {
            let c = crate::squareart::compose_base_cover(&j.dir, j.scene.as_deref(), j.logo.as_deref(), j.keep, j.from_bg)?;
            Some((j, c))
        })
        .collect();
    let Ok(mut st) = store.lock() else { return false };
    let mut changed = false;
    for (j, c) in done {
        let prev = st.art(&j.id).cloned().unwrap_or_default();
        if prev.cover.as_deref() == Some(c.as_path()) {
            continue;
        }
        // the Steam portrait we cached earlier is the update art this override exists to avoid
        if let Some(old) = prev.cover.as_ref().filter(|p| p.starts_with(&j.dir) && **p != c) {
            let _ = std::fs::remove_file(old);
        }
        let mut a = prev;
        a.cover = Some(c);
        st.set_art(&j.id, a);
        changed = true;
    }
    drop(st);
    if changed {
        save_unlocked(store);
    }
    changed
}

/// Saves new art; the store is locked for making the text only, not for the disk. A failed write is made up for by the next one.
pub(crate) fn save_unlocked(store: &SharedStore) {
    let save = store.lock().ok().and_then(|mut s| s.save_later(|s| s.save()).1);
    if let Some(save) = save {
        let _ = save.write();
    }
}

/// Progress callback of [`run_pass_progress`]: apps done, apps total, title just finished, network looks offline.
pub type StepFn<'a> = &'a (dyn Fn(u32, u32, Option<String>, bool) + Sync);

pub fn run_pass(store: &SharedStore, steam_root: Option<PathBuf>, fetcher: Arc<dyn Fetcher>, opts: &Options, on_change: &(dyn Fn() + Sync)) -> Report {
    run_pass_progress(store, steam_root, fetcher, opts, on_change, &|_, _, _, _| {})
}

/// Runs one pass over every Steam game (and same-title copies on other launchers). Blocks; the app uses [`spawn_pass`].
/// The first round fetches what every game needs, installed and recent games first; only then the second one looks for more backgrounds
/// for the games whose own is weak. `on_change` is called once the store has new art: at once for the first, then every few seconds and
/// at the end (see [`News`]). `on_step` is called after every app of the first round.
pub fn run_pass_progress(
    store: &SharedStore,
    steam_root: Option<PathBuf>,
    fetcher: Arc<dyn Fetcher>,
    opts: &Options,
    on_change: &(dyn Fn() + Sync),
    on_step: StepFn,
) -> Report {
    let (covers, apps): (PathBuf, Vec<App>) = {
        let Ok(st) = store.lock() else { return Report::default() };
        (st.paths().covers(), planned(&st))
    };
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let offline = AtomicU32::new(0);
    let stop = AtomicBool::new(false);
    let news = News::new(store, on_change);
    let total = Mutex::new(Report { apps: apps.len() as u32, ..Default::default() });
    let add = |rep: &Report| {
        let mut t = total.lock().unwrap_or_else(PoisonError::into_inner);
        t.cached += rep.cached;
        t.from_local += rep.from_local;
        t.downloaded += rep.downloaded;
        t.renewed += rep.renewed;
        t.low_or_missing += rep.low_or_missing;
        t.new_misses += rep.new_misses;
    };
    let thumbs = covers.with_file_name("thumbs");
    let renewals = AtomicUsize::new(MAX_RENEWED);
    // places in `apps` of the games whose background is weak
    let weak = Mutex::new(BTreeSet::new());
    let recently = |st: &crate::Store, key: &str| st.art_failed_at(key).is_some_and(|t| hex_core::age_secs(crate::store::now_unix(), t) < RETRY_AFTER_SECS);
    let steam_root_ref = steam_root.as_deref();
    let (addresses, asked) = addresses(store, fetcher.as_ref(), steam_root_ref, &covers, &apps, opts, &news);

    std::thread::scope(|sc| {
        for _ in 0..opts.workers.clamp(1, 4) {
            sc.spawn(|| loop {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(App { id: appid, ids, installed, played, .. }) = apps.get(i) else { break };
                opts.manners.wait(|| news.all());
                // hidden, or the downloads switched off, while the pass runs
                if !store.lock().is_ok_and(|st| st.may_fetch_art(ids)) {
                    done.fetch_add(1, Ordering::Relaxed);
                    continue;
                }
                let cx = Ctx { fetcher: fetcher.as_ref(), steam_root: steam_root_ref, delay: opts.delay, offline: &offline, thumbs: &thumbs };
                let dir = art_dir(&covers, *appid);
                let known = addresses.get(appid);
                let in_use = *installed || (*played > 0 && hex_core::age_secs(crate::store::now_unix(), *played) < RECENT_SECS);
                let bgbase = format!("{appid}:bgbase");
                let mut failed: BTreeSet<String> = KINDS.iter().flat_map(|k| k.files(known).into_iter().map(|f| miss_key(*appid, k.name, f))).collect();
                failed.insert(bgbase.clone());
                let mut title_of_first = None;
                if let Ok(st) = store.lock() {
                    failed.retain(|key| recently(&st, key));
                    title_of_first = ids.first().and_then(|i| st.title_of(i));
                }
                let mut rep = Report::default();
                let mut art = ArtSet::default();
                let mut misses = BTreeSet::new();
                // files that went with an older picture
                let mut gone: Vec<PathBuf> = Vec::new();
                opts.manners.calm(|| {
                    let mut net = false;
                    let before = Origins::read(&dir);
                    let mut origins = before.clone();
                    for k in &KINDS {
                        let known_at = known.map(|a| k.known(a)).unwrap_or_default();
                        let origin = origins.of(k.name);
                        let mut renewed = None;
                        let mut due = false;
                        if let (Some(now_at), Some(_)) = (known_at.first(), find_dest(&dir, k.stem)) {
                            due = match origin {
                                Some(o) => o != now_at,
                                // of a picture from before this was written down nothing is known: the plain name may be years behind
                                None => *appid == WAS_COMPOSED || (in_use && now_at.contains('/')),
                            };
                            let open = || known_at.iter().any(|f| !failed.contains(&miss_key(*appid, k.name, f)));
                            if !due {
                                *origin = Some(now_at.clone());
                            } else if open() && renewals.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1)).is_ok() {
                                renewed = Some(renew(&cx, *appid, &dir, k, known_at, &failed, &mut rep));
                            }
                        }

                        let got = renewed.unwrap_or_else(|| do_kind(&cx, *appid, &dir, k, known, &failed, &mut rep));
                        if got.fresh {
                            *origin = known_at.first().cloned();
                        }
                        // a first cover also ends the square made without one
                        if got.fresh && (due || k.name == "cover") {
                            gone.extend(drop_files(&dir, &thumbs, made_from(k.name)));
                        }
                        misses.extend(got.misses);
                        net |= got.net;
                        let path = got.path;
                        match k.name {
                            "hero" => art.hero = path,
                            "logo" => art.logo = path,
                            _ => art.cover = path,
                        }
                        if offline.load(Ordering::Relaxed) >= 6 {
                            stop.store(true, Ordering::Relaxed);
                        }
                    }
                    if origins != before {
                        origins.at = crate::store::now_unix();
                        origins.write(&dir);
                    }
                    // only now: a pass cut short asks again where the pictures are
                    if asked.contains(appid) && !net {
                        misses.insert(format!("{appid}:assets"));
                    }
                    let title_for_override = title_of_first.as_deref().unwrap_or("");
                    if crate::overrides::base_cover(*appid, title_for_override) {
                        let keep = crate::overrides::logo_keep(*appid, title_for_override);
                        let (bg, bg_miss) = base_background(&cx, *appid, &dir, failed.contains(&bgbase));
                        if bg_miss {
                            misses.insert(bgbase);
                        }
                        // no store page background: the hero is the scene, never the Steam portrait (it is the update art)
                        let from_bg = bg.is_some();
                        let scene = bg.or_else(|| art.hero.clone());
                        if let Some(c) = scene.and_then(|bg| crate::squareart::compose_base_cover(&dir, Some(&bg), art.logo.as_deref(), keep, from_bg)) {
                            art.cover = Some(c);
                        }
                    } else if *appid == WAS_COMPOSED {
                        use crate::squareart::{BASE_COVER, BASE_COVER_HERO, COMPOSED_BASE, COMPOSED_BASE_HERO};
                        if art.cover.is_some() {
                            gone.extend(drop_files(&dir, &thumbs, &[BASE_COVER, BASE_COVER_HERO, "art-base-bg.jpg", COMPOSED_BASE, COMPOSED_BASE_HERO]));
                        } else {
                            art.cover = [BASE_COVER, BASE_COVER_HERO].iter().map(|n| dir.join(n)).find(|p| p.is_file());
                        }
                    }
                });
                rep.new_misses = misses.len() as u32;
                // the files are looked at without the lock: the library must stay readable meanwhile
                let extras: Vec<Option<PathBuf>> = store.lock().map(|st| ids.iter().map(|id| st.base_hero(id)).collect()).unwrap_or_default();
                let arts: Vec<ArtSet> = extras
                    .iter()
                    .map(|extra| {
                        let mut a = art.clone();
                        crate::heroes::apply(&mut a, &dir, extra.as_deref());
                        a
                    })
                    .collect();
                if arts.first().is_some_and(|a| wants_extras(a.heroes.iter().filter(|h| h.path.starts_with(&dir)))) {
                    weak.lock().unwrap_or_else(PoisonError::into_inner).insert(i);
                }
                let mut bare = false;
                if let Ok(mut st) = store.lock() {
                    for (id, mut a) in ids.iter().zip(arts) {
                        a.square = st.art(id).and_then(|x| x.square.clone());
                        if a.square.as_ref().is_some_and(|p| gone.contains(p)) {
                            (a.square, bare) = (None, true);
                        }
                        if st.art(id) != Some(&a) {
                            st.set_art(id, a);
                            news.art();
                        }
                    }
                    if !misses.is_empty() {
                        news.note();
                    }
                    for m in &misses {
                        st.mark_art_failed(m);
                    }
                }
                if bare && opts.manners.calm(|| crate::squareart::make_again(store, ids)) {
                    news.art();
                }
                add(&rep);
                let finished = done.fetch_add(1, Ordering::Relaxed) + 1;
                on_step(finished as u32, apps.len() as u32, title_of_first.clone(), offline.load(Ordering::Relaxed) >= 3);
                news.tell();
            });
        }
    });

    // the order of `apps` again
    let weak: Vec<usize> = weak.into_inner().unwrap_or_default().into_iter().collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..opts.workers.clamp(1, 4).min(weak.len()) {
            sc.spawn(|| {
                while !stop.load(Ordering::Relaxed) {
                    let Some(App { id: appid, ids, .. }) = weak.get(next.fetch_add(1, Ordering::Relaxed)).map(|i| &apps[*i]) else { break };
                    opts.manners.wait(|| news.all());
                    let key = format!("{appid}:details");
                    if !store.lock().is_ok_and(|st| st.may_fetch_art(ids) && !recently(&st, &key)) {
                        continue;
                    }
                    let cx = Ctx { fetcher: fetcher.as_ref(), steam_root: steam_root_ref, delay: opts.delay, offline: &offline, thumbs: &thumbs };
                    let dir = art_dir(&covers, *appid);
                    let mut rep = Report::default();
                    let miss = opts.manners.calm(|| fetch_extras(&cx, *appid, &dir, &mut rep));
                    if offline.load(Ordering::Relaxed) >= 6 {
                        stop.store(true, Ordering::Relaxed);
                    }
                    if miss {
                        rep.new_misses = 1;
                        if let Ok(mut st) = store.lock() {
                            st.mark_art_failed(&key);
                        }
                        news.note();
                    }
                    if rep.downloaded > 0 {
                        show_backgrounds(store, ids, &dir, &news);
                    }
                    add(&rep);
                    news.tell();
                }
            });
        }
    });

    news.all();
    let mut r = total.into_inner().unwrap_or_default();
    r.aborted_offline = stop.load(Ordering::Relaxed);
    r.cut_short = r.aborted_offline || offline.load(Ordering::Relaxed) > 0;
    r
}

/// Puts the backgrounds in `dir` into the art of these copies.
fn show_backgrounds(store: &SharedStore, ids: &[String], dir: &Path, news: &News) {
    let Ok(copies) = store.lock().map(|st| ids.iter().map(|id| (st.art(id).cloned().unwrap_or_default(), st.base_hero(id))).collect::<Vec<_>>()) else {
        return;
    };
    // the files are looked at without the lock
    let lists: Vec<ArtSet> = copies
        .into_iter()
        .map(|(mut a, extra)| {
            crate::heroes::apply(&mut a, dir, extra.as_deref());
            a
        })
        .collect();
    let Ok(mut st) = store.lock() else { return };
    for (id, new) in ids.iter().zip(lists) {
        // the rest may have changed meanwhile, a square for one
        let mut a = st.art(id).cloned().unwrap_or_default();
        (a.hero, a.heroes) = (new.hero, new.heroes);
        if st.art(id) != Some(&a) {
            st.set_art(id, a);
            news.art();
        }
    }
}

/// The title lookup before a pass. It ends when a game starts and goes on after it: the titles still to ask for are listed anew then, without
/// those hidden meanwhile.
fn link_titles(store: &SharedStore, f: &dyn Fetcher, manners: &Manners, delay: Duration) {
    struct Polite<'a>(&'a dyn Fetcher, &'a Manners, AtomicBool);
    impl Fetcher for Polite<'_> {
        fn get(&self, host: &str, appid: u32, file: &str) -> Result<Vec<u8>, FetchError> {
            self.0.get(host, appid, file)
        }
        fn get_url(&self, url: &str) -> Result<Vec<u8>, FetchError> {
            if (self.1.playing)() {
                self.2.store(true, Ordering::Relaxed);
                return Err(FetchError::Net("a game runs".into()));
            }
            self.0.get_url(url)
        }
    }
    loop {
        manners.wait(|| {});
        // a game that never ends: the pictures go on without new links
        let polite = Polite(f, manners, AtomicBool::new(false));
        let _ = crate::artlink::auto_link_pass(store, &polite, delay);
        if !polite.2.into_inner() || *manners.turn.lock().unwrap_or_else(PoisonError::into_inner) {
            return;
        }
    }
}

/// [`spawn_pass`] with a progress callback (see [`StepFn`]).
pub fn spawn_pass_progress(
    store: SharedStore,
    steam_root: Option<PathBuf>,
    manners: Manners,
    on_change: impl Fn() + Send + Sync + 'static,
    on_step: impl Fn(u32, u32, Option<String>, bool) + Send + Sync + 'static,
) -> std::thread::JoinHandle<Report> {
    std::thread::spawn(move || {
        let Ok(f) = HttpFetcher::new() else { return Report { aborted_offline: true, cut_short: true, ..Report::default() } };
        link_titles(&store, &f, &manners, Duration::from_millis(250));
        let opts = Options { manners, ..Options::default() };
        run_pass_progress(&store, steam_root, Arc::new(f), &opts, &on_change, &on_step)
    })
}

/// [`run_pass`] on a background thread.
pub fn spawn_pass(
    store: SharedStore,
    steam_root: Option<PathBuf>,
    manners: Manners,
    on_change: impl Fn() + Send + Sync + 'static,
) -> std::thread::JoinHandle<Report> {
    std::thread::spawn(move || {
        let Ok(f) = HttpFetcher::new() else { return Report::default() };
        link_titles(&store, &f, &manners, Duration::from_millis(250));
        let opts = Options { manners, ..Options::default() };
        run_pass(&store, steam_root, Arc::new(f), &opts, &on_change)
    })
}

/// Steam folder from the detected launcher (`steam.exe` parent), for callers that have no better source.
pub fn steam_root_from(sources: &[Box<dyn hex_core::LibrarySource>]) -> Option<PathBuf> {
    let s = sources.iter().find(|s| s.id() == Source::Steam)?;
    steam_root_of(s.detect(), || hex_sources::util::unix_store_root(hex_platform::StoreId::Steam))
}

/// On Windows `steam.exe` lies in the folder with `steamapps`, `logs` and `appcache`. Elsewhere the program lives apart from it
/// (`/Applications/Steam.app`, `/usr/bin/steam`), so its place says nothing about the data.
fn steam_root_of(found: hex_core::LauncherInfo, data: impl FnOnce() -> Option<PathBuf>) -> Option<PathBuf> {
    match found.exe {
        Some(exe) if exe.file_name().is_some_and(|n| n.eq_ignore_ascii_case("steam.exe")) => exe.parent().map(Path::to_path_buf),
        _ if found.installed => data(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const APEX_APPID: u32 = 1172470;
    use crate::{Paths, Store};
    use hex_core::ScannedGame;
    use std::sync::Mutex;

    #[test]
    fn steams_folder_is_the_one_with_its_data_not_the_one_with_its_program() {
        let found = |exe: &str| hex_core::LauncherInfo { installed: true, exe: Some(exe.into()) };
        let data = || Some(PathBuf::from("/Users/x/Library/Application Support/Steam"));
        assert_eq!(steam_root_of(found("/Applications/Steam.app"), data), data());
        assert_eq!(steam_root_of(hex_core::LauncherInfo { installed: true, exe: None }, data), data(), "only the data was found");
        assert_eq!(steam_root_of(hex_core::LauncherInfo::default(), data), None);
        assert_eq!(steam_root_of(found("/games/Steam/steam.exe"), || None), Some("/games/Steam".into()));
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-test-art-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut img = image::RgbImage::from_pixel(w, h, image::Rgb([9, 9, 9]));
        // a sheet of one colour is no picture
        for (x, y) in (0..w).flat_map(|x| (0..h.div_ceil(16)).map(move |y| (x, y))) {
            img.put_pixel(x, y, image::Rgb([200, 9, 9]));
        }
        encoded(img)
    }
    fn encoded(img: image::RgbImage) -> Vec<u8> {
        let mut out = Vec::new();
        image::DynamicImage::ImageRgb8(img).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
        out
    }

    #[test]
    fn a_grey_sheet_from_steam_is_no_picture_and_one_that_was_kept_goes() {
        let mut grey = image::RgbImage::from_pixel(600, 900, image::Rgb([75, 75, 75]));
        (0..600).for_each(|x| grey.put_pixel(x, 0, image::Rgb([103, 103, 103])));
        let sheet = encoded(grey);
        assert!(is_blank(&sheet) && sniff(&sheet).is_none());
        assert!(!is_blank(&png(600, 900)) && sniff(&png(600, 900)).is_some());
        let clear = image::RgbaImage::from_pixel(600, 300, image::Rgba([0, 0, 0, 0]));
        let mut b = Vec::new();
        image::DynamicImage::ImageRgba8(clear).write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Png).unwrap();
        assert!(!is_blank(&b), "only what covers the page");

        // Battlefield 6: the sheet was kept as its logo, Steam's own cache has a small real one, the servers still send the sheet
        struct Grey(Vec<u8>);
        impl Fetcher for Grey {
            fn get(&self, _: &str, _: u32, _: &str) -> Result<Vec<u8>, FetchError> {
                Ok(self.0.clone())
            }
            fn get_url(&self, _: &str) -> Result<Vec<u8>, FetchError> {
                Err(FetchError::NotFound)
            }
        }
        let d = tmp("grey");
        let (dir, local) = (d.join("art"), d.join("steam/appcache/librarycache/7"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&local).unwrap();
        std::fs::write(dir.join("art-logo.png"), &sheet).unwrap();
        std::fs::write(dir.join(crate::squareart::COMPOSED), "made from the sheet").unwrap();
        std::fs::write(local.join("logo.png"), png(300, 450)).unwrap();
        let (f, offline, root) = (Grey(sheet), AtomicU32::new(0), d.join("steam"));
        let cx = Ctx { fetcher: &f, steam_root: Some(&root), delay: Duration::ZERO, offline: &offline, thumbs: &d };
        let k = KINDS.iter().find(|k| k.name == "logo").unwrap();
        let got = do_kind(&cx, 7, &dir, k, None, &BTreeSet::new(), &mut Report::default());
        let p = got.path.unwrap();
        assert!(got.fresh && width_of(&p) == Some(300) && !is_blank(&std::fs::read(&p).unwrap()));
        assert!(!dir.join(crate::squareart::COMPOSED).exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A logo-like PNG: stripes with transparent gaps.
    fn logo_png(w: u32, h: u32) -> Vec<u8> {
        let im = image::RgbaImage::from_fn(w, h, |x, _| if x % 2 == 0 { image::Rgba([255, 255, 255, 255]) } else { image::Rgba([0, 0, 0, 0]) });
        let mut out = Vec::new();
        image::DynamicImage::ImageRgba8(im).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
        out
    }

    struct Fake {
        files: BTreeMap<(u32, String), Vec<u8>>,
        calls: Mutex<Vec<String>>,
    }
    impl Fetcher for Fake {
        fn get(&self, host: &str, appid: u32, file: &str) -> Result<Vec<u8>, FetchError> {
            self.calls.lock().unwrap().push(format!("{host}/{appid}/{file}"));
            self.files.get(&(appid, file.to_string())).cloned().ok_or(FetchError::NotFound)
        }
    }

    #[test]
    fn appid_mapping() {
        let t: BTreeMap<String, u32> = [("apex legends".to_string(), APEX_APPID)].into();
        assert_eq!(appid_for("steam:578080", "PUBG", &t), Some(578080));
        assert_eq!(appid_for("ea:Origin.OFR.50.0001", "Apex Legends", &t), Some(APEX_APPID));
        assert_eq!(appid_for("epic:x", "APEX LEGENDS™", &t), Some(APEX_APPID));
        assert_eq!(appid_for("riot:valorant", "VALORANT", &t), None);
        assert_eq!(appid_for("epic:y", "Hades II", &t), None);
        assert_eq!(appid_for("steam:abc", "x", &t), None);
    }

    #[test]
    fn local_first_then_cdn_2x_and_misses_remembered() {
        let d = tmp("pass");
        let steam = d.join("steam");
        let lc = steam.join("appcache").join("librarycache").join("10");
        std::fs::create_dir_all(&lc).unwrap();
        // app 10: local hero already 4K -> no download; local logo small -> CDN logo_2x wins
        std::fs::write(lc.join("library_hero.jpg"), {
            let mut o = Vec::new();
            image::DynamicImage::ImageRgb8(image::RgbImage::new(3840, 1240)).write_to(&mut std::io::Cursor::new(&mut o), image::ImageFormat::Jpeg).unwrap();
            o
        })
        .unwrap();
        std::fs::write(lc.join("logo.png"), png(640, 300)).unwrap();

        let mut st = Store::open(Paths::new(d.join("data"))).unwrap();
        st.set_imported(vec![
            ScannedGame::new(Source::Steam, "10", "Ten", false),
            ScannedGame::new(Source::Steam, "20", "Twenty", false),
            ScannedGame::new(Source::Ea, "apex", "Apex Legends", false),
            ScannedGame::new(Source::Steam, "1172470", "Apex Legends", false),
            ScannedGame::new(Source::Riot, "valorant", "VALORANT", false),
        ]);
        let store: SharedStore = Arc::new(Mutex::new(st));
        let mut files = BTreeMap::new();
        files.insert((10, "logo_2x.png".to_string()), png(1280, 600));
        files.insert((10, "library_600x900_2x.jpg".to_string()), png(1200, 1800));
        files.insert((20, "library_hero_2x.jpg".to_string()), png(3840, 1240));
        files.insert((APEX_APPID, "library_hero.jpg".to_string()), png(1920, 620));
        let fake = Arc::new(Fake { files, calls: Mutex::new(vec![]) });
        let opts = Options { workers: 3, delay: Duration::ZERO, ..Options::default() };

        let rep = run_pass(&store, Some(steam.clone()), fake.clone(), &opts, &|| {});
        assert_eq!(rep.apps, 3, "steam 10, steam 20, apex; valorant untouched");
        let g10 = store.lock().unwrap().game("steam:10").unwrap();
        assert_eq!(width_of(g10.hero.as_deref().unwrap()), Some(3840));
        assert_eq!(width_of(g10.logo.as_deref().unwrap()), Some(1280));
        assert_eq!(width_of(g10.cover.as_deref().unwrap()), Some(1200));
        assert!(!fake.calls.lock().unwrap().iter().any(|c| c.contains("/10/library_hero")), "local 4K hero needs no download");
        let g20 = store.lock().unwrap().game("steam:20").unwrap();
        assert_eq!(width_of(g20.hero.as_deref().unwrap()), Some(3840));
        assert!(g20.logo.is_none() && g20.cover.is_none());
        let apex = store.lock().unwrap().game("ea:apex").unwrap();
        assert_eq!(width_of(apex.hero.as_deref().unwrap()), Some(1920), "1x hero is the fallback");
        assert!(store.lock().unwrap().game("riot:valorant").unwrap().hero.is_none());
        assert!(store.lock().unwrap().is_image_allowed(g10.hero.as_deref().unwrap()));
        assert!(rep.new_misses > 0 && rep.downloaded >= 4);

        // second pass: everything cached or remembered, no request at all except Apex's 2x-less hero (kept: 1x was taken)
        let before = fake.calls.lock().unwrap().len();
        let rep2 = run_pass(&store, Some(steam), fake.clone(), &opts, &|| {});
        assert_eq!(rep2.new_misses, 0);
        assert_eq!(fake.calls.lock().unwrap().len(), before, "failures remembered, files cached");

        // survives a reload
        let st2 = Store::open(Paths::new(d.join("data"))).unwrap();
        assert!(st2.art("steam:10").is_some() && st2.art_failed_at("20:logo").is_some());
        let _ = std::fs::remove_dir_all(&d);
    }

    const H: &str = "0123456789abcdef0123456789abcdef01234567";

    /// Picture files by app and name, answers by address. Counts what was asked for.
    #[derive(Default)]
    struct Steam {
        files: BTreeMap<(u32, String), Vec<u8>>,
        urls: BTreeMap<String, Vec<u8>>,
        /// The store service cannot be reached.
        items_down: bool,
        calls: Mutex<Vec<String>>,
    }
    impl Steam {
        fn file(mut self, appid: u32, name: &str, w: u32, h: u32) -> Self {
            self.files.insert((appid, name.to_string()), png(w, h));
            self
        }
        /// `store_items` of the service's answer.
        fn items(mut self, items: &str) -> Self {
            self.urls.insert(crate::steamassets::ITEMS_URL.into(), format!(r#"{{"response":{{"store_items":[{items}]}}}}"#).into_bytes());
            self
        }
        fn asked(&self) -> Vec<String> {
            std::mem::take(&mut *self.calls.lock().unwrap())
        }
    }
    impl Fetcher for Steam {
        fn get(&self, host: &str, appid: u32, file: &str) -> Result<Vec<u8>, FetchError> {
            assert!(HOSTS.contains(&host));
            self.calls.lock().unwrap().push(format!("{appid}/{file}"));
            self.files.get(&(appid, file.to_string())).cloned().ok_or(FetchError::NotFound)
        }
        fn get_url(&self, url: &str) -> Result<Vec<u8>, FetchError> {
            self.calls.lock().unwrap().push(url.to_string());
            if self.items_down && url.starts_with(crate::steamassets::ITEMS_URL) {
                return Err(FetchError::Net("down".into()));
            }
            self.urls.iter().find(|(u, _)| url.starts_with(u.as_str())).map(|(_, b)| b.clone()).ok_or(FetchError::NotFound)
        }
    }

    /// An item of the service's answer with cover and hero under [`H`].
    fn item(appid: u32) -> String {
        format!(
            r#"{{"appid":{appid},"visible":true,"assets":{{"asset_url_format":"steam/apps/{appid}/${{FILENAME}}?t=1","library_capsule_2x":"{H}/library_capsule_2x.jpg","library_hero_2x":"{H}/library_hero_2x.jpg"}}}}"#
        )
    }

    fn library(name: &str, ids: &[u32]) -> (PathBuf, SharedStore) {
        let d = tmp(name);
        let mut st = Store::open(Paths::new(d.join("data"))).unwrap();
        st.set_imported(ids.iter().map(|n| ScannedGame::new(Source::Steam, n.to_string(), format!("G{n}"), false)).collect());
        (d, Arc::new(Mutex::new(st)))
    }

    fn one_by_one() -> Options {
        Options { workers: 1, delay: Duration::ZERO, ..Options::default() }
    }

    #[test]
    fn new_games_are_found_where_the_service_says_and_old_ones_by_name() {
        let (d, store) = library("hashed", &[10, 20, 30]);
        // an old miss of the plain names does not stand in the way of a real address
        store.lock().unwrap().mark_art_failed("20:cover");
        store.lock().unwrap().mark_art_failed("20:hero");
        let steam = Steam::default()
            .file(20, &format!("{H}/library_capsule_2x.jpg"), 600, 900)
            .file(20, &format!("{H}/library_hero_2x.jpg"), 3840, 1240)
            .file(30, "library_600x900_2x.jpg", 600, 900)
            .items(&format!(r#"{},{{"appid":30,"visible":false}}"#, item(20)));
        let steam = Arc::new(steam);
        run_pass(&store, None, steam.clone(), &one_by_one(), &|| {});
        let has = |n: u32| store.lock().unwrap().game(&format!("steam:{n}")).map(|g| (g.cover.is_some(), g.hero.is_some())).unwrap();
        assert_eq!((has(10), has(20), has(30)), ((false, false), (true, true), (true, false)));
        let calls = steam.asked();
        assert_eq!(calls.iter().filter(|c| c.starts_with("https://api.")).count(), 1, "one request for all of them");
        assert!(!calls.contains(&"20/library_600x900.jpg".to_string()), "the plain names were a miss");
        assert!(calls.contains(&"30/library_600x900.jpg".to_string()) || calls.contains(&"30/library_600x900_2x.jpg".to_string()));
        run_pass(&store, None, steam.clone(), &one_by_one(), &|| {});
        assert_eq!(steam.asked(), Vec::<String>::new(), "nothing is asked twice");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The disk refuses the new picture (here a folder stands in its place): the old one stays, and nothing is remembered as missing.
    #[test]
    fn a_picture_that_cannot_be_saved_costs_neither_the_old_one_nor_the_next_try() {
        let (d, store) = library("full", &[20]);
        let dir = art_dir(&store.lock().unwrap().paths().covers(), 20);
        let lc = d.join("steam/appcache/librarycache/20");
        for p in [dir.join("art-hero.png/x"), dir.join("art-logo.png/x"), lc.clone()] {
            std::fs::create_dir_all(p).unwrap();
        }
        let old = image::RgbImage::new(200, 100);
        old.save(dir.join("art-hero.jpg")).unwrap();
        old.save(dir.join("art-logo.jpg")).unwrap();
        std::fs::write(lc.join("logo.png"), png(1200, 600)).unwrap();
        let steam = Arc::new(Steam::default().file(20, "library_hero_2x.jpg", 3840, 1240));
        let pass = || run_pass(&store, Some(d.join("steam")), steam.clone(), &one_by_one(), &|| {});
        pass();
        assert!(dir.join("art-hero.jpg").is_file(), "from the network");
        assert!(dir.join("art-logo.jpg").is_file(), "from Steam's own folder");
        assert!(store.lock().unwrap().art_failed_at("20:hero").is_none());
        // room again
        for n in ["art-hero.png", "art-logo.png"] {
            std::fs::remove_dir_all(dir.join(n)).unwrap();
        }
        pass();
        let names = |s: &str| ["jpg", "png"].iter().filter(|e| dir.join(format!("{s}.{e}")).is_file()).count();
        assert_eq!((names("art-hero"), names("art-logo")), (1, 1));
        assert_eq!(
            (find_dest(&dir, "art-hero").as_deref().and_then(width_of), find_dest(&dir, "art-logo").as_deref().and_then(width_of)),
            (Some(3840), Some(1200))
        );
        assert!(find_dest(&dir, "art-logo-new").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The sign-in page of a hotel, or of a proxy, in the place of every picture.
    #[test]
    fn a_web_page_is_no_missing_picture() {
        let (d, store) = library("hotel", &[20]);
        let mut steam = Steam::default();
        for f in KINDS.iter().flat_map(|k| k.remote) {
            steam.files.insert((20, f.to_string()), b"\r\n<!DOCTYPE html><title>Hotel Wi-Fi</title>".to_vec());
        }
        let rep = run_pass(&store, None, Arc::new(steam), &one_by_one(), &|| {});
        for k in ["20:cover", "20:logo", "20:hero"] {
            assert!(store.lock().unwrap().art_failed_at(k).is_none(), "{k}: asked again next time");
        }
        assert!(rep.cut_short && !rep.aborted_offline, "one game is too little to give up, and still something is missing");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn without_the_service_everything_is_as_before() {
        let (d, store) = library("items-down", &[20]);
        let steam = Arc::new(Steam { items_down: true, ..Steam::default().file(20, "library_600x900_2x.jpg", 600, 900) });
        let rep = run_pass(&store, None, steam.clone(), &one_by_one(), &|| {});
        assert!(!rep.aborted_offline && !rep.cut_short && store.lock().unwrap().game("steam:20").unwrap().cover.is_some());
        assert!(store.lock().unwrap().art_failed_at("20:assets").is_none(), "asked again next time");
        // now it answers, and the miss of the plain hero is no obstacle
        let steam = Arc::new(Steam::default().file(20, &format!("{H}/library_hero_2x.jpg"), 3840, 1240).items(&item(20)));
        run_pass(&store, None, steam, &one_by_one(), &|| {});
        assert!(store.lock().unwrap().game("steam:20").unwrap().hero.is_some());
        assert!(store.lock().unwrap().art_failed_at("20:assets").is_some());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_hidden_game_is_in_no_list() {
        let (d, store) = library("hidden-items", &[1111, 2222]);
        store.lock().unwrap().set_hidden("steam:1111", true).unwrap();
        let steam = Arc::new(Steam::default().items(&item(2222)));
        run_pass(&store, None, steam.clone(), &one_by_one(), &|| {});
        let calls = steam.asked();
        assert!(calls.iter().any(|c| c.starts_with("https://api.") && c.contains("2222")));
        assert!(!calls.iter().any(|c| c.contains("1111")), "{calls:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn installed_and_recent_games_come_first_and_extra_backgrounds_last() {
        let d = tmp("order");
        let mut st = Store::open(Paths::new(d.join("data"))).unwrap();
        let game = |n: u32, installed: bool, played: Option<i64>| {
            let mut g = ScannedGame::new(Source::Steam, n.to_string(), format!("G{n}"), installed);
            g.last_played = played;
            g
        };
        st.set_imported(vec![game(100, false, None), game(300, false, Some(1_700_000_000)), game(900, true, None), game(200, false, Some(1_600_000_000))]);
        let store: SharedStore = Arc::new(Mutex::new(st));
        let mut steam = Steam::default();
        for n in [100, 200, 300, 900] {
            steam = steam.file(n, "library_600x900_2x.jpg", 1000, 1500).file(n, "library_hero.jpg", 1920, 620);
        }
        let steam = Arc::new(steam);
        let steps = Mutex::new(Vec::new());
        run_pass_progress(&store, None, steam.clone(), &one_by_one(), &|| {}, &|done, total, _, _| steps.lock().unwrap().push((done, total)));
        let calls: Vec<String> = steam.asked().into_iter().filter(|c| !c.starts_with(crate::steamassets::ITEMS_URL)).collect();
        assert_eq!(calls[0], "900/library_600x900_2x.jpg", "the first file is a cover");
        let mut order: Vec<&str> = calls.iter().filter_map(|c| c.strip_suffix("/library_600x900_2x.jpg")).collect();
        assert_eq!(order, ["900", "300", "200", "100"]);
        order = calls.iter().filter_map(|c| c.split_once("appids=").map(|x| x.1)).collect();
        assert_eq!(order, ["900", "300", "200", "100"]);
        let first_extra = calls.iter().position(|c| c.contains("appdetails")).unwrap();
        assert!(calls[first_extra..].iter().all(|c| c.contains("appdetails")), "after the last picture: {calls:?}");
        assert_eq!(*steps.lock().unwrap(), [(1, 4), (2, 4), (3, 4), (4, 4)]);
        run_pass(&store, None, steam.clone(), &one_by_one(), &|| {});
        assert!(steam.asked().iter().all(|c| c.starts_with(crate::steamassets::ITEMS_URL)), "the misses are remembered");
        let _ = std::fs::remove_dir_all(&d);
    }

    const H2: &str = "fedcba9876543210fedcba9876543210fedcba98";

    /// A library whose games have a hero and a cover, and a Steam that can say where the pictures of all of them are.
    fn with_pictures(name: &str, ids: &[u32], played: Option<i64>) -> (PathBuf, SharedStore, PathBuf) {
        let d = tmp(name);
        let mut st = Store::open(Paths::new(d.join("data"))).unwrap();
        let game = |n: &u32| {
            let mut g = ScannedGame::new(Source::Steam, n.to_string(), format!("G{n}"), false);
            g.last_played = played;
            g
        };
        st.set_imported(ids.iter().map(game).collect());
        for n in ids {
            let dir = art_dir(&st.paths().covers(), *n);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("art-hero.png"), png(3000, 60)).unwrap();
            std::fs::write(dir.join("art-cover.png"), png(600, 20)).unwrap();
        }
        let steam = d.join("steam");
        std::fs::create_dir_all(steam.join("appcache")).unwrap();
        (d, Arc::new(Mutex::new(st)), steam)
    }

    /// Steam's app list with cover, hero and logo of these apps under `hash`.
    fn app_list(steam: &Path, ids: &[u32], hash: &str) {
        let keys = ["appinfo", "common", "library_assets_full", "library_capsule", "library_hero", "library_logo", "image2x", "english"];
        let open = |b: &mut Vec<u8>, key: u32| {
            b.push(0);
            b.extend(key.to_le_bytes());
        };
        let mut f = [0x0756_4429u32.to_le_bytes(), 1u32.to_le_bytes(), [0; 4], [0; 4]].concat();
        for id in ids {
            let mut b = vec![0u8; 60];
            (0..3).for_each(|k| open(&mut b, k));
            for (key, name) in [(3, "library_capsule_2x.jpg"), (4, "library_hero_2x.jpg"), (5, "logo_2x.png")] {
                open(&mut b, key);
                open(&mut b, 6);
                b.push(1);
                b.extend(7u32.to_le_bytes());
                b.extend(format!("{hash}/{name}\0").as_bytes());
                b.extend([8, 8]);
            }
            b.extend([8; 4]);
            f.extend(id.to_le_bytes());
            f.extend((b.len() as u32).to_le_bytes());
            f.extend(b);
        }
        f.extend([0; 4]);
        let at = (f.len() as u64).to_le_bytes();
        f[8..16].copy_from_slice(&at);
        f.extend((keys.len() as u32).to_le_bytes());
        keys.iter().for_each(|k| f.extend(format!("{k}\0").as_bytes()));
        std::fs::write(steam.join("appcache").join("appinfo.vdf"), f).unwrap();
    }

    fn year_ago() -> Option<i64> {
        Some(crate::store::now_unix() - 365 * 24 * 3600)
    }

    #[test]
    fn pictures_that_are_there_count_as_current_until_steam_has_others() {
        let (d, store, steam) = with_pictures("renew", &[7], year_ago());
        let dir = art_dir(&store.lock().unwrap().paths().covers(), 7);
        // the player's own choice is kept elsewhere and wins
        store
            .lock()
            .unwrap()
            .set_user_picture("steam:7", crate::EditField::Cover, &crate::prepare_picture(crate::EditField::Cover, &png(400, 600)).unwrap())
            .unwrap();
        let own = store.lock().unwrap().shown_games()[0].cover.clone().unwrap();
        assert!(!own.starts_with(&dir));
        for f in ["art-hero-ai.jpg", "art-hero-lz.jpg", "art-sq-c3.jpg", "art-sq-fit.jpg", "art-sq-xbox.jpg"] {
            std::fs::write(dir.join(f), png(64, 64)).unwrap();
        }
        let thumbs = store.lock().unwrap().paths().covers().with_file_name("thumbs");
        let small = crate::images::thumbnail(&dir.join("art-hero.png"), 256, None, &thumbs).unwrap().unwrap();
        store.lock().unwrap().set_art("steam:7", ArtSet { square: Some(dir.join("art-sq-c3.jpg")), ..Default::default() });
        app_list(&steam, &[7], H);
        let cdn = Arc::new(Steam::default());
        let pass = |f: &Arc<Steam>| run_pass(&store, Some(steam.clone()), f.clone(), &one_by_one(), &|| {});
        pass(&cdn);
        let calls = cdn.asked();
        assert!(!calls.iter().any(|c| c.contains("hero") || c.contains("capsule") || c.contains("600x900")), "{calls:?}");
        assert_eq!(Origins::read(&dir).hero, Some(format!("{H}/library_hero_2x.jpg")));

        // Steam names others, which are not there yet: the old ones stay
        app_list(&steam, &[7], H2);
        assert_eq!(pass(&cdn).renewed, 0);
        assert!(cdn.asked().contains(&format!("7/{H2}/library_hero_2x.jpg")));
        assert!(small.is_file() && dir.join("art-hero.png").is_file() && dir.join("art-sq-c3.jpg").is_file());
        assert_eq!(Origins::read(&dir).hero, Some(format!("{H}/library_hero_2x.jpg")));
        pass(&cdn);
        assert!(cdn.asked().is_empty(), "the miss is remembered");

        // a third address, now with pictures of the same width
        let h3 = "00000000ffffffff00000000ffffffff00000000";
        app_list(&steam, &[7], h3);
        let cdn =
            Arc::new(Steam::default().file(7, &format!("{h3}/library_hero_2x.jpg"), 3000, 100).file(7, &format!("{h3}/library_capsule_2x.jpg"), 600, 900));
        assert_eq!(pass(&cdn).renewed, 2);
        let left: Vec<bool> =
            ["art-hero-ai.jpg", "art-hero-lz.jpg", "art-sq-c3.jpg", "art-sq-fit.jpg", "art-sq-xbox.jpg"].iter().map(|f| dir.join(f).is_file()).collect();
        assert_eq!(left, [false, false, false, false, true], "what was made from the old ones is gone");
        assert!(!small.is_file());
        assert_eq!(store.lock().unwrap().art("steam:7").unwrap().square, Some(dir.join("art-sq-xbox.jpg")), "the best one left");
        assert_eq!(store.lock().unwrap().shown_games()[0].cover, Some(own.clone()));
        assert!(own.is_file());
        cdn.asked();
        assert_eq!(pass(&cdn).renewed, 0);
        assert!(cdn.asked().is_empty(), "fetched once");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_tile_does_not_lose_its_square_with_the_old_background() {
        let (d, store, steam) = with_pictures("square-again", &[7], Some(crate::store::now_unix() - 3600));
        let dir = art_dir(&store.lock().unwrap().paths().covers(), 7);
        std::fs::write(dir.join("art-logo.png"), logo_png(1200, 300)).unwrap();
        let square = dir.join(crate::squareart::COMPOSED);
        std::fs::write(&square, png(64, 64)).unwrap();
        store.lock().unwrap().set_art("steam:7", ArtSet { square: Some(square.clone()), ..Default::default() });
        app_list(&steam, &[7], H);
        let cdn = Steam::default().file(7, &format!("{H}/library_hero_2x.jpg"), 3000, 900);
        // the Steam pass alone: the square pass comes minutes later
        assert_eq!(run_pass(&store, Some(steam), Arc::new(cdn), &one_by_one(), &|| {}).renewed, 1);
        assert_eq!(store.lock().unwrap().art("steam:7").unwrap().square, Some(square.clone()));
        assert!(width_of(&square).unwrap() > 64, "made from the new background");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_few_pictures_are_renewed_in_each_pass() {
        let ids: Vec<u32> = (1..=41).collect();
        let (d, store, steam) = with_pictures("renew-many", &ids, Some(crate::store::now_unix() - 3600));
        for n in &ids {
            let _ = std::fs::remove_file(art_dir(&store.lock().unwrap().paths().covers(), *n).join("art-hero.png"));
        }
        app_list(&steam, &ids, H);
        let mut cdn = Steam::default();
        for n in &ids {
            cdn = cdn.file(*n, &format!("{H}/library_capsule_2x.jpg"), 600, 20);
        }
        let cdn = Arc::new(cdn);
        let pass = || run_pass(&store, Some(steam.clone()), cdn.clone(), &one_by_one(), &|| {});
        assert_eq!(pass().renewed, 40, "played lately: the present ones may be old");
        assert!(!cdn.asked().contains(&format!("1/{H}/library_capsule_2x.jpg")), "the last in line waits");
        assert_eq!((pass().renewed, pass().renewed), (1, 0));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_cover_composed_by_hex_gives_way_to_the_new_one() {
        use crate::squareart::{BASE_COVER, COMPOSED_BASE};
        let (d, store, steam) = with_pictures("was-composed", &[WAS_COMPOSED], None);
        let dir = art_dir(&store.lock().unwrap().paths().covers(), WAS_COMPOSED);
        std::fs::remove_file(dir.join("art-cover.png")).unwrap();
        for f in [BASE_COVER, COMPOSED_BASE, "art-base-bg.jpg"] {
            std::fs::write(dir.join(f), png(64, 64)).unwrap();
        }
        let id = format!("steam:{WAS_COMPOSED}");
        app_list(&steam, &[WAS_COMPOSED], H);
        let shown = || store.lock().unwrap().art(&id).unwrap().cover.clone().unwrap();
        run_pass(&store, Some(steam.clone()), Arc::new(Steam::default()), &one_by_one(), &|| {});
        assert_eq!(shown(), dir.join(BASE_COVER), "until there is another");
        app_list(&steam, &[WAS_COMPOSED], H2);
        let cdn = Steam::default().file(WAS_COMPOSED, &format!("{H2}/library_capsule_2x.jpg"), 600, 900);
        run_pass(&store, Some(steam), Arc::new(cdn), &one_by_one(), &|| {});
        assert_eq!(shown(), dir.join("art-cover.png"));
        assert!(![BASE_COVER, COMPOSED_BASE, "art-base-bg.jpg"].iter().any(|f| dir.join(f).exists()));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_picture_chosen_by_hand_is_found_the_same_way() {
        let steam = Steam::default().file(20, &format!("{H}/library_capsule_2x.jpg"), 600, 900).file(30, "logo.png", 640, 360).items(&item(20));
        assert!(picture_of(&steam, crate::EditField::Icon, 20, None).is_ok());
        steam.asked();
        assert!(picture_of(&steam, crate::EditField::Logo, 30, None).is_ok());
        assert!(!steam.asked().iter().any(|c| c.starts_with("https:")), "the service knows no logos");
        assert!(matches!(picture_of(&steam, crate::EditField::Hero, 40, None), Err(FetchError::NotFound)));
    }

    #[test]
    fn a_hidden_game_is_not_asked_about() {
        let d = tmp("hidden");
        let mut st = Store::open(Paths::new(d.join("data"))).unwrap();
        st.set_imported(vec![ScannedGame::new(Source::Steam, "10", "Ten", true), ScannedGame::new(Source::Steam, "20", "Twenty", true)]);
        st.set_hidden("steam:10", true).unwrap();
        let store: SharedStore = Arc::new(Mutex::new(st));
        let fake = Arc::new(Fake { files: BTreeMap::new(), calls: Mutex::new(vec![]) });
        let opts = Options { workers: 2, delay: Duration::ZERO, ..Options::default() };
        let rep = run_pass(&store, None, fake.clone(), &opts, &|| {});
        let calls = fake.calls.lock().unwrap().clone();
        assert_eq!(rep.apps, 1);
        assert!(!calls.is_empty() && calls.iter().all(|c| c.contains("/20/") || c.contains("=20")), "{calls:?}");
        assert!(store.lock().unwrap().art_failed_at("10:hero").is_none(), "not a miss: it is fetched once it is shown again");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn override_list_replaces_a_cached_update_cover_without_network() {
        let d = tmp("local-override");
        let mut st = Store::open(Paths::new(d.join("data"))).unwrap();
        let appid = crate::overrides::BASE_COVER_GAME;
        let id = format!("steam:{appid}");
        st.set_imported(vec![ScannedGame::new(Source::Steam, appid.to_string(), "Some Game", false)]);
        let covers = st.paths().covers();
        let dir = art_dir(&covers, appid);
        std::fs::create_dir_all(&dir).unwrap();
        for (n, w, h) in [("art-hero.jpg", 1920, 620), ("art-cover.jpg", 600, 900)] {
            let mut b = Vec::new();
            image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(w, h, image::Rgb([40, 60, 90])))
                .write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Jpeg)
                .unwrap();
            std::fs::write(dir.join(n), b).unwrap();
        }
        std::fs::write(dir.join("art-logo.png"), logo_png(640, 300)).unwrap();
        st.set_art(&id, ArtSet { cover: Some(dir.join("art-cover.jpg")), ..Default::default() });
        let store: SharedStore = Arc::new(Mutex::new(st));
        assert!(apply_local_overrides(&store));
        let c = store.lock().unwrap().art(&id).unwrap().cover.clone().unwrap();
        assert!(c.ends_with(crate::squareart::BASE_COVER_HERO) && image::image_dimensions(&c).unwrap() == (800, 1200));
        assert!(!dir.join("art-cover.jpg").exists(), "the stale update portrait is gone");
        assert!(!apply_local_overrides(&store), "second run changes nothing");
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn weak_hero_gets_background_and_screenshots_from_appdetails() {
        struct Details(BTreeMap<String, Vec<u8>>, Mutex<Vec<String>>);
        impl Fetcher for Details {
            fn get(&self, _: &str, appid: u32, file: &str) -> Result<Vec<u8>, FetchError> {
                if appid == 7 && file == "library_hero.jpg" {
                    Ok(png(1920, 620))
                } else {
                    Err(FetchError::NotFound)
                }
            }
            fn get_url(&self, url: &str) -> Result<Vec<u8>, FetchError> {
                if !url.starts_with(crate::steamassets::ITEMS_URL) {
                    self.1.lock().unwrap().push(url.to_string());
                }
                if !url_allowed(url) {
                    return Err(FetchError::NotFound);
                }
                self.0.get(url).cloned().ok_or(FetchError::NotFound)
            }
        }
        assert!(url_allowed("https://store.steampowered.com/api/appdetails?appids=1"));
        assert!(url_allowed("https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1/x.jpg?t=1"));
        assert!(url_allowed("https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json=1"));
        assert!(url_allowed("https://api.steampowered.com/IUserReviewsService/GetAppReviews/v1/?input_json=1"));
        assert!(!url_allowed("https://api.steampowered.com/ISteamNews/GetNewsForApp/v2/?appid=1"));
        assert!(!url_allowed("https://api.steampowered.com/IStoreBrowseService/GetItems/v1/../x"));
        assert!(!url_allowed("http://shared.akamai.steamstatic.com/x.jpg"));
        assert!(!url_allowed("https://evil.example/steamstatic.com/x.jpg"));
        assert!(!url_allowed("https://steamstatic.com.evil.example/x.jpg"));
        assert!(!url_allowed("https://store.steampowered.com@evil.example/x"));
        assert!(!url_allowed("https://evil.example\\.steamstatic.com/x"));
        assert!(!url_allowed("https://evil.example%2f.steamstatic.com/x"));
        assert!(!url_allowed("https://store.steampowered.com:444/x"));
        assert!(!url_allowed("https://ev il.steamstatic.com/x"));
        let mut m = BTreeMap::new();
        m.insert(
            "https://store.steampowered.com/api/appdetails?appids=7".to_string(),
            br#"{"7":{"success":true,"data":{"background_raw":"https://shared.akamai.steamstatic.com/a/bg.jpg?t=1","screenshots":[
              {"path_full":"https://shared.akamai.steamstatic.com/a/s1.jpg"},{"path_full":"https://evil.example/s2.jpg"},{"path_full":"https://shared.akamai.steamstatic.com/a/s3.jpg"}]}}}"#.to_vec(),
        );
        m.insert("https://shared.akamai.steamstatic.com/a/bg.jpg?t=1".to_string(), png(1438, 810));
        m.insert("https://shared.akamai.steamstatic.com/a/s1.jpg".to_string(), png(1920, 1080));
        m.insert("https://shared.akamai.steamstatic.com/a/s3.jpg".to_string(), png(1920, 1080));
        let d = tmp("extras");
        let mut st = Store::open(Paths::new(d.join("data"))).unwrap();
        st.set_imported(vec![ScannedGame::new(Source::Steam, "7", "Seven", false)]);
        let store: SharedStore = Arc::new(Mutex::new(st));
        let f = Arc::new(Details(m, Mutex::new(vec![])));
        let opts = Options { workers: 1, delay: Duration::ZERO, ..Options::default() };
        run_pass(&store, None, f.clone(), &opts, &|| {});
        let g = store.lock().unwrap().game("steam:7").unwrap();
        let kinds: Vec<_> = g.heroes.iter().map(|h| (h.kind.as_str(), h.width)).collect();
        assert_eq!(kinds, [("hero", 1920), ("background", 1438), ("screenshot", 1920)], "only the first MAX_SHOTS screenshots, evil host skipped");
        assert_eq!(g.hero.as_deref(), Some(g.heroes[0].path.as_path()));
        let n = f.1.lock().unwrap().len();
        run_pass(&store, None, f.clone(), &opts, &|| {});
        assert_eq!(f.1.lock().unwrap().len(), n, "extras are fetched once");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A game "starts" with the tenth request. The second value counts the requests.
    struct Starts(Arc<AtomicBool>, AtomicUsize);
    impl Fetcher for Starts {
        fn get(&self, _: &str, _: u32, _: &str) -> Result<Vec<u8>, FetchError> {
            if self.1.fetch_add(1, Ordering::SeqCst) == 9 {
                self.0.store(true, Ordering::SeqCst);
            }
            Err(FetchError::NotFound)
        }
    }

    fn many(name: &str) -> (PathBuf, SharedStore) {
        let d = tmp(name);
        let mut st = Store::open(Paths::new(d.join("data"))).unwrap();
        st.set_imported((1..=40).map(|n| ScannedGame::new(Source::Steam, n.to_string(), format!("G{n}"), false)).collect());
        (d, Arc::new(Mutex::new(st)))
    }

    #[test]
    fn stands_still_while_a_game_runs() {
        let (d, store) = many("still");
        let playing = Arc::new(AtomicBool::new(false));
        let fetcher = Arc::new(Starts(playing.clone(), AtomicUsize::new(0)));
        let (p2, f2, s2) = (playing.clone(), fetcher.clone(), store.clone());
        // the workers that have heard of the game: each of them asks before its next job and does nothing until it is over
        let standing = Arc::new(Mutex::new(std::collections::HashSet::new()));
        let hears = standing.clone();
        let game_runs = move || {
            let yes = p2.load(Ordering::SeqCst);
            if yes {
                hears.lock().unwrap().insert(std::thread::current().id());
            }
            yes
        };
        let manners = Manners::quick(game_runs, Duration::from_secs(600));
        let finished = Arc::new(AtomicUsize::new(0));
        let f3 = finished.clone();
        let pass = std::thread::spawn(move || {
            let step = |_: u32, _: u32, _: Option<String>, _: bool| {
                let _ = f3.fetch_add(1, Ordering::SeqCst);
            };
            run_pass_progress(&s2, None, f2, &Options { workers: 3, delay: Duration::ZERO, manners }, &|| {}, &step)
        });
        while !playing.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(1));
        }
        let at_start = finished.load(Ordering::SeqCst);
        // on a busy PC a worker may still be on its way to its last request
        while standing.lock().unwrap().len() < 3 {
            std::thread::sleep(Duration::from_millis(1));
        }
        let (held, asked) = (finished.load(Ordering::SeqCst), fetcher.1.load(Ordering::SeqCst));
        assert!(held <= at_start + 3, "at most the job each worker was at: {at_start} -> {held}");
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(fetcher.1.load(Ordering::SeqCst), asked, "no request while the game runs");
        // the disk of a busy PC takes its time
        let saved = || Store::open(Paths::new(d.join("data"))).unwrap().art_failed_at("40:hero").is_some();
        let end = std::time::Instant::now() + Duration::from_secs(20);
        while !saved() {
            assert!(std::time::Instant::now() < end, "what was found is saved before the wait");
            std::thread::sleep(Duration::from_millis(50));
        }
        playing.store(false, Ordering::SeqCst);
        assert_eq!(pass.join().unwrap().apps, 40);
        assert_eq!(finished.load(Ordering::SeqCst), 40, "goes on after the game");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_game_that_never_ends_does_not_hold_a_pass_for_ever() {
        let (d, store) = many("forever");
        let manners = Manners::quick(|| true, Duration::from_millis(50));
        let fetcher = Arc::new(Starts(Arc::default(), AtomicUsize::new(0)));
        run_pass(&store, None, fetcher.clone(), &Options { workers: 3, delay: Duration::ZERO, manners }, &|| {});
        assert!(store.lock().unwrap().art_failed_at("40:hero").is_some());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn titles_are_not_looked_up_during_a_game() {
        let (d, store) = many("titles");
        store.lock().unwrap().set_imported(vec![ScannedGame::new(Source::Hydra, "x", "Some Game", true)]);
        struct Asks(AtomicUsize);
        impl Fetcher for Asks {
            fn get(&self, _: &str, _: u32, _: &str) -> Result<Vec<u8>, FetchError> {
                Err(FetchError::NotFound)
            }
            fn get_url(&self, _: &str) -> Result<Vec<u8>, FetchError> {
                self.0.fetch_add(1, Ordering::SeqCst);
                Err(FetchError::NotFound)
            }
        }
        assert_eq!(store.lock().unwrap().needs_art_link().len(), 1);
        // the game starts between the list and the request, and ends later
        let looks = Arc::new(AtomicUsize::new(0));
        let l2 = looks.clone();
        let manners = Manners::quick(move || (1..6).contains(&l2.fetch_add(1, Ordering::SeqCst)), Duration::from_secs(600));
        let asks = Asks(AtomicUsize::new(0));
        link_titles(&store, &asks, &manners, Duration::ZERO);
        assert!(looks.load(Ordering::SeqCst) > 6 && asks.0.load(Ordering::SeqCst) > 0, "asked once the game is over");
        assert!(store.lock().unwrap().needs_art_link().is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_first_picture_is_shown_at_once_and_the_rest_together() {
        let (d, store) = many("news");
        let told = AtomicUsize::new(0);
        let on_change = || {
            let _ = told.fetch_add(1, Ordering::SeqCst);
        };
        let news = News::new(&store, &on_change);
        let find = |id: &str| {
            store.lock().unwrap().set_art(id, ArtSet { cover: Some(d.join("c.jpg")), ..Default::default() });
            news.art();
            news.tell();
        };
        let saved = |id: &str| Store::open(Paths::new(d.join("data"))).unwrap().art(id).is_some();
        news.tell();
        assert_eq!(told.load(Ordering::SeqCst), 0, "nothing new, nothing said");
        find("steam:1");
        assert_eq!((told.load(Ordering::SeqCst), saved("steam:1")), (1, false));
        for n in 2..30 {
            find(&format!("steam:{n}"));
        }
        assert_eq!(told.load(Ordering::SeqCst), 1);
        news.all();
        assert_eq!((told.load(Ordering::SeqCst), saved("steam:29")), (2, true));
        news.note();
        news.all();
        assert_eq!(told.load(Ordering::SeqCst), 2, "a miss is no picture");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn offline_ends_the_pass_without_remembering() {
        struct Down;
        impl Fetcher for Down {
            fn get(&self, _: &str, _: u32, _: &str) -> Result<Vec<u8>, FetchError> {
                Err(FetchError::Net("down".into()))
            }
        }
        let d = tmp("offline");
        let mut st = Store::open(Paths::new(d.join("data"))).unwrap();
        st.set_imported((1..=30).map(|n| ScannedGame::new(Source::Steam, n.to_string(), format!("G{n}"), false)).collect());
        let store: SharedStore = Arc::new(Mutex::new(st));
        let rep = run_pass(&store, None, Arc::new(Down), &Options { workers: 1, delay: Duration::ZERO, ..Options::default() }, &|| {});
        assert!(rep.aborted_offline);
        assert_eq!(rep.new_misses, 0);
        assert!(store.lock().unwrap().art_failed_at("1:hero").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod redirect_tests {
    use super::*;

    #[test]
    fn location_is_resolved_and_only_steam_hosts_pass() {
        assert_eq!(resolve_location("https://shared.akamai.steamstatic.com/a/b.jpg", "/c/d.jpg"), "https://shared.akamai.steamstatic.com/c/d.jpg");
        assert_eq!(resolve_location("https://x.steamstatic.com/a", "https://evil.example/x"), "https://evil.example/x");
        assert!(!url_allowed(&resolve_location("https://x.steamstatic.com/a", "//evil.example/x")));
        assert!(!url_allowed("http://cdn.steamstatic.com/x"));
    }
}
