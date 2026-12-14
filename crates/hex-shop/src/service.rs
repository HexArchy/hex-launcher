//! The one object `hex-app` holds. All methods block (call them from `spawn_blocking`) and never fail because of the network:
//! they answer from the disk cache (marked `stale`) or with empty / "no data" values.

use crate::cache::Cache;
use crate::money::{Money, Rates};
use crate::net::{Http, NetError, UreqHttp};
use crate::offers::{best_offer, country, expected_currency, low_of, normalize_region, seller_trusted, verdict as price_verdict};
use crate::providers::{catalog, cbr, epic, gog, plati, steam, Ctx, PriceProvider, Query};
use crate::types::*;
use crate::wishlist::{last_drop, WishEntry, Wishlist};
use hex_store::{now_unix, Paths};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// Regions shown for reference on a game page (Steam sells in their own currency there).
const REFERENCE_REGIONS: [&str; 5] = ["US", "KZ", "PL", "EU", "UA"];

struct NoNet;
impl Http for NoNet {
    fn get(&self, _: &str) -> Result<Vec<u8>, NetError> {
        Err(NetError::Net("no TLS stack".into()))
    }
}

pub struct ShopService {
    http: Arc<dyn Http>,
    cache: Cache,
    wl_path: PathBuf,
    state: Mutex<Wishlist>,
    refreshing: AtomicBool,
    rerun: AtomicBool,
    offline: AtomicBool,
    updated_at: AtomicI64,
    /// Tests: a fixed clock (0 = real time).
    fixed_now: AtomicI64,
    /// Nothing was saved before this start (see `adopt_region`).
    fresh: AtomicBool,
}

pub fn steam_app_id(key: &str) -> Option<u32> {
    key.strip_prefix("steam:")?.parse().ok()
}

fn valid_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= 80 && key.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '_' | '-' | '.'))
}

impl ShopService {
    /// Data lives in `<data root>/shop/`.
    pub fn open(paths: &Paths) -> ShopService {
        let http: Arc<dyn Http> = match UreqHttp::new() {
            Ok(h) => Arc::new(crate::net::Backoff::new(Arc::new(h))),
            Err(_) => Arc::new(NoNet),
        };
        Self::with_http(paths, http)
    }

    pub fn with_http(paths: &Paths, http: Arc<dyn Http>) -> ShopService {
        let root = paths.root.join("shop");
        let wl_path = root.join("wishlist.json");
        let fresh = !wl_path.exists();
        let state = Wishlist::load(&wl_path);
        ShopService {
            http,
            cache: Cache::new(root),
            wl_path,
            state: Mutex::new(state),
            refreshing: AtomicBool::new(false),
            rerun: AtomicBool::new(false),
            offline: AtomicBool::new(false),
            updated_at: AtomicI64::new(0),
            fixed_now: AtomicI64::new(0),
            fresh: AtomicBool::new(fresh),
        }
    }

    /// First start (nothing saved yet): the store region is the computer's own country when Steam prices it in a known currency
    /// (Uzbekistan -> UZ, priced in USD); an unknown country (or none found) is the United States. Later starts keep what was
    /// saved or picked. The price sources follow the region on their own (`PriceSources::auto`).
    pub fn adopt_region(&self, place: Option<&str>) {
        if !self.fresh.swap(false, Ordering::SeqCst) {
            return;
        }
        let r = place.and_then(normalize_region).filter(|r| expected_currency(r).is_some()).unwrap_or_else(|| "US".to_string());
        let mut w = self.lock();
        if w.settings.region != r {
            w.settings.region = r;
            self.save(&w);
        }
    }

    /// Nothing was saved before this start and no region was adopted yet.
    pub fn is_fresh(&self) -> bool {
        self.fresh.load(Ordering::SeqCst)
    }

    pub fn set_fixed_now(&self, now: i64) {
        self.fixed_now.store(now, Ordering::SeqCst);
    }

    pub(crate) fn now(&self) -> i64 {
        match self.fixed_now.load(Ordering::SeqCst) {
            0 => now_unix(),
            n => n,
        }
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, Wishlist> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn save(&self, w: &Wishlist) {
        w.save(&self.wl_path);
    }

    pub(crate) fn with_ctx<R>(&self, network: bool, f: impl FnOnce(&Ctx) -> R) -> R {
        let settings = self.settings();
        let now = self.now();
        let probe = Ctx { http: &*self.http, cache: &self.cache, now, rates: None, settings: &settings };
        let rates: Option<Rates> = cbr::rates(&probe, network).value;
        let ctx = Ctx { rates: rates.as_ref(), ..probe };
        f(&ctx)
    }

    // ---- settings ------------------------------------------------------------------------------------------------------

    pub fn settings(&self) -> ShopSettings {
        self.lock().settings.clone().with_active()
    }

    /// CBR rates (RUB per unit) for showing prices in the currency the owner picked; `None` offline with nothing cached.
    pub fn rates(&self) -> Option<Rates> {
        self.with_ctx(true, |ctx| ctx.rates.cloned())
    }

    /// Region is normalised to two uppercase letters; anything else is a programmer error.
    pub fn set_settings(&self, s: ShopSettings) -> Result<ShopSettings, String> {
        let region = normalize_region(&s.region).ok_or("region must be two letters")?;
        let currency = s.currency.trim().to_ascii_uppercase();
        if !(currency.is_empty() || (currency.len() == 3 && currency.chars().all(|c| c.is_ascii_uppercase()))) {
            return Err("currency must be a three-letter code".into());
        }
        let mut w = self.lock();
        w.settings = ShopSettings { region, currency, ..s };
        self.save(&w);
        Ok(w.settings.clone().with_active())
    }

    pub fn badge(&self) -> bool {
        self.lock().badge_since.is_some()
    }

    /// The Store tab was opened.
    pub fn mark_seen(&self) {
        let keys = self.free_keys_cached();
        let mut w = self.lock();
        w.mark_seen(&keys);
        self.save(&w);
    }

    fn free_keys_cached(&self) -> Vec<String> {
        self.with_ctx(false, |ctx| epic_free(ctx, false).into_iter().filter(|g| g.state == FreeState::Now).map(|g| g.key).collect())
    }

    // ---- items ---------------------------------------------------------------------------------------------------------

    fn steam_item(&self, ctx: &Ctx, appid: u32, title: &str, price: Option<Price>, owned: &Owned) -> StoreItem {
        let key = format!("steam:{appid}");
        StoreItem {
            ownership: owned.check(&key, title),
            in_wishlist: self.lock().contains(&key),
            key,
            title: title.to_string(),
            image: Some(steam::header_image(appid)),
            hero: Some(steam::hero_image(appid)),
            steam_app_id: Some(appid),
            price,
            free: false,
            ..empty_item(ctx)
        }
    }

    fn wish_items(&self, ctx: &Ctx, owned: &Owned, network: bool) -> Vec<WishItem> {
        let region = ctx.settings.region.clone();
        let ids: Vec<u32> = self.lock().items.iter().filter_map(|e| steam_app_id(&e.key)).collect();
        if network {
            // titles stored as "steam:<id>" (meta failed when the game was added): fill them in now
            let nameless: Vec<u32> = self.lock().items.iter().filter(|e| e.title == e.key).filter_map(|e| steam_app_id(&e.key)).collect();
            if !nameless.is_empty() {
                let metas = steam::meta(ctx, &nameless, &region, "ru", true);
                let mut w = self.lock();
                let mut changed = false;
                for e in w.items.iter_mut().filter(|e| e.title == e.key) {
                    if let Some(m) = steam_app_id(&e.key).and_then(|id| metas.get(&id)) {
                        e.title = m.name.clone();
                        changed = true;
                    }
                }
                if changed {
                    self.save(&w);
                }
            }
        }
        let prices = steam::prices(ctx, &ids, &region, network);
        if network {
            let mut w = self.lock();
            let mut changed = false;
            for id in &ids {
                if let Some(c) = prices.get(id).filter(|c| !c.stale) {
                    // an answer in another currency (Steam falls back to USD for a region it does not price) would wipe the history
                    if let Some(raw) =
                        c.value.as_ref().and_then(|v| v.price.as_ref()).filter(|raw| expected_currency(&region).is_none_or(|e| e == raw.currency))
                    {
                        changed |= w.record_price(&format!("steam:{id}"), &region, &Money::new(raw.fin, &raw.currency), c.fetched_at);
                    }
                }
            }
            if changed {
                self.save(&w);
            }
        }
        let entries: Vec<WishEntry> = self.lock().items.clone();
        let w = self.lock().clone();
        let mut out: Vec<WishItem> = entries
            .iter()
            .map(|e| {
                let appid = steam_app_id(&e.key);
                let c = appid.and_then(|id| prices.get(&id));
                let raw = c.and_then(|c| c.value.as_ref()).and_then(|v| v.price.as_ref());
                let price = raw.zip(c).map(|(r, c)| steam::to_price(r, ctx, c.fetched_at, c.stale));
                let points = w.points(&e.key, &region);
                let same_currency = raw.is_some_and(|r| w.currency(&e.key, &region) == Some(r.currency.as_str()));
                let (low, verdict) = match raw {
                    Some(r) if same_currency => (low_of(points, ctx.now).map(|m| Money::new(m, &r.currency)), price_verdict(r.fin, points, ctx.now)),
                    _ => (None, Verdict::Unknown),
                };
                let drop = last_drop(e, &region, ctx.now);
                let mut item = match appid {
                    Some(id) => self.steam_item_nolock(ctx, id, &e.title, price.clone(), owned, true),
                    None => {
                        StoreItem { key: e.key.clone(), title: e.title.clone(), ownership: owned.check(&e.key, &e.title), in_wishlist: true, ..empty_item(ctx) }
                    }
                };
                item.in_wishlist = true;
                let target = e.target.clone();
                let target_hit = target.as_ref().zip(price.as_ref()).is_some_and(|(t, p)| p.money.currency == t.currency && p.money.minor <= t.minor);
                WishItem {
                    item,
                    added_at: e.added_at,
                    price_now: price,
                    low,
                    verdict,
                    dropped: drop.is_some(),
                    dropped_from: drop.map(|d| d.0),
                    target,
                    target_hit,
                }
            })
            .collect();
        let mut items: Vec<StoreItem> = out.iter().map(|w| w.item.clone()).collect();
        self.resolve_art_net(ctx, &mut items, network);
        for (w, it) in out.iter_mut().zip(items) {
            w.item.image = it.image;
            w.item.hero = it.hero;
        }
        out.sort_by(|a, b| {
            let disc = |w: &WishItem| w.price_now.as_ref().map_or(0, |p| p.discount_percent);
            (b.dropped, disc(b), b.added_at).cmp(&(a.dropped, disc(a), a.added_at))
        });
        out
    }

    /// Items that came without a price: the price from the shared Steam price cache (the one the store page shows), else, for a game
    /// that is not out yet, its release state ("coming soon" / date) so the tile never claims there is no price in the region.
    pub(crate) fn fill_unpriced(&self, ctx: &Ctx, items: &mut [StoreItem], network: bool) {
        let region = ctx.settings.region.clone();
        let ids: Vec<u32> = items.iter().filter(|i| i.price.is_none() && !i.free).filter_map(|i| i.steam_app_id).collect();
        if ids.is_empty() {
            return;
        }
        let prices = steam::prices(ctx, &ids, &region, network);
        for it in items.iter_mut().filter(|i| i.price.is_none() && !i.free) {
            let Some(c) = it.steam_app_id.and_then(|id| prices.get(&id)) else { continue };
            if let Some(raw) = c.value.as_ref().and_then(|v| v.price.as_ref()) {
                it.price = Some(steam::to_price(raw, ctx, c.fetched_at, c.stale));
            }
        }
        let rest: Vec<u32> = items.iter().filter(|i| i.price.is_none() && !i.free).filter_map(|i| i.steam_app_id).collect();
        if rest.is_empty() {
            return;
        }
        let rel = steam::releases(ctx, &rest, &region, true);
        for it in items.iter_mut().filter(|i| i.price.is_none() && !i.free) {
            if let Some(r) = it.steam_app_id.and_then(|id| rel.get(&id)) {
                it.coming_soon = r.coming_soon;
                it.release_at = r.release_at;
            }
        }
    }

    /// Same as `steam_item` but with a known wishlist flag (avoids re-locking inside loops that already hold a snapshot).
    pub(crate) fn steam_item_nolock(&self, ctx: &Ctx, appid: u32, title: &str, price: Option<Price>, owned: &Owned, in_wishlist: bool) -> StoreItem {
        let key = format!("steam:{appid}");
        StoreItem {
            ownership: owned.check(&key, title),
            in_wishlist,
            key,
            title: title.to_string(),
            image: Some(steam::header_image(appid)),
            hero: Some(steam::hero_image(appid)),
            steam_app_id: Some(appid),
            price,
            ..empty_item(ctx)
        }
    }

    // ---- public: lists -------------------------------------------------------------------------------------------------

    pub fn wishlist(&self, owned: &Owned) -> Vec<WishItem> {
        self.with_ctx(true, |ctx| self.wish_items(ctx, owned, true))
    }

    pub fn free_games(&self, owned: &Owned, network: bool) -> Vec<FreeGame> {
        self.with_ctx(network, |ctx| self.free_inner(ctx, owned, network))
    }

    fn free_inner(&self, ctx: &Ctx, owned: &Owned, network: bool) -> Vec<FreeGame> {
        epic_free(ctx, network)
            .into_iter()
            .map(|mut g| {
                if !g.mystery {
                    g.ownership = owned.check(&g.key, &g.title);
                }
                g
            })
            .collect()
    }

    pub fn deals(&self, owned: &Owned, network: bool) -> Vec<Deal> {
        self.with_ctx(network, |ctx| self.deals_inner(ctx, owned, network))
    }

    fn deals_inner(&self, ctx: &Ctx, owned: &Owned, network: bool) -> Vec<Deal> {
        let region = &ctx.settings.region;
        let mut out: Vec<Deal> = Vec::new();
        let wish = self.wish_items(ctx, owned, false);
        let mut seen: HashSet<String> = HashSet::new();
        for w in wish.iter().filter(|w| !w.item.ownership.owned) {
            if let Some(p) = w.price_now.as_ref().filter(|p| p.discount_percent > 0 && buyable_price(region, p)) {
                seen.insert(w.item.key.clone());
                out.push(Deal { item: w.item.clone(), discount_percent: p.discount_percent, ends_at: None, source: DealSource::Wishlist });
            }
        }
        // specials are the curated set; only the user's own regional prices count (a different currency = reference only)
        let sc = steam::specials(ctx, region, network);
        let (sc_at, sc_stale) = (sc.fetched_at, sc.stale);
        let mut sp: Vec<Deal> = Vec::new();
        for s in sc.value.unwrap_or_default() {
            let key = format!("steam:{}", s.id);
            if seen.contains(&key) || !expected_currency(region).is_some_and(|c| c == s.raw.currency) || s.ends_at.is_some_and(|t| t <= ctx.now) {
                continue;
            }
            let mut item = self.steam_item(ctx, s.id, &s.name, Some(steam::to_price(&s.raw, ctx, sc_at, sc_stale)), owned);
            // the addresses Steam gave with the special beat the guessed plain ones (404 for newer apps)
            if let Some(u) = catalog::tile_image(&s.art) {
                item.image = Some(u.clone());
            }
            if item.ownership.owned {
                continue;
            }
            sp.push(Deal { item, discount_percent: s.raw.discount, ends_at: s.ends_at, source: DealSource::SteamSpecial });
        }
        sp.sort_by_key(|d| std::cmp::Reverse(d.discount_percent));
        out.extend(sp);
        // every Steam tile gets its real (hashed) art from one cached GetItems call; what it cannot resolve keeps the guess above
        let mut items: Vec<StoreItem> = out.iter().map(|d| d.item.clone()).collect();
        self.resolve_art_net(ctx, &mut items, network);
        for (d, it) in out.iter_mut().zip(items) {
            d.item.image = it.image;
            d.item.hero = it.hero;
        }
        out
    }

    /// Cache-only home (instant); `refresh_all` fills the cache in the background.
    pub fn store_home(&self, owned: &Owned, steam_signed_in: bool) -> StoreHome {
        self.with_ctx(false, |ctx| {
            let wishlist = self.wish_items(ctx, owned, false);
            let free = self.free_inner(ctx, owned, false);
            let deals = self.deals_inner(ctx, owned, false);
            let hero = pick_hero(&wishlist, &free);
            let rates_date = ctx.rates.map(|r| r.date.clone()).filter(|d| !d.is_empty());
            StoreHome {
                region: ctx.settings.region.clone(),
                rates_date,
                hero,
                badge: self.badge(),
                wishlist,
                free,
                deals,
                steam_signed_in,
                updated_at: self.updated_at.load(Ordering::SeqCst),
                offline: self.offline.load(Ordering::SeqCst),
            }
        })
    }

    pub fn search(&self, term: &str, owned: &Owned) -> Vec<StoreItem> {
        let term = term.trim();
        if term.chars().count() < 2 {
            return vec![];
        }
        self.with_ctx(true, |ctx| {
            let region = &ctx.settings.region;
            let found = steam::search(ctx, term, region, true);
            let (at, stale) = (found.fetched_at, found.stale);
            let hits = found.value.unwrap_or_default();
            let wl = self.lock().clone();
            let mut items: Vec<StoreItem> = hits
                .iter()
                .take(12)
                .map(|h| {
                    let price = h.price.as_ref().map(|r| steam::to_price(r, ctx, at, stale));
                    let it = self.steam_item_nolock(ctx, h.id, &h.name, price, owned, wl.contains(&format!("steam:{}", h.id)));
                    it
                })
                .collect();
            // prices / release dates and the art lookup are independent: side by side instead of one after the other
            // (the search hits already carry header / hero addresses, the lookup only swaps in better ones)
            let mut art = items.clone();
            std::thread::scope(|sc| {
                let a = sc.spawn(|| self.resolve_art(ctx, &mut art));
                self.fill_unpriced(ctx, &mut items, true);
                let _ = a.join();
            });
            for (it, a) in items.iter_mut().zip(art) {
                it.image = a.image;
                it.hero = a.hero;
            }
            // a game that is not out has no library hero: its search capsule is the only art Steam gives, used as the backdrop
            for it in items.iter_mut().filter(|i| i.coming_soon && i.price.is_none()) {
                if let Some(img) = hits.iter().find(|h| Some(h.id) == it.steam_app_id).and_then(|h| h.image.clone()) {
                    it.hero = Some(img);
                }
            }
            items
        })
    }

    // ---- public: wishlist ----------------------------------------------------------------------------------------------

    pub fn wishlist_add(&self, key: &str, title: &str, owned: &Owned) -> Result<WishItem, String> {
        let appid = steam_app_id(key).filter(|_| valid_key(key)).ok_or("only steam:<appid> can be added to the wishlist")?;
        let title = title.trim();
        let name = if title.is_empty() {
            self.with_ctx(true, |ctx| steam::meta(ctx, &[appid], &ctx.settings.region, "ru", true).remove(&appid).map(|m| m.name))
                .unwrap_or_else(|| key.to_string())
        } else {
            title.to_string()
        };
        {
            let mut w = self.lock();
            w.add(key, &name, self.now());
            self.save(&w);
        }
        // price now: the first history point
        let items = self.wishlist(owned);
        items.into_iter().find(|i| i.item.key == key).ok_or_else(|| "not added".to_string())
    }

    pub fn wishlist_remove(&self, key: &str) {
        let mut w = self.lock();
        if w.remove(key) {
            self.save(&w);
        }
    }

    /// Import the public Steam wishlist of the signed-in account. Owned games and games already listed are skipped.
    pub fn import_steam_wishlist(&self, steamid: Option<&str>, owned: &Owned) -> ImportResult {
        let Some(steamid) = steamid else { return ImportResult { added: 0, total: 0, status: ImportStatus::NotSignedIn } };
        let Ok(ids) = self.with_ctx(true, |ctx| steam::fetch_wishlist(ctx, steamid)) else {
            return ImportResult { added: 0, total: 0, status: ImportStatus::Failed };
        };
        if ids.is_empty() {
            return ImportResult { added: 0, total: 0, status: ImportStatus::PrivateOrEmpty };
        }
        let total = ids.len() as u32;
        let metas = self.with_ctx(true, |ctx| steam::meta(ctx, &ids, &ctx.settings.region, "ru", true));
        let mut added = 0;
        {
            let now = self.now();
            let mut w = self.lock();
            for id in &ids {
                let key = format!("steam:{id}");
                let Some(m) = metas.get(id) else { continue };
                if owned.check(&key, &m.name).owned {
                    continue;
                }
                if w.add(&key, &m.name, now) {
                    added += 1;
                }
            }
            self.save(&w);
        }
        // first price points
        self.with_ctx(true, |ctx| self.wish_items(ctx, owned, true));
        ImportResult { added, total, status: ImportStatus::Ok }
    }

    // ---- public: game page ---------------------------------------------------------------------------------------------

    pub fn game_page(&self, key: &str, title_hint: Option<&str>, owned: &Owned) -> Result<StorePage, String> {
        self.game_page_lang(key, title_hint, "ru", owned)
    }

    pub fn game_page_lang(&self, key: &str, title_hint: Option<&str>, lang: &str, owned: &Owned) -> Result<StorePage, String> {
        let lang = if lang == "en" { "en" } else { "ru" };
        if !valid_key(key) {
            return Err("bad store key".into());
        }
        let (store, rest) = key.split_once(':').ok_or("bad store key")?;
        if !matches!(store, "steam" | "gog" | "epic") {
            return Err("unknown store".into());
        }
        let appid = steam_app_id(key);
        if store == "steam" && appid.is_none() {
            return Err("bad steam id".into());
        }
        let hint = title_hint.map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
        Ok(self.with_ctx(true, |ctx| {
            std::thread::scope(|sc| {
                let region = ctx.settings.region.clone();
                // a source switched off in the settings sends nothing at all
                let on = |s: Source| ctx.settings.source_on(s);
                let steam_ids = appid.filter(|_| on(Source::Steam));
                // independent sources run side by side (Steam starts stay spaced by its rate gate, other hosts are not gated):
                // the reference-region prices and the facts of the page start at once, GOG, Epic and plati as soon as the title is known
                let region_jobs: Vec<_> = steam_ids
                    .map(|id| {
                        REFERENCE_REGIONS
                            .iter()
                            .filter(|r| !r.eq_ignore_ascii_case(&region))
                            .map(|r| (*r, sc.spawn(move || steam::price_of(ctx, id, r, true))))
                            .collect()
                    })
                    .unwrap_or_default();
                let info_job = appid.map(|id| {
                    let region = region.clone();
                    sc.spawn(move || crate::providers::catalog::game_info(ctx, id, &region, lang, true).value)
                });
                let meta = appid.and_then(|id| steam::meta(ctx, &[id], &region, lang, true).remove(&id));
                let wl_title = self.lock().find(key).map(|e| e.title.clone());
                let title = meta.as_ref().map(|m| m.name.clone()).or(hint).or(wl_title).unwrap_or_else(|| rest.replace('_', " "));
                let ownership = owned.check(key, &title);
                {
                    let mut w = self.lock();
                    w.record_recent(key, &title, ctx.now);
                    self.save(&w);
                }

                let q = Query { steam_app_id: appid, title: title.clone(), gog_slug: (store == "gog").then(|| rest.to_string()) };
                let gog_job = on(Source::Gog).then(|| {
                    let region = region.clone();
                    sc.spawn(move || gog::GogProvider.quote(ctx, &q, &region).into_iter().next())
                });
                // owned game: nothing to buy, so no Epic / plati request at all
                let epic_job = (on(Source::Epic) && !ownership.owned).then(|| {
                    let (t, region) = (title.clone(), region.clone());
                    sc.spawn(move || {
                        let (country, lang) = free_args(ctx);
                        epic::quote(ctx, &t, &region, &country, lang)
                    })
                });
                let plati_job = (on(Source::Plati) && !ownership.owned).then(|| {
                    let (t, region) = (title.clone(), region.clone());
                    sc.spawn(move || plati::block(ctx, &t, &region, true))
                });
                let steam_c = steam_ids.map(|id| steam::price_of(ctx, id, &region, true));
                let steam_offer = steam_ids.zip(steam_c.as_ref()).and_then(|(id, c)| steam::offer(ctx, id, &title, &region, c));
                let gog_offer = gog_job.and_then(|j| j.join().ok().flatten());
                let epic_offer = epic_job.and_then(|j| j.join().ok().flatten());
                let plati_empty = |note| PlatiBlock { offers: vec![], hidden_count: 0, note };
                let plati = match plati_job {
                    Some(j) => j.join().unwrap_or_else(|_| plati_empty(PlatiNote::NoData)),
                    None if !on(Source::Plati) => plati_empty(PlatiNote::Off),
                    None => plati_empty(PlatiNote::NoData),
                };

                // "best" only from trusted sellers (risky ones may stay in the list when the user shows them)
                let mut all: Vec<Offer> = Vec::new();
                all.extend(steam_offer.clone());
                all.extend(gog_offer.clone());
                all.extend(epic_offer.clone());
                all.extend(plati.offers.iter().filter(|o| o.seller.as_ref().is_none_or(seller_trusted)).cloned());
                let best = if ownership.owned { None } else { best_offer(&all).cloned() };

                // history: only for wishlist games; a fresh price is a new point
                let (low, verdict) = {
                    let mut w = self.lock();
                    if let (Some(c), true) = (steam_c.as_ref().filter(|c| !c.stale), w.contains(key)) {
                        if let Some(raw) = c.value.as_ref().and_then(|v| v.price.as_ref()) {
                            if w.record_price(key, &region, &Money::new(raw.fin, &raw.currency), c.fetched_at) {
                                self.save(&w);
                            }
                        }
                    }
                    let cur = steam_c.as_ref().and_then(|c| c.value.as_ref()).and_then(|v| v.price.as_ref());
                    match cur {
                        Some(r) if w.currency(key, &region) == Some(r.currency.as_str()) => {
                            let pts = w.points(key, &region);
                            (low_of(pts, ctx.now).map(|m| Money::new(m, &r.currency)), price_verdict(r.fin, pts, ctx.now))
                        }
                        _ => (None, Verdict::Unknown),
                    }
                };

                // a store switched off has no row at all
                let row = |store: &str, offer: Option<Offer>| OfficialRow { store: store.into(), note: offer.is_none().then(|| "noData".to_string()), offer };
                let mut official = Vec::new();
                if on(Source::Gog) {
                    official.push(row("gog", gog_offer));
                }
                if on(Source::Epic) {
                    official.push(row("epic", epic_offer));
                }
                for s in ["ea", "ubisoft", "xbox"] {
                    official.push(row(s, None));
                }

                let mut regions = Vec::new();
                for (r, job) in region_jobs {
                    let Ok(c) = job.join() else { continue };
                    // Steam answers in USD for regions it does not price: that is not this region's price
                    if let Some(raw) = c.value.as_ref().and_then(|v| v.price.as_ref()).filter(|raw| expected_currency(r).is_some_and(|e| e == raw.currency)) {
                        regions.push(RegionPrice { region: r.to_string(), price: steam::to_price(raw, ctx, c.fetched_at, c.stale) });
                    }
                }
                let info = info_job.and_then(|j| j.join().ok().flatten());

                let (history, target) = {
                    let w = self.lock();
                    let pts = w.points(key, &region).iter().map(|p| HistoryPoint { at: p.at, minor: p.minor }).collect::<Vec<_>>();
                    (pts, w.find(key).and_then(|e| e.target.clone()))
                };
                let history_currency = self.lock().currency(key, &region).map(str::to_string);
                let ignored = self.lock().is_ignored(key);
                StorePage {
                    key: key.to_string(),
                    title,
                    image: appid.map(steam::header_image),
                    hero: appid.map(steam::hero_image),
                    description: meta.and_then(|m| m.description),
                    ownership,
                    in_wishlist: self.lock().contains(key),
                    ignored,
                    best,
                    steam: steam_offer,
                    low,
                    verdict,
                    plati,
                    official,
                    regions,
                    rates_date: ctx.rates.map(|r| r.date.clone()).filter(|d| !d.is_empty()),
                    settings: ctx.settings.clone(),
                    info: info.map(|g| self.build_info(ctx, &g, lang)),
                    history,
                    history_currency,
                    target,
                }
            })
        }))
    }

    // ---- background ----------------------------------------------------------------------------------------------------

    pub fn refresh_rates(&self) {
        self.with_ctx(true, |_| ());
    }

    /// One background pass: rates, free games, specials, wishlist prices, then drop / badge detection.
    /// `None` when another pass is already running.
    /// A background pass is running now (its result will be announced).
    pub fn is_refreshing(&self) -> bool {
        self.refreshing.load(Ordering::SeqCst)
    }

    pub fn refresh_all(&self, owned: &Owned) -> Option<DropReport> {
        self.refresh_all_with(owned, &|| {})
    }

    /// `refresh_all` that calls `home_ready` as soon as the Store home has fresh data (free games, specials, deal art),
    /// before the slower rest (catalogue rows in both languages, every wishlist price): the screen fills in early.
    pub fn refresh_all_with(&self, owned: &Owned, home_ready: &dyn Fn()) -> Option<DropReport> {
        if self.refreshing.swap(true, Ordering::SeqCst) {
            // a pass is running (maybe for the old region): run once more when it ends
            self.rerun.store(true, Ordering::SeqCst);
            return None;
        }
        // clears the flag even when a pass panics
        struct Guard<'a>(&'a AtomicBool);
        impl Drop for Guard<'_> {
            fn drop(&mut self) {
                self.0.store(false, Ordering::SeqCst);
            }
        }
        let _guard = Guard(&self.refreshing);
        let mut report = self.refresh_pass(owned, home_ready);
        while self.rerun.swap(false, Ordering::SeqCst) {
            let next = self.refresh_pass(owned, home_ready);
            report.drops.extend(next.drops);
            report.new_free.extend(next.new_free);
            report.badge = next.badge;
        }
        self.updated_at.store(self.now(), Ordering::SeqCst);
        Some(report)
    }

    fn refresh_pass(&self, owned: &Owned, home_ready: &dyn Fn()) -> DropReport {
        self.with_ctx(true, |ctx| {
            let region = ctx.settings.region.clone();
            let free = self.free_inner(ctx, owned, true);
            let specials = steam::specials(ctx, &region, true);
            // the real (hashed) art of every deal tile goes into the cache now: the Store home reads the cache only
            let _ = self.deals_inner(ctx, owned, true);
            self.updated_at.store(ctx.now, Ordering::SeqCst);
            home_ready();
            self.prefetch_catalog(ctx);
            let _ = self.wish_items(ctx, owned, true);
            let ok =
                ctx.rates.is_some_and(|r| hex_core::age_secs(ctx.now, r.fetched_at) < crate::cache::TTL_RATES) || specials.value.is_some() && !specials.stale;
            self.offline.store(!ok && free.is_empty(), Ordering::SeqCst);
            let free_now: Vec<String> = free.iter().filter(|g| g.state == FreeState::Now && !g.ownership.owned).map(|g| g.key.clone()).collect();
            let mut w = self.lock();
            let drops = w.check_drops(&region, ctx.now);
            let new_free = w.note_free(&free_now, ctx.now);
            self.save(&w);
            DropReport { drops, new_free, badge: w.badge_since.is_some() }
        })
    }
}

/// Epic's free games for the region.
fn epic_free(ctx: &Ctx, network: bool) -> Vec<FreeGame> {
    let (country, lang) = free_args(ctx);
    epic::free_cached(ctx, &country, lang, network).value.unwrap_or_default()
}

/// The country Epic is asked for. Epic hides the weekly game from Russia and Belarus (only the "Mystery Game" comes back),
/// and hardly anyone there has an Epic account of that country (people sign in through a VPN with another one), so those
/// regions ask as Kazakhstan.
pub(crate) fn epic_country(region: &str) -> String {
    match country(region).as_str() {
        "RU" | "BY" => "KZ".to_string(),
        c => c.to_string(),
    }
}

pub(crate) fn free_args(ctx: &Ctx) -> (String, &'static str) {
    let region = &ctx.settings.region;
    let lang = if matches!(region.as_str(), "RU" | "BY" | "KZ" | "UA" | "UZ") { "ru" } else { "en" };
    (epic_country(region), lang)
}

pub(crate) fn buyable_price(region: &str, p: &Price) -> bool {
    expected_currency(region).is_some_and(|c| c == p.money.currency)
}

pub(crate) fn empty_item(_ctx: &Ctx) -> StoreItem {
    StoreItem {
        key: String::new(),
        title: String::new(),
        image: None,
        hero: None,
        steam_app_id: None,
        price: None,
        free: false,
        ownership: Ownership::default(),
        in_wishlist: false,
        coming_soon: false,
        release_at: None,
    }
}

/// Hero of the Store tab: a wishlist game that got cheaper, else one at its local yearly low, else the current free game.
pub fn pick_hero(wish: &[WishItem], free: &[FreeGame]) -> Option<Hero> {
    let open = |w: &&WishItem| !w.item.ownership.owned;
    if let Some(w) = wish.iter().filter(open).find(|w| w.dropped) {
        return Some(Hero { kind: HeroKind::WishlistDrop, item: Some(w.item.clone()), free: None, text: "store.heroDrop".into() });
    }
    if let Some(w) = wish.iter().filter(open).find(|w| w.verdict == Verdict::AtLow) {
        return Some(Hero { kind: HeroKind::YearLow, item: Some(w.item.clone()), free: None, text: "store.heroLow".into() });
    }
    free.iter().find(|g| g.state == FreeState::Now && !g.ownership.owned).map(|g| Hero {
        kind: HeroKind::FreeGame,
        item: None,
        free: Some(g.clone()),
        text: "store.heroFree".into(),
    })
}

#[cfg(test)]
mod free_tests {
    #[test]
    fn epic_is_asked_as_kazakhstan_for_russia_and_belarus() {
        assert_eq!(super::epic_country("RU"), "KZ");
        assert_eq!(super::epic_country("BY"), "KZ");
        assert_eq!(super::epic_country("UZ"), "UZ");
        assert_eq!(super::epic_country("US"), "US");
    }
}
