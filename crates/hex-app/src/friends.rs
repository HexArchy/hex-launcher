//! Friends panel backend: one merged list from the accounts the user already signed in with (Steam, Epic) and the optional
//! Xbox sign-in. Writing, inviting and joining: `social`. Everything stays on this PC (`friends.json` holds switches and manual links, `friends-cache.json`
//! the last answer).
//!
//! Merging, parsing and the fetch of each platform live in `hex-accounts::friends` and `hex-accounts::xbox`. This file keeps
//! the state, the rate gate, the schedule and the Tauri commands. Contract: docs/ARCHITECTURE.md ("Friends").

use crate::state::AppState;
use hex_accounts::friends::{self as fr, Friend, Person, Presence, PLATFORMS};
use hex_accounts::{AccError, Credential, UreqHttp};
use hex_core::{LaunchCmd, Source};
use hex_store::persist;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

type CmdResult<T> = Result<T, String>;

pub const EVENT: &str = "friends-changed";
/// One request series per platform at most this often, whoever asks (panel, timer, repeated Enter).
const MIN_GAP: Duration = Duration::from_secs(45);
const BACKGROUND_EVERY: Duration = Duration::from_secs(10 * 60);
/// Who is online and what they play is shown as true for this long after a platform said so (seconds): two rounds of the background check.
const FRESH_FOR: i64 = 20 * 60;
/// Back on the screen, Hex asks again when the last answer is older (seconds).
const NUDGE_AFTER: i64 = 2 * 60;
/// A Steam sign-in that ran out is read again from Steam's own web profile in the background, at most this often.
const REREAD_EVERY: Duration = Duration::from_secs(12 * 3600);
const SIGNIN_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const XBOX_LABEL: &str = "xbox-signin";

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct CfgData {
    /// Off until the user switches it on (wizard step or Settings).
    enabled: bool,
    /// Platforms the user switched off (everything else is on).
    off: Vec<String>,
    /// Manual links: groups of account keys that are one person.
    links: Vec<Vec<String>>,
    /// Accounts that must never be joined to another one by name.
    apart: Vec<String>,
    social: Social,
}

impl CfgData {
    /// The master switch; true: it was off until now. Off also ends the consent to invitations: it is given with the switch
    /// (`invites`), where the page said so.
    fn switch(&mut self, on: bool, invites: bool) -> bool {
        self.social.on = on && (invites || self.social.on);
        self.social.announce &= self.social.on;
        let was = std::mem::replace(&mut self.enabled, on);
        on && !was
    }
}

/// Invitations and joining. `on` is agreed to where the user switches friends on: the page says there what Steam is asked. Friends that
/// came on by a sign-in or in an older Hex are asked with the first invitation.
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Social {
    pub on: bool,
    /// A card when a friend can be joined. Its own switch in Settings: nothing shows itself without being asked.
    pub announce: bool,
    /// Account keys without a card.
    pub muted: Vec<String>,
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PlatStatus {
    /// ok | expired | network | rate | error | xbox-no-account | xbox-child | xbox-denied
    pub state: String,
    /// The last try.
    pub at: i64,
    /// The last answer; 0 in a file of an older Hex.
    pub good: i64,
    /// local = names from the Steam client's own file (no status); noPresence = the platform gives no status over plain REST.
    pub note: Option<String>,
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Cache {
    friends: Vec<Friend>,
    status: BTreeMap<String, PlatStatus>,
    at: i64,
}

/// The turn, when nobody has it now. One that ended in a panic is over too: it must not stop every later one.
pub(crate) fn free(turn: &Mutex<()>) -> Option<std::sync::MutexGuard<'_, ()>> {
    match turn.try_lock() {
        Ok(g) => Some(g),
        Err(std::sync::TryLockError::Poisoned(g)) => Some(g.into_inner()),
        Err(std::sync::TryLockError::WouldBlock) => None,
    }
}

/// May the status of this platform's friends still be shown? A failure does not renew it, and a time in the future (the clock was set back) is old.
fn is_fresh(c: &Cache, p: &str) -> bool {
    let Some(s) = c.status.get(p) else { return false };
    let good = if s.good == 0 && s.state == "ok" { s.at } else { s.good };
    (0..FRESH_FOR).contains(&(now() - good))
}

pub struct Friends {
    dir: PathBuf,
    cfg: Mutex<CfgData>,
    cache: Mutex<Cache>,
    last: Mutex<BTreeMap<String, Instant>>,
    run: Mutex<()>,
    /// The last numbers of `lobby_note`.
    lobbies: Mutex<(usize, usize)>,
    /// When the background last opened Steam's web profile.
    reread: Mutex<Option<Instant>>,
    xsts: Mutex<Option<hex_accounts::xbox::Xsts>>,
    /// Game title (normalised) -> Steam appid, found by a public store search so a game of another platform gets art (0 = none).
    art: Mutex<BTreeMap<String, u32>>,
    /// Does the user's optional Web API key see the Steam friend list? (when it was asked, hash of the key, answer)
    key_probe: Mutex<Option<(Instant, u64, bool)>>,
    key_probing: AtomicBool,
    art_busy: AtomicBool,
    /// Titles the store search did not match (this run only): asked again after a few hours, never stored as "none" on disk.
    art_miss: Mutex<BTreeMap<String, Instant>>,
    xbox_busy: AtomicBool,
    xbox_cancel: AtomicBool,
    epoch: AtomicU64,
    pub memory: crate::social::Memory,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlatView {
    pub platform: String,
    pub state: String,
    pub note: Option<String>,
    pub count: u32,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub enabled: bool,
    /// Writing, invitations and joining are on.
    pub social: bool,
    /// People without a card about joining them.
    pub muted: Vec<String>,
    pub people: Vec<Person>,
    pub platforms: Vec<PlatView>,
    pub in_game: u32,
    pub online: u32,
    pub updated_at: i64,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PlatConfig {
    pub platform: String,
    pub on: bool,
    pub connected: bool,
    pub name: Option<String>,
    /// Beta platform (EA): shown with a "beta" mark, fails quietly.
    pub beta: bool,
    /// Not signed in, but the optional Steam Web API key reads this friend list (so it counts as connected).
    pub via_key: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ConfigView {
    pub enabled: bool,
    pub platforms: Vec<PlatConfig>,
    pub linked: u32,
    pub xbox_busy: bool,
    pub social: bool,
    pub announce: bool,
    pub muted: u32,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Count {
    pub enabled: bool,
    pub in_game: u32,
    pub online: u32,
}

fn now() -> i64 {
    hex_accounts::util::now_unix()
}

/// Short stable code of a failure; no secrets.
pub fn status_code(e: &AccError) -> &'static str {
    match e {
        AccError::Auth(_) | AccError::NeedsSession => "expired",
        AccError::RateLimited => "rate",
        AccError::Network(_) => "network",
        AccError::Parse(m) if m == "xbox-no-account" => "xbox-no-account",
        AccError::Parse(m) if m == "xbox-child" => "xbox-child",
        AccError::Parse(m) if m == "xbox-denied" => "xbox-denied",
        _ => "error",
    }
}

impl Friends {
    pub fn open(root: &Path) -> Friends {
        let read = |name: &str| root.join(name);
        let mut cfg = persist::read_json_lenient::<CfgData>(&read("friends.json")).ok().and_then(|(v, _)| v).unwrap_or_default();
        // an older Hex wrote the card as on for everybody, also where invitations were never agreed to
        cfg.social.announce &= cfg.social.on;
        let cache = persist::read_json_lenient::<Cache>(&read("friends-cache.json")).ok().and_then(|(v, _)| v).unwrap_or_default();
        Friends {
            dir: root.to_path_buf(),
            cfg: Mutex::new(cfg),
            cache: Mutex::new(cache),
            last: Mutex::new(BTreeMap::new()),
            run: Mutex::new(()),
            lobbies: Mutex::new((0, 0)),
            reread: Mutex::new(None),
            xsts: Mutex::new(None),
            art: Mutex::new(
                persist::read_json_lenient::<BTreeMap<String, u32>>(&read("friends-art.json"))
                    .ok()
                    .and_then(|(v, _)| v)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|(_, a)| *a != 0)
                    .collect(),
            ),
            key_probe: Mutex::new(None),
            key_probing: AtomicBool::new(false),
            art_busy: AtomicBool::new(false),
            art_miss: Mutex::new(BTreeMap::new()),
            xbox_busy: AtomicBool::new(false),
            xbox_cancel: AtomicBool::new(false),
            epoch: AtomicU64::new(0),
            memory: Default::default(),
        }
    }

    fn cfg(&self) -> CfgData {
        self.cfg.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn save_cfg(&self, c: &CfgData) {
        let _ = persist::write_json_atomic(&self.dir.join("friends.json"), c);
    }

    fn save_cache(&self, c: &Cache) {
        let _ = persist::write_json_atomic(&self.dir.join("friends-cache.json"), c);
    }

    /// The copy beside a file still holds what was just taken out of it.
    fn drop_copy(&self, file: &str) {
        let _ = std::fs::remove_file(persist::backup_path(&self.dir.join(file)));
    }

    pub fn enabled(&self) -> bool {
        self.cfg().enabled
    }

    pub fn social(&self) -> Social {
        self.cfg().social
    }

    pub fn set_social(&self, change: impl FnOnce(&mut Social)) {
        let mut c = lock(&self.cfg);
        change(&mut c.social);
        c.social.announce &= c.social.on;
        self.save_cfg(&c);
    }

    pub fn mute(&self, keys: &[String], on: bool) {
        self.set_social(|s| {
            s.muted.retain(|k| !keys.contains(k));
            if on {
                s.muted.extend(keys.iter().cloned());
            }
        });
    }

    /// Friends whose session can be joined, of the platforms that are on and answered lately.
    pub fn joinable(&self) -> Vec<Friend> {
        let off = self.cfg().off;
        let c = lock(&self.cache);
        c.friends.iter().filter(|f| f.join_link().is_some() && !off.contains(&f.platform) && is_fresh(&c, &f.platform)).cloned().collect()
    }

    /// Is nothing known about who is online, though a platform with friends could say it? Epic never can: its answer does not make up for a
    /// silent Steam, and with Epic alone there is nothing to wait for. Names from Steam's own file are no status.
    pub fn in_the_dark(&self) -> bool {
        let off = self.cfg().off;
        let c = lock(&self.cache);
        let note = |p: &str| c.status.get(p).and_then(|s| s.note.as_deref());
        let mut tells = PLATFORMS
            .iter()
            .filter(|p| !off.iter().any(|o| o == *p) && note(p) != Some("noPresence") && c.friends.iter().any(|f| f.platform == **p))
            .peekable();
        tells.peek().is_some() && !tells.any(|p| note(p) != Some("local") && is_fresh(&c, p))
    }

    /// For the diagnostics: does Steam say which friends can be joined? Two numbers, no names, no games; nothing when they are the same as before.
    fn lobby_note(&self, list: &[Friend]) -> Option<String> {
        let new = fr::lobby_stats(list);
        let old = std::mem::replace(&mut *lock(&self.lobbies), new);
        (new.0 > 0 && new != old).then(|| format!("friends steam: {} in a game, {} with a lobby", new.0, new.1))
    }

    /// Was a platform that is on not asked for a while? A failed try counts: coming back to Hex ten times does not ask a silent server ten times.
    fn old_news(&self) -> bool {
        let off = self.cfg().off;
        let c = lock(&self.cache);
        c.status.is_empty() || c.status.iter().any(|(p, s)| !off.contains(p) && !(0..NUDGE_AFTER).contains(&(now() - s.at)))
    }

    /// May the background open Steam's web profile now? Only for a sign-in that ran out, and then not again for hours.
    fn reread_due(&self) -> bool {
        if lock(&self.cache).status.get("steam").is_none_or(|s| s.state != "expired") {
            return false;
        }
        let mut last = lock(&self.reread);
        if last.is_some_and(|t| t.elapsed() < REREAD_EVERY) {
            return false;
        }
        *last = Some(Instant::now());
        true
    }

    pub fn knows(&self, platform: &str, id: &str) -> bool {
        self.lookup(platform, id).is_some()
    }

    /// (platform, id) of every account of a person; `key` is the person's or one of their accounts'.
    pub fn accounts_of(&self, key: &str) -> Option<Vec<(String, String)>> {
        let hit = |p: &Person| p.key == key || p.accounts.iter().any(|a| fr::account_key(&a.platform, &a.id) == key);
        self.view().people.into_iter().find(hit).map(|p| p.accounts.into_iter().map(|a| (a.platform, a.id)).collect())
    }

    pub fn platform_on(&self, p: &str) -> bool {
        !self.cfg().off.iter().any(|x| x == p)
    }

    /// The rate gate: true (and the clock restarts) when this platform was not asked within `MIN_GAP`.
    fn gate(&self, p: &str) -> bool {
        let mut l = self.last.lock().unwrap_or_else(|e| e.into_inner());
        if l.get(p).is_some_and(|t| t.elapsed() < MIN_GAP) {
            return false;
        }
        l.insert(p.to_string(), Instant::now());
        true
    }

    /// The network is back: every platform may be asked at once.
    pub fn ask_again(&self) {
        lock(&self.last).clear();
    }

    fn ungate(&self, p: &str) {
        self.last.lock().unwrap_or_else(|e| e.into_inner()).remove(p);
    }

    /// An answer of one platform: a list replaces that platform's friends; a failure keeps the old list (its status for `FRESH_FOR`) and notes why.
    #[cfg(test)]
    pub fn apply(&self, p: &str, res: Result<Vec<Friend>, &'static str>, note: Option<&str>) {
        self.apply_at(None, p, res, note);
    }

    /// The reading generation: `forget`/`forget_all` bump it, so an answer that was requested before them is dropped.
    pub fn epoch(&self) -> u64 {
        self.epoch.load(Ordering::SeqCst)
    }

    /// Like `apply`, but with `Some(epoch)` the answer is thrown away when the feature or the platform was turned off,
    /// or the friends were forgotten, while the request was in flight.
    pub fn apply_at(&self, epoch: Option<u64>, p: &str, res: Result<Vec<Friend>, &'static str>, note: Option<&str>) {
        let mut c = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(e) = epoch {
            if e != self.epoch() || !self.enabled() || !self.platform_on(p) {
                return;
            }
        }
        match res {
            Ok(list) => {
                c.friends.retain(|f| f.platform != p);
                c.friends.extend(list);
                c.status.insert(p.to_string(), PlatStatus { state: "ok".into(), at: now(), good: now(), note: note.map(str::to_string) });
                c.at = now();
            }
            Err(code) => {
                let old = c.status.get(p).cloned().unwrap_or_default();
                let good = if old.good == 0 && old.state == "ok" { old.at } else { old.good };
                c.status.insert(p.to_string(), PlatStatus { state: code.to_string(), at: now(), good, note: old.note });
            }
        }
        self.save_cache(&c);
    }

    /// Sign-out or "off": this platform's friends leave the disk at once.
    pub fn forget(&self, p: &str) {
        let mut c = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        self.epoch.fetch_add(1, Ordering::SeqCst);
        c.friends.retain(|f| f.platform != p);
        c.status.remove(p);
        self.memory.clear();
        self.save_cache(&c);
        self.drop_copy("friends-cache.json");
    }

    pub fn forget_all(&self) {
        let mut c = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        self.epoch.fetch_add(1, Ordering::SeqCst);
        *c = Cache::default();
        self.memory.clear();
        self.save_cache(&c);
        let _ = std::fs::remove_file(self.dir.join("friends-cache.json"));
        self.art.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.art_miss.lock().unwrap_or_else(|e| e.into_inner()).clear();
        let _ = std::fs::remove_file(self.dir.join("friends-art.json"));
        self.drop_copy("friends-cache.json");
        self.drop_copy("friends-art.json");
    }

    /// The titles to look up now, a few at a time: played on a platform that says no Steam number, not found yet and not missed lately.
    /// `may`: titles may go to the search.
    fn art_todo(&self, may: bool) -> Vec<String> {
        if !may {
            return vec![];
        }
        let (c, art, miss) = (lock(&self.cache), lock(&self.art), lock(&self.art_miss));
        let new = |title: &str| {
            let k = hex_sources::normalize_title(title);
            !art.contains_key(&k) && !miss.get(&k).is_some_and(|at| at.elapsed() < Duration::from_secs(6 * 3600))
        };
        let games = c.friends.iter().filter_map(|x| x.game.as_ref()).filter(|g| g.appid.is_none() && new(&g.title));
        let mut v: Vec<String> = games.map(|g| g.title.clone()).collect();
        v.sort();
        v.dedup();
        v.truncate(6);
        v
    }

    pub fn has_friends_of(&self, p: &str) -> bool {
        self.cache.lock().unwrap_or_else(|e| e.into_inner()).friends.iter().any(|f| f.platform == p)
    }

    pub fn view(&self) -> View {
        let cfg = self.cfg();
        let c = self.cache.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if !cfg.enabled {
            return View { enabled: false, social: false, muted: vec![], people: vec![], platforms: vec![], in_game: 0, online: 0, updated_at: 0 };
        }
        let art = self.art.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut visible: Vec<Friend> = c.friends.iter().filter(|f| !cfg.off.contains(&f.platform)).cloned().collect();
        for g in visible.iter_mut().filter_map(|f| f.game.as_mut()).filter(|g| g.appid.is_none()) {
            g.appid = art.get(&hex_sources::normalize_title(&g.title)).copied().filter(|a| *a != 0);
        }
        // the names stay, what is no longer known goes
        for f in visible.iter_mut().filter(|f| !is_fresh(&c, &f.platform)) {
            (f.state, f.game, f.lobby) = (Presence::Unknown, None, None);
        }
        let mut people = fr::merge(&visible, &cfg.links, &cfg.apart);
        if !cfg.social.on {
            people.iter_mut().for_each(|p| p.join = None);
        }
        let quiet = |p: &&Person| p.accounts.iter().any(|a| cfg.social.muted.contains(&fr::account_key(&a.platform, &a.id)));
        let muted = people.iter().filter(quiet).map(|p| p.key.clone()).collect();
        let platforms = PLATFORMS
            .iter()
            .filter(|p| !cfg.off.iter().any(|o| o == *p))
            .filter_map(|p| {
                let s = c.status.get(*p)?;
                Some(PlatView {
                    platform: p.to_string(),
                    state: s.state.clone(),
                    note: s.note.clone(),
                    count: visible.iter().filter(|f| f.platform == *p).count() as u32,
                })
            })
            .collect();
        let in_game = people.iter().filter(|p| p.game.is_some()).count() as u32;
        let online = people.iter().filter(|p| p.state.is_up()).count() as u32;
        View { enabled: true, social: cfg.social.on, muted, people, platforms, in_game, online, updated_at: c.at }
    }

    pub fn count(&self) -> Count {
        let v = self.view();
        Count { enabled: v.enabled, in_game: v.in_game, online: v.online }
    }

    fn lookup(&self, platform: &str, id: &str) -> Option<Friend> {
        self.cache.lock().unwrap_or_else(|e| e.into_inner()).friends.iter().find(|f| f.platform == platform && f.id == id).cloned()
    }

    /// "Это тот же человек": the accounts of two people become one.
    pub fn link(&self, a: &str, b: &str) -> bool {
        let v = self.view();
        let (Some(pa), Some(pb)) = (v.people.iter().find(|p| p.key == a), v.people.iter().find(|p| p.key == b)) else { return false };
        let keys: Vec<String> = pa.accounts.iter().chain(pb.accounts.iter()).map(|x| fr::account_key(&x.platform, &x.id)).collect();
        let mut c = self.cfg.lock().unwrap_or_else(|e| e.into_inner());
        c.links = fr::add_link(&c.links, &keys);
        c.apart.retain(|k| !keys.contains(k));
        self.save_cfg(&c);
        true
    }

    /// "Это разные люди": the accounts of one person are separated for good (links removed, no joining by name).
    pub fn unlink(&self, a: &str) -> bool {
        let v = self.view();
        let Some(p) = v.people.iter().find(|p| p.key == a) else { return false };
        let keys: Vec<String> = p.accounts.iter().map(|x| fr::account_key(&x.platform, &x.id)).collect();
        let mut c = self.cfg.lock().unwrap_or_else(|e| e.into_inner());
        c.links = fr::remove_from_links(&c.links, &keys);
        for k in keys {
            if !c.apart.contains(&k) {
                c.apart.push(k);
            }
        }
        self.save_cfg(&c);
        true
    }
}

// ------------------------------------------------------------------------------------------------ fetching

/// One platform. `Ok(None)` = nothing to do now (not signed in, or another job holds the key).
fn fetch_platform(app: &AppHandle, p: &str, interactive: bool, epoch: u64) -> Result<Option<(Vec<Friend>, Option<&'static str>)>, &'static str> {
    let st = app.state::<AppState>();
    let acc = st.accounts.clone();
    match p {
        "steam" => {
            let Some(cred) = crate::accounts::steam_key_for_friends(app, interactive) else { return fetch_steam_by_key(app) };
            let http = UreqHttp::new(Source::Steam).map_err(|e| status_code(&e))?;
            match fr::fetch_steam(&http, &cred) {
                Ok(list) => Ok(Some((list, None))),
                Err(e) => {
                    // AccError text never holds a token or a query string.
                    crate::diag::note(&format!("friends steam: {e}"));
                    // Steam answered but not with a list (an odd 4xx, an unparsable body): the optional Web API key is a second
                    // way to the same list. Not tried after a network error (already retried), a 429, or a sign-in problem.
                    if matches!(e, AccError::Parse(_)) {
                        if let Ok(Some(got)) = fetch_steam_by_key(app) {
                            return Ok(Some(got));
                        }
                    }
                    // names from the Steam client's own files while there is no usable answer and nothing cached
                    if !st.friends.has_friends_of("steam") {
                        if let Some(list) = local_steam(app, &cred).filter(|l| !l.is_empty()) {
                            st.friends.apply_at(Some(epoch), "steam", Ok(list), Some("local"));
                        }
                    }
                    Err(status_code(&e))
                }
            }
        }
        "epic" => {
            if acc.credential(Source::Epic).is_none() {
                return Ok(None);
            }
            let gate = acc.sync_lock(Source::Epic);
            let Some(_g) = free(&gate) else { return Ok(None) };
            let http = UreqHttp::new(Source::Epic).map_err(|e| status_code(&e))?;
            let cred = acc.fresh_epic(&http).map_err(|e| status_code(&e))?;
            fr::fetch_epic(&http, &cred).map(|l| Some((l, Some("noPresence")))).map_err(|e| status_code(&e))
        }
        "ea" => {
            // Beta: any failure is a quiet state; nothing is shown to the user about it.
            let Some(cred) = acc.credential(Source::Ea) else { return Ok(None) };
            let gate = acc.sync_lock(Source::Ea);
            let Some(_g) = free(&gate) else { return Ok(None) };
            let http = UreqHttp::new(Source::Ea).map_err(|e| status_code(&e))?;
            fr::fetch_ea(&http, &cred).map(|l| Some((l, None))).map_err(|e| status_code(&e))
        }
        "xbox" => {
            let Some(cred) = acc.named_credential(hex_accounts::xbox::VAULT_KEY) else { return Ok(None) };
            let http = UreqHttp::for_hosts(hex_accounts::xbox::API_HOSTS).map_err(|e| status_code(&e))?;
            let cached = st.friends.xsts.lock().unwrap_or_else(|e| e.into_inner()).clone();
            match hex_accounts::xbox::friends_with(&http, &cred, cached.as_ref()) {
                Ok((list, updated, x)) => {
                    if let Some(u) = updated {
                        let _ = acc.put_named_if_present(hex_accounts::xbox::VAULT_KEY, u);
                    }
                    *st.friends.xsts.lock().unwrap_or_else(|e| e.into_inner()) = Some(x);
                    Ok(Some((list, None)))
                }
                Err(e) => {
                    *st.friends.xsts.lock().unwrap_or_else(|e| e.into_inner()) = None;
                    Err(status_code(&e))
                }
            }
        }
        _ => Ok(None),
    }
}

/// The user's optional Web API key + the Steam id of this PC (profile from Settings, the signed-in account or Steam's own login file).
pub(crate) fn steam_key_and_id(app: &AppHandle) -> Option<(String, String)> {
    let key = app.state::<AppState>().extras.data().key;
    if key.is_empty() {
        return None;
    }
    let h = crate::extras::http()?;
    let g = crate::extras::Gated { http: h, gate: crate::extras::gate("steam") };
    Some((key, crate::extras::steam_account(app, &g)?))
}

/// Clears a busy flag when dropped, so every exit path (a panic included) frees it.
struct ClearOnDrop<'a>(&'a AtomicBool);
impl Drop for ClearOnDrop<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

fn hash_of(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// Steam without a sign-in: only with the key; a hidden friend list is a plain "key-private" state.
fn fetch_steam_by_key(app: &AppHandle) -> Result<Option<(Vec<Friend>, Option<&'static str>)>, &'static str> {
    let Some((key, id)) = steam_key_and_id(app) else { return Ok(None) };
    let http = UreqHttp::new(Source::Steam).map_err(|e| status_code(&e))?;
    match fr::fetch_steam_key(&http, &key, &id) {
        Ok(list) => Ok(Some((list, Some("key")))),
        Err(AccError::NeedsSession | AccError::Auth(_)) => Err("key-private"),
        Err(e) => {
            crate::diag::note(&format!("friends steam (key): {e}"));
            Err(status_code(&e))
        }
    }
}

/// Does the key see the friend list? Asked in the background at most every 10 minutes (and when the key changes); the UI is
/// told when the answer arrives.
fn key_covers(app: &AppHandle, has_cred: bool) -> bool {
    let st = app.state::<AppState>();
    let f = &st.friends;
    let key = st.extras.data().key;
    if has_cred || key.is_empty() {
        return false;
    }
    let kh = hash_of(&key);
    let known = *lock(&f.key_probe);
    if let Some((at, h, ok)) = known {
        if h == kh && at.elapsed() < Duration::from_secs(600) {
            return ok;
        }
    }
    if !f.key_probing.swap(true, Ordering::SeqCst) {
        let app2 = app.clone();
        std::thread::spawn(move || {
            let st = app2.state::<AppState>();
            let _reset = ClearOnDrop(&st.friends.key_probing);
            let ok = steam_key_and_id(&app2)
                .and_then(|(key, id)| {
                    let http = UreqHttp::new(Source::Steam).ok()?;
                    fr::steam_key_covers(&http, &key, &id).ok()
                })
                .unwrap_or(false);
            *lock(&st.friends.key_probe) = Some((Instant::now(), kh, ok));
            let _ = app2.emit(EVENT, st.friends.count());
        });
    }
    known.is_some_and(|(_, h, ok)| h == kh && ok)
}

fn local_steam(app: &AppHandle, cred: &Credential) -> Option<Vec<Friend>> {
    let root = hex_store::steamart::steam_root_from(&app.state::<AppState>().sources)?;
    let path = fr::steam_localconfig_path(&root, cred.user_id.as_deref()?)?;
    Some(fr::parse_local_steam_friends(&std::fs::read_to_string(path).ok()?))
}

/// Asks every platform that is on and signed in (each at most once per `MIN_GAP`), then tells the UI. Blocking.
/// `interactive`: the panel is open, so a dead Steam key may be re-read from Steam's own web profile.
pub fn refresh(app: &AppHandle, interactive: bool) {
    ask(app, interactive, false);
}

/// `reread`: the background may re-read a dead Steam key too, now and then.
fn ask(app: &AppHandle, interactive: bool, reread: bool) {
    let st = app.state::<AppState>();
    let f = &st.friends;
    if !f.enabled() {
        return;
    }
    let Some(_run) = free(&f.run) else { return };
    for p in PLATFORMS {
        if !f.platform_on(p) || !f.gate(p) {
            continue;
        }
        let epoch = f.epoch();
        let session = interactive || reread && p == "steam" && f.reread_due();
        match fetch_platform(app, p, session, epoch) {
            Ok(Some((list, note))) => {
                if let Some(line) = if p == "steam" { f.lobby_note(&list) } else { None } {
                    crate::diag::note(&line);
                }
                f.apply_at(Some(epoch), p, Ok(list), note);
            }
            Ok(None) => f.ungate(p), // nothing was read (not signed in, a library sync holds the store): the next try may come soon
            Err(code) => {
                f.apply_at(Some(epoch), p, Err(code), None);
                if !interactive {
                    f.ungate(p); // a failed background read must not block the panel's own try (e.g. Steam web-profile re-read)
                }
            }
        }
    }
    resolve_art(app);
    let _ = app.emit(EVENT, f.count());
    crate::social::announce(app);
}

/// Games of other platforms have no Steam appid, so the title is looked up in the public store search to get real art.
/// Only the title is sent, and only while "Covers from the internet" goes by title. Runs in its own thread, at most a few lookups per run. Hits are cached on disk; a title the
/// search did not match is asked again after a few hours.
fn resolve_art(app: &AppHandle) {
    let st = app.state::<AppState>();
    let f = &st.friends;
    let todo = f.art_todo(st.store.lock().is_ok_and(|s| s.may_search_art()));
    if todo.is_empty() || f.art_busy.swap(true, Ordering::SeqCst) {
        return;
    }
    let app2 = app.clone();
    std::thread::spawn(move || {
        let st = app2.state::<AppState>();
        let f = &st.friends;
        let _reset = ClearOnDrop(&f.art_busy);
        let Some(h) = crate::extras::http() else { return };
        let g = crate::extras::Gated { http: h, gate: crate::extras::gate("steam") };
        let mut found = false;
        for title in todo {
            let key = hex_sources::normalize_title(&title);
            let url = format!("https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=us", hex_shop::net::enc(title.trim()));
            use hex_shop::net::Http as _;
            let Ok(body) = g.get(&url) else { break }; // offline or over the courtesy cap: try again next time
            if serde_json::from_slice::<serde_json::Value>(&body).ok().and_then(|v| v.get("items").cloned()).is_none() {
                continue; // not a store answer (an error page): neither a hit nor a miss
            }
            match hex_shop::providers::steam::parse_storesearch(&body).into_iter().find(|x| hex_sources::normalize_title(&x.name) == key) {
                Some(x) => {
                    f.art.lock().unwrap_or_else(|e| e.into_inner()).insert(key, x.id);
                    found = true;
                }
                None => {
                    f.art_miss.lock().unwrap_or_else(|e| e.into_inner()).insert(key, Instant::now());
                }
            }
        }
        if found {
            let art = f.art.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let _ = persist::write_json_atomic(&f.dir.join("friends-art.json"), &art);
            let _ = app2.emit(EVENT, f.count());
        }
    });
}

/// Test copies of Hex ask no account by themselves.
fn never_by_itself() -> bool {
    std::env::var("HEX_NO_ACCOUNTS").as_deref() == Ok("1")
}

/// May Hex ask the platforms now without being told to? Not before the setup is done, beside a game or in the background.
fn may_ask(app: &AppHandle) -> bool {
    let st = app.state::<AppState>();
    set_up(&st) && st.friends.enabled() && !st.launch.any_active() && !crate::background::is_background()
}

fn set_up(st: &AppState) -> bool {
    st.store.lock().map(|s| s.settings().setup_done).unwrap_or(false) && !st.prepare_running.load(Ordering::SeqCst)
}

pub fn start_background(app: &AppHandle) {
    if never_by_itself() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(40));
        loop {
            let ready = set_up(&app.state::<AppState>());
            if may_ask(&app) {
                ask(&app, false, true);
            }
            // who is online is old news after a sleep
            let every = if ready { BACKGROUND_EVERY } else { Duration::from_secs(60) };
            crate::wake::rest(every, Duration::from_secs(60));
        }
    });
}

/// Hex is on the screen again, or a game ended: what is too old goes from the number at the top at once, and who is online is asked again.
pub fn nudge(app: &AppHandle) {
    if !app.state::<AppState>().friends.enabled() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let f = &app.state::<AppState>().friends;
        let _ = app.emit(EVENT, f.count());
        if never_by_itself() {
            return;
        }
        std::thread::sleep(Duration::from_secs(3));
        if f.old_news() && may_ask(&app) {
            refresh(&app, false);
        }
    });
}

/// Somebody opens the overlay over a game, beside which Hex asks nobody by itself: who is online is asked then, if the last answer is
/// old. True: there may be news. Blocking.
pub fn refresh_if_old(app: &AppHandle) -> bool {
    let f = &app.state::<AppState>().friends;
    let ask = f.enabled() && !never_by_itself() && f.old_news();
    if ask {
        refresh(app, false);
    }
    ask
}

/// A store account was signed out: its friends leave the disk with it.
pub fn on_sign_out(app: &AppHandle, s: Source) {
    let f = &app.state::<AppState>().friends;
    f.forget(s.as_str());
    let _ = app.emit(EVENT, f.count());
}

// ------------------------------------------------------------------------------------------------ Xbox window

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn xbox_profile(app: &AppHandle) -> PathBuf {
    app.state::<AppState>().friends.dir.join("webview").join("friends-xbox")
}

/// The Microsoft session of the sign-in window goes. `false`: still there, and the next sign-in tries again before it opens.
fn drop_xbox_session(app: &AppHandle) -> bool {
    let profile = xbox_profile(app);
    crate::webprofile::forget(app, &profile, &|host| hex_accounts::hosts::Provider::Xbox.owns(host))
        && hex_accounts::accounts::remove_session_dir(&profile).is_ok()
}

fn xbox_sign_in_blocking(app: &AppHandle) -> Result<(), String> {
    let st = app.state::<AppState>();
    if st.friends.xbox_busy.swap(true, Ordering::SeqCst) {
        return Err("another sign-in window is already open".into());
    }
    st.friends.xbox_cancel.store(false, Ordering::SeqCst);
    let res = {
        let _reset = ClearOnDrop(&st.friends.xbox_busy);
        xbox_window(app)
    };
    let _ = app.emit(EVENT, st.friends.count());
    res
}

/// A code for one more session of the signed-in Microsoft account, from a window nobody sees. None when Microsoft wants something typed.
pub(crate) fn xbox_second_code(app: &AppHandle) -> Option<String> {
    let st = app.state::<AppState>();
    if !xbox_profile(app).exists() || st.friends.xbox_busy.swap(true, Ordering::SeqCst) {
        return None;
    }
    let _reset = ClearOnDrop(&st.friends.xbox_busy);
    st.friends.xbox_cancel.store(false, Ordering::SeqCst);
    xbox_code(app, false).ok().flatten()
}

fn xbox_code(app: &AppHandle, visible: bool) -> Result<Option<String>, String> {
    use hex_accounts::xbox as xb;
    let st = app.state::<AppState>();
    let nonce = crate::accounts::new_nonce();
    let limit = if visible { SIGNIN_TIMEOUT } else { Duration::from_secs(25) };
    let url: tauri::Url = if visible { xb::login_url(&nonce) } else { xb::silent_url(&nonce) }.parse().map_err(|_| "bad login url".to_string())?;
    let profile = xbox_profile(app);
    std::fs::create_dir_all(&profile).map_err(|e| e.to_string())?;
    if let Some(w) = app.get_webview_window(XBOX_LABEL) {
        let _ = w.destroy();
    }
    let capture: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let closed = Arc::new(AtomicBool::new(false));
    let cap2 = capture.clone();
    let win = crate::samescreen::middle(app, crate::webprofile::keep_in(WebviewWindowBuilder::new(app, XBOX_LABEL, WebviewUrl::External(url)), &profile))
        .title("Hex Launcher - Xbox")
        .inner_size(520.0, 760.0)
        .min_inner_size(420.0, 560.0)
        .visible(visible)
        .focused(visible)
        .on_navigation(move |u| match xb::nav_decide(u.as_str(), &nonce) {
            xb::Nav::Allow => true,
            xb::Nav::Code(c) => {
                *lock(&cap2) = Some(c);
                false
            }
            xb::Nav::Block => false,
        })
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
        .build()
        .map_err(|e| e.to_string())?;
    let flag = closed.clone();
    win.on_window_event(move |e| {
        if matches!(e, tauri::WindowEvent::Destroyed | tauri::WindowEvent::CloseRequested { .. }) {
            flag.store(true, Ordering::SeqCst);
        }
    });
    let started = Instant::now();
    let mut last_host = String::new();
    let code = loop {
        if let Some(c) = lock(&capture).take() {
            break Some(c);
        }
        if closed.load(Ordering::SeqCst) || st.friends.xbox_cancel.load(Ordering::SeqCst) || started.elapsed() > limit {
            break None;
        }
        // the real host and whether it is HTTPS stay visible in the title, as in the store sign-in windows
        if let Some(line) = win.url().ok().and_then(|u| hex_accounts::nav::host_line(u.as_str())) {
            if line.0 != last_host {
                let _ = win.set_title(&format!("Hex Launcher - Xbox: {}  ({})", line.0, if line.1 { "HTTPS" } else { "NOT secure" }));
                last_host = line.0;
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    };
    let _ = win.destroy();
    Ok(code)
}

fn xbox_window(app: &AppHandle) -> Result<(), String> {
    use hex_accounts::xbox as xb;
    let st = app.state::<AppState>();
    // A session left behind by an earlier sign-out would sign the old account straight back in.
    if st.accounts.named_credential(xb::VAULT_KEY).is_none() && !drop_xbox_session(app) {
        return Err("profile-locked".into());
    }
    let Some(code) = xbox_code(app, true)? else { return Ok(()) };
    let http = UreqHttp::for_hosts(xb::API_HOSTS).map_err(|e| e.to_string())?;
    let cred = xb::exchange_code(&http, &code).map_err(|e| status_code(&e).to_string())?;
    st.accounts.put_named(xb::VAULT_KEY, cred).map_err(|e| e.to_string())?;
    *lock(&st.friends.xsts) = None;
    // first answer right away (in the background: the caller returns the new state at once)
    let app2 = app.clone();
    std::thread::spawn(move || {
        let f = &app2.state::<AppState>().friends;
        lock(&f.last).remove("xbox");
        refresh(&app2, true);
    });
    Ok(())
}

// ------------------------------------------------------------------------------------------------ commands

pub(crate) fn config_view(app: &AppHandle) -> ConfigView {
    let st = app.state::<AppState>();
    let cfg = st.friends.cfg();
    let xbox = st.accounts.named_credential(hex_accounts::xbox::VAULT_KEY);
    let platforms = PLATFORMS
        .iter()
        .map(|p| {
            let (mut connected, name, mut via_key) = match *p {
                "steam" => (st.accounts.credential(Source::Steam).is_some(), None, false),
                "epic" => (st.accounts.credential(Source::Epic).is_some(), None, false),
                "ea" => (st.accounts.credential(Source::Ea).is_some(), None, false),
                _ => (xbox.is_some(), xbox.as_ref().and_then(|c| c.display_name.clone()), false),
            };
            if *p == "steam" && key_covers(app, connected) {
                connected = true;
                via_key = true;
            }
            PlatConfig { platform: p.to_string(), on: !cfg.off.iter().any(|o| o == p), connected, name, beta: *p == "ea", via_key }
        })
        .collect();
    ConfigView {
        enabled: cfg.enabled,
        platforms,
        linked: cfg.links.len() as u32,
        xbox_busy: st.friends.xbox_busy.load(Ordering::SeqCst),
        social: cfg.social.on,
        announce: cfg.social.announce,
        muted: cfg.social.muted.len() as u32,
    }
}

#[tauri::command]
pub async fn friends_get(app: AppHandle, refresh_now: bool) -> CmdResult<View> {
    tauri::async_runtime::spawn_blocking(move || {
        if refresh_now {
            refresh(&app, true);
        }
        let st = app.state::<AppState>();
        let mut v = st.friends.view();
        let clients = clients_here(&st);
        for a in v.people.iter_mut().flat_map(|p| p.accounts.iter_mut()) {
            a.can_client = !a.can_chat && clients.contains(&a.platform);
        }
        v
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn friends_count(app: AppHandle) -> Count {
    app.state::<AppState>().friends.count()
}

#[tauri::command(async)]
pub fn friends_get_config(app: AppHandle) -> ConfigView {
    config_view(&app)
}

/// `enabled`: the master switch, `invites`: with the consent to invitations. `platform` + `on`: one platform. Turning something off removes its friends from the disk.
#[tauri::command(async)]
pub fn friends_set_config(app: AppHandle, enabled: Option<bool>, invites: Option<bool>, platform: Option<String>, on: Option<bool>) -> CmdResult<ConfigView> {
    let st = app.state::<AppState>();
    let f = &st.friends;
    let mut started = false;
    {
        let mut c = lock(&f.cfg);
        if let Some(e) = enabled {
            started = c.switch(e, invites == Some(true));
        }
        if let (Some(p), Some(on)) = (platform.as_deref(), on) {
            if !PLATFORMS.contains(&p) {
                return Err("unknown platform".into());
            }
            c.off.retain(|x| x != p);
            if !on {
                c.off.push(p.to_string());
            }
            started = started || on;
        }
        f.save_cfg(&c);
    }
    if enabled == Some(false) {
        f.memory.clear();
        f.forget_all();
    }
    if let (Some(p), Some(false)) = (platform.as_deref(), on) {
        f.forget(p);
    }
    let _ = app.emit(EVENT, f.count());
    if started {
        lock(&f.last).clear(); // switching something on reads at once
        let app2 = app.clone();
        std::thread::spawn(move || refresh(&app2, true));
    }
    Ok(config_view(&app))
}

#[tauri::command(async)]
pub fn friends_link(app: AppHandle, key: String, other: String) -> CmdResult<()> {
    let f = &app.state::<AppState>().friends;
    if !f.link(&key, &other) {
        return Err("unknown person".into());
    }
    let _ = app.emit(EVENT, f.count());
    Ok(())
}

#[tauri::command(async)]
pub fn friends_unlink(app: AppHandle, key: String) -> CmdResult<()> {
    let f = &app.state::<AppState>().friends;
    if !f.unlink(&key) {
        return Err("unknown person".into());
    }
    let _ = app.emit(EVENT, f.count());
    Ok(())
}

/// Platforms without a link to a chat whose own client is on this PC.
fn clients_here(st: &AppState) -> Vec<String> {
    ["epic", "ea", "xbox"]
        .iter()
        .filter(|p| st.sources.iter().find(|s| s.id().as_str() == **p).is_some_and(|s| s.detect().installed && s.open_launcher_cmd().is_ok()))
        .map(|p| p.to_string())
        .collect()
}

/// "Написать" / "Профиль": the URL is built here from the cached friend, never taken from the page. `client` opens the platform's own
/// app. A chat or an app comes in front of Hex, and Hex comes back when it closes.
#[tauri::command(async)]
pub fn friends_open(app: AppHandle, platform: String, id: String, action: String) -> CmdResult<()> {
    let st = app.state::<AppState>();
    let f = st.friends.lookup(&platform, &id).ok_or("unknown friend")?;
    let source = Source::parse(&f.platform).ok_or("unknown platform")?;
    let url = fr::link_for(&f.platform, &f.id, &f.name, &action);
    if url.is_none() && !(action == "client" && clients_here(&st).contains(&f.platform)) {
        return Err("no such link".into());
    }
    let chat = action != "profile";
    if chat {
        crate::prompts::expect(&app, source, None, crate::prompts::watch::Why::Chat);
    }
    let out = match url {
        Some(u) => st.launch.run_untracked(&LaunchCmd::uri(u)).map_err(|e| e.to_string()),
        None => crate::commands::open_client(&st, source),
    };
    if chat && out.is_err() {
        crate::prompts::nothing_asked(&app, source);
    }
    out
}

#[tauri::command]
pub async fn friends_xbox_sign_in(app: AppHandle) -> CmdResult<ConfigView> {
    let a2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || xbox_sign_in_blocking(&a2)).await.map_err(|e| e.to_string())??;
    Ok(config_view(&app))
}

#[tauri::command]
pub fn friends_xbox_cancel(app: AppHandle) {
    app.state::<AppState>().friends.xbox_cancel.store(true, Ordering::SeqCst);
}

#[tauri::command]
pub async fn friends_xbox_sign_out(app: AppHandle) -> CmdResult<ConfigView> {
    let a2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let st = a2.state::<AppState>();
        st.friends.xbox_cancel.store(true, Ordering::SeqCst);
        if let Some(w) = a2.get_webview_window(XBOX_LABEL) {
            let _ = w.destroy();
        }
        let _ = st.accounts.remove_named(hex_accounts::xbox::VAULT_KEY);
        *lock(&st.friends.xsts) = None;
        st.friends.forget("xbox");
        let gone = drop_xbox_session(&a2);
        let _ = a2.emit(EVENT, st.friends.count());
        if gone {
            Ok(())
        } else {
            Err("profile-locked".to_string())
        }
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(config_view(&app))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_accounts::friends::FriendGame;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-friends-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn fx(platform: &str, id: &str, name: &str, state: Presence, game: Option<&str>) -> Friend {
        Friend {
            platform: platform.into(),
            id: id.into(),
            name: name.into(),
            avatar: None,
            state,
            game: game.map(|t| FriendGame { title: t.into(), appid: None }),
            ..Friend::default()
        }
    }

    fn on(d: &Path) -> Friends {
        let f = Friends::open(d);
        f.cfg.lock().unwrap().enabled = true;
        f
    }

    #[test]
    fn disabled_is_empty_and_off_platforms_are_hidden() {
        let d = tmp("off");
        let f = Friends::open(&d);
        f.apply("steam", Ok(vec![fx("steam", "1", "Anna", Presence::Online, Some("Dota 2"))]), None);
        assert!(!f.view().enabled && f.view().people.is_empty(), "nothing is shown until the user switches it on");
        let f = on(&d);
        assert_eq!(f.view().people.len(), 1);
        assert_eq!(f.count(), Count { enabled: true, in_game: 1, online: 1 });
        f.cfg.lock().unwrap().off.push("steam".into());
        assert!(f.view().people.is_empty() && f.view().platforms.is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn titles_are_looked_up_only_while_covers_go_by_title() {
        let d = tmp("titles");
        let f = on(&d);
        f.apply("epic", Ok(vec![fx("epic", "e1", "Ded", Presence::Online, Some("Alan Wake 2")), fx("epic", "e2", "Bo", Presence::Online, None)]), None);
        assert_eq!(f.art_todo(true), ["Alan Wake 2"]);
        assert!(f.art_todo(false).is_empty());
        lock(&f.art).insert(hex_sources::normalize_title("Alan Wake 2"), 1);
        assert!(f.art_todo(true).is_empty(), "known already");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_failed_platform_keeps_its_old_friends_and_says_why() {
        let d = tmp("fail");
        let f = on(&d);
        f.apply("epic", Ok(vec![fx("epic", "e1", "Ded", Presence::Unknown, None)]), Some("noPresence"));
        f.apply("epic", Err("expired"), None);
        let v = f.view();
        assert_eq!(v.people.len(), 1, "stale but shown");
        assert_eq!(v.platforms[0], PlatView { platform: "epic".into(), state: "expired".into(), note: Some("noPresence".into()), count: 1 });
        // a good answer replaces the list of that platform only
        f.apply("steam", Ok(vec![fx("steam", "1", "Anna", Presence::Offline, None)]), None);
        f.apply("epic", Ok(vec![]), Some("noPresence"));
        assert_eq!(f.view().people.len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_card_waits_for_its_own_switch_and_stays_with_those_who_had_it() {
        let d = tmp("card");
        let read = |social: &str| {
            std::fs::write(d.join("friends.json"), format!(r#"{{"enabled":true,"social":{social}}}"#)).unwrap();
            Friends::open(&d).social()
        };
        assert!(!read("{}").announce);
        assert!(!read(r#"{"on":false,"announce":true,"muted":[]}"#).announce, "written by an older Hex, never agreed to");
        assert!(read(r#"{"on":true,"announce":true,"muted":[]}"#).announce, "had it on");
        assert!(!read(r#"{"on":true,"announce":false,"muted":[]}"#).announce);
        let f = Friends::open(&d);
        lock(&f.cfg).switch(false, false);
        lock(&f.cfg).switch(true, true);
        assert!(f.social().on && !f.social().announce, "the consent to invitations is not the card");
        f.set_social(|s| s.announce = true);
        assert!(f.social().announce);
        lock(&f.cfg).switch(false, false);
        lock(&f.cfg).switch(true, true);
        assert!(!f.social().announce, "friends off takes it back");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// As if the last answer of the platform had come `mins` minutes ago.
    fn age(f: &Friends, p: &str, mins: i64) {
        let mut c = lock(&f.cache);
        let s = c.status.get_mut(p).unwrap();
        (s.at, s.good) = (now() - mins * 60, now() - mins * 60);
    }

    fn playing(lobby: u64) -> Friend {
        let mut anna = fx("steam", "76561198000000002", "Anna", Presence::Online, Some("Deep Rock Galactic"));
        anna.game.as_mut().unwrap().appid = Some(548430);
        anna.lobby = Some(lobby);
        anna
    }

    #[test]
    fn a_status_expires_and_the_name_stays() {
        let d = tmp("old");
        let f = on(&d);
        f.set_social(|s| s.on = true);
        f.apply("steam", Ok(vec![playing(7)]), None);
        f.apply("epic", Ok(vec![fx("epic", "e1", "Ded", Presence::Unknown, None)]), Some("noPresence"));
        assert!(f.view().people[0].join.is_some() && f.joinable().len() == 1 && !f.in_the_dark());
        // five minutes after the last answer a failure changes nothing
        age(&f, "steam", 5);
        f.apply("steam", Err("network"), None);
        assert_eq!(f.count(), Count { enabled: true, in_game: 1, online: 1 });
        // twenty-five minutes after it, nobody knows any more
        age(&f, "steam", 25);
        f.apply("steam", Err("network"), None);
        let v = f.view();
        assert_eq!((v.in_game, v.online, v.people.len()), (0, 0, 2));
        let anna = v.people.iter().find(|p| p.name == "Anna").unwrap();
        assert_eq!((anna.state, anna.game.is_none(), anna.join.is_none(), anna.accounts.len()), (Presence::Unknown, true, true, 1));
        assert!(f.joinable().is_empty() && f.in_the_dark(), "that Epic answered says nothing about who is online");
        assert!(v.people.iter().any(|p| p.name == "Ded"), "no status to lose");
        // the same without a failure in between
        f.apply("steam", Ok(vec![playing(7)]), None);
        assert_eq!(f.count().in_game, 1);
        age(&f, "steam", 21);
        assert_eq!(f.count().in_game, 0);
        // the clock was set back
        age(&f, "steam", -60);
        assert_eq!(f.count().in_game, 0);
        assert!(f.in_the_dark());
        f.apply("steam", Ok(vec![fx("steam", "1", "Anna", Presence::Unknown, None)]), Some("local"));
        assert!(f.in_the_dark(), "names from a file");
        f.cfg.lock().unwrap().off.push("steam".into());
        assert!(!f.in_the_dark(), "Epic alone never says it");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_cache_of_an_older_hex_counts_from_its_last_try_if_that_was_good() {
        let d = tmp("oldfile");
        let write = |state: &str, at: i64| {
            let text = format!(
                r#"{{"friends":[{{"platform":"steam","id":"1","name":"Anna","avatar":null,"state":"online","game":null}}],"status":{{"steam":{{"state":"{state}","at":{at},"note":null}}}},"at":{at}}}"#
            );
            std::fs::write(d.join("friends-cache.json"), text).unwrap();
            let f = on(&d);
            let v = f.view();
            assert_eq!(v.people[0].name, "Anna");
            // the next failure keeps what is known about the last answer
            f.apply("steam", Err("network"), None);
            assert_eq!(f.count().online, v.online);
            v.online
        };
        assert_eq!(write("ok", now() - 60), 1);
        assert_eq!(write("ok", now() - 3 * 3600), 0);
        assert_eq!(write("network", now() - 60), 0, "nobody knows when it last answered");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_note_about_sessions_holds_two_numbers_and_is_written_once() {
        let d = tmp("note");
        let f = on(&d);
        let mut alone = playing(0);
        alone.lobby = None;
        assert_eq!(f.lobby_note(&[fx("steam", "1", "Anna", Presence::Online, None)]), None, "nobody plays");
        assert_eq!(f.lobby_note(&[playing(7), alone.clone()]).as_deref(), Some("friends steam: 2 in a game, 1 with a lobby"));
        assert_eq!(f.lobby_note(&[alone.clone(), playing(8)]), None, "the same numbers");
        assert_eq!(f.lobby_note(&[alone]).as_deref(), Some("friends steam: 1 in a game, 0 with a lobby"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn coming_back_asks_only_for_old_news_and_a_dead_steam_sign_in_is_read_again_rarely() {
        let d = tmp("nudge");
        let f = on(&d);
        assert!(f.old_news(), "nothing was read yet");
        f.apply("steam", Ok(vec![]), None);
        assert!(!f.old_news() && !f.reread_due());
        age(&f, "steam", 3);
        assert!(f.old_news());
        f.apply("steam", Err("network"), None);
        assert!(!f.old_news() && !f.reread_due(), "a failure is a try, and no sign-in that ran out");
        f.apply("steam", Err("expired"), None);
        assert!(f.reread_due());
        assert!(!f.reread_due(), "not again for hours");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_look_that_panicked_does_not_stop_the_next_ones() {
        let turn = Mutex::new(());
        let fell = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _g = free(&turn).unwrap();
            assert!(free(&turn).is_none(), "somebody has it");
            panic!("meant to");
        }));
        assert!(fell.is_err() && free(&turn).is_some());
    }

    #[test]
    fn sign_out_and_off_remove_the_friends_from_disk() {
        let d = tmp("disk");
        let f = on(&d);
        f.apply("steam", Ok(vec![fx("steam", "1", "Anna", Presence::Online, None)]), None);
        f.apply("xbox", Ok(vec![fx("xbox", "9", "KnightX", Presence::Online, None)]), None);
        let text = std::fs::read_to_string(d.join("friends-cache.json")).unwrap();
        assert!(text.contains("Anna") && text.contains("KnightX"));
        f.forget("xbox");
        let text = std::fs::read_to_string(d.join("friends-cache.json")).unwrap();
        assert!(text.contains("Anna") && !text.contains("KnightX"));
        let left = |name: &str| {
            let files = std::fs::read_dir(&d).unwrap().flatten().filter_map(|e| std::fs::read_to_string(e.path()).ok());
            files.filter(|t| t.contains(name)).count()
        };
        assert_eq!(left("KnightX"), 0, "nor in a copy of the file");
        f.apply("steam", Ok(vec![fx("steam", "1", "Anna", Presence::Online, None)]), None);
        f.forget_all();
        assert!(!d.join("friends-cache.json").exists());
        assert_eq!(left("Anna"), 0);
        assert!(f.view().people.is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn links_are_stored_and_survive_a_restart() {
        let d = tmp("links");
        let f = on(&d);
        f.apply("steam", Ok(vec![fx("steam", "1", "Rytsar", Presence::Online, None)]), None);
        f.apply("xbox", Ok(vec![fx("xbox", "9", "KnightX", Presence::Offline, None)]), None);
        assert_eq!(f.view().people.len(), 2);
        assert!(f.link("steam:1", "xbox:9"));
        assert!(!f.link("steam:1", "epic:nope"));
        assert_eq!(f.view().people.len(), 1);
        f.save_cfg(&f.cfg());
        let g = Friends::open(&d);
        g.cfg.lock().unwrap().enabled = true;
        g.apply("steam", Ok(vec![fx("steam", "1", "Rytsar", Presence::Online, None)]), None);
        g.apply("xbox", Ok(vec![fx("xbox", "9", "KnightX", Presence::Offline, None)]), None);
        assert_eq!(g.view().people.len(), 1, "the link was read back from friends.json");
        assert!(g.unlink("steam:1"));
        assert_eq!(g.view().people.len(), 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_game_found_by_title_gets_its_steam_appid_and_ea_is_a_platform() {
        let d = tmp("art");
        let f = on(&d);
        f.apply("xbox", Ok(vec![fx("xbox", "9", "HaloFan", Presence::Online, Some("Halo Infinite"))]), None);
        f.apply("ea", Ok(vec![fx("ea", "7", "Vik", Presence::Online, Some("Apex Legends"))]), None);
        assert!(f.view().people.iter().all(|p| p.game.as_ref().is_some_and(|g| g.appid.is_none())));
        f.art.lock().unwrap().insert(hex_sources::normalize_title("Halo Infinite"), 1240440);
        f.art.lock().unwrap().insert(hex_sources::normalize_title("Apex Legends"), 0);
        let v = f.view();
        let halo = v.people.iter().find(|p| p.name == "HaloFan").unwrap();
        assert_eq!(halo.game.as_ref().unwrap().appid, Some(1240440));
        assert_eq!(v.people.iter().find(|p| p.name == "Vik").unwrap().game.as_ref().unwrap().appid, None, "0 = looked up, nothing found");
        assert!(PLATFORMS.contains(&"ea") && v.platforms.iter().any(|p| p.platform == "ea"));
        f.forget_all();
        assert!(f.art.lock().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_rate_gate_lets_one_request_series_through() {
        let d = tmp("gate");
        let f = Friends::open(&d);
        assert!(f.gate("steam"));
        assert!(!f.gate("steam"), "a second call within the gap is refused");
        assert!(f.gate("epic"), "platforms have their own gate");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn failures_map_to_plain_codes_without_secrets() {
        assert_eq!(status_code(&AccError::NeedsSession), "expired");
        assert_eq!(status_code(&AccError::Auth("TOKEN-SECRET".into())), "expired");
        assert_eq!(status_code(&AccError::RateLimited), "rate");
        assert_eq!(status_code(&AccError::Network("x".into())), "network");
        assert_eq!(status_code(&AccError::Parse("xbox-child".into())), "xbox-child");
        assert_eq!(status_code(&AccError::Parse("other".into())), "error");
    }

    #[test]
    fn joining_is_off_until_switched_on_and_a_lobby_never_reaches_the_disk() {
        let d = tmp("social");
        let f = Friends::open(&d);
        lock(&f.cfg).enabled = true;
        f.apply("steam", Ok(vec![playing(109775241005993000)]), None);
        assert_eq!(f.view().people[0].join, None, "off by default");
        f.set_social(|s| s.on = true);
        let v = f.view();
        assert_eq!(v.people[0].join.as_deref(), Some("steam:76561198000000002"));
        f.mute(&["steam:76561198000000002".into()], true);
        assert_eq!(f.view().muted, [v.people[0].key.clone()]);
        assert!(!serde_json::to_string(&f.view()).unwrap().contains("109775241005993000"));
        for e in std::fs::read_dir(&d).unwrap().flatten().filter(|e| e.path().is_file()) {
            assert!(!String::from_utf8_lossy(&std::fs::read(e.path()).unwrap()).contains("109775241005993000"), "{:?}", e.path());
        }
        // after a restart the switch stays, the session is gone
        let f = Friends::open(&d);
        assert!(f.social().on && !f.social().announce && f.joinable().is_empty());
        assert_eq!(f.view().people[0].join, None);
        assert_eq!(f.accounts_of("steam:76561198000000002").unwrap().len(), 1);
        // friends off takes the consent to invitations back, and on again does not give it by itself
        let mut c = lock(&f.cfg);
        assert!(!c.switch(true, false) && c.social.on, "on already");
        assert!(!c.switch(false, true) && !c.enabled && !c.social.on);
        assert!(c.switch(true, false) && c.enabled && !c.social.on, "a sign-in is no consent");
        assert!(!c.switch(true, true) && c.social.on, "friends that came on by a sign-in, then the page of the setup");
    }
}
