//! Trophies: Steam achievements shown the PS5 way. The game page asks for one game (`get_trophies`), the overview screen for the
//! whole library (`trophies_overview`), and a finished play session refreshes that game and tells the UI what was earned.
//!
//! The data sources (account token, optional key, public profile XML, public rarity) are in `hex-accounts::trophies`.
//! This file keeps the identity, the disk cache (`store-cache/trophy-*.json`, per game and language), one courtesy rate gate,
//! the background scan of the library and the Tauri commands. A failure hides the block, nothing here ever shows an error
//! and no token leaves the Steam API hosts.

use crate::details::{cache_dir, read_cache, resolve_appid, safe_lang, write_cache};
use crate::extras::{http as shop_http, mark_failed, recently_failed, steam_account, Gated};
use crate::state::AppState;
use hex_accounts::http::Resp;
use hex_accounts::trophies::{self as tr, Auth, GameTrophies, Meta, Raw, Tier};
use hex_accounts::{AccError, UreqHttp};
use hex_core::Source;
use hex_shop::net::RateGate;
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::OnceLock;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

type CmdResult<T> = Result<T, String>;

pub const EVENT: &str = "trophies-changed";
/// A game page asks again after this long; a finished session asks at once.
const GAME_TTL: i64 = 6 * 3600;
/// The overview scan leaves a game alone for this long.
const SCAN_TTL: i64 = 24 * 3600;
/// Not played since the last read: it is read again after this long all the same (a trophy earned elsewhere, new shares of players).
const SCAN_REST: i64 = 30 * 86_400;
/// Nobody knows when it was played last.
const SCAN_REST_UNKNOWN: i64 = 7 * 86_400;
const META_TTL: i64 = 7 * 86_400;
const SCAN_CAP: usize = 150;
const FAIL_KEY: &str = "trophies";
/// The token was refused (private profile): the scan waits.
const REFUSED_KEY: &str = "trophies-refused";
/// A dead token is not re-read from the web profile at every page open.
const REREAD_KEY: &str = "trophies-reread";
/// The scan reads one game (two or three calls) per this long, far under the rate gate so a game page is never starved.
const SCAN_PACE: Duration = Duration::from_secs(12);

// ---- plumbing

fn steam_http() -> Option<&'static UreqHttp> {
    static H: OnceLock<Option<UreqHttp>> = OnceLock::new();
    H.get_or_init(|| UreqHttp::new(Source::Steam).ok()).as_ref()
}

/// Roughly 120 calls per 5 minutes, 400 ms apart: a whole library is read in the background over some minutes.
fn rate() -> &'static RateGate {
    static G: OnceLock<RateGate> = OnceLock::new();
    G.get_or_init(|| RateGate::new(Duration::from_millis(400), 120, Duration::from_secs(300)))
}

/// The http client behind the courtesy gate; `hit` says the gate (not Steam) refused a call.
pub(crate) struct Paced<'a> {
    pub(crate) inner: &'a dyn hex_accounts::Http,
    pub(crate) hit: AtomicBool,
    pub(crate) gate: fn() -> &'static RateGate,
}

impl hex_accounts::Http for Paced<'_> {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> hex_accounts::Result<Resp> {
        if !(self.gate)().acquire() {
            self.hit.store(true, Ordering::SeqCst);
            return Err(AccError::RateLimited);
        }
        self.inner.get(url, headers)
    }
    fn post_form(&self, url: &str, headers: &[(&str, &str)], form: &[(&str, &str)]) -> hex_accounts::Result<Resp> {
        self.inner.post_form(url, headers, form)
    }
    fn post_json(&self, url: &str, headers: &[(&str, &str)], body: &str) -> hex_accounts::Result<Resp> {
        self.inner.post_json(url, headers, body)
    }
    fn delete(&self, url: &str, headers: &[(&str, &str)]) -> hex_accounts::Result<Resp> {
        self.inner.delete(url, headers)
    }
}

/// Why a network read of one game gave nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fail {
    /// Steam / the network failed: pause Steam for a while.
    Net,
    /// Our own call cap: not Steam's fault, nothing is marked failed.
    Gate,
    /// The token was refused and the public profile has nothing: the answer is unknown, nothing is cached.
    Refused,
    /// The public page of the profile has no list Hex can read any more (Steam is moving these pages): unknown, and not an outage.
    Gone,
}

/// Set after several games in a row were [`Fail::Gone`]: the overview says so in one line.
static PUBLIC_GONE: AtomicBool = AtomicBool::new(false);
const GONE_IN_A_ROW: u32 = 3;

/// Whose trophies and how to ask for them.
#[derive(Clone)]
struct Who {
    steamid: String,
    token: Option<String>,
    key: Option<String>,
    /// The answers of this identity are final (an empty one means "no trophies", not "could not ask").
    final_answer: bool,
    /// May the network be asked (token / key / public profile)? `false`: only the Steam client's own files on this PC.
    net: bool,
}

fn id64(s: &str) -> bool {
    s.len() == 17 && s.starts_with("7656") && s.bytes().all(|b| b.is_ascii_digit())
}

/// The signed-in Steam account first (its token reads private profiles too), else the profile / key from the extras settings.
/// `interactive`: a dead token may be re-read from the store's own web profile, only while the user is looking at the screen.
fn who(app: &AppHandle, interactive: bool) -> Option<Who> {
    let state = app.state::<AppState>();
    let cfg = state.extras.data();
    let key = Some(cfg.key.clone()).filter(|k| !k.is_empty());
    let reread = interactive && !recently_failed(REREAD_KEY);
    if let Some(cred) = crate::accounts::steam_key_for_friends(app, reread) {
        if let Some(steamid) = cred.user_id.filter(|i| id64(i)) {
            let alive = cred.expires_at.is_none_or(|e| e > hex_accounts::util::now_unix() + 30);
            if reread && !alive {
                // The web profile could not give a fresh token: do not try again at every page open.
                mark_failed(REREAD_KEY);
            }
            let token = cred.access_token.filter(|_| alive);
            let final_answer = token.is_some() || key.is_some();
            return Some(Who { steamid, token, key, final_answer, net: true });
        }
    }
    let net_id = if cfg.enabled { shop_http().and_then(|h| steam_account(app, &Gated { http: h, gate: crate::extras::gate("steam") })) } else { None };
    if let Some(steamid) = net_id {
        return Some(Who { steamid, token: None, key, final_answer: true, net: true });
    }
    // No account to ask the network about: the Steam client on this PC still keeps every earned achievement of its account.
    let l = local_ctx(app, None)?;
    Some(Who { steamid: hex_accounts::steamstats::id64_of(l.account), token: None, key, final_answer: false, net: false })
}

// ---- the Steam client's own files

/// The Steam folder and the account whose stats files are read.
struct Local {
    root: PathBuf,
    account: u32,
}

/// `preferred`: the id64 of the signed-in account; the Steam user that signed in last is used when it has no files.
fn local_ctx(app: &AppHandle, preferred: Option<&str>) -> Option<Local> {
    let root = hex_store::steamart::steam_root_from(&app.state::<AppState>().sources)?;
    let account = hex_accounts::steamstats::local_account(&root, preferred)?;
    Some(Local { root, account })
}

/// What the Steam client wrote for one game, as the achievements list. `None` when there are no such files.
fn local_raw(l: &Option<Local>, appid: u32, lang: &str) -> Option<Vec<Raw>> {
    let l = l.as_ref()?;
    hex_accounts::steamstats::read_game(&l.root, l.account, appid, lang)
}

/// What is kept of a game that does not depend on the player, and whether it may be written back with today's date: a kept one that could
/// not be renewed may not. Without `http` its age does not matter.
fn kept_meta(http: Option<&dyn hex_accounts::Http>, path: Option<&Path>, appid: u32, lang: &str) -> (Meta, bool) {
    let read = |stale| path.and_then(|p| read_cache(p, META_TTL, stale)).and_then(|v| serde_json::from_value::<Meta>(v).ok());
    match (read(false), http) {
        (Some(m), _) => (m, true),
        (None, None) => (read(true).unwrap_or_default(), false),
        (None, Some(h)) => read(true).map_or((Meta::default(), true), |m| m.renewed(h, appid, lang)),
    }
}

/// Its date says when Steam was asked, so a meta that did not change is written only after it was renewed.
fn write_meta(path: Option<&Path>, before: &Option<Meta>, meta: &Meta) {
    if before.as_ref() != Some(meta) {
        if let (Some(p), Ok(j)) = (path, serde_json::to_value(meta)) {
            write_cache(p, &j);
        }
    }
}

/// The local list as trophies. The rarity comes from the cached public percentages. With `ask` a missing one is fetched
/// (one public call per game and week, no key), so a game without any account still gets its tiers.
fn local_trophies(app: &AppHandle, appid: u32, lang: &str, raws: Vec<Raw>, ask: bool) -> GameTrophies {
    let mp = meta_path(app, appid, lang);
    let paced = steam_http().filter(|_| ask && !recently_failed(FAIL_KEY)).map(|h| Paced { inner: h, hit: AtomicBool::new(false), gate: rate });
    let http = paced.as_ref().map(|p| p as &dyn hex_accounts::Http);
    let before = fresh_meta(mp.as_deref());
    let (mut meta, may_write) = kept_meta(http, mp.as_deref(), appid, lang);
    if let Some(h) = http {
        rarity(h, appid, lang, &mut meta);
        if may_write {
            write_meta(mp.as_deref(), &before, &meta);
        }
    }
    let looks = tr::by_id(&raws);
    tr::assemble(appid, "local", raws, &looks, &meta.global)
}

/// Picks between the network answer and the local one for a game. The public profile page may be partial and an old copy
/// may miss recent unlocks, which only ever grow, so the one with more earned wins and a tie keeps the network's.
fn best(net: Option<GameTrophies>, local: Option<GameTrophies>) -> Option<GameTrophies> {
    match (net, local) {
        (Some(n), Some(l)) => Some(if n.source == "public" || l.unlocked > n.unlocked || n.total == 0 { l } else { n }),
        (n, l) => n.or(l),
    }
}

/// The shares of players, when nothing kept has them.
fn rarity(http: &dyn hex_accounts::Http, appid: u32, lang: &str, meta: &mut Meta) {
    if meta.global_asked || !meta.global.is_empty() {
        return;
    }
    meta.look(http, appid, lang);
    if meta.global.is_empty() {
        if let Some(g) = tr::fetch_global(http, appid) {
            meta.global = g;
            meta.global_asked = true;
        }
    }
}

fn fresh_meta(path: Option<&Path>) -> Option<Meta> {
    serde_json::from_value(read_cache(path?, META_TTL, false)?).ok()
}

fn auth_of<'a>(w: &'a Who) -> (Auth<'a>, Option<&'a str>) {
    match (&w.token, &w.key) {
        (Some(t), k) => (Auth::Token(t), k.as_deref()),
        (None, Some(k)) => (Auth::Key(k), None),
        (None, None) => (Auth::None, None),
    }
}

fn game_path(app: &AppHandle, appid: u32, steamid: &str, lang: &str) -> Option<PathBuf> {
    Some(cache_dir(app)?.join(format!("trophy-{appid}-{steamid}-{lang}.json")))
}

fn meta_path(app: &AppHandle, appid: u32, lang: &str) -> Option<PathBuf> {
    Some(cache_dir(app)?.join(format!("trophy-meta-{appid}-{lang}.json")))
}

fn read_game(path: &Path, ttl: i64, stale: bool) -> Option<Option<GameTrophies>> {
    read_cache(path, ttl, stale).map(|v| serde_json::from_value::<Option<GameTrophies>>(v).ok().flatten())
}

/// The copy on disk whatever its age, and when Steam was asked for it; the file is read once. `None`: there is none.
fn read_with_age(path: &Path) -> Option<(Option<GameTrophies>, Option<i64>)> {
    let w: serde_json::Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let at = w.get("fetchedAt")?.as_i64()?;
    // a time in the future says nothing, as in `read_cache`
    let at = Some(at).filter(|t| *t <= hex_accounts::util::now_unix());
    Some((serde::Deserialize::deserialize(w.get("body")?).ok().flatten(), at))
}

/// Does the background scan read this game now? Only a game that was played can have new trophies, and Steam may be a day behind.
fn due(now: i64, fetched_at: Option<i64>, last_played: Option<i64>) -> bool {
    let Some(at) = fetched_at else { return true };
    match now - at {
        age if age < SCAN_TTL => false,
        age if age >= SCAN_REST => true,
        age => last_played.map_or(age >= SCAN_REST_UNKNOWN, |t| t > at - SCAN_TTL),
    }
}

/// The games of one round: the never read ones, then the last played, then the most played.
fn queue(all: Vec<(Cand, Option<i64>)>, now: i64, rescan: bool) -> Vec<Cand> {
    // a hidden game is read only when its page is opened
    let mut out: Vec<(Cand, Option<i64>)> = all.into_iter().filter(|(c, at)| !c.hidden && (rescan || due(now, *at, c.last_played))).collect();
    out.sort_by_key(|(c, at)| (at.is_some(), std::cmp::Reverse(c.last_played), std::cmp::Reverse(c.playtime)));
    out.truncate(SCAN_CAP);
    out.into_iter().map(|(c, _)| c).collect()
}

/// The network step of one game: meta from the cache or Steam, then the player's list. Writes both caches.
/// `has_local`: the Steam client's own files have this game, so "the network knows nothing" is not "no trophies".
fn fetch_net(app: &AppHandle, w: &Who, appid: u32, lang: &str, has_local: bool) -> Result<Option<GameTrophies>, Fail> {
    let (Some(h), Some(path)) = (steam_http(), game_path(app, appid, &w.steamid, lang)) else { return Err(Fail::Net) };
    let mp = meta_path(app, appid, lang);
    let (auth, key) = auth_of(w);
    let paced = Paced { inner: h, hit: AtomicBool::new(false), gate: rate };
    let before = fresh_meta(mp.as_deref());
    let (meta, may_write) = kept_meta(Some(&paced), mp.as_deref(), appid, lang);
    match tr::fetch_game(&paced, auth, key, &w.steamid, appid, lang, Some(meta)) {
        Ok(Some((g, meta))) => {
            PUBLIC_GONE.store(false, Ordering::SeqCst);
            // without the schema the hidden flags are guesses: show it now, read it again next time
            if g.source == "public" || !meta.schema.is_empty() {
                if let Ok(j) = serde_json::to_value(&g) {
                    write_cache(&path, &j);
                }
            }
            if may_write {
                write_meta(mp.as_deref(), &before, &meta);
            }
            Ok(Some(g))
        }
        Ok(None) => {
            // Beside the client's files it only says when Steam was asked, and never takes the place of a list.
            if w.final_answer && (!has_local || read_game(&path, 0, true).flatten().is_none()) {
                write_cache(&path, &serde_json::Value::Null);
            }
            Ok(None)
        }
        Err(AccError::NeedsSession) => {
            mark_failed(REFUSED_KEY);
            Err(Fail::Refused)
        }
        Err(AccError::Unsupported(_)) => Err(Fail::Gone),
        Err(_) if paced.hit.load(Ordering::SeqCst) => Err(Fail::Gate),
        Err(_) => Err(Fail::Net),
    }
}

/// One game from all sources, merged with `best`. The result is `Err` or `None` only when neither the network nor the
/// Steam client's own files know the game.
fn fetch_store(app: &AppHandle, w: &Who, appid: u32, lang: &str) -> Result<Option<GameTrophies>, Fail> {
    let local = local_ctx(app, Some(&w.steamid));
    let raws = local_raw(&local, appid, lang);
    let has_local = raws.is_some();
    // A refused token is not asked again for every game while the client's files can answer.
    let ask = w.net && !(has_local && recently_failed(REFUSED_KEY));
    let net = if ask {
        match fetch_net(app, w, appid, lang, has_local) {
            Ok(g) => g,
            Err(f) if !has_local => return Err(f),
            Err(_) => None,
        }
    } else {
        None
    };
    let local_g = raws.map(|r| local_trophies(app, appid, lang, r, w.net));
    Ok(best(net, local_g))
}

/// Cache first, else the network (unless Steam failed lately), else an old copy. The client's own files are always asked
/// because they are free and a cached "no trophies" must not hide what they know.
fn load_game(app: &AppHandle, w: &Who, appid: u32, lang: &str) -> Option<GameTrophies> {
    let path = game_path(app, appid, &w.steamid, lang)?;
    let local = || {
        let raws = local_raw(&local_ctx(app, Some(&w.steamid)), appid, lang)?;
        Some(local_trophies(app, appid, lang, raws, false))
    };
    if let Some(v) = read_game(&path, GAME_TTL, false) {
        return best(v, local());
    }
    if recently_failed(FAIL_KEY) || !w.net {
        return best(read_game(&path, 0, true).flatten(), local());
    }
    match fetch_store(app, w, appid, lang) {
        Ok(v) => v,
        Err(f) => {
            if f == Fail::Net {
                mark_failed(FAIL_KEY);
            }
            best(read_game(&path, 0, true).flatten(), local())
        }
    }
}

// ---- the overview

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Totals {
    pub ultra_rare: u32,
    pub very_rare: u32,
    pub rare: u32,
    pub common: u32,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Recent {
    pub game_id: String,
    pub game: String,
    pub name: String,
    pub icon: Option<String>,
    pub tier: Tier,
    pub rarity: Option<f32>,
    /// See `Trophy::graded`.
    pub graded: bool,
    pub at: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GameRow {
    pub game_id: String,
    pub title: String,
    pub unlocked: u32,
    pub total: u32,
    pub percent: u32,
    pub platinum: bool,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    /// Steam no longer shows this profile's lists to the public, and there is no sign-in and no key: what is shown is what is known.
    pub public_gone: bool,
    /// false: no account / profile to read trophies from (the screen explains how to get them).
    pub available: bool,
    pub scanning: bool,
    pub scan_done: u32,
    pub scan_total: u32,
    pub totals: Totals,
    pub earned: u32,
    pub platinums: u32,
    pub recent: Vec<Recent>,
    pub games: Vec<GameRow>,
}

#[derive(Debug, Clone)]
struct Cand {
    id: String,
    title: String,
    appid: u32,
    playtime: u64,
    last_played: Option<i64>,
    hidden: bool,
}

/// A game of an emulator among the others.
fn emulated(g: crate::emutrophies::EmuGame) -> Cand {
    Cand { id: g.id, title: g.title, appid: 0, playtime: 0, last_played: None, hidden: g.hidden }
}

fn aggregate(items: &[(Cand, GameTrophies)]) -> Overview {
    let mut o = Overview { available: true, ..Default::default() };
    let mut recent: Vec<Recent> = Vec::new();
    for (c, g) in items.iter().filter(|(_, g)| g.total > 0) {
        for t in g.items.iter().filter(|t| t.unlocked) {
            o.earned += 1;
            // a metal of a PlayStation game says nothing about how rare the trophy is
            match t.tier {
                _ if t.graded => {}
                Tier::UltraRare => o.totals.ultra_rare += 1,
                Tier::VeryRare => o.totals.very_rare += 1,
                Tier::Rare => o.totals.rare += 1,
                Tier::Common => o.totals.common += 1,
            }
            if let Some(at) = t.at {
                recent.push(Recent {
                    game_id: c.id.clone(),
                    game: c.title.clone(),
                    name: t.name.clone(),
                    icon: t.icon.clone(),
                    tier: t.tier,
                    rarity: t.rarity,
                    graded: t.graded,
                    at,
                });
            }
        }
        if g.platinum {
            o.platinums += 1;
        }
        o.games.push(GameRow { game_id: c.id.clone(), title: c.title.clone(), unlocked: g.unlocked, total: g.total, percent: g.percent, platinum: g.platinum });
    }
    recent.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.name.cmp(&b.name)));
    recent.truncate(12);
    o.recent = recent;
    o.games.sort_by(|a, b| b.percent.cmp(&a.percent).then(b.total.cmp(&a.total)).then_with(|| a.title.cmp(&b.title)));
    o.games.truncate(120);
    o
}

/// Library games that have a Steam appid, most played first, one per appid. A game never played is left out unless the
/// Steam client has stats for it (`with_stats`), which happens when it was played elsewhere.
fn candidates(app: &AppHandle, with_stats: &HashSet<u32>) -> Vec<Cand> {
    let games = {
        let state = app.state::<AppState>();
        let Ok(st) = state.store.lock() else { return Vec::new() };
        st.shown_games()
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for g in games {
        let Some(appid) = resolve_appid(app, g.id.as_str()) else { continue };
        if g.playtime_secs < 60 && !with_stats.contains(&appid) {
            continue;
        }
        if seen.insert(appid) {
            out.push(Cand { id: g.id, title: g.title, appid, playtime: g.playtime_secs, last_played: g.last_played, hidden: g.hidden });
        }
    }
    out.sort_by_key(|g| std::cmp::Reverse(g.playtime));
    out
}

static LANG: std::sync::Mutex<&str> = std::sync::Mutex::new("russian");

/// The language the UI asked in last: the one a finished session refreshes.
fn last_lang() -> &'static str {
    *LANG.lock().unwrap_or_else(|e| e.into_inner())
}

fn remember_lang(l: &'static str) {
    *LANG.lock().unwrap_or_else(|e| e.into_inner()) = l;
}

static SCANNING: AtomicBool = AtomicBool::new(false);
static SCAN_DONE: AtomicU32 = AtomicU32::new(0);
static SCAN_TOTAL: AtomicU32 = AtomicU32::new(0);

pub(crate) fn emit(app: &AppHandle, payload: serde_json::Value) {
    let _ = app.emit(EVENT, payload);
}

/// Reads the games in `todo` one by one, slowly, and tells the UI after each. Stops when Steam is down or our rate cap is hit.
fn start_scan(app: &AppHandle, lang: &'static str, todo: Vec<Cand>) {
    if todo.is_empty() || SCANNING.swap(true, Ordering::SeqCst) {
        return;
    }
    SCAN_DONE.store(0, Ordering::SeqCst);
    SCAN_TOTAL.store(todo.len() as u32, Ordering::SeqCst);
    let app = app.clone();
    std::thread::spawn(move || {
        // Clears the flag even if a fetch panics, a stuck flag would stop every later scan.
        struct Done;
        impl Drop for Done {
            fn drop(&mut self) {
                SCANNING.store(false, Ordering::SeqCst);
            }
        }
        let _done = Done;
        let mut started = false;
        let mut gone = 0;
        for c in todo {
            // nobody looks at the numbers during a game: the scan goes on after it
            while crate::downloads::game_running(&app) {
                std::thread::sleep(SCAN_PACE);
            }
            if recently_failed(FAIL_KEY) {
                break;
            }
            let Some(w) = who(&app, false) else { break };
            // A refused token cannot read a game the Steam client has no files for: skip it.
            let has_local = local_raw(&local_ctx(&app, Some(&w.steamid)), c.appid, lang).is_some();
            if recently_failed(REFUSED_KEY) && !has_local {
                continue;
            }
            if app.state::<AppState>().store.lock().map_or(true, |s| s.all_hidden(std::slice::from_ref(&c.id))) {
                continue; // hidden while the scan runs
            }
            if started {
                std::thread::sleep(SCAN_PACE);
            }
            started = true;
            match fetch_store(&app, &w, c.appid, lang) {
                Ok(_) => gone = 0,
                // this game, or all of them? A few more tell
                Err(Fail::Gone) => {
                    gone += 1;
                    if gone >= GONE_IN_A_ROW {
                        PUBLIC_GONE.store(true, Ordering::SeqCst);
                        break;
                    }
                }
                // Steam is down: pause it. Our own cap or a refused token: just stop, the next visit goes on.
                Err(Fail::Net) => {
                    mark_failed(FAIL_KEY);
                    break;
                }
                Err(Fail::Gate | Fail::Refused) => break,
            }
            SCAN_DONE.fetch_add(1, Ordering::SeqCst);
            emit(&app, serde_json::json!({ "scan": true }));
        }
        SCANNING.store(false, Ordering::SeqCst);
        emit(&app, serde_json::json!({ "scan": false }));
    });
}

fn overview_blocking(app: &AppHandle, lang: &str, mode: &str) -> Overview {
    let lang = safe_lang(lang);
    remember_lang(lang);
    let mut have: Vec<(Cand, GameTrophies)> = crate::emutrophies::all_on_disk(app, lang).into_iter().map(|(g, t)| (emulated(g), t)).collect();
    if mode != "view" {
        crate::emutrophies::scan(app);
    }
    let Some(w) = who(app, mode != "view") else {
        return if have.is_empty() { Overview::default() } else { aggregate(&have) };
    };
    // The Steam client's own files are instant, so the screen has numbers before the slow network scan has read anything.
    let local = local_ctx(app, Some(&w.steamid));
    let with_stats: HashSet<u32> = local.as_ref().map(|l| hex_accounts::steamstats::local_appids(&l.root, l.account).into_iter().collect()).unwrap_or_default();
    let cands = candidates(app, &with_stats);
    let mut todo = Vec::new();
    for c in cands {
        let path = game_path(app, c.appid, &w.steamid, lang);
        let (cached, at) = path.as_ref().and_then(|p| read_with_age(p)).unwrap_or_default();
        let from_files = local_raw(&local, c.appid, lang).map(|r| local_trophies(app, c.appid, lang, r, false));
        if let Some(g) = best(cached, from_files) {
            have.push((c.clone(), g));
        }
        if w.net {
            todo.push((c, at));
        }
    }
    let todo = queue(todo, hex_accounts::util::now_unix(), mode == "rescan");
    if mode != "view" {
        if mode == "rescan" {
            crate::extras::forget_failed(FAIL_KEY);
            crate::extras::forget_failed(REFUSED_KEY);
        }
        start_scan(app, lang, todo);
    }
    let mut o = aggregate(&have);
    o.public_gone = PUBLIC_GONE.load(Ordering::SeqCst) && w.token.is_none() && w.key.is_none();
    o.scanning = SCANNING.load(Ordering::SeqCst);
    o.scan_done = SCAN_DONE.load(Ordering::SeqCst);
    o.scan_total = SCAN_TOTAL.load(Ordering::SeqCst);
    o
}

/// One earned trophy whose date is known (yearreview.rs).
#[derive(Debug, Clone, PartialEq)]
pub struct Earned {
    pub at: i64,
    pub name: String,
    pub game_id: String,
    pub game: String,
    pub rarity: Option<f32>,
}

/// Every dated trophy that is on the disk already, hidden games left out. Never asks the network for one.
pub fn earned_on_disk(app: &AppHandle, lang: &str) -> Vec<Earned> {
    let lang = safe_lang(lang);
    let mut out = Vec::new();
    let mut take = |c: &Cand, g: GameTrophies| {
        for t in g.items.into_iter().filter(|t| t.unlocked) {
            if let Some(at) = t.at {
                out.push(Earned { at, name: t.name, game_id: c.id.clone(), game: c.title.clone(), rarity: t.rarity });
            }
        }
    };
    for (g, t) in crate::emutrophies::all_on_disk(app, lang).into_iter().filter(|(g, _)| !g.hidden) {
        take(&emulated(g), t);
    }
    let Some(w) = who(app, false) else { return out };
    let local = local_ctx(app, Some(&w.steamid));
    let with_stats: HashSet<u32> = local.as_ref().map(|l| hex_accounts::steamstats::local_appids(&l.root, l.account).into_iter().collect()).unwrap_or_default();
    for c in candidates(app, &with_stats).into_iter().filter(|c| !c.hidden) {
        let cached = game_path(app, c.appid, &w.steamid, lang).and_then(|p| read_game(&p, 0, true)).flatten();
        let from_files = local_raw(&local, c.appid, lang).map(|r| local_trophies(app, c.appid, lang, r, false));
        if let Some(g) = best(cached, from_files) {
            take(&c, g);
        }
    }
    out
}

/// What is on the disk about one game. Never asks the network.
pub fn of_game_on_disk(app: &AppHandle, id: &str) -> Option<GameTrophies> {
    let lang = last_lang();
    if hex_store::group::own_tile(id) {
        return crate::emutrophies::of_game_on_disk(app, id, lang);
    }
    let (appid, w) = (resolve_appid(app, id)?, who(app, false)?);
    let cached = game_path(app, appid, &w.steamid, lang).and_then(|p| read_game(&p, 0, true)).flatten();
    let from_files = local_raw(&local_ctx(app, Some(&w.steamid)), appid, lang).map(|r| local_trophies(app, appid, lang, r, false));
    best(cached, from_files)
}

// ---- after a game

/// Names of the trophies that are unlocked in `new` and were not in `old`. Nothing when there was no earlier copy (first read).
fn gained(old: Option<&GameTrophies>, new: &GameTrophies) -> Vec<String> {
    let Some(old) = old else { return Vec::new() };
    let had: HashSet<&str> = old.items.iter().filter(|t| t.unlocked).map(|t| t.id.as_str()).collect();
    new.items.iter().filter(|t| t.unlocked && !had.contains(t.id.as_str())).map(|t| t.name.clone()).collect()
}

fn tell(app: &AppHandle, game_id: &str, names: &[String]) {
    let title = app.state::<AppState>().store.lock().ok().and_then(|s| s.shown_title(game_id)).unwrap_or_default();
    emit(app, serde_json::json!({ "gameId": game_id, "title": title, "gained": names.iter().take(3).collect::<Vec<_>>(), "count": names.len() }));
}

/// A play session ended: Steam syncs the unlocks a little later, so wait, then read this game again and tell the UI what is new.
pub fn on_session_end(app: &AppHandle, game_id: &str) {
    let (app, game_id) = (app.clone(), game_id.to_string());
    std::thread::spawn(move || {
        if app.state::<AppState>().store.lock().map_or(true, |s| s.all_hidden(std::slice::from_ref(&game_id))) {
            return;
        }
        if hex_store::group::own_tile(&game_id) {
            // RPCS3 writes at once, the site needs a moment
            let old = crate::emutrophies::last_seen(&app, &game_id);
            std::thread::sleep(Duration::from_secs(6));
            if let Some(new) = crate::emutrophies::of_game(&app, &game_id, last_lang(), true) {
                tell(&app, &game_id, &gained(old.as_ref(), &new));
            }
            return;
        }
        let Some(appid) = resolve_appid(&app, &game_id) else { return };
        std::thread::sleep(Duration::from_secs(12));
        let Some(w) = who(&app, false) else { return };
        let lang = last_lang();
        let Some(path) = game_path(&app, appid, &w.steamid, lang) else { return };
        let old = read_game(&path, 0, true).flatten();
        match fetch_store(&app, &w, appid, lang) {
            Ok(new) => {
                let names = new.as_ref().map(|n| gained(old.as_ref(), n)).unwrap_or_default();
                tell(&app, &game_id, &names);
            }
            Err(Fail::Net) => mark_failed(FAIL_KEY),
            Err(_) => {}
        }
    });
}

// ---- commands

#[tauri::command]
pub async fn get_trophies(app: AppHandle, id: String, lang: String) -> CmdResult<Option<GameTrophies>> {
    tauri::async_runtime::spawn_blocking(move || {
        remember_lang(safe_lang(&lang));
        if hex_store::group::own_tile(&id) {
            return crate::emutrophies::of_game(&app, &id, &lang, false);
        }
        let appid = resolve_appid(&app, &id)?;
        let w = who(&app, true)?;
        load_game(&app, &w, appid, safe_lang(&lang))
    })
    .await
    .map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
pub struct TrophyText {
    name: String,
    desc: String,
}

/// What a hidden trophy is, for a player who asked: `get_trophies` keeps it back. Only from the disk; `null`: nothing here has a name for it.
#[tauri::command]
pub async fn show_trophy(app: AppHandle, id: String, trophy: String, lang: String) -> CmdResult<Option<TrophyText>> {
    tauri::async_runtime::spawn_blocking(move || {
        let lang = safe_lang(&lang);
        let text = if hex_store::group::own_tile(&id) {
            crate::emutrophies::text_of(&app, &id, &trophy, lang)
        } else {
            let appid = resolve_appid(&app, &id)?;
            let (mut meta, _) = kept_meta(None, meta_path(&app, appid, lang).as_deref(), appid, lang);
            meta.schema.remove(&trophy).map(|s| (s.name, s.desc)).filter(|x| !x.0.is_empty()).or_else(|| {
                let l = local_ctx(&app, who(&app, false).map(|w| w.steamid).as_deref());
                local_raw(&l, appid, lang)?.into_iter().find(|r| r.id == trophy).map(|r| (r.name, r.desc))
            })
        };
        text.filter(|x| !x.0.is_empty()).map(|(name, desc)| TrophyText { name, desc })
    })
    .await
    .map_err(|e| e.to_string())
}

/// The trophies the user marked in this game, at most five.
#[tauri::command(async)]
pub fn get_trophy_pins(state: tauri::State<'_, AppState>, id: String) -> CmdResult<Vec<String>> {
    state.store.lock().map_err(|e| e.to_string())?.trophy_pins(&id).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn set_trophy_pins(state: tauri::State<'_, AppState>, id: String, pins: Vec<String>) -> CmdResult<()> {
    state.store.lock().map_err(|e| e.to_string())?.set_trophy_pins(&id, &pins).map_err(|e| e.to_string())
}

/// `mode`: "view" = only what is on the disk, "scan" = also read the games that were never read or were played since, "rescan" = all.
#[tauri::command]
pub async fn trophies_overview(app: AppHandle, lang: String, mode: String) -> CmdResult<Overview> {
    tauri::async_runtime::spawn_blocking(move || overview_blocking(&app, &lang, &mode)).await.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_accounts::trophies::{assemble, Raw};
    use std::collections::HashMap;

    fn game(appid: u32, rows: &[(&str, bool, Option<i64>, f32)]) -> GameTrophies {
        let player = rows.iter().map(|(id, u, at, _)| Raw { id: id.to_string(), name: id.to_string(), unlocked: *u, at: *at, ..Default::default() }).collect();
        let global: HashMap<String, f32> = rows.iter().map(|(id, _, _, p)| (id.to_string(), *p)).collect();
        assemble(appid, "token", player, &HashMap::new(), &global)
    }

    fn cand(id: &str, title: &str, appid: u32) -> Cand {
        Cand { id: id.into(), title: title.into(), appid, playtime: 100, last_played: None, hidden: false }
    }

    #[test]
    fn the_scan_reads_only_what_may_have_changed() {
        const DAY: i64 = 86_400;
        let now = 1_000 * DAY;
        for (what, at, played, want) in [
            ("never read", None, Some(1), true),
            ("read today, played since", Some(now - DAY + 1), Some(now), false),
            ("a day old, played since", Some(now - DAY), Some(now - 60), true),
            ("a day old, played the day before the read", Some(now - 2 * DAY), Some(now - 3 * DAY + 1), true),
            ("a day old, not played since", Some(now - 2 * DAY), Some(now - 3 * DAY), false),
            ("nearly a month", Some(now - 30 * DAY + 1), Some(1), false),
            ("a month", Some(now - 30 * DAY), Some(1), true),
            ("no date, six days", Some(now - 7 * DAY + 1), None, false),
            ("no date, a week", Some(now - 7 * DAY), None, true),
        ] {
            assert_eq!(due(now, at, played), want, "{what}");
        }
        let lib = |n: u32| -> Vec<(Cand, Option<i64>)> {
            let played = |i| if i == 5 || i == 9 { now - i64::from(i) } else { now - 100 * DAY };
            (0..n).map(|i| (Cand { last_played: Some(played(i)), ..cand(&format!("steam:{i}"), "G", i) }, Some(now - 2 * DAY))).collect()
        };
        let ids = |v: Vec<Cand>| v.into_iter().map(|c| c.appid).collect::<Vec<_>>();
        assert_eq!(ids(queue(lib(200), now, false)), [5, 9], "two of two hundred were played");
        assert_eq!(queue(lib(100), now, true).len(), 100);
        assert_eq!(queue(lib(200), now, true).len(), SCAN_CAP);
        let mut mixed = lib(10);
        mixed[7].1 = None;
        mixed[5].0.hidden = true;
        assert_eq!(ids(queue(mixed.clone(), now, false)), [7, 9], "never read first, a hidden one not at all");
        assert!(!ids(queue(mixed, now, true)).contains(&5));
    }

    #[test]
    fn a_kept_meta_keeps_its_date_until_steam_was_asked() {
        let dir = std::env::temp_dir().join(format!("hex-trophy-meta-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("trophy-meta-1.json");
        let meta = Meta { global: [("a".to_string(), 5.0)].into(), global_asked: true, ..Default::default() };
        let put = |ago: i64| {
            std::fs::write(&p, serde_json::json!({ "fetchedAt": hex_accounts::util::now_unix() - ago, "body": meta }).to_string()).unwrap();
        };
        let at = || serde_json::from_slice::<serde_json::Value>(&std::fs::read(&p).unwrap()).unwrap()["fetchedAt"].as_i64().unwrap();
        put(META_TTL - 100);
        let old = at();
        write_meta(Some(&p), &fresh_meta(Some(&p)), &meta);
        assert_eq!(at(), old, "nothing new: the week goes on");
        put(META_TTL + 100);
        assert_eq!(kept_meta(None, Some(&p), 1, "english"), (meta.clone(), false), "an old share is better than none");
        write_meta(Some(&p), &fresh_meta(Some(&p)), &meta);
        assert!(at() > old);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn one_read_tells_the_copy_and_its_age() {
        let dir = std::env::temp_dir().join(format!("hex-trophy-age-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("trophy-1.json");
        let put = |ago: i64, body: serde_json::Value| {
            std::fs::write(&p, serde_json::json!({ "fetchedAt": hex_accounts::util::now_unix() - ago, "body": body }).to_string()).unwrap();
        };
        // the same answers as two reads through `read_game`
        let check = |what: &str, want: Option<(bool, bool)>| {
            let young = |t: i64| hex_accounts::util::now_unix() - t < 100;
            let got = read_with_age(&p).map(|(g, at)| (g.is_some(), at.is_some_and(young)));
            assert_eq!(got, want, "{what}");
            assert_eq!(got.is_some_and(|g| g.1), read_game(&p, 100, false).is_some(), "{what}");
            assert_eq!(got.is_some_and(|g| g.0), read_game(&p, 0, true).flatten().is_some(), "{what}");
        };
        check("no file", None);
        let g = serde_json::to_value(game(1, &[("a", true, Some(100), 2.0)])).unwrap();
        put(10, g.clone());
        check("young", Some((true, true)));
        put(500, g.clone());
        check("old, still shown", Some((true, false)));
        put(-500, g);
        check("from the future", Some((true, false)));
        put(10, serde_json::Value::Null);
        check("known to have none", Some((false, true)));
        std::fs::write(&p, "{\"fetchedAt\":").unwrap();
        check("cut off", None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn totals_recent_and_completion_order() {
        let a = game(1, &[("a1", true, Some(100), 2.0), ("a2", true, Some(300), 10.0), ("a3", false, None, 30.0)]);
        let b = game(2, &[("b1", true, Some(200), 70.0), ("b2", true, Some(250), 20.0)]);
        let c = game(3, &[("c1", false, None, 90.0)]);
        let o = aggregate(&[(cand("steam:1", "Alpha", 1), a), (cand("steam:2", "Beta", 2), b), (cand("steam:3", "Gamma", 3), c)]);
        assert_eq!((o.totals.ultra_rare, o.totals.very_rare, o.totals.rare, o.totals.common), (1, 1, 1, 1));
        assert_eq!((o.earned, o.platinums), (4, 1));
        assert_eq!(o.recent.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["a2", "b2", "b1", "a1"]);
        assert_eq!(o.games.iter().map(|g| g.title.as_str()).collect::<Vec<_>>(), ["Beta", "Alpha", "Gamma"]);
        assert!(o.games[0].platinum && !o.games[1].platinum);
        assert_eq!(o.games[1].percent, 66);
    }

    #[test]
    fn recent_is_capped_and_empty_games_are_skipped() {
        let rows: Vec<(String, bool, Option<i64>, f32)> = (0..30).map(|i| (format!("t{i}"), true, Some(1000 + i as i64), 60.0)).collect();
        let r: Vec<(&str, bool, Option<i64>, f32)> = rows.iter().map(|(a, b, c, d)| (a.as_str(), *b, *c, *d)).collect();
        let o = aggregate(&[(cand("steam:1", "A", 1), game(1, &r)), (cand("steam:2", "Empty", 2), game(2, &[]))]);
        assert_eq!(o.recent.len(), 12);
        assert_eq!(o.recent[0].name, "t29");
        assert_eq!(o.games.len(), 1);
        assert_eq!(aggregate(&[]), Overview { available: true, ..Default::default() });
    }

    #[test]
    fn gained_names_only_with_an_earlier_copy() {
        let old = game(1, &[("a", true, Some(1), 50.0), ("b", false, None, 50.0)]);
        let new = game(1, &[("a", true, Some(1), 50.0), ("b", true, Some(9), 50.0)]);
        assert_eq!(gained(Some(&old), &new), ["b"]);
        assert!(gained(None, &new).is_empty(), "the first read must not toast every old trophy");
        assert!(gained(Some(&new), &new).is_empty());
    }

    #[test]
    fn a_metal_of_the_game_counts_as_earned_but_not_as_rare() {
        let mut ps3 = game(0, &[("p", true, Some(5), 1.0), ("b", true, Some(4), 80.0)]);
        ps3.items.iter_mut().for_each(|t| t.graded = true);
        let o = aggregate(&[(cand("emulators:ps3.x", "Game", 0), ps3), (cand("steam:1", "A", 1), game(1, &[("a", true, None, 60.0)]))]);
        assert_eq!((o.earned, o.platinums, o.totals), (3, 2, Totals { common: 1, ..Default::default() }));
        assert!(o.recent.iter().all(|r| r.graded));
    }

    #[test]
    fn identity_ids_are_checked() {
        assert!(id64("76561198000000001"));
        assert!(!id64("1234"));
        assert!(!id64("7656119800000000x"));
    }
}
