//! The accounts service: stored keys, card state, sync, sign-out. No Tauri, no UI: the app wires windows to it.
use crate::error::{AccError, Result};
use crate::handover::Handover;
use crate::http::Http;
use crate::vault::{write_atomic, Credential, Vault};
use crate::{epic, gog, nav, playtimes, steam};
use hex_core::{AccountInfo, AccountState, ScannedGame, Source};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Stores that can sign in (Riot, Battle.net and Ubisoft have no usable library API: see docs/ACCOUNTS-RESEARCH.md).
pub fn can_sign_in(s: Source) -> bool {
    matches!(s, Source::Steam | Source::Epic | Source::Gog | Source::Ea)
}

/// The stores that get a card, in launcher-bar order.
pub fn card_sources() -> Vec<Source> {
    Source::ALL
        .iter()
        .copied()
        .filter(|s| {
            !s.is_small()
                && !matches!(
                    s,
                    Source::Custom
                        | Source::Xbox
                        | Source::Hydra
                        | Source::Thirdparty
                        | Source::Emulators
                        | Source::Heroic
                        | Source::Lutris
                        | Source::Rockstar
                        | Source::Amazon
                        | Source::Itch
                        | Source::Crossover
                )
        })
        .collect()
}

/// No secrets here: what the cards show plus name caches.
#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct CacheFile {
    schema_version: u32,
    stores: BTreeMap<String, StoreMeta>,
    epic_catalog: BTreeMap<String, epic::CatalogEntry>,
    /// App name -> its entry in `epic_catalog`.
    epic_apps: BTreeMap<String, String>,
    gog_products: BTreeMap<String, gog::ProductEntry>,
    /// Store -> what it said about play time (`playtimes`).
    play_times: BTreeMap<String, playtimes::Times>,
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct StoreMeta {
    display_name: Option<String>,
    owned_count: Option<u32>,
    last_sync: Option<i64>,
    expired: bool,
    error: Option<String>,
}

/// Local knowledge that helps a sync.
#[derive(Default)]
pub struct SyncHints {
    /// appid -> title from the local scan (names for the userdata fallback).
    pub steam_known_names: BTreeMap<u32, String>,
    /// steamid -> (persona, most recent) from loginusers.vdf.
    pub steam_local: BTreeMap<String, (String, bool)>,
    /// Native ids of this store's games that are installed or were played lately: their play time is asked for first.
    pub recent: BTreeSet<String>,
    /// Native ids of games the user hid: never asked about one by one.
    pub hidden: BTreeSet<String>,
    /// Play time the store's own client keeps on this PC (GOG Galaxy): not asked for online.
    pub local_times: BTreeMap<String, (u64, Option<i64>)>,
}

pub struct SyncOutcome {
    pub games: Vec<ScannedGame>,
    /// false = a degraded answer (fallback, failed chunks, early end of paging, empty list): the library may only add games.
    pub complete: bool,
    pub display_name: Option<String>,
}

pub struct Accounts {
    root: PathBuf,
    vault: Mutex<Vault>,
    cache: Mutex<CacheFile>,
    busy: Mutex<BTreeMap<Source, AccountState>>,
    /// Bumped by every sign-out: work that started before it must not store anything afterwards.
    epochs: Mutex<BTreeMap<Source, u64>>,
    /// One sync (or sign-out cleanup) of a store at a time: a rotating refresh token must not be spent twice.
    locks: Mutex<BTreeMap<Source, Arc<Mutex<()>>>>,
}

impl Accounts {
    pub fn open(root: &Path) -> Accounts {
        Accounts::open_with(root, hex_platform::Platform::shared().sealer_arc())
    }

    /// Same, with an explicit sealer (tests use an in-memory one so they never touch the OS key store).
    pub fn open_with(root: &Path, sealer: Arc<dyn hex_platform::Sealer>) -> Accounts {
        let cache: CacheFile = std::fs::read(root.join("accounts-cache.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Accounts {
            root: root.to_path_buf(),
            vault: Mutex::new(Vault::open_with(&root.join("accounts.dat"), sealer)),
            cache: Mutex::new(cache),
            busy: Mutex::new(BTreeMap::new()),
            epochs: Mutex::new(BTreeMap::new()),
            locks: Mutex::new(BTreeMap::new()),
        }
    }

    /// `<data>\webview\accounts\<store>`: the store's own WebView2 profile (cookies, local storage).
    pub fn profile_dir(&self, s: Source) -> PathBuf {
        self.root.join("webview").join("accounts").join(s.as_str())
    }

    fn save_cache(&self, c: &CacheFile) {
        if let Ok(b) = serde_json::to_vec_pretty(c) {
            let _ = write_atomic(&self.root.join("accounts-cache.json"), &b);
        }
    }

    fn meta_mut<R>(&self, s: Source, f: impl FnOnce(&mut StoreMeta) -> R) -> R {
        let mut c = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        c.schema_version = 1;
        let r = f(c.stores.entry(s.as_str().to_string()).or_default());
        self.save_cache(&c);
        r
    }

    /// Current sign-out generation of a store (see `epochs`).
    pub fn epoch(&self, s: Source) -> u64 {
        self.epochs.lock().unwrap_or_else(|e| e.into_inner()).get(&s).copied().unwrap_or(0)
    }

    /// The per-store lock that serialises syncs and the sign-out cleanup.
    pub fn sync_lock(&self, s: Source) -> Arc<Mutex<()>> {
        self.locks.lock().unwrap_or_else(|e| e.into_inner()).entry(s).or_default().clone()
    }

    /// Put a key into the vault unless the store was signed out since `epoch` was read. Checked under the vault lock, and
    /// `sign_out_keys` bumps the epoch under the same lock, so a late write can never revive a signed-out account.
    fn put_checked(&self, s: Source, c: Credential, epoch: Option<u64>) -> Result<()> {
        let mut v = self.vault.lock().unwrap_or_else(|e| e.into_inner());
        if epoch.is_some_and(|e| e != self.epoch(s)) {
            return Err(AccError::Cancelled);
        }
        v.put(s, c)
    }

    pub fn credential(&self, s: Source) -> Option<Credential> {
        self.vault.lock().unwrap_or_else(|e| e.into_inner()).get(s)
    }

    /// Sign-ins that are not a library store (Xbox, for the friends panel).
    pub fn named_credential(&self, key: &str) -> Option<Credential> {
        self.vault.lock().unwrap_or_else(|e| e.into_inner()).get_key(key)
    }

    pub fn put_named(&self, key: &str, c: Credential) -> Result<()> {
        self.vault.lock().unwrap_or_else(|e| e.into_inner()).put_key(key, c)
    }

    /// Stores a refreshed named sign-in only while it is still there: a sign-out that happened meanwhile stays a sign-out.
    pub fn put_named_if_present(&self, key: &str, c: Credential) -> Result<()> {
        let mut v = self.vault.lock().unwrap_or_else(|e| e.into_inner());
        if v.get_key(key).is_none() {
            return Err(AccError::Cancelled);
        }
        v.put_key(key, c)
    }

    pub fn remove_named(&self, key: &str) -> Result<()> {
        self.vault.lock().unwrap_or_else(|e| e.into_inner()).remove_key(key)
    }

    pub fn handover(&self) -> Handover {
        self.vault.lock().unwrap_or_else(|e| e.into_inner()).handover().clone()
    }

    /// See `Vault::transact`.
    pub(crate) fn transact<R>(&self, f: impl FnOnce(&mut BTreeMap<String, Credential>, &mut Handover) -> R) -> Result<R> {
        self.vault.lock().unwrap_or_else(|e| e.into_inner()).transact(f)
    }

    /// The card of a sign-in that came from another device.
    pub(crate) fn note_brought(&self, s: Source, name: Option<String>) {
        self.meta_mut(s, |m| *m = StoreMeta { display_name: name, ..Default::default() });
    }

    /// Epic key with a fresh access token for a read-only call (friends): refreshed and stored when it has under 10 minutes left.
    pub fn fresh_epic(&self, http: &dyn Http) -> Result<Credential> {
        let cred = self.credential(Source::Epic).ok_or_else(|| AccError::Auth("not signed in".into()))?;
        let epoch = self.epoch(Source::Epic);
        let fresh = epic::ensure_fresh(http, &cred)?;
        if fresh != cred {
            self.put_checked(Source::Epic, fresh.clone(), Some(epoch))?;
        }
        Ok(fresh)
    }

    /// Transient state while a window or a sync is running (not persisted). `None` clears it.
    pub fn set_busy(&self, s: Source, st: Option<AccountState>) {
        let mut b = self.busy.lock().unwrap_or_else(|e| e.into_inner());
        match st {
            Some(st) => b.insert(s, st),
            None => b.remove(&s),
        };
    }

    /// The card for one store. `launcher_installed` and `local_name` come from the app (adapter detection, loginusers.vdf).
    pub fn info(&self, s: Source, launcher_installed: bool, local_name: Option<String>) -> AccountInfo {
        let meta = self.cache.lock().unwrap_or_else(|e| e.into_inner()).stores.get(s.as_str()).cloned().unwrap_or_default();
        let signed = can_sign_in(s) && self.credential(s).is_some();
        let state = if !can_sign_in(s) {
            AccountState::Unsupported
        } else if let Some(b) = self.busy.lock().unwrap_or_else(|e| e.into_inner()).get(&s) {
            *b
        } else if !signed {
            AccountState::SignedOut
        } else if meta.expired {
            AccountState::Expired
        } else {
            AccountState::SignedIn
        };
        AccountInfo {
            source: s,
            name: s.display_name().to_string(),
            launcher_installed,
            can_sign_in: can_sign_in(s),
            beta: s == Source::Ea,
            state,
            display_name: if signed { meta.display_name } else { None },
            owned_count: if signed { meta.owned_count } else { None },
            last_sync: if signed { meta.last_sync } else { None },
            local_name: if s == Source::Steam { local_name } else { None },
            error: meta.error,
            account_id: if signed { self.credential(s).and_then(|c| c.user_id).filter(|id| !id.is_empty()) } else { None },
        }
    }

    /// A sign-in finished: keep the credential, clear old errors.
    pub fn store_credential(&self, s: Source, c: Credential) -> Result<()> {
        self.store_credential_at(s, c, None)
    }

    /// Like `store_credential`, but refused (`Cancelled`) when the store was signed out after `epoch` was read.
    pub fn store_credential_at(&self, s: Source, c: Credential, epoch: Option<u64>) -> Result<()> {
        if !can_sign_in(s) {
            return Err(AccError::Unsupported("this store has no sign-in"));
        }
        let name = c.display_name.clone();
        self.put_checked(s, c, epoch)?;
        self.meta_mut(s, |m| {
            m.expired = false;
            m.error = None;
            if name.is_some() {
                m.display_name = name;
            }
        });
        Ok(())
    }

    /// Remember a failure for the card: a short code (`AccError::code`, or one of the app's own), no secrets.
    /// `expired` flips the card to "нужно войти снова".
    pub fn note_failure(&self, s: Source, msg: &str, expired: bool) {
        self.meta_mut(s, |m| {
            m.error = Some(msg.to_string());
            if expired {
                m.expired = true;
            }
        });
    }

    /// A failure that is not the account's fault (offline, VPN, store outage): shown on the card, the account stays signed in.
    pub fn note_soft_failure(&self, s: Source, msg: &str) {
        self.note_failure(s, msg, false);
    }

    /// Epic / GOG: authorization code -> credential (with the account name) -> stored.
    pub fn complete_with_code(&self, s: Source, code: &str, http: &dyn Http) -> Result<()> {
        self.complete_with_code_at(s, code, http, None)
    }

    pub fn complete_with_code_at(&self, s: Source, code: &str, http: &dyn Http, epoch: Option<u64>) -> Result<()> {
        let mut c = match s {
            Source::Epic => epic::exchange_code(http, code)?,
            Source::Gog => gog::exchange_code(http, code)?,
            _ => return Err(AccError::Unsupported("no code flow for this store")),
        };
        if s == Source::Gog {
            c.display_name = gog::display_name(http, &c);
        }
        self.store_credential_at(s, c, epoch)?;
        // maybe another account than before. Only now: a sign-in that failed keeps what the old one had
        self.update_cache(|c| {
            c.play_times.remove(s.as_str());
        });
        Ok(())
    }

    /// Refresh the key if needed, fetch the owned games, update the card. Steam and EA return `NeedsSession` when the cached
    /// token is dead: the app then re-reads it from the store's WebView profile (`store_credential`) and calls this once more.
    /// `Cancelled`: the store was signed out meanwhile, nothing was stored. The caller holds `sync_lock(s)`.
    pub fn sync(&self, s: Source, http: &dyn Http, hints: &SyncHints) -> Result<SyncOutcome> {
        let epoch = self.epoch(s);
        let mut res = self.sync_inner(s, http, hints, epoch);
        // an empty list is no proof of an empty library (private profile, hiccup): never a reason to remove games
        if let Ok(o) = &mut res {
            if o.games.is_empty() {
                o.complete = false;
            }
        }
        // signed out while this ran: the card and the caches stay as sign-out left them
        if self.epoch(s) != epoch {
            return Err(AccError::Cancelled);
        }
        match &res {
            Ok(o) => {
                let n = o.games.len() as u32;
                let (name, complete) = (o.display_name.clone(), o.complete);
                self.meta_mut(s, |m| {
                    // a degraded answer never lowers the count: the library keeps the games it has
                    m.owned_count = Some(if complete { n } else { m.owned_count.unwrap_or(0).max(n) });
                    m.last_sync = Some(crate::util::now_unix());
                    m.expired = false;
                    m.error = if complete { None } else { Some("sync-partial".to_string()) };
                    if name.is_some() {
                        m.display_name = name;
                    }
                });
            }
            Err(e @ AccError::Auth(_)) => self.note_failure(s, e.code(), true),
            Err(AccError::NeedsSession | AccError::Cancelled) => {} // the app decides: retry with a fresh session or `note_failure(.., true)`
            Err(e) => self.note_failure(s, e.code(), false),
        }
        res
    }

    fn sync_inner(&self, s: Source, http: &dyn Http, hints: &SyncHints, epoch: u64) -> Result<SyncOutcome> {
        let cred = self.credential(s).ok_or_else(|| AccError::Auth("not signed in".into()))?;
        match s {
            Source::Steam => {
                let o = steam::fetch_owned(http, &cred, &hints.steam_known_names, &steam::Retry::default())?;
                let name = cred.user_id.as_deref().and_then(|id| steam::display_name(http, id, &hints.steam_local));
                Ok(SyncOutcome { games: o.games, complete: o.complete, display_name: name })
            }
            Source::Epic => {
                let fresh = epic::ensure_fresh(http, &cred)?;
                if fresh != cred {
                    self.put_checked(s, fresh.clone(), Some(epoch))?;
                }
                let (mut cache, mut apps) = {
                    let c = self.cache.lock().unwrap_or_else(|e| e.into_inner());
                    (c.epic_catalog.clone(), c.epic_apps.clone())
                };
                let r = epic::fetch_owned(http, &fresh, &mut cache, &mut apps);
                if self.epoch(s) == epoch {
                    self.update_cache(|c| {
                        c.epic_catalog = cache;
                        c.epic_apps = apps;
                    });
                }
                let mut o = r?;
                let got = playtimes::epic(http, &fresh, crate::util::now_unix());
                self.with_times(s, epoch, &mut o.games, |t| *t = got.unwrap_or_else(|| std::mem::take(t)));
                Ok(SyncOutcome { games: o.games, complete: o.complete, display_name: fresh.display_name })
            }
            Source::Gog => {
                let mut fresh = gog::ensure_fresh(http, &cred)?;
                if fresh.display_name.is_none() {
                    fresh.display_name = gog::display_name(http, &fresh);
                }
                if fresh != cred {
                    self.put_checked(s, fresh.clone(), Some(epoch))?;
                }
                let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner()).gog_products.clone();
                let r = gog::fetch_owned(http, &fresh, &mut cache);
                if self.epoch(s) == epoch {
                    self.update_cache(|c| c.gog_products = cache);
                }
                let mut o = r?;
                let ids: Vec<String> =
                    o.games.iter().map(|g| g.native_id.clone()).filter(|id| !hints.local_times.contains_key(id) && !hints.hidden.contains(id)).collect();
                self.with_times(s, epoch, &mut o.games, |t| {
                    playtimes::refresh(t, &ids, &hints.recent, crate::util::now_unix(), |id| playtimes::gog(http, &fresh, id));
                });
                for g in &mut o.games {
                    if let Some((secs, last)) = hints.local_times.get(&g.native_id) {
                        g.playtime_secs = g.playtime_secs.max(*secs);
                        g.last_played = g.last_played.max(*last);
                    }
                }
                Ok(SyncOutcome { games: o.games, complete: o.complete, display_name: fresh.display_name })
            }
            Source::Ea => {
                let (mut o, slugs) = crate::ea::fetch_owned(http, &cred)?;
                let bearer = crate::ea::bearer(&cred)?;
                let ids: Vec<String> = o.games.iter().map(|g| g.native_id.clone()).filter(|id| slugs.contains_key(id) && !hints.hidden.contains(id)).collect();
                self.with_times(s, epoch, &mut o.games, |t| {
                    playtimes::refresh(t, &ids, &hints.recent, crate::util::now_unix(), |id| playtimes::ea(http, &bearer, &slugs[id]));
                });
                Ok(SyncOutcome { games: o.games, complete: o.complete, display_name: None })
            }
            _ => Err(AccError::Unsupported("this store has no account")),
        }
    }

    /// Lets `f` bring the kept play times of a store up to date, then writes them into `games`. The lock is not held while it asks.
    fn with_times(&self, s: Source, epoch: u64, games: &mut [ScannedGame], f: impl FnOnce(&mut playtimes::Times)) {
        let mut t = self.cache.lock().unwrap_or_else(|e| e.into_inner()).play_times.get(s.as_str()).cloned().unwrap_or_default();
        f(&mut t);
        for g in games {
            if let Some(p) = t.get(&g.native_id) {
                g.playtime_secs = g.playtime_secs.max(p.secs);
                g.last_played = g.last_played.max(p.last);
            }
        }
        if self.epoch(s) == epoch {
            self.update_cache(|c| {
                c.play_times.insert(s.as_str().to_string(), t);
            });
        }
    }

    fn update_cache(&self, f: impl FnOnce(&mut CacheFile)) {
        let mut c = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut c);
        self.save_cache(&c);
    }

    /// Where Epic's cloud finds the saves of a game, in Epic's own words: of the Windows build and of the macOS build. `None`: Epic names
    /// no folder, or the library was not read yet.
    pub fn epic_saves(&self, app_name: &str) -> Option<(Option<String>, Option<String>)> {
        let c = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        let e = c.epic_catalog.get(c.epic_apps.get(app_name)?)?;
        (e.save.is_some() || e.save_mac.is_some()).then(|| (e.save.clone(), e.save_mac.clone()))
    }

    /// First half of "Выйти": bumps the sign-out generation (so a running sync or sign-in stores nothing any more), deletes the
    /// key, forgets the card and this store's name caches. Returns the key that was stored (for the server-side revoke).
    pub fn sign_out_keys(&self, s: Source) -> Result<Option<Credential>> {
        let old = {
            let mut v = self.vault.lock().unwrap_or_else(|e| e.into_inner());
            *self.epochs.lock().unwrap_or_else(|e| e.into_inner()).entry(s).or_insert(0) += 1;
            let old = v.get(s);
            v.remove(s)?;
            old
        };
        let mut c = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        c.stores.insert(s.as_str().to_string(), StoreMeta::default());
        c.play_times.remove(s.as_str());
        match s {
            Source::Epic => {
                c.epic_catalog.clear();
                c.epic_apps.clear();
            }
            Source::Gog => c.gog_products.clear(),
            _ => {}
        }
        self.save_cache(&c);
        drop(c);
        self.set_busy(s, None);
        Ok(old)
    }

    /// Second half: remove the store's WebView profile folder (that profile IS the session for Steam and EA). The folder may be
    /// locked for a moment by a closing WebView2: a few retries. `Err` = still there; the next sign-in without a key
    /// tries again and refuses to start on it, so the old session can never sign the old account back in.
    pub fn remove_profile(&self, s: Source) -> Result<()> {
        remove_session_dir(&self.profile_dir(s))
    }

    /// "Выйти", both halves in one go (tests, simple callers).
    pub fn sign_out(&self, s: Source) -> Result<()> {
        self.sign_out_keys(s)?;
        self.remove_profile(s)
    }

    pub fn login_url(s: Source) -> Option<String> {
        nav::login_url(s)
    }
}

/// Removes the folder of a sign-in window, waiting for a WebView2 that is still closing. No folder is fine; `Err`: it is still there.
pub fn remove_session_dir(dir: &Path) -> Result<()> {
    remove_session_dir_with(dir, &mut std::thread::sleep)
}

/// `pause`: waits between two tries.
fn remove_session_dir_with(dir: &Path, pause: &mut dyn FnMut(std::time::Duration)) -> Result<()> {
    let mut last = None;
    for i in 0..8 {
        match std::fs::remove_dir_all(dir) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => {
                last = Some(e);
                pause(std::time::Duration::from_millis(150 * (i + 1)));
            }
        }
    }
    Err(AccError::Io(format!("profile folder not removed: {}", last.map(|e| e.kind().to_string()).unwrap_or_default())))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::http::mock::MockHttp;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-accsvc-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn epic_http() -> MockHttp {
        let h = MockHttp::default();
        h.on("https://account-public-service-prod03.ol.epicgames.com/", 200, include_str!("../tests/fixtures/epic_token.json"))
            .on(
                "https://library-service.live.use1a.on.epicgames.com/library/api/public/items?includeMetadata=true&platform=Windows&cursor=",
                200,
                include_str!("../tests/fixtures/epic_library_page2.json"),
            )
            .on("https://library-service.live.use1a.on.epicgames.com/library/api/public/items", 200, include_str!("../tests/fixtures/epic_library_page1.json"))
            .on("https://catalog-public-service-prod06.ol.epicgames.com/", 200, include_str!("../tests/fixtures/epic_catalog.json"));
        h
    }

    #[test]
    fn play_time_comes_with_the_sync_stays_when_the_store_is_silent_and_goes_with_the_sign_out() {
        const TIMES: &str = "https://library-service.live.use1a.on.epicgames.com/library/api/public/playtime/account/";
        let root = tmp("playtimes");
        let a = Accounts::open(&root);
        let h = epic_http();
        a.complete_with_code(Source::Epic, "CODE", &h).unwrap();
        let name = a.sync(Source::Epic, &h, &SyncHints::default()).unwrap().games[0].native_id.clone();
        h.on(TIMES, 200, &format!(r#"[{{"artifactId":"{name}","totalTime":7200}}]"#)).on(TIMES, 500, "");
        let secs = |a: &Accounts| a.sync(Source::Epic, &h, &SyncHints::default()).unwrap().games.iter().find(|g| g.native_id == name).unwrap().playtime_secs;
        assert_eq!((secs(&a), secs(&a)), (7200, 7200));
        assert_eq!(secs(&Accounts::open(&root)), 7200, "kept on disk");
        a.sign_out(Source::Epic).unwrap();
        a.complete_with_code(Source::Epic, "CODE", &h).unwrap();
        assert_eq!(secs(&a), 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_folders_of_the_saves_come_with_the_sync_and_go_with_the_sign_out() {
        let root = tmp("epicsaves");
        let a = Accounts::open(&root);
        let h = epic_http();
        a.complete_with_code(Source::Epic, "CODE", &h).unwrap();
        assert_eq!(a.epic_saves("Sugar"), None);
        a.sync(Source::Epic, &h, &SyncHints::default()).unwrap();
        let a = Accounts::open(&root);
        assert_eq!(a.epic_saves("Sugar"), Some((Some("{UserDir}/Studio/Cars/{EpicID}".into()), None)));
        assert_eq!(a.epic_saves("Salt"), Some((None, Some("{AppData}/Studio/Lake".into()))));
        assert_eq!((a.epic_saves("SugarDlcPack"), a.epic_saves("cat-sugar")), (None, None));
        a.sign_out(Source::Epic).unwrap();
        assert_eq!((a.epic_saves("Sugar"), Accounts::open(&root).epic_saves("Sugar")), (None, None));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn sign_in_sync_and_card_states() {
        let d = tmp("flow");
        let acc = Accounts::open(&d);
        let http = epic_http();
        assert_eq!(acc.info(Source::Epic, true, None).state, AccountState::SignedOut);
        assert_eq!(acc.info(Source::Riot, true, None).state, AccountState::Unsupported);
        assert!(!acc.info(Source::Riot, true, None).can_sign_in);
        assert!(acc.info(Source::Ea, false, None).beta);

        acc.complete_with_code(Source::Epic, "CODE", &http).unwrap();
        let out = acc.sync(Source::Epic, &http, &SyncHints::default()).unwrap();
        assert_eq!(out.games.len(), 2);
        let card = acc.info(Source::Epic, true, Some("ignored".into()));
        assert_eq!(card.state, AccountState::SignedIn);
        assert_eq!(card.display_name.as_deref(), Some("Knight"));
        assert_eq!(card.owned_count, Some(2));
        assert!(card.last_sync.is_some() && card.local_name.is_none() && card.error.is_none());
        assert_eq!(
            card.account_id.as_deref(),
            Some("8a1b2c3d4e5f60718293a4b5c6d7e8f9"),
            "the card carries the store account id (the UI merges same accounts by it)"
        );
        assert!(acc.info(Source::Gog, true, None).account_id.is_none(), "signed out: no id");

        // the card survives a restart, the key too
        let acc2 = Accounts::open(&d);
        assert_eq!(acc2.info(Source::Epic, true, None).owned_count, Some(2));
        assert!(acc2.credential(Source::Epic).is_some());

        // busy overlay
        acc.set_busy(Source::Epic, Some(AccountState::Syncing));
        assert_eq!(acc.info(Source::Epic, true, None).state, AccountState::Syncing);
        acc.set_busy(Source::Epic, None);

        // dead refresh token -> "нужно войти снова", key stays so the card can say so
        let dead = MockHttp::default();
        dead.on(
            "https://account-public-service-prod03.ol.epicgames.com/",
            400,
            r#"{"errorCode":"errors.com.epicgames.account.auth_token.invalid_refresh_token"}"#,
        );
        let mut c = acc.credential(Source::Epic).unwrap();
        c.expires_at = Some(5);
        acc.store_credential(Source::Epic, c).unwrap();
        assert!(matches!(acc.sync(Source::Epic, &dead, &SyncHints::default()), Err(AccError::Auth(_))));
        assert_eq!(acc.info(Source::Epic, true, None).state, AccountState::Expired);
        // a sign-in that fails takes nothing away, one that works may be another account
        let kept = || acc.cache.lock().unwrap().play_times.contains_key("epic");
        acc.update_cache(|c| {
            c.play_times.insert("epic".into(), Default::default());
        });
        assert!(acc.complete_with_code(Source::Epic, "CODE2", &dead).is_err() && kept());
        // sign in again clears it
        acc.complete_with_code(Source::Epic, "CODE2", &http).unwrap();
        assert!(!kept());
        assert_eq!(acc.info(Source::Epic, true, None).state, AccountState::SignedIn);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_session_that_is_still_held_goes_a_moment_later_or_counts_as_there() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = tmp("held").join("friends-xbox");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("Cookies"), b"session").unwrap();
        // as WebView2 has it open for a moment after its window
        let mut held = Some(std::fs::File::options().read(true).share_mode(1).open(d.join("Cookies")).unwrap());
        assert!(std::fs::remove_dir_all(&d).is_err() && d.join("Cookies").exists(), "one try is not enough");
        let mut waited = std::time::Duration::ZERO;
        assert!(remove_session_dir_with(&d, &mut |t| waited += t).is_err(), "held for good: told, so that nobody signs in on it");
        assert!(waited >= std::time::Duration::from_secs(3), "WebView2 gets its time: {waited:?}");
        let mut pauses = 0;
        let mut pause = |_| {
            pauses += 1;
            if pauses == 2 {
                held.take();
            }
        };
        remove_session_dir_with(&d, &mut pause).unwrap();
        assert_eq!(pauses, 2);
        assert!(!d.exists());
        remove_session_dir(&d).unwrap();
    }

    #[test]
    fn sign_out_removes_key_card_and_webview_profile() {
        let d = tmp("signout");
        let acc = Accounts::open(&d);
        let http = epic_http();
        acc.complete_with_code(Source::Epic, "CODE", &http).unwrap();
        acc.sync(Source::Epic, &http, &SyncHints::default()).unwrap();
        // pretend WebView2 wrote a profile for epic and for steam
        for s in ["epic", "steam"] {
            let p = d.join("webview").join("accounts").join(s).join("EBWebView").join("Default");
            std::fs::create_dir_all(&p).unwrap();
            std::fs::write(p.join("Cookies"), b"session").unwrap();
        }
        assert!(acc.profile_dir(Source::Epic).join("EBWebView").exists());
        assert!(d.join("accounts.dat").exists());

        acc.sign_out(Source::Epic).unwrap();
        assert!(!acc.profile_dir(Source::Epic).exists(), "profile folder must be gone");
        assert!(d.join("webview").join("accounts").join("steam").exists(), "other stores untouched");
        assert!(acc.credential(Source::Epic).is_none());
        assert!(!d.join("accounts.dat").exists(), "the vault file is deleted with its last key");
        let card = acc.info(Source::Epic, true, None);
        assert_eq!((card.state, card.display_name, card.owned_count), (AccountState::SignedOut, None, None));
        // and it stays gone after a restart
        assert!(Accounts::open(&d).credential(Source::Epic).is_none());
        // signing out twice is fine
        acc.sign_out(Source::Epic).unwrap();
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn cache_file_has_no_secrets() {
        let d = tmp("nosecret");
        let acc = Accounts::open(&d);
        let http = epic_http();
        acc.complete_with_code(Source::Epic, "CODE", &http).unwrap();
        acc.sync(Source::Epic, &http, &SyncHints::default()).unwrap();
        let text = std::fs::read_to_string(d.join("accounts-cache.json")).unwrap();
        for secret in ["eg1~AAA", "eg1~BBB", "CODE", "access", "refresh"] {
            assert!(!text.contains(secret), "{secret} leaked into accounts-cache.json");
        }
        assert!(text.contains("Knight"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn steam_needs_session_is_not_an_error_state() {
        let d = tmp("steamsess");
        let acc = Accounts::open(&d);
        let c = steam::credential_from_cookie("76561198000000001%7C%7Ceyj.e30.sig").unwrap();
        acc.store_credential(Source::Steam, c).unwrap();
        let http = MockHttp::default();
        http.on("https://api.steampowered.com/", 401, "");
        assert!(matches!(acc.sync(Source::Steam, &http, &SyncHints::default()), Err(AccError::NeedsSession)));
        assert_eq!(acc.info(Source::Steam, true, Some("Рыцарь".into())).state, AccountState::SignedIn);
        assert_eq!(acc.info(Source::Steam, true, Some("Рыцарь".into())).local_name.as_deref(), Some("Рыцарь"));
        acc.note_failure(Source::Steam, "session expired", true);
        assert_eq!(acc.info(Source::Steam, true, None).state, AccountState::Expired);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn sign_out_during_a_sync_stores_nothing_and_blocks_a_late_sign_in() {
        let d = tmp("race");
        let acc = Accounts::open(&d);
        let http = epic_http();
        acc.complete_with_code(Source::Epic, "CODE", &http).unwrap();
        let before = acc.epoch(Source::Epic);
        // a sign-in window that already produced its key, then the user signs out
        let late = acc.credential(Source::Epic).unwrap();
        acc.sign_out_keys(Source::Epic).unwrap();
        assert_eq!(acc.epoch(Source::Epic), before + 1);
        assert!(matches!(acc.store_credential_at(Source::Epic, late.clone(), Some(before)), Err(AccError::Cancelled)));
        assert!(acc.credential(Source::Epic).is_none(), "a key that arrived after sign-out must not come back");
        // a plain sign-in (no epoch) still works
        acc.store_credential(Source::Epic, late).unwrap();
        assert!(acc.credential(Source::Epic).is_some());
        // sync that was overtaken by a sign-out: Cancelled, the card stays signed out, caches stay empty
        let c = acc.credential(Source::Epic).unwrap();
        let mut expired = c.clone();
        expired.expires_at = Some(5);
        acc.store_credential(Source::Epic, expired).unwrap();
        struct SignOutOnFirstCall<'a>(&'a Accounts, MockHttp);
        impl Http for SignOutOnFirstCall<'_> {
            fn get(&self, u: &str, h: &[(&str, &str)]) -> Result<crate::http::Resp> {
                let _ = self.0.sign_out_keys(Source::Epic);
                self.1.get(u, h)
            }
            fn post_form(&self, u: &str, h: &[(&str, &str)], f: &[(&str, &str)]) -> Result<crate::http::Resp> {
                self.1.post_form(u, h, f)
            }
            fn post_json(&self, u: &str, h: &[(&str, &str)], b: &str) -> Result<crate::http::Resp> {
                self.1.post_json(u, h, b)
            }
            fn delete(&self, u: &str, h: &[(&str, &str)]) -> Result<crate::http::Resp> {
                self.1.delete(u, h)
            }
        }
        let racing = SignOutOnFirstCall(&acc, epic_http());
        assert!(matches!(acc.sync(Source::Epic, &racing, &SyncHints::default()), Err(AccError::Cancelled)));
        assert!(acc.credential(Source::Epic).is_none(), "the refreshed key was not written back");
        let card = acc.info(Source::Epic, true, None);
        assert_eq!((card.state, card.owned_count, card.error), (AccountState::SignedOut, None, None));
        assert!(!std::fs::read_to_string(d.join("accounts-cache.json")).unwrap_or_default().contains("Rocket League"), "name caches stay empty after sign-out");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn degraded_answers_are_marked_incomplete_and_failures_have_codes() {
        let d = tmp("partial");
        let acc = Accounts::open(&d);
        // Epic: the catalog answers 500 -> games missing -> incomplete, card keeps the count and says so
        let h = MockHttp::default();
        h.on("https://account-public-service-prod03.ol.epicgames.com/", 200, include_str!("../tests/fixtures/epic_token.json"))
            .on(
                "https://library-service.live.use1a.on.epicgames.com/library/api/public/items?includeMetadata=true&platform=Windows&cursor=",
                200,
                include_str!("../tests/fixtures/epic_library_page2.json"),
            )
            .on("https://library-service.live.use1a.on.epicgames.com/library/api/public/items", 200, include_str!("../tests/fixtures/epic_library_page1.json"))
            .on("https://catalog-public-service-prod06.ol.epicgames.com/", 500, "");
        acc.complete_with_code(Source::Epic, "CODE", &h).unwrap();
        let out = acc.sync(Source::Epic, &h, &SyncHints::default()).unwrap();
        assert!(!out.complete);
        assert_eq!(acc.info(Source::Epic, true, None).error.as_deref(), Some("sync-partial"));
        // a full answer clears it
        let ok = epic_http();
        assert!(acc.sync(Source::Epic, &ok, &SyncHints::default()).unwrap().complete);
        assert_eq!(acc.info(Source::Epic, true, None).error, None);
        // network failure -> code, still signed in
        let down = MockHttp::default();
        let mut c = acc.credential(Source::Epic).unwrap();
        c.expires_at = Some(i64::MAX / 2);
        acc.store_credential(Source::Epic, c).unwrap();
        assert!(acc.sync(Source::Epic, &down, &SyncHints::default()).is_err());
        let card = acc.info(Source::Epic, true, None);
        assert_eq!((card.state, card.error.as_deref()), (AccountState::SignedIn, Some("network")));
        assert_eq!(AccError::Parse("ea-site-changed".into()).code(), "ea-site-changed");
        assert_eq!(AccError::Parse("ea-site-changed: graphql error".into()).code(), "ea-site-changed");
        assert_eq!(AccError::RateLimited.code(), "rate-limited");
        let _ = std::fs::remove_dir_all(&d);
    }
}
