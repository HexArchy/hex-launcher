//! Tauri commands of the Store tab (see docs/store-spec.md). Every command is async, does its work in `spawn_blocking`, and
//! never returns `Err` for network trouble (hex-shop degrades to cached / empty data). `Err` only for bad arguments.

use crate::state::AppState;
use hex_core::{LaunchCmd, Source};
use hex_shop::{
    CatalogItem, CatalogMeta, CatalogPage, CatalogQuery, DropReport, ImportResult, LateNews, Owned, OwnedRef, PageAsk, Related, SaleEvent, ShopSettings,
    StoreFront, StoreHome, StoreItem, StorePage, WishItem,
};
use serde::Serialize;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

type CmdResult<T> = Result<T, String>;

const REFRESH_EVERY: Duration = Duration::from_secs(6 * 3600);
/// The tab asks for a home many times; a network pass is started at most this often.
const REFRESH_MIN_AGE_SECS: i64 = 10 * 60;
/// Between a background pass that did not come about and the next try.
const PASS_AGAIN_SECS: i64 = 60;
/// Coming back to the window refreshes free games and prices when the data is older than this.
const FOCUS_MIN_AGE_SECS: i64 = 2 * 60;

#[derive(Serialize, Clone)]
struct Changed {
    what: &'static str,
    /// Of the store page it is about.
    #[serde(skip_serializing_if = "Option::is_none")]
    key: Option<String>,
}

pub(crate) fn shop(app: &AppHandle) -> Arc<hex_shop::ShopService> {
    app.state::<AppState>().shop.clone()
}

/// Games the user owns (installed or bought on a signed-in account): one entry per copy. What the Steam family lends can still be bought,
/// it only tells the taste. The store lock is held only here.
fn owned_snapshot(app: &AppHandle) -> Owned {
    let state = app.state::<AppState>();
    let Ok(st) = state.store.lock() else { return Owned::default() };
    owned_in(&st)
}

fn owned_in(st: &hex_store::Store) -> Owned {
    let mut played: Vec<(u64, u32)> = Vec::new();
    let list = st
        .copy_ids()
        .into_iter()
        .filter_map(|id| st.game(&id))
        .filter(|g| g.owned)
        .filter_map(|g| {
            if let Some(id) = hex_shop::steam_app_id(&g.id).filter(|_| g.playtime_secs >= 3600 && !g.hidden) {
                played.push((g.playtime_secs, id));
            }
            g.is_bought().then_some(OwnedRef { id: g.id, title: g.title, installed: g.installed })
        })
        .collect();
    played.sort_unstable_by(|a, b| b.cmp(a));
    let mut owned = Owned::new(list);
    owned.taste = played.into_iter().take(30).map(|p| p.1).collect();
    owned
}

/// Steam id64 of the signed-in Steam account.
fn steam_id(app: &AppHandle) -> Option<String> {
    app.state::<AppState>().accounts.credential(Source::Steam).and_then(|c| c.user_id)
}

fn emit_changed(app: &AppHandle, what: &'static str) {
    let _ = app.emit("shop-changed", Changed { what, key: None });
}

fn emit_badge(app: &AppHandle) {
    let _ = app.emit("shop-badge", shop(app).badge());
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())
}

/// `HEX_NO_SHOP=1`: no request for the store in this run, neither from the background nor from the page. `shop/wishlist.json` is still written:
/// it also holds the settings of the store (the region found at the first start).
pub fn switched_off() -> bool {
    std::env::var("HEX_NO_SHOP").as_deref() == Ok("1")
}

/// A network pass (rates, free games, specials, wishlist prices, drop check) off the UI thread; announces what changed.
fn refresh_in_background(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || run_refresh(&app));
}

fn run_refresh(app: &AppHandle) -> Option<DropReport> {
    if switched_off() {
        return None;
    }
    let owned = owned_snapshot(app);
    // the Store home redraws as soon as its own data is in (the catalogue and wishlist prices follow in the same pass)
    let report = hex_shop::net::as_background(|| shop(app).refresh_all_with(&owned, &|| emit_changed(app, "home")))?;
    tell(app, &owned, &report);
    Some(report)
}

/// Epic's free games alone, in the minute a giveaway begins or ends.
fn run_refresh_free(app: &AppHandle) {
    let owned = owned_snapshot(app);
    if let Some(report) = hex_shop::net::as_background(|| shop(app).refresh_free(&owned)) {
        tell(app, &owned, &report);
    }
}

/// What a pass found: the page draws again, the notices go out.
fn tell(app: &AppHandle, owned: &Owned, report: &DropReport) {
    emit_changed(app, "home");
    let _ = app.emit("shop-badge", report.badge);
    for d in report.drops.iter().filter(|d| d.target) {
        crate::sysmod::announce(app, "price", &d.key, &d.title, &crate::notify::money_text(d.to.minor, &d.to.currency));
    }
    if !report.new_free.is_empty() {
        let free = shop(app).free_games(owned, false);
        for k in &report.new_free {
            let title = free.iter().find(|f| &f.key == k).map(|f| f.title.clone()).unwrap_or_else(|| k.clone());
            crate::sysmod::announce(app, "free", k, &title, "");
        }
    }
    for d in &report.wish_free {
        crate::sysmod::announce(app, "free", &d.key, &d.title, "");
    }
    for (key, title) in &report.released {
        crate::sysmod::announce(app, "release", key, title, "");
    }
    let hits: Vec<_> = report.wish_free.iter().chain(report.drops.iter().filter(|d| d.target)).collect();
    if !hits.is_empty() {
        let _ = app.emit("shop-target-hit", hits);
    }
}

#[tauri::command]
pub async fn shop_home(app: AppHandle) -> CmdResult<StoreHome> {
    let a = app.clone();
    let home = blocking(move || {
        let signed = steam_id(&a).is_some();
        let s = shop(&a);
        let home = s.store_home(&owned_snapshot(&a), signed);
        let age = hex_core::age_secs(hex_store::now_unix(), s.checked_at());
        (home, age, s.is_refreshing())
    })
    .await?;
    // a pass that is already running announces its result: asking again would only queue a second full pass
    if home.1 > REFRESH_MIN_AGE_SECS && !home.2 {
        refresh_in_background(&app);
    }
    Ok(home.0)
}

#[tauri::command]
pub async fn shop_search(app: AppHandle, term: String) -> CmdResult<Vec<StoreItem>> {
    if term.len() > 200 {
        return Err("search text too long".into());
    }
    blocking(move || shop(&app).search(&term, &owned_snapshot(&app))).await
}

/// A page that says `cached` at all asks for the other regions by itself (`shop_page_regions`); one that does not gets them in the answer.
fn page_ask(cached: Option<bool>) -> PageAsk {
    match cached {
        None => PageAsk::Whole,
        Some(false) => PageAsk::Short,
        Some(true) => PageAsk::Disk,
    }
}

#[tauri::command]
pub async fn shop_page(app: AppHandle, key: String, title: Option<String>, lang: Option<String>, cached: Option<bool>) -> CmdResult<StorePage> {
    let ask = page_ask(cached);
    let lang = lang.unwrap_or_else(|| "ru".into());
    blocking(move || shop(&app).game_page_as(ask, &key, title.as_deref(), &lang, &owned_snapshot(&app))).await?
}

/// What the game costs in other regions, for the folded row of its store page.
#[tauri::command]
pub async fn shop_page_regions(app: AppHandle, key: String) -> CmdResult<Vec<hex_shop::RegionPrice>> {
    blocking(move || shop(&app).regions(&key)).await?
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

/// Exchange rates (RUB per unit, CBR) for the "show prices in" setting.
#[tauri::command]
pub async fn shop_rates(app: AppHandle) -> CmdResult<Option<hex_shop::money::Rates>> {
    blocking(move || shop(&app).rates()).await
}

/// "Не интересует" on / off for a Steam game.
#[tauri::command]
pub async fn shop_ignore(app: AppHandle, key: String, on: bool) -> CmdResult<()> {
    blocking(move || shop(&app).set_ignored(&key, on)).await?
}

#[tauri::command]
pub async fn shop_wishlist_add(app: AppHandle, key: String, title: String) -> CmdResult<WishItem> {
    let a = app.clone();
    let item = blocking(move || shop(&a).wishlist_add(&key, &title, &owned_snapshot(&a))).await??;
    emit_changed(&app, "wishlist");
    // the price of the new one comes behind the answer
    std::thread::spawn(move || {
        shop(&app).wishlist(&owned_snapshot(&app));
        emit_changed(&app, "wishlist");
    });
    Ok(item)
}

#[tauri::command]
pub async fn shop_wishlist_remove(app: AppHandle, key: String) -> CmdResult<()> {
    let a = app.clone();
    blocking(move || shop(&a).wishlist_remove(&key)).await??;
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

/// Sync changed the wishlist or its settings.
pub(crate) fn synced(app: &AppHandle, region: bool) {
    if region {
        refresh_in_background(app);
    }
    emit_changed(app, "home");
    emit_changed(app, "wishlist");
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

/// "Ждать ≤ N": target price in minor units of the region currency (`None` clears it).
#[tauri::command]
pub async fn shop_wishlist_target(app: AppHandle, key: String, minor: Option<i64>) -> CmdResult<Option<hex_shop::money::Money>> {
    let a = app.clone();
    let r = blocking(move || shop(&a).set_target(&key, minor)).await??;
    emit_changed(&app, "wishlist");
    Ok(r)
}

/// Recently opened store pages.
#[tauri::command]
pub async fn shop_recent(app: AppHandle) -> CmdResult<Vec<StoreItem>> {
    blocking(move || shop(&app).recent(&owned_snapshot(&app))).await
}

/// Import a public wishlist by profile link / id / custom URL name.
#[tauri::command]
pub async fn shop_wishlist_import_profile(app: AppHandle, input: String) -> CmdResult<ImportResult> {
    let a = app.clone();
    let r = blocking(move || shop(&a).import_profile(&input, &owned_snapshot(&a))).await?;
    emit_changed(&app, "wishlist");
    Ok(r)
}

/// Rows of an extra catalogue source (`gog` | `epic`); empty when disabled or unreachable.
#[tauri::command]
pub async fn shop_catalog_extra(app: AppHandle, source: String) -> CmdResult<Vec<CatalogItem>> {
    blocking(move || shop(&app).extra_catalog(&source, &owned_snapshot(&app))).await
}

/// The sale calendar (static list): running and upcoming sales.
#[tauri::command]
pub async fn shop_sales() -> CmdResult<Vec<SaleEvent>> {
    Ok(hex_shop::extras::upcoming_sales(hex_store::now_unix(), 5))
}

/// The window came back to the front: a network pass, at most once per `FOCUS_MIN_AGE_SECS` (free games, prices, drops).
#[tauri::command]
pub async fn shop_refresh(app: AppHandle, force: Option<bool>) -> CmdResult<()> {
    if force == Some(true) {
        refresh_in_background(&app);
        return Ok(());
    }
    let a = app.clone();
    let age = hex_core::age_secs(hex_store::now_unix(), shop(&a).checked_at());
    if age > FOCUS_MIN_AGE_SECS {
        refresh_in_background(&app);
    }
    Ok(())
}

/// Hosts whose pages the Store may open in the browser (https only, no credentials / ports).
const EXTERNAL_HOSTS: [&str; 5] = ["store.epicgames.com", "store.steampowered.com", "www.gog.com", "plati.market", "plati.io"];
/// Where the user's own keys are given out, these pages only.
const KEY_PAGES: [&str; 2] = ["https://steamcommunity.com/dev/apikey", "https://retroachievements.org/settings"];

pub fn external_allowed(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    if url.chars().any(|c| c.is_control() || c.is_whitespace() || c == '\\') || url.len() > 2000 {
        return false;
    }
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = rest[..end].to_ascii_lowercase();
    EXTERNAL_HOSTS.contains(&host.as_str()) || KEY_PAGES.contains(&url) || crate::riotinfo::on_site(url)
}

#[tauri::command(async)]
pub fn shop_open_external(app: AppHandle, url: String) -> CmdResult<()> {
    if !external_allowed(&url) {
        return Err("this address cannot be opened from the store".into());
    }
    let target = match epic_deeplink(&url) {
        Some(link) if epic_launcher_installed() => link,
        _ => url,
    };
    app.state::<AppState>().launch.run_untracked(&LaunchCmd::uri(target)).map_err(|e| e.to_string())
}

/// `https://store.epicgames.com/<locale>/p/<slug>` -> `com.epicgames.launcher://store/p/<slug>` (opens the page inside the Epic launcher).
pub fn epic_deeplink(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://store.epicgames.com/")?;
    let path = rest.split(['?', '#']).next()?;
    let mut it = path.split('/').filter(|p| !p.is_empty());
    let first = it.next()?;
    let slug = if first == "p" || it.next()? == "p" {
        it.next()?
    } else {
        return None;
    };
    let ok = !slug.is_empty() && slug.len() <= 120 && slug.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    ok.then(|| format!("com.epicgames.launcher://store/p/{slug}"))
}

/// The Epic launcher registered its protocol handler.
fn epic_launcher_installed() -> bool {
    hex_sources::reg::protocol_command("com.epicgames.launcher").is_some_and(|c| !c.trim().is_empty())
}

/// The Store tab was opened: the badge goes.
#[tauri::command]
pub async fn shop_mark_seen(app: AppHandle) -> CmdResult<()> {
    let a = app.clone();
    blocking(move || shop(&a).mark_seen()).await?;
    emit_badge(&app);
    Ok(())
}

/// A pass that did not get through is made up for in growing steps, then the next one comes at its usual time: a line that fails for ten
/// minutes would otherwise leave the store old for six hours. What was answered is not asked for again.
const TRY_AGAIN: [i64; 4] = [5 * 60, 15 * 60, 45 * 60, 2 * 3600];

/// Seconds until the pass is tried again, `age` seconds after the last one, of which `failed` in a row did not get through.
fn again_in(failed: usize, age: i64) -> Option<i64> {
    TRY_AGAIN.get(failed.checked_sub(1)?).map(|s| (s - age).max(0))
}

/// Seconds until the next pass: the whole one is due six hours after the last (`age`), one for the free games when a giveaway begins or
/// ends (`free_in`). `spread` keeps all the Hexes from asking Epic in the same second.
fn next_pass(age: i64, free_in: Option<i64>, spread: i64) -> i64 {
    let whole = (REFRESH_EVERY.as_secs() as i64 - age).max(PASS_AGAIN_SECS);
    free_in.map_or(whole, |s| whole.min(s.max(0) + spread))
}

/// Whether the whole pass is due: by its age, or because the last look at it was without a network (`missed`) and now there is one.
fn whole_due(age: i64, missed: bool, offline: bool) -> bool {
    age >= REFRESH_EVERY.as_secs() as i64 || (missed && !offline)
}

/// 5 to 60 seconds.
fn spread() -> i64 {
    let mut b = [0u8; 1];
    let _ = getrandom::fill(&mut b);
    5 + i64::from(b[0]) % 56
}

/// First pass 20 s after start, then every 6 h (while the app runs), and Epic's free games when a giveaway begins or ends.
/// `HEX_NO_SHOP=1` disables it. Never during the wizard.
pub fn start_background(app: &AppHandle) {
    if switched_off() {
        return;
    }
    hex_shop::net::on_full(|which| crate::diag::note(&format!("[shop] asked too often for now: {which}")));
    let a = app.clone();
    shop(app).on_late_news(move |news| match news {
        LateNews::Rates => emit_changed(&a, "rates"),
        LateNews::Page(key) => _ = a.emit("shop-changed", Changed { what: "page", key: Some(key) }),
    });
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(20));
        let mut missed = false;
        let mut failed = 0;
        let mut back = crate::online::times_back();
        loop {
            let st = app.state::<AppState>();
            let ready = st.store.lock().map(|s| s.settings().setup_done).unwrap_or(false) && !st.prepare_running.load(std::sync::atomic::Ordering::SeqCst);
            // a running game (or a hidden window) keeps the network and the CPU to itself: the pass waits and looks again in 5 minutes
            let playing = st.launch.any_active() || crate::background::is_background();
            let age = || hex_core::age_secs(hex_store::now_unix(), shop(&app).checked_at());
            let every = if !ready {
                Duration::from_secs(60)
            } else if playing {
                Duration::from_secs(300)
            } else {
                let again = failed > 0 && crate::online::times_back() != back;
                back = crate::online::times_back();
                let due = whole_due(age(), missed || again, crate::online::offline());
                if due || again_in(failed, age()) == Some(0) {
                    run_refresh(&app);
                    failed = if !shop(&app).pass_failed() {
                        crate::state::art_when_back(&app);
                        0
                    } else if due {
                        1
                    } else {
                        failed + 1
                    };
                } else if shop(&app).free_next().is_some_and(|t| t <= hex_store::now_unix()) {
                    run_refresh_free(&app);
                }
                missed = crate::online::offline();
                let free_in = shop(&app).free_next().map(|t| t - hex_store::now_unix());
                let next = next_pass(age(), free_in, spread());
                Duration::from_secs(again_in(failed, age()).map_or(next, |s| next.min(s + spread())).unsigned_abs())
            };
            crate::wake::rest(every, every);
        }
    });
}

/// Art for a title from the Xbox / PlayStation stores as a `data:` address (the last fallback of a store tile); `None` = nothing found.
#[tauri::command]
pub async fn shop_title_art(app: AppHandle, title: String) -> CmdResult<Option<String>> {
    if title.len() > 200 {
        return Err("title too long".into());
    }
    if switched_off() {
        return Ok(None);
    }
    blocking(move || shop(&app).title_art(&title)).await
}

/// The store search used by tiles looking for art of the same title: background work, on the smaller Steam budget, so it never
/// eats the calls a search or a game page the user is waiting for needs.
#[tauri::command]
pub async fn shop_art_search(app: AppHandle, term: String) -> CmdResult<Vec<StoreItem>> {
    if term.len() > 200 {
        return Err("search text too long".into());
    }
    blocking(move || hex_shop::net::as_background(|| shop(&app).search(&term, &owned_snapshot(&app)))).await
}

#[cfg(test)]
mod tests {
    use super::external_allowed as ok;

    #[test]
    fn a_game_the_steam_family_lends_can_still_be_wished_for() {
        use hex_core::{LauncherInfo, ScannedGame, Source};
        let d = std::env::temp_dir().join(format!("hex-shop-family-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut st = hex_store::Store::open(hex_store::Paths::new(&d)).unwrap();
        let game = |id: &str, title: &str, here, family| ScannedGame { family, playtime_secs: 7200, ..ScannedGame::new(Source::Steam, id, title, here) };
        let scan = vec![game("1", "Bought", true, false), game("2", "Lent", true, false)];
        let info = LauncherInfo { installed: true, exe: None };
        st.apply_scan(vec![hex_sources::ScanReport { source: Source::Steam, info, result: Ok(scan) }]).unwrap();
        st.set_owned(Source::Steam, vec![game("1", "Bought", false, false), game("2", "Lent", false, true), game("3", "Far", false, true)]).unwrap();
        let o = super::owned_in(&st);
        let says = [("steam:1", "Bought"), ("steam:2", "Lent"), ("steam:3", "Far")].map(|(k, t)| o.check(k, t).owned);
        assert_eq!(says, [true, false, false], "2 is installed and still not bought");
        assert_eq!(o.taste, [2, 1], "it was played, so it tells what is liked");
        drop(st);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_pass_comes_when_a_giveaway_changes_and_no_later_than_every_six_hours() {
        use super::{again_in, next_pass, spread, whole_due};
        const H: i64 = 3600;
        assert_eq!(next_pass(0, None, 9), 6 * H);
        assert_eq!(next_pass(H, None, 9), 5 * H);
        assert_eq!(next_pass(0, Some(2 * H), 9), 2 * H + 9);
        assert_eq!(next_pass(H, Some(8 * H), 9), 5 * H);
        assert_eq!(next_pass(0, Some(-3), 9), 9, "a giveaway began while this pass was running");
        assert_eq!(next_pass(20 * H, None, 9), 60, "the pass did not come about: soon again, not at once");
        assert_eq!([0, 1, 2, 4, 5].map(|n| again_in(n, 60)), [None, Some(240), Some(840), Some(2 * H - 60), None], "growing steps, then no more");
        assert_eq!(again_in(1, 5 * 60), Some(0));
        assert!(whole_due(6 * H, false, false) && !whole_due(6 * H - 1, false, false));
        assert!(whole_due(5, true, false), "the network is back: a pass that found none does not count");
        assert!(!whole_due(5, true, true), "still none: not again every minute");
        assert!((0..200).all(|_| (5..=60).contains(&spread())));
    }

    #[test]
    fn external_hosts() {
        assert!(ok("https://store.epicgames.com/ru/p/some-game"));
        assert!(ok("https://plati.market/itm/123"));
        assert!(ok("https://store.steampowered.com/app/1245620/"));
        assert!(ok("https://www.gog.com/en/game/x"));
        assert!(ok("https://steamcommunity.com/dev/apikey") && ok("https://retroachievements.org/settings"));
        assert!(!ok("https://steamcommunity.com/linkfilter/?u=x") && !ok("https://retroachievements.org/settings?x=1"));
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

    #[test]
    fn epic_links_open_in_the_launcher() {
        use super::epic_deeplink as dl;
        assert_eq!(dl("https://store.epicgames.com/ru/p/cloud-gardens").as_deref(), Some("com.epicgames.launcher://store/p/cloud-gardens"));
        assert_eq!(dl("https://store.epicgames.com/p/dysmantle?x=1#a").as_deref(), Some("com.epicgames.launcher://store/p/dysmantle"));
        assert_eq!(dl("https://store.epicgames.com/en-US/p/x/").as_deref(), Some("com.epicgames.launcher://store/p/x"));
        assert_eq!(dl("https://store.epicgames.com/ru/browse"), None);
        assert_eq!(dl("https://store.epicgames.com/ru/p/"), None);
        assert_eq!(dl("https://store.epicgames.com/ru/p/a%20b"), None);
        assert_eq!(dl("https://store.epicgames.com/ru/p/../x"), None);
        assert_eq!(dl("https://www.gog.com/en/game/x"), None);
    }
}
