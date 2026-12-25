//! The one object `hex-app` holds. All methods block (call them from `spawn_blocking`) and never fail because of the network:
//! they answer from the disk cache (marked `stale`) or with empty / "no data" values.

use crate::cache::{Cache, Cached};
use crate::money::{Money, Rates};
use crate::net::{next_by, Errand, Http, NetError, UreqHttp};
use crate::offers::{best_offer, country, expected_currency, normalize_region, seller_trusted};
use crate::pricebook::PriceBook;
use crate::providers::steam::PriceEntry;
use crate::providers::{cbr, epic, gog, plati, steam, Ctx};
use crate::types::*;
use crate::wishlist::{last_drop, Wishlist};
use hex_store::{now_unix, Paths};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU8, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, OnceLock};
use std::thread::{Scope, ScopedJoinHandle};
use std::time::{Duration, Instant};

/// Regions shown for reference on a game page (Steam sells in their own currency there).
const REFERENCE_REGIONS: [&str; 5] = ["US", "KZ", "PL", "EU", "UA"];

struct NoNet;
impl Http for NoNet {
    fn get(&self, _: &str) -> Result<Vec<u8>, NetError> {
        Err(NetError::Net("no network for the store in this run".into()))
    }
}

pub struct ShopService {
    http: Arc<dyn Http>,
    cache: Cache,
    wl_path: PathBuf,
    state: Mutex<Wishlist>,
    pub(crate) book_path: PathBuf,
    /// Never locked together with `state`.
    pub(crate) book: Mutex<PriceBook>,
    /// Place of the interface language in `Lang::ALL`; beyond its end while nobody said one.
    ui_lang: AtomicU8,
    refreshing: AtomicBool,
    rerun: AtomicBool,
    /// Stores that did not answer the last pass.
    failed: Mutex<Vec<String>>,
    /// When the last pass ended (whether or not the stores answered).
    checked_at: AtomicI64,
    /// Tests: a fixed clock (0 = real time).
    fixed_now: AtomicI64,
    /// Nothing was saved before this start (see `adopt_region`).
    fresh: AtomicBool,
    /// The question for exchange rates.
    rates: Arc<Errand>,
    late: Arc<OnceLock<Listener>>,
    /// The beginning or end of a giveaway Epic was asked about, how often in vain, and when last.
    free_asked: Mutex<(i64, usize, i64)>,
}

/// Seconds until Epic is asked again for a giveaway it has not shown at its hour.
const FREE_AGAIN: [i64; 3] = [60, 300, 900];

pub fn steam_app_id(key: &str) -> Option<u32> {
    key.strip_prefix("steam:")?.parse().ok()
}

fn valid_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= 80 && key.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '_' | '-' | '.'))
}

/// How long a command waits for the first exchange rates; without them prices are shown in their own currency only.
const RATES_PATIENCE: Duration = Duration::from_secs(2);

/// How long a page waits for the shops beside Steam.
const SHOP_PATIENCE: Duration = Duration::from_secs(3);

/// What a shop beside Steam said about one game.
enum Quote {
    Gog(Option<Offer>),
    Epic(Option<Offer>),
    Plati(PlatiBlock),
}

/// The question to the shops beside Steam. It owns all it needs, so a slow one can answer after the page has gone out.
#[derive(Clone)]
struct ShopQuestion {
    http: Arc<dyn Http>,
    cache: Cache,
    now: i64,
    rates: Option<Rates>,
    settings: ShopSettings,
    title: String,
    gog_slug: Option<String>,
}

impl ShopQuestion {
    fn ask(&self, shop: Source) -> Quote {
        let ctx = Ctx { http: &*self.http, cache: &self.cache, now: self.now, rates: self.rates.as_ref(), settings: &self.settings };
        let region = &self.settings.region;
        match shop {
            Source::Gog => Quote::Gog(gog::quote(&ctx, &self.title, self.gog_slug.as_deref(), region)),
            Source::Epic => {
                let (country, lang) = free_args(&ctx);
                Quote::Epic(epic::quote(&ctx, &self.title, region, &country, lang))
            }
            _ => Quote::Plati(plati::block(&ctx, &self.title, region, true)),
        }
    }
}

/// The disk has an answer of this shop, be it "not sold here".
fn shop_known(ctx: &Ctx, shop: Source, title: &str) -> bool {
    let region = &ctx.settings.region;
    match shop {
        // nobody is asked for a title this short
        _ if title.trim().chars().count() < 2 => true,
        Source::Gog => gog::search(ctx, title, region, false).value.is_some(),
        Source::Epic => {
            let (country, lang) = free_args(ctx);
            epic::find(ctx, title, &country, lang, false).value.is_some()
        }
        _ => plati::search(ctx, title, false).value.is_some(),
    }
}

fn shop_name(shop: Source) -> &'static str {
    match shop {
        Source::Steam => "steam",
        Source::Gog => "gog",
        Source::Epic => "epic",
        Source::Plati => "plati",
    }
}

/// Something that arrived after the answer it belongs to had gone out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LateNews {
    /// Exchange rates of another day than the ones shown so far.
    Rates,
    /// The shops that were `pending` on the page of this key have answered, or will not.
    Page(String),
}

type Listener = Box<dyn Fn(LateNews) + Send + Sync>;

/// Store, the rest of the key, and the app number of a Steam game.
fn page_key(key: &str) -> Result<(&str, &str, Option<u32>), String> {
    let (store, rest) = key.split_once(':').filter(|_| valid_key(key)).ok_or("bad store key")?;
    match (store, steam_app_id(key)) {
        ("steam", None) => Err("bad steam id".into()),
        ("steam" | "gog" | "epic", id) => Ok((store, rest, id)),
        _ => Err("unknown store".into()),
    }
}

type RegionJob<'s> = (&'static str, ScopedJoinHandle<'s, Cached<PriceEntry>>);

/// One call to Steam per reference region but the user's own, side by side.
fn ask_regions<'s, 'e: 's>(sc: &'s Scope<'s, 'e>, ctx: &'e Ctx<'e>, id: u32) -> Vec<RegionJob<'s>> {
    let other = REFERENCE_REGIONS.into_iter().filter(|r| !r.eq_ignore_ascii_case(&ctx.settings.region));
    other.map(|r| (r, sc.spawn(move || steam::price_of(ctx, id, r, true)))).collect()
}

fn region_prices(ctx: &Ctx, jobs: Vec<RegionJob>) -> Vec<RegionPrice> {
    let price = |(r, job): RegionJob| {
        let c = job.join().ok()?;
        // Steam answers in USD for regions it does not price: that is not this region's price
        let raw = c.value.as_ref()?.price.as_ref().filter(|raw| expected_currency(r).is_some_and(|e| e == raw.currency))?;
        Some(RegionPrice { region: r.to_string(), price: steam::to_price(raw, ctx, c.fetched_at, c.stale) })
    };
    jobs.into_iter().filter_map(price).collect()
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

    /// Never asks a store: only what is already on the disk.
    pub fn offline(paths: &Paths) -> ShopService {
        Self::with_http(paths, Arc::new(NoNet))
    }

    pub fn with_http(paths: &Paths, http: Arc<dyn Http>) -> ShopService {
        let root = paths.root.join("shop");
        let wl_path = root.join("wishlist.json");
        let fresh = !wl_path.exists();
        let state = Wishlist::load(&wl_path);
        let book_path = root.join("prices.json");
        let mut book = PriceBook::load(&book_path);
        if book.adopt(&state) {
            book.save(&book_path);
        }
        ShopService {
            http,
            cache: Cache::new(root),
            wl_path,
            state: Mutex::new(state),
            book_path,
            book: Mutex::new(book),
            ui_lang: AtomicU8::new(u8::MAX),
            refreshing: AtomicBool::new(false),
            rerun: AtomicBool::new(false),
            failed: Mutex::new(Vec::new()),
            checked_at: AtomicI64::new(0),
            fixed_now: AtomicI64::new(0),
            fresh: AtomicBool::new(fresh),
            rates: Arc::default(),
            late: Arc::default(),
            free_asked: Mutex::new((0, 0, 0)),
        }
    }

    /// `f` hears what arrives after an answer has gone out, on a thread of the shop. The first listener stays.
    pub fn on_late_news(&self, f: impl Fn(LateNews) + Send + Sync + 'static) {
        let _ = self.late.set(Box::new(f));
    }

    /// First start only: the region is the computer's country when Steam prices it in a known currency, else the United States.
    /// Later starts keep what was saved or picked.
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
        self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(crate) fn save(&self, w: &Wishlist) {
        w.save(&self.wl_path);
    }

    /// [`ShopService::save`] for callers that must know whether it worked.
    pub(crate) fn try_save(&self, w: &Wishlist) -> Result<(), String> {
        if w.read_only {
            return Err("the wishlist file could not be read at start".into());
        }
        hex_store::persist::write_json_atomic(&self.wl_path, w).map_err(|e| e.to_string())
    }

    /// Something the user did: it is on the disk when this is `Ok`, and not done at all when it is not. A file that was held at the start
    /// is asked for once more before.
    pub(crate) fn change<T>(&self, f: impl FnOnce(&mut Wishlist) -> T) -> Result<T, String> {
        let mut w = self.lock();
        if w.read_only {
            let now = Wishlist::load(&self.wl_path);
            if !now.read_only {
                *w = now;
            }
        }
        let before = w.clone();
        let r = f(&mut w);
        if *w == before && !w.read_only && self.wl_path.exists() {
            return Ok(r);
        }
        self.try_save(&w).inspect_err(|_| *w = before)?;
        Ok(r)
    }

    /// Reads the wishlist again (a failed restore has put the old file back).
    pub fn reload(&self) -> Result<(), String> {
        let new = Wishlist::load(&self.wl_path);
        let ok = !new.read_only;
        *self.lock() = new;
        if ok {
            Ok(())
        } else {
            Err("the wishlist file cannot be read".into())
        }
    }

    pub(crate) fn with_ctx<R>(&self, network: bool, f: impl FnOnce(&Ctx) -> R) -> R {
        let settings = self.settings();
        let rates = self.known_rates(network, false);
        f(&Ctx { http: &*self.http, cache: &self.cache, now: self.now(), rates: rates.as_ref(), settings: &settings })
    }

    /// `with_ctx` for an answer from the disk: whatever `f` asks of a store is refused.
    fn with_disk<R>(&self, f: impl FnOnce(&Ctx) -> R) -> R {
        self.with_ctx(false, |ctx| f(&Ctx { http: &NoNet, ..*ctx }))
    }

    /// The answers of these shops, side by side. `Short` waits for a moment only; who is still missing then is returned by name and
    /// announced once all of them are through.
    fn ask_shops(&self, ask: PageAsk, ctx: &Ctx, shops: Vec<Source>, title: &str, key: &str) -> (Vec<Quote>, Vec<Source>) {
        let q = ShopQuestion {
            http: if ask == PageAsk::Disk { Arc::new(NoNet) } else { self.http.clone() },
            cache: self.cache.clone(),
            now: ctx.now,
            rates: ctx.rates.cloned(),
            settings: ctx.settings.clone(),
            title: title.to_string(),
            gog_slug: key.strip_prefix("gog:").map(str::to_string),
        };
        if ask == PageAsk::Disk {
            let (known, open) = shops.into_iter().partition(|s| shop_known(ctx, *s, title));
            let known: Vec<Source> = known;
            return (known.into_iter().map(|s| q.ask(s)).collect(), open);
        }
        let until = (ask == PageAsk::Short).then(|| Instant::now() + SHOP_PATIENCE);
        let (send, answers) = mpsc::channel();
        let mut open = shops;
        for &shop in &open {
            let (q, send) = (q.clone(), send.clone());
            std::thread::spawn(move || {
                // nobody hears it when the page has gone out and the program ends
                let _ = send.send((shop, q.ask(shop)));
            });
        }
        drop(send);
        let mut got = Vec::new();
        while !open.is_empty() {
            let Some((shop, quote)) = next_by(&answers, until) else { break };
            open.retain(|s| *s != shop);
            got.push(quote);
        }
        if until.is_none() {
            open.clear(); // nobody is left who could answer
        }
        if !open.is_empty() {
            let (late, key) = (self.late.clone(), key.to_string());
            std::thread::spawn(move || {
                while next_by(&answers, None).is_some() {}
                if let Some(tell) = late.get() {
                    tell(LateNews::Page(key));
                }
            });
        }
        (got, open)
    }

    /// The rates on disk, however old: they carry their date. With `network` old ones are asked for again behind the answer, and only
    /// who has none at all (or is `patient`) waits for a moment.
    fn known_rates(&self, network: bool, patient: bool) -> Option<Rates> {
        let now = self.now();
        let known = cbr::stored(&self.cache, now);
        if !network || (known.value.is_some() && !known.stale) {
            return known.value;
        }
        let (http, cache, late, before) = (self.http.clone(), self.cache.clone(), self.late.clone(), known.value.as_ref().map(|r| r.date.clone()));
        self.rates.start(move || {
            let settings = ShopSettings::default();
            let new = cbr::rates(&Ctx { http: &*http, cache: &cache, now, rates: None, settings: &settings }, true);
            if new.value.map(|r| r.date) != before {
                if let Some(tell) = late.get() {
                    tell(LateNews::Rates);
                }
            }
        });
        if known.value.is_some() && !patient {
            return known.value;
        }
        self.rates.wait(RATES_PATIENCE);
        cbr::stored(&self.cache, now).value
    }

    pub fn settings(&self) -> ShopSettings {
        let ui_lang = hex_core::Lang::ALL.get(usize::from(self.ui_lang.load(Ordering::Relaxed))).copied();
        ShopSettings { ui_lang, ..self.lock().settings.clone().with_active() }
    }

    /// The language of the interface, for names the store brings itself (wishlist, free games).
    pub fn set_ui_lang(&self, lang: hex_core::Lang) {
        self.ui_lang.store(hex_core::Lang::ALL.iter().position(|l| *l == lang).unwrap_or(0) as u8, Ordering::Relaxed);
    }

    /// CBR rates (RUB per unit) for showing prices in the currency the owner picked; `None` offline with nothing cached. The page keeps
    /// them for as long as it is open, so new ones are given a moment even when there are old ones.
    pub fn rates(&self) -> Option<Rates> {
        self.known_rates(true, true)
    }

    /// Region is normalised to two uppercase letters; anything else is a programmer error.
    pub fn set_settings(&self, s: ShopSettings) -> Result<ShopSettings, String> {
        let region = normalize_region(&s.region).ok_or("region must be two letters")?;
        let currency = s.currency.trim().to_ascii_uppercase();
        if !(currency.is_empty() || (currency.len() == 3 && currency.chars().all(|c| c.is_ascii_uppercase()))) {
            return Err("currency must be a three-letter code".into());
        }
        self.change(|w| {
            w.settings = ShopSettings { region, currency, ..s };
            w.settings.clone().with_active()
        })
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

    pub(crate) fn wish_items(&self, ctx: &Ctx, owned: &Owned, network: bool) -> Vec<WishItem> {
        let region = ctx.settings.region.clone();
        let ids: Vec<u32> = self.lock().items.iter().filter_map(|e| steam_app_id(&e.key)).collect();
        if network {
            // titles stored as "steam:<id>" (meta failed when the game was added): fill them in now
            let nameless: Vec<u32> = self.lock().items.iter().filter(|e| e.title == e.key).filter_map(|e| steam_app_id(&e.key)).collect();
            if !nameless.is_empty() {
                let metas = steam::meta(ctx, &nameless, &region, ctx.settings.names_lang(), true);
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
            self.note_prices(&region, &prices);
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
        let releases = steam::releases(ctx, &ids, &region, network);
        if network {
            let mut w = self.lock();
            let mut changed = false;
            for id in releases.iter().filter(|(_, r)| r.coming_soon).map(|(id, _)| id) {
                changed |= w.await_release(&format!("steam:{id}"));
            }
            if changed {
                self.save(&w);
            }
        }
        let w = self.lock().clone();
        let giveaways: HashMap<String, FreeGame> = epic_free(ctx, false)
            .into_iter()
            .filter(|g| g.state == FreeState::Now && !g.mystery && !g.url.is_empty())
            .map(|g| (hex_store::normalize_title(&g.title), g))
            .collect();
        let mut out: Vec<WishItem> = w
            .items
            .iter()
            .map(|e| {
                let appid = steam_app_id(&e.key);
                let c = appid.and_then(|id| prices.get(&id));
                let raw = c.and_then(|c| c.value.as_ref()).and_then(|v| v.price.as_ref());
                let price = raw.zip(c).map(|(r, c)| steam::to_price(r, ctx, c.fetched_at, c.stale));
                let past = raw.map(|r| self.past_prices(&region, &e.key, r, ctx.now)).unwrap_or_default();
                let low = past.low.zip(raw).map(|((m, _), r)| Money::new(m, &r.currency));
                let drop = last_drop(e, &region, ctx.now);
                let out = appid.and_then(|id| releases.get(&id)).cloned();
                let item = match appid {
                    Some(id) => StoreItem {
                        coming_soon: out.as_ref().is_some_and(|r| r.coming_soon),
                        release_at: out.as_ref().and_then(|r| r.release_at),
                        release_by: out.and_then(|r| r.release_by),
                        ..steam_item(id, &e.title, price.clone(), owned, true)
                    },
                    None => StoreItem {
                        key: e.key.clone(),
                        title: e.title.clone(),
                        ownership: owned.check(&e.key, &e.title),
                        in_wishlist: true,
                        ..Default::default()
                    },
                };
                let target = e.target.clone();
                let target_hit = target.as_ref().zip(price.as_ref()).is_some_and(|(t, p)| p.money.currency == t.currency && p.money.minor <= t.minor);
                let free_now = giveaways
                    .get(&hex_store::normalize_title(&e.title))
                    .map(|g| WishFree { key: g.key.clone(), url: g.url.clone(), ends_at: g.ends_at })
                    .or_else(|| {
                        let id = appid.filter(|_| raw.is_some_and(|r| r.fin == 0 && r.discount > 0))?;
                        Some(WishFree { key: e.key.clone(), url: steam::store_url(id), ends_at: None })
                    });
                WishItem {
                    item,
                    added_at: e.added_at,
                    price_now: price,
                    low,
                    verdict: past.verdict.unwrap_or(Verdict::Unknown),
                    inflated: past.judged.is_some_and(|j| j.inflated),
                    free_now,
                    dropped: drop.is_some(),
                    dropped_from: drop.map(|d| d.0),
                    target,
                    target_hit,
                }
            })
            .collect();
        let mut items: Vec<StoreItem> = out.iter().map(|w| w.item.clone()).collect();
        self.resolve_art(ctx, &mut items, network);
        for (w, it) in out.iter_mut().zip(items) {
            w.item.image = it.image;
            w.item.hero = it.hero;
        }
        out.sort_by(|a, b| {
            let disc = |w: &WishItem| w.price_now.as_ref().map_or(0, |p| p.discount_percent);
            let key = |w: &WishItem| (w.free_now.is_some(), w.target_hit, w.dropped, disc(w), w.added_at);
            key(b).cmp(&key(a))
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
                it.release_by = r.release_by.clone();
            }
        }
    }

    pub fn wishlist(&self, owned: &Owned) -> Vec<WishItem> {
        self.with_ctx(true, |ctx| self.wish_items(ctx, owned, true))
    }

    /// The wished games of Steam: key and app number. No prices, no network.
    pub fn wished_apps(&self) -> Vec<(String, u32)> {
        self.lock().items.iter().filter_map(|e| Some((e.key.clone(), steam_app_id(&e.key)?))).collect()
    }

    pub fn free_games(&self, owned: &Owned, network: bool) -> Vec<FreeGame> {
        self.with_ctx(network, |ctx| self.free_inner(ctx, owned, network))
    }

    fn free_inner(&self, ctx: &Ctx, owned: &Owned, network: bool) -> Vec<FreeGame> {
        let wished: HashSet<String> = self.lock().items.iter().map(|e| hex_store::normalize_title(&e.title)).filter(|t| !t.is_empty()).collect();
        epic_free(ctx, network)
            .into_iter()
            .map(|mut g| {
                if !g.mystery {
                    g.ownership = owned.check(&g.key, &g.title);
                    g.in_wishlist = wished.contains(&hex_store::normalize_title(&g.title));
                }
                g
            })
            .collect()
    }

    /// Cache-only home (instant); `refresh_all` fills the cache in the background.
    pub fn store_home(&self, owned: &Owned, steam_signed_in: bool) -> StoreHome {
        self.with_ctx(false, |ctx| {
            let wishlist = self.wish_items(ctx, owned, false);
            let free = self.free_inner(ctx, owned, false);
            let deals = self.deals_inner(ctx, owned, false);
            let hero = pick_hero(&wishlist, &free);
            let rates_date = ctx.rates.map(|r| r.date.clone()).filter(|d| !d.is_empty());
            let failed = self.failed.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
            StoreHome {
                region: ctx.settings.region.clone(),
                rates_date,
                hero,
                badge: self.badge(),
                wishlist,
                free,
                deals,
                steam_signed_in,
                updated_at: steam::specials(ctx, &ctx.settings.region, false).fetched_at.max(epic_fetched_at(ctx)),
                offline: failed.len() == 2,
                failed,
            }
        })
    }

    /// Games of the store by name. When Steam has none, up to three it takes the term for, marked as a `guess`; the search for pictures by title
    /// (background work) gets none.
    pub fn search(&self, term: &str, owned: &Owned) -> Vec<StoreItem> {
        let term = term.trim();
        if term.chars().count() < 2 {
            return vec![];
        }
        self.with_ctx(true, |ctx| {
            let region = &ctx.settings.region;
            let found = steam::search(ctx, term, region, true);
            let (at, stale) = (found.fetched_at, found.stale);
            let nothing = !stale && found.value.as_ref().is_some_and(Vec::is_empty);
            let mut hits = found.value.unwrap_or_default();
            if nothing && !crate::net::is_background() {
                let guess = |(id, name)| steam::SearchHit { id, name, price: None, image: None };
                hits.extend(steam::suggest(ctx, term, region).into_iter().map(guess));
            }
            let wl = self.lock().clone();
            let mut items: Vec<StoreItem> = hits
                .iter()
                .take(12)
                .map(|h| {
                    let price = h.price.as_ref().map(|r| steam::to_price(r, ctx, at, stale));
                    let item = steam_item(h.id, &h.name, price, owned, wl.contains(&format!("steam:{}", h.id)));
                    StoreItem { guess: nothing, ..item }
                })
                .collect();
            // prices / release dates and the art lookup are independent, so they run side by side
            let mut art = items.clone();
            std::thread::scope(|sc| {
                let a = sc.spawn(|| self.resolve_art(ctx, &mut art, true));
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

    /// Saves the game and answers with what is known about it here; the caller asks for its price with `wishlist` afterwards.
    pub fn wishlist_add(&self, key: &str, title: &str, owned: &Owned) -> Result<WishItem, String> {
        let appid = steam_app_id(key).filter(|_| valid_key(key)).ok_or("only steam:<appid> can be added to the wishlist")?;
        let title = title.trim();
        let name = if title.is_empty() {
            self.with_ctx(true, |ctx| steam::meta(ctx, &[appid], &ctx.settings.region, ctx.settings.names_lang(), true).remove(&appid).map(|m| m.name))
                .unwrap_or_else(|| key.to_string())
        } else {
            title.to_string()
        };
        self.change(|w| w.add(key, &name, self.now()))?;
        let items = self.with_ctx(false, |ctx| self.wish_items(ctx, owned, false));
        items.into_iter().find(|i| i.item.key == key).ok_or_else(|| "not added".to_string())
    }

    pub fn wishlist_remove(&self, key: &str) -> Result<(), String> {
        self.change(|w| w.remove(key)).map(drop)
    }

    /// Import the public Steam wishlist of the signed-in account. Owned games and games already listed are skipped.
    pub fn import_steam_wishlist(&self, steamid: Option<&str>, owned: &Owned) -> ImportResult {
        let Some(steamid) = steamid else { return ImportResult { added: 0, total: 0, status: ImportStatus::NotSignedIn } };
        let Ok(wished) = self.with_ctx(true, |ctx| steam::fetch_wishlist(ctx, steamid)) else {
            return ImportResult { added: 0, total: 0, status: ImportStatus::Failed };
        };
        if wished.is_empty() {
            return ImportResult { added: 0, total: 0, status: ImportStatus::PrivateOrEmpty };
        }
        let total = wished.len() as u32;
        let ids: Vec<u32> = wished.iter().map(|w| w.0).collect();
        let metas = self.with_ctx(true, |ctx| steam::meta(ctx, &ids, &ctx.settings.region, ctx.settings.names_lang(), true));
        let now = self.now();
        let new = |w: &mut Wishlist| {
            let mut added = 0;
            for (id, at) in &wished {
                let key = format!("steam:{id}");
                let Some(m) = metas.get(id) else { continue };
                // wished for on Steam long ago, not today; the price history begins today all the same
                let since = at.filter(|t| *t > 0 && *t <= now).unwrap_or(now);
                if !owned.check(&key, &m.name).owned && w.add(&key, &m.name, since) {
                    added += 1;
                }
            }
            added
        };
        let Ok(added) = self.change(new) else { return ImportResult { added: 0, total, status: ImportStatus::Failed } };
        self.with_ctx(true, |ctx| self.wish_items(ctx, owned, true));
        ImportResult { added, total, status: ImportStatus::Ok }
    }

    pub fn game_page(&self, key: &str, title_hint: Option<&str>, owned: &Owned) -> Result<StorePage, String> {
        self.game_page_lang(key, title_hint, "ru", owned)
    }

    pub fn game_page_lang(&self, key: &str, title_hint: Option<&str>, lang: &str, owned: &Owned) -> Result<StorePage, String> {
        self.game_page_as(PageAsk::Whole, key, title_hint, lang, owned)
    }

    /// What a Steam game costs in the regions people compare with. Empty for a game of another store and with Steam prices off.
    pub fn regions(&self, key: &str) -> Result<Vec<RegionPrice>, String> {
        let Some(id) = page_key(key)?.2 else { return Ok(vec![]) };
        if !self.settings().source_on(Source::Steam) {
            return Ok(vec![]);
        }
        Ok(self.with_ctx(true, |ctx| std::thread::scope(|sc| region_prices(ctx, ask_regions(sc, ctx, id)))))
    }

    pub fn game_page_as(&self, ask: PageAsk, key: &str, title_hint: Option<&str>, lang: &str, owned: &Owned) -> Result<StorePage, String> {
        let lang = hex_core::Lang::from_tag(lang).unwrap_or(hex_core::Lang::Ru).code();
        let (_, rest, appid) = page_key(key)?;
        let hint = title_hint.map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
        let page = |ctx: &Ctx| {
            std::thread::scope(|sc| {
                let region = ctx.settings.region.clone();
                // a source switched off in the settings sends nothing at all
                let on = |s: Source| ctx.settings.source_on(s);
                let steam_ids = appid.filter(|_| on(Source::Steam));
                // independent sources run side by side (Steam starts stay spaced by its rate gate, other hosts are not gated):
                // the name, the price and the facts start at once, GOG, Epic and plati as soon as the title is known, other regions last
                let steam_job = steam_ids.map(|id| {
                    let region = region.clone();
                    sc.spawn(move || steam::price_of(ctx, id, &region, true))
                });
                let info_job = appid.map(|id| {
                    let region = region.clone();
                    sc.spawn(move || crate::providers::catalog::game_info(ctx, id, &region, lang, true).value.map(|g| self.build_info(ctx, &g, lang)))
                });
                let meta = appid.and_then(|id| steam::meta(ctx, &[id], &region, lang, true).remove(&id));
                let wl_title = self.lock().find(key).map(|e| e.title.clone());
                let title = meta.as_ref().map(|m| m.name.clone()).or(hint).or(wl_title).unwrap_or_else(|| rest.replace('_', " "));
                let ownership = owned.check(key, &title);
                if ask != PageAsk::Disk {
                    let mut w = self.lock();
                    w.record_recent(key, &title, ctx.now);
                    self.save(&w);
                }

                // owned game: nothing to buy, so no Epic / plati request at all
                let shops = [Source::Gog, Source::Epic, Source::Plati].into_iter().filter(|s| on(*s) && (*s == Source::Gog || !ownership.owned)).collect();
                let region_jobs = steam_ids.filter(|_| ask == PageAsk::Whole).map(|id| ask_regions(sc, ctx, id)).unwrap_or_default();
                let (quotes, mut pending) = self.ask_shops(ask, ctx, shops, &title, key);
                let steam_c = steam_job.map(|j| j.join().unwrap_or_else(|_| Cached::none()));
                let steam_offer = steam_ids.zip(steam_c.as_ref()).and_then(|(id, c)| steam::offer(ctx, id, &title, &region, c));
                let (mut gog_offer, mut epic_offer) = (None, None);
                let note = if on(Source::Plati) { PlatiNote::NoData } else { PlatiNote::Off };
                let mut plati = PlatiBlock { offers: vec![], hidden_count: 0, note };
                for q in quotes {
                    match q {
                        Quote::Gog(o) => gog_offer = o,
                        Quote::Epic(o) => epic_offer = o,
                        Quote::Plati(b) => plati = b,
                    }
                }
                if ask == PageAsk::Disk && steam_c.as_ref().is_some_and(|c| c.value.is_none()) {
                    pending.insert(0, Source::Steam);
                }

                // "best" only from trusted sellers (risky ones may stay in the list when the user shows them)
                let mut all: Vec<Offer> = Vec::new();
                all.extend(steam_offer.clone());
                all.extend(gog_offer.clone());
                all.extend(epic_offer.clone());
                all.extend(plati.offers.iter().filter(|o| o.seller.as_ref().is_none_or(seller_trusted)).cloned());
                let best = if ownership.owned { None } else { best_offer(&all).cloned() };

                if ask != PageAsk::Disk {
                    self.note_page_price(key, &region, steam_ids, steam_c.as_ref());
                }
                let steam_raw = steam_c.as_ref().and_then(|c| c.value.as_ref()).and_then(|v| v.price.as_ref());
                let past = steam_raw.map(|r| self.past_prices(&region, key, r, ctx.now)).unwrap_or_default();
                let low = past.low.zip(steam_raw).map(|((m, _), r)| Money::new(m, &r.currency));
                let official = official_rows(on(Source::Gog).then_some(gog_offer), on(Source::Epic).then_some(epic_offer));

                let regions = region_prices(ctx, region_jobs);
                let info = info_job.and_then(|j| j.join().ok().flatten());

                let (history, history_currency, history_seen_at) = match self.book().track(&region, key) {
                    Some(t) => (t.points.iter().map(|p| HistoryPoint { at: p.0, minor: p.1 }).collect::<Vec<_>>(), Some(t.currency.clone()), t.seen_at),
                    None => (vec![], None, 0),
                };
                let (target, ignored, in_wishlist) = {
                    let w = self.lock();
                    (w.find(key).and_then(|e| e.target.clone()), w.is_ignored(key), w.contains(key))
                };
                StorePage {
                    key: key.to_string(),
                    title,
                    image: appid.map(steam::header_image),
                    hero: appid.map(steam::hero_image),
                    description: meta.and_then(|m| m.description),
                    ownership,
                    in_wishlist,
                    ignored,
                    best,
                    steam: steam_offer,
                    low,
                    low_at: past.low.map(|l| l.1),
                    verdict: past.verdict.unwrap_or(Verdict::Unknown),
                    inflated: past.judged.is_some_and(|j| j.inflated),
                    plati,
                    official,
                    regions,
                    rates_date: ctx.rates.map(|r| r.date.clone()).filter(|d| !d.is_empty()),
                    settings: ctx.settings.clone(),
                    info,
                    history,
                    history_seen_at,
                    history_currency,
                    target,
                    pending: pending.into_iter().map(|s| shop_name(s).to_string()).collect(),
                }
            })
        };
        Ok(if ask == PageAsk::Disk { self.with_disk(page) } else { self.with_ctx(true, page) })
    }

    /// A fresh Steam price goes into the price book, and into the wishlist history when the game is listed.
    fn note_page_price(&self, key: &str, region: &str, appid: Option<u32>, steam_c: Option<&Cached<PriceEntry>>) {
        let (Some(id), Some(c)) = (appid, steam_c.filter(|c| !c.stale)) else { return };
        self.note_prices(region, &HashMap::from([(id, c.clone())]));
        let mut w = self.lock();
        if !w.contains(key) {
            return;
        }
        if let Some(raw) = c.value.as_ref().and_then(|v| v.price.as_ref()) {
            if w.record_price(key, region, &Money::new(raw.fin, &raw.currency), c.fetched_at) {
                self.save(&w);
            }
        }
    }

    /// When the last network pass ended, 0 before the first one.
    pub fn checked_at(&self) -> i64 {
        self.checked_at.load(Ordering::SeqCst)
    }

    /// The last pass did not get through to one of the two big stores.
    pub fn pass_failed(&self) -> bool {
        !self.failed.lock().unwrap_or_else(std::sync::PoisonError::into_inner).is_empty()
    }

    /// A background pass is running now (its result will be announced).
    pub fn is_refreshing(&self) -> bool {
        self.refreshing.load(Ordering::SeqCst)
    }

    /// One background pass: rates, free games, specials, wishlist prices, then drop and badge detection.
    /// `None` when another pass is already running.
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
        let _guard = Guard(&self.refreshing);
        let mut report = self.refresh_pass(owned, home_ready);
        while self.rerun.swap(false, Ordering::SeqCst) {
            report.join(self.refresh_pass(owned, home_ready));
        }
        self.checked_at.store(self.now(), Ordering::SeqCst);
        Some(report)
    }

    /// When Epic's free games are worth a question of their own: when a giveaway begins or ends (which may be past), soon again when Epic
    /// had no news then.
    pub fn free_next(&self) -> Option<i64> {
        self.with_ctx(false, |ctx| {
            let c = epic::free_stored(ctx, &free_args(ctx).0);
            let again = epic::overdue(&c, ctx.now).and_then(|edge| {
                let (asked, times, last) = *self.free_asked.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                match if asked == edge { times } else { 0 } {
                    0 => Some(edge),
                    n => FREE_AGAIN.get(n - 1).map(|s| last + s),
                }
            });
            [again, epic::next_edge(&c, ctx.now)].into_iter().flatten().min()
        })
    }

    /// Only Epic's free games, for the minute a giveaway begins or ends. `None` when a pass is running: it asks for them too.
    pub fn refresh_free(&self, owned: &Owned) -> Option<DropReport> {
        if self.refreshing.swap(true, Ordering::SeqCst) {
            return None;
        }
        let guard = Guard(&self.refreshing);
        let mut report = self.with_ctx(false, |ctx| {
            let country = free_args(ctx).0;
            let due = epic::overdue(&epic::free_stored(ctx, &country), ctx.now);
            let free = self.free_inner(ctx, owned, true);
            let c = epic::free_stored(ctx, &country);
            {
                let mut asked = self.free_asked.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                if let Some(edge) = due.filter(|_| epic::overdue(&c, ctx.now) == due) {
                    *asked = (edge, if asked.0 == edge { asked.1 + 1 } else { 1 }, ctx.now);
                }
            }
            if c.fetched_at == ctx.now {
                self.failed.lock().unwrap_or_else(std::sync::PoisonError::into_inner).retain(|s| s != "epic");
            }
            let wishes = self.wish_items(ctx, owned, false);
            let mut w = self.lock();
            let (new_free, wish_free) = note_giveaways(&mut w, &free, &wishes, ctx.now);
            self.save(&w);
            DropReport { wish_free, new_free, badge: w.badge_since.is_some(), ..Default::default() }
        });
        drop(guard);
        // a whole pass was asked for meanwhile and turned away
        if self.rerun.swap(false, Ordering::SeqCst) {
            if let Some(next) = self.refresh_all(owned) {
                report.join(next);
            }
        }
        Some(report)
    }

    fn refresh_pass(&self, owned: &Owned, home_ready: &dyn Fn()) -> DropReport {
        self.with_ctx(true, |ctx| {
            let region = ctx.settings.region.clone();
            let free = self.free_inner(ctx, owned, true);
            let specials = steam::specials(ctx, &region, true);
            // the real (hashed) art of every deal tile goes into the cache now: the Store home reads the cache only
            let _ = self.deals_inner(ctx, owned, true);
            let steam_ok = specials.value.is_some() && !specials.stale;
            let (country, lang) = free_args(ctx);
            let e = epic::free_cached(ctx, &country, lang, false);
            let epic_ok = e.value.is_some() && !e.stale;
            *self.failed.lock().unwrap_or_else(std::sync::PoisonError::into_inner) =
                [("steam", steam_ok), ("epic", epic_ok)].iter().filter(|(_, ok)| !ok).map(|(s, _)| s.to_string()).collect();
            self.checked_at.store(ctx.now, Ordering::SeqCst);
            home_ready();
            self.prefetch_catalog(ctx);
            let wishes = self.wish_items(ctx, owned, true);
            let mut w = self.lock();
            let drops = w.check_drops(&region, ctx.now);
            let (new_free, wish_free) = note_giveaways(&mut w, &free, &wishes, ctx.now);
            let mut released = Vec::new();
            for i in wishes.iter().filter(|i| !i.item.coming_soon) {
                let Some(at) = i.item.release_at else { continue };
                if w.note_release(&i.item.key, at, ctx.now) && !i.item.ownership.owned {
                    released.push((i.item.key.clone(), i.item.title.clone()));
                }
            }
            self.save(&w);
            DropReport { drops, wish_free, new_free, released, badge: w.badge_since.is_some() }
        })
    }
}

/// Clears the flag of a running pass, even when the pass panics.
struct Guard<'a>(&'a AtomicBool);
impl Drop for Guard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// What is free now and was not told yet: the giveaways, and the wished games among them.
fn note_giveaways(w: &mut Wishlist, free: &[FreeGame], wishes: &[WishItem], now: i64) -> (Vec<String>, Vec<DropInfo>) {
    let free_now: Vec<String> = free.iter().filter(|g| g.state == FreeState::Now && !g.ownership.owned).map(|g| g.key.clone()).collect();
    let new_free = w.note_free(&free_now, now);
    let mut wish_free = Vec::new();
    for i in wishes.iter().filter(|i| !i.item.ownership.owned) {
        let Some(f) = &i.free_now else { continue };
        if w.note_wish_free(&f.key, f.ends_at, now) {
            let from = i.price_now.as_ref().map_or_else(|| Money::rub(0), |p| p.initial.clone().unwrap_or_else(|| p.money.clone()));
            let to = Money::new(0, &from.currency);
            wish_free.push(DropInfo { key: f.key.clone(), title: i.item.title.clone(), from, to, target: false });
        }
    }
    (new_free, wish_free)
}

/// Official-store rows of a game page. `gog` / `epic` are `Some` when that store is switched on (its offer may still be missing);
/// a store switched off has no row at all. EA, Ubisoft and Xbox have no price source yet.
fn official_rows(gog: Option<Option<Offer>>, epic: Option<Option<Offer>>) -> Vec<OfficialRow> {
    let row = |store: &str, offer: Option<Offer>| OfficialRow { store: store.into(), note: offer.is_none().then(|| "noData".to_string()), offer };
    let mut rows = Vec::new();
    rows.extend(gog.map(|o| row("gog", o)));
    rows.extend(epic.map(|o| row("epic", o)));
    rows.extend(["ea", "ubisoft", "xbox"].map(|s| row(s, None)));
    rows
}

/// A Steam store tile; `in_wishlist` comes from the caller so loops can use one wishlist snapshot.
pub(crate) fn steam_item(appid: u32, title: &str, price: Option<Price>, owned: &Owned, in_wishlist: bool) -> StoreItem {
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
        ..Default::default()
    }
}

/// Epic's free games for the region.
fn epic_free(ctx: &Ctx, network: bool) -> Vec<FreeGame> {
    let (country, lang) = free_args(ctx);
    epic::free_cached(ctx, &country, lang, network).value.unwrap_or_default()
}

/// The country Epic is asked for. Epic hides the weekly game from Russia and Belarus (only the "Mystery Game" comes back), and
/// people there sign in with another country anyway, so those regions ask as Kazakhstan.
pub(crate) fn epic_country(region: &str) -> String {
    match country(region).as_str() {
        "RU" | "BY" => "KZ".to_string(),
        c => c.to_string(),
    }
}

pub(crate) fn free_args(ctx: &Ctx) -> (String, &'static str) {
    let region = &ctx.settings.region;
    let lang = match ctx.settings.ui_lang {
        Some(hex_core::Lang::Es) => "es-ES",
        Some(hex_core::Lang::Uk) => "en", // Epic has no Ukrainian
        Some(l) if l.is_newer() => l.code(),
        _ if matches!(region.as_str(), "RU" | "BY" | "KZ" | "UA" | "UZ") => "ru",
        _ => "en",
    };
    (epic_country(region), lang)
}

fn epic_fetched_at(ctx: &Ctx) -> i64 {
    let (country, lang) = free_args(ctx);
    epic::free_cached(ctx, &country, lang, false).fetched_at
}

/// Hero of the Store tab: a wishlist game that is free now or reached its target price, one that got cheaper, else one at its local yearly low, else the current free game.
pub fn pick_hero(wish: &[WishItem], free: &[FreeGame]) -> Option<Hero> {
    let open = |w: &&WishItem| !w.item.ownership.owned;
    let of = |kind, w: &WishItem, text: &str| Some(Hero { kind, item: Some(w.item.clone()), free: None, text: text.into() });
    if let Some(w) = wish.iter().filter(open).find(|w| w.free_now.is_some()) {
        return of(HeroKind::WishFree, w, "store.heroFree");
    }
    if let Some(w) = wish.iter().filter(open).find(|w| w.target_hit) {
        return of(HeroKind::TargetHit, w, "store.heroTarget");
    }
    if let Some(w) = wish.iter().filter(open).find(|w| w.dropped) {
        return of(HeroKind::WishlistDrop, w, "store.heroDrop");
    }
    if let Some(w) = wish.iter().filter(open).find(|w| w.verdict == Verdict::AtLow) {
        return of(HeroKind::YearLow, w, "store.heroLow");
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
