//! Tauri commands of the Store tab (see docs/store-spec.md). Every command is async, does its work in `spawn_blocking`, and
//! never returns `Err` for network trouble (hex-shop degrades to cached / empty data). `Err` only for bad arguments.

use crate::state::AppState;
use hex_core::{LaunchCmd, Source};
use hex_shop::{CatalogMeta, CatalogPage, CatalogQuery, Deal, DropReport, FreeGame, ImportResult, Owned, OwnedRef, Related, ShopSettings, StoreFront, StoreHome, StoreItem, StorePage, WishItem};
use serde::Serialize;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

type CmdResult<T> = Result<T, String>;

const REFRESH_EVERY: Duration = Duration::from_secs(6 * 3600);
/// The tab asks for a home many times; a network pass is started at most this often.
const REFRESH_MIN_AGE_SECS: i64 = 10 * 60;

#[derive(Serialize, Clone)]
struct Changed {
    what: &'static str,
}

fn shop(app: &AppHandle) -> Arc<hex_shop::ShopService> {
    app.state::<AppState>().shop.clone()
}

/// Games the user owns (installed or bought on a signed-in account): one entry per copy. The store lock is held only here.
fn owned_snapshot(app: &AppHandle) -> Owned {
    let state = app.state::<AppState>();
    let Ok(st) = state.store.lock() else { return Owned::default() };
    let list = st
        .copy_ids()
        .into_iter()
        .filter_map(|id| st.game(&id))
        .filter(|g| g.owned)
        .map(|g| OwnedRef { id: g.id, title: g.title, installed: g.installed })
        .collect();
    Owned::new(list)
}

/// Steam id64 of the signed-in Steam account.
fn steam_id(app: &AppHandle) -> Option<String> {
    app.state::<AppState>().accounts.credential(Source::Steam).and_then(|c| c.user_id)
}

fn emit_changed(app: &AppHandle, what: &'static str) {
    let _ = app.emit("shop-changed", Changed { what });
}

fn emit_badge(app: &AppHandle) {
    let _ = app.emit("shop-badge", shop(app).badge());
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())
}

/// A network pass (rates, free games, specials, wishlist prices, drop check) off the UI thread; announces what changed.
fn refresh_in_background(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || run_refresh(&app));
}

fn run_refresh(app: &AppHandle) -> Option<DropReport> {
    if std::env::var("HEX_NO_SHOP").as_deref() == Ok("1") {
        return None;
    }
    let owned = owned_snapshot(app);
    let report = shop(app).refresh_all(&owned)?;
    emit_changed(app, "home");
    let _ = app.emit("shop-badge", report.badge);
    Some(report)
}

#[tauri::command]
pub async fn shop_home(app: AppHandle) -> CmdResult<StoreHome> {
    let a = app.clone();
    let home = blocking(move || {
        let signed = steam_id(&a).is_some();
        let s = shop(&a);
        let home = s.store_home(&owned_snapshot(&a), signed);
        let age = hex_store::now_unix() - home.updated_at;
        (home, age)
    })
    .await?;
    if home.1 > REFRESH_MIN_AGE_SECS {
        refresh_in_background(&app);
    }
    Ok(home.0)
}

#[tauri::command]
pub async fn shop_free(app: AppHandle) -> CmdResult<Vec<FreeGame>> {
    blocking(move || shop(&app).free_games(&owned_snapshot(&app), true)).await
}

#[tauri::command]
pub async fn shop_deals(app: AppHandle) -> CmdResult<Vec<Deal>> {
    blocking(move || shop(&app).deals(&owned_snapshot(&app), true)).await
}

#[tauri::command]
pub async fn shop_search(app: AppHandle, term: String) -> CmdResult<Vec<StoreItem>> {
    if term.len() > 200 {
        return Err("search text too long".into());
    }
    blocking(move || shop(&app).search(&term, &owned_snapshot(&app))).await
}

#[tauri::command]
pub async fn shop_page(app: AppHandle, key: String, title: Option<String>, lang: Option<String>) -> CmdResult<StorePage> {
    let lang = lang.unwrap_or_else(|| "ru".into());
    blocking(move || shop(&app).game_page_lang(&key, title.as_deref(), &lang, &owned_snapshot(&app))).await?
}

/// One page of the catalogue (filters, sort, paging by `start`). The filters are validated: bad values are an `Err`.
#[tauri::command]
pub async fn shop_catalog(app: AppHandle, query: CatalogQuery) -> CmdResult<CatalogPage> {
    blocking(move || shop(&app).catalog(&query, &owned_snapshot(&app))).await?
}

/// Genres, tags and price steps for the filter sheet.
#[tauri::command]
pub async fn shop_catalog_meta(app: AppHandle, lang: String) -> CmdResult<CatalogMeta> {
    blocking(move || shop(&app).catalog_meta(&lang)).await?
}

/// Rows of the catalogue front (top sellers, new, coming soon, genres).
#[tauri::command]
pub async fn shop_front(app: AppHandle, lang: String) -> CmdResult<StoreFront> {
    blocking(move || shop(&app).store_front(&lang, &owned_snapshot(&app), true)).await?
}

/// DLC, demo and similar games of a store game (second screen).
#[tauri::command]
pub async fn shop_related(app: AppHandle, key: String, lang: String) -> CmdResult<Related> {
    blocking(move || shop(&app).related(&key, &lang, &owned_snapshot(&app))).await?
}

/// "Не интересует" on / off for a Steam game.
#[tauri::command]
pub async fn shop_ignore(app: AppHandle, key: String, on: bool) -> CmdResult<()> {
    blocking(move || shop(&app).set_ignored(&key, on)).await?
}

#[tauri::command]
pub async fn shop_wishlist(app: AppHandle) -> CmdResult<Vec<WishItem>> {
    blocking(move || shop(&app).wishlist(&owned_snapshot(&app))).await
}

#[tauri::command]
pub async fn shop_wishlist_add(app: AppHandle, key: String, title: String) -> CmdResult<WishItem> {
    let a = app.clone();
    let item = blocking(move || shop(&a).wishlist_add(&key, &title, &owned_snapshot(&a))).await??;
    emit_changed(&app, "wishlist");
    Ok(item)
}

#[tauri::command]
pub async fn shop_wishlist_remove(app: AppHandle, key: String) -> CmdResult<()> {
    let a = app.clone();
    blocking(move || shop(&a).wishlist_remove(&key)).await?;
    emit_changed(&app, "wishlist");
    Ok(())
}

#[tauri::command]
pub async fn shop_wishlist_import_steam(app: AppHandle) -> CmdResult<ImportResult> {
    let a = app.clone();
    let r = blocking(move || {
        let id = steam_id(&a);
        shop(&a).import_steam_wishlist(id.as_deref(), &owned_snapshot(&a))
    })
    .await?;
    emit_changed(&app, "wishlist");
    Ok(r)
}

#[tauri::command]
pub async fn shop_get_settings(app: AppHandle) -> CmdResult<ShopSettings> {
    blocking(move || shop(&app).settings()).await
}

#[tauri::command]
pub async fn shop_set_settings(app: AppHandle, settings: ShopSettings) -> CmdResult<ShopSettings> {
    let a = app.clone();
    let before = shop(&app).settings().region;
    let s = blocking(move || shop(&a).set_settings(settings)).await??;
    if s.region != before {
        // other region = other prices: refill the cache
        refresh_in_background(&app);
    }
    emit_changed(&app, "home");
    Ok(s)
}

/// Hosts whose pages the Store may open in the browser (https only, no credentials / ports).
const EXTERNAL_HOSTS: [&str; 5] = ["store.epicgames.com", "store.steampowered.com", "www.gog.com", "plati.market", "plati.io"];

pub fn external_allowed(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    if url.chars().any(|c| c.is_control() || c.is_whitespace() || c == '\\') || url.len() > 2000 {
        return false;
    }
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = rest[..end].to_ascii_lowercase();
    EXTERNAL_HOSTS.contains(&host.as_str())
}

#[tauri::command]
pub fn shop_open_external(app: AppHandle, url: String) -> CmdResult<()> {
    if !external_allowed(&url) {
        return Err("this address cannot be opened from the store".into());
    }
    app.state::<AppState>().launch.run_untracked(&LaunchCmd::uri(url)).map_err(|e| e.to_string())
}

/// Cheap, disk only.
#[tauri::command]
pub async fn shop_badge(app: AppHandle) -> CmdResult<bool> {
    blocking(move || shop(&app).badge()).await
}

/// The Store tab was opened: the badge goes.
#[tauri::command]
pub async fn shop_mark_seen(app: AppHandle) -> CmdResult<()> {
    let a = app.clone();
    blocking(move || shop(&a).mark_seen()).await?;
    emit_badge(&app);
    Ok(())
}

/// First pass 20 s after start, then every 6 h (while the app runs). `HEX_NO_SHOP=1` disables it. Never during the wizard.
pub fn start_background(app: &AppHandle) {
    if std::env::var("HEX_NO_SHOP").as_deref() == Ok("1") {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(20));
        loop {
            let st = app.state::<AppState>();
            let ready = st.store.lock().map(|s| s.settings().setup_done).unwrap_or(false) && !st.prepare_running.load(std::sync::atomic::Ordering::SeqCst);
            if ready {
                run_refresh(&app);
            }
            std::thread::sleep(if ready { REFRESH_EVERY } else { Duration::from_secs(60) });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::external_allowed as ok;

    #[test]
    fn external_hosts() {
        assert!(ok("https://store.epicgames.com/ru/p/some-game"));
        assert!(ok("https://plati.market/itm/123"));
        assert!(ok("https://store.steampowered.com/app/1245620/"));
        assert!(ok("https://www.gog.com/en/game/x"));
        assert!(!ok("http://plati.market/itm/1"));
        assert!(!ok("https://plati.market@evil.com/x"));
        assert!(!ok("https://plati.market.evil.com/"));
        assert!(!ok("https://evil.com/?u=https://plati.market/"));
        assert!(!ok("https://plati.market:444/x"));
        assert!(!ok("file:///c:/windows/system32/calc.exe"));
        assert!(!ok("steam://run/1"));
        assert!(!ok("https://plati.market/\nx"));
        assert!(!ok(""));
    }
}
