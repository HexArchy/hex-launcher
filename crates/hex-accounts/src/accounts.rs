//! The accounts service: stored keys, card state, sync, sign-out. No Tauri, no UI: the app wires windows to it.
use crate::error::{AccError, Result};
use crate::http::Http;
use crate::vault::{write_atomic, Credential, Vault};
use crate::{epic, gog, nav, steam, urls};
use hex_core::{AccountInfo, AccountState, ScannedGame, Source};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Stores that can sign in (Riot, Battle.net and Ubisoft have no usable library API: see docs/ACCOUNTS-RESEARCH.md).
pub fn can_sign_in(s: Source) -> bool {
    matches!(s, Source::Steam | Source::Epic | Source::Gog | Source::Ea)
}

/// The stores that get a card, in launcher-bar order.
pub fn card_sources() -> Vec<Source> {
    Source::ALL.iter().copied().filter(|s| *s != Source::Custom).collect()
}

/// No secrets here: what the cards show plus name caches.
#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct CacheFile {
    schema_version: u32,
    stores: BTreeMap<String, StoreMeta>,
    epic_catalog: BTreeMap<String, epic::CatalogEntry>,
    gog_products: BTreeMap<String, gog::ProductEntry>,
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

/// Local knowledge that helps a sync (Steam only).
#[derive(Default)]
pub struct SyncHints {
    /// appid -> title from the local scan (names for the userdata fallback).
    pub steam_known_names: BTreeMap<u32, String>,
    /// steamid -> (persona, most recent) from loginusers.vdf.
    pub steam_local: BTreeMap<String, (String, bool)>,
}

pub struct SyncOutcome {
    pub games: Vec<ScannedGame>,
    pub display_name: Option<String>,
}

pub struct Accounts {
    root: PathBuf,
    vault: Mutex<Vault>,
    cache: Mutex<CacheFile>,
    busy: Mutex<BTreeMap<Source, AccountState>>,
}

impl Accounts {
    pub fn open(root: &Path) -> Accounts {
        let cache: CacheFile = std::fs::read(root.join("accounts-cache.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Accounts { root: root.to_path_buf(), vault: Mutex::new(Vault::open(&root.join("accounts.dat"))), cache: Mutex::new(cache), busy: Mutex::new(BTreeMap::new()) }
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

    pub fn credential(&self, s: Source) -> Option<Credential> {
        self.vault.lock().unwrap_or_else(|e| e.into_inner()).get(s)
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
        }
    }

    /// A sign-in finished: keep the credential, clear old errors.
    pub fn store_credential(&self, s: Source, c: Credential) -> Result<()> {
        if !can_sign_in(s) {
            return Err(AccError::Unsupported("this store has no sign-in"));
        }
        let name = c.display_name.clone();
        self.vault.lock().unwrap_or_else(|e| e.into_inner()).put(s, c)?;
        self.meta_mut(s, |m| {
            m.expired = false;
            m.error = None;
            if name.is_some() {
                m.display_name = name;
            }
        });
        Ok(())
    }

    /// Remember a failure for the card (English diagnostic, no secrets). `expired` flips the card to "нужно войти снова".
    pub fn note_failure(&self, s: Source, msg: &str, expired: bool) {
        self.meta_mut(s, |m| {
            m.error = Some(msg.to_string());
            if expired {
                m.expired = true;
            }
        });
    }

    /// Epic / GOG: authorization code -> credential (with the account name) -> stored.
    pub fn complete_with_code(&self, s: Source, code: &str, http: &dyn Http) -> Result<()> {
        let mut c = match s {
            Source::Epic => epic::exchange_code(http, code)?,
            Source::Gog => gog::exchange_code(http, code)?,
            _ => return Err(AccError::Unsupported("no code flow for this store")),
        };
        if s == Source::Gog {
            c.display_name = gog::display_name(http, &c);
        }
        self.store_credential(s, c)
    }

    /// Refresh the key if needed, fetch the owned games, update the card. Steam and EA return `NeedsSession` when the cached
    /// token is dead: the app then re-reads it from the store's WebView profile (`store_credential`) and calls this once more.
    pub fn sync(&self, s: Source, http: &dyn Http, hints: &SyncHints) -> Result<SyncOutcome> {
        let res = self.sync_inner(s, http, hints);
        match &res {
            Ok(o) => {
                let n = o.games.len() as u32;
                let name = o.display_name.clone();
                self.meta_mut(s, |m| {
                    m.owned_count = Some(n);
                    m.last_sync = Some(crate::util::now_unix());
                    m.expired = false;
                    m.error = None;
                    if name.is_some() {
                        m.display_name = name;
                    }
                });
            }
            Err(AccError::Auth(m)) => self.note_failure(s, m, true),
            Err(AccError::NeedsSession) => {} // the app decides: retry with a fresh session or `note_failure(.., true)`
            Err(e) => self.note_failure(s, &e.to_string(), false),
        }
        res
    }

    fn sync_inner(&self, s: Source, http: &dyn Http, hints: &SyncHints) -> Result<SyncOutcome> {
        let cred = self.credential(s).ok_or_else(|| AccError::Auth("not signed in".into()))?;
        match s {
            Source::Steam => {
                let games = steam::fetch_owned(http, &cred, &hints.steam_known_names, &steam::Retry::default())?;
                let name = cred.user_id.as_deref().and_then(|id| steam::display_name(http, id, &hints.steam_local));
                Ok(SyncOutcome { games, display_name: name })
            }
            Source::Epic => {
                let fresh = epic::ensure_fresh(http, &cred)?;
                if fresh != cred {
                    self.vault.lock().unwrap_or_else(|e| e.into_inner()).put(s, fresh.clone())?;
                }
                let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner()).epic_catalog.clone();
                let r = epic::fetch_owned(http, &fresh, &mut cache);
                self.update_cache(|c| c.epic_catalog = cache);
                Ok(SyncOutcome { games: r?, display_name: fresh.display_name })
            }
            Source::Gog => {
                let fresh = gog::ensure_fresh(http, &cred)?;
                let mut fresh = fresh;
                if fresh.display_name.is_none() {
                    fresh.display_name = gog::display_name(http, &fresh);
                }
                if fresh != cred {
                    self.vault.lock().unwrap_or_else(|e| e.into_inner()).put(s, fresh.clone())?;
                }
                let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner()).gog_products.clone();
                let r = gog::fetch_owned(http, &fresh, &mut cache);
                self.update_cache(|c| c.gog_products = cache);
                Ok(SyncOutcome { games: r?, display_name: fresh.display_name })
            }
            Source::Ea => Ok(SyncOutcome { games: crate::ea::fetch_owned(http, &cred)?, display_name: None }),
            _ => Err(AccError::Unsupported("this store has no account")),
        }
    }

    fn update_cache(&self, f: impl FnOnce(&mut CacheFile)) {
        let mut c = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut c);
        self.save_cache(&c);
    }

    /// "Выйти": the key is deleted, the card forgotten and the store's WebView profile folder removed (that profile IS the
    /// session for Steam and EA). The folder may be locked for a moment by a closing WebView2: a few retries. The app removes
    /// the store's owned games from the library.
    pub fn sign_out(&self, s: Source) -> Result<()> {
        self.vault.lock().unwrap_or_else(|e| e.into_inner()).remove(s)?;
        self.meta_mut(s, |m| *m = StoreMeta::default());
        self.set_busy(s, None);
        let dir = self.profile_dir(s);
        let mut last = None;
        for i in 0..8 {
            match std::fs::remove_dir_all(&dir) {
                Ok(()) => return Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
                Err(e) => {
                    last = Some(e);
                    std::thread::sleep(std::time::Duration::from_millis(150 * (i + 1)));
                }
            }
        }
        Err(AccError::Io(format!("profile folder not removed: {}", last.map(|e| e.kind().to_string()).unwrap_or_default())))
    }

    pub fn download_url(s: Source) -> Option<&'static str> {
        urls::download_url(s)
    }

    pub fn login_url(s: Source) -> Option<String> {
        nav::login_url(s)
    }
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
            .on("https://library-service.live.use1a.on.epicgames.com/library/api/public/items?includeMetadata=true&platform=Windows&cursor=", 200, include_str!("../tests/fixtures/epic_library_page2.json"))
            .on("https://library-service.live.use1a.on.epicgames.com/library/api/public/items", 200, include_str!("../tests/fixtures/epic_library_page1.json"))
            .on("https://catalog-public-service-prod06.ol.epicgames.com/", 200, include_str!("../tests/fixtures/epic_catalog.json"));
        h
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
        dead.on("https://account-public-service-prod03.ol.epicgames.com/", 400, r#"{"errorCode":"errors.com.epicgames.account.auth_token.invalid_refresh_token"}"#);
        let mut c = acc.credential(Source::Epic).unwrap();
        c.expires_at = Some(5);
        acc.store_credential(Source::Epic, c).unwrap();
        assert!(matches!(acc.sync(Source::Epic, &dead, &SyncHints::default()), Err(AccError::Auth(_))));
        assert_eq!(acc.info(Source::Epic, true, None).state, AccountState::Expired);
        // sign in again clears it
        acc.complete_with_code(Source::Epic, "CODE2", &http).unwrap();
        assert_eq!(acc.info(Source::Epic, true, None).state, AccountState::SignedIn);
        let _ = std::fs::remove_dir_all(&d);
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
}
