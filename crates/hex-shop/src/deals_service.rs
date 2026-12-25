//! Deals side of [`ShopService`]: candidates (wishlist, Steam's specials, well-reviewed discounted games), checked against the prices
//! Hex has seen and ranked for this user; and the price book itself.

use crate::cache::{Cached, TTL_PRICE};
use crate::deals::{self, Signals, Taste};
use crate::offers::{expected_currency, verdict as price_verdict};
use crate::pricebook::{Judged, PriceBook};
use crate::providers::catalog::{self, RawGame};
use crate::providers::steam::{self, PriceEntry, Raw};
use crate::providers::Ctx;
use crate::service::{steam_item, ShopService};
use crate::types::*;
use std::collections::{HashMap, HashSet};
use std::sync::{MutexGuard, PoisonError};

const TTL_TASTE: i64 = 7 * 86400;
/// Suggestions without a known end date are not shown from an older cache: the sale is probably over.
const POOL_MAX_AGE: i64 = 2 * 86400;

/// What the price book says about one game.
#[derive(Debug, Clone, Default)]
pub(crate) struct PastPrices {
    /// Lowest price and when it was last in force.
    pub low: Option<(i64, i64)>,
    pub verdict: Option<Verdict>,
    pub judged: Option<Judged>,
}

impl ShopService {
    pub(crate) fn book(&self) -> MutexGuard<'_, PriceBook> {
        self.book.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Fresh Steam prices go into the price book (written only when something is new).
    pub(crate) fn note_prices(&self, region: &str, prices: &HashMap<u32, Cached<PriceEntry>>) {
        let mut book = self.book();
        let mut write = false;
        for (id, c) in prices.iter().filter(|(_, c)| !c.stale) {
            // Steam answers in USD for a region it does not price: not this region's price
            let Some(raw) = c.value.as_ref().and_then(|v| v.price.as_ref()).filter(|r| expected_currency(region).is_none_or(|e| e == r.currency)) else {
                continue;
            };
            write |= book.record(region, &format!("steam:{id}"), &crate::money::Money::new(raw.fin, &raw.currency), raw.initial, c.fetched_at);
        }
        if write {
            let wish: HashSet<String> = {
                drop(book);
                let w = self.lock();
                w.items.iter().map(|e| e.key.clone()).collect()
            };
            book = self.book();
            book.trim(&|k| wish.contains(k));
            book.save(&self.book_path);
        }
    }

    pub(crate) fn past_prices(&self, region: &str, key: &str, raw: &Raw, now: i64) -> PastPrices {
        let book = self.book();
        let Some(t) = book.track(region, key).filter(|t| t.currency == raw.currency) else { return PastPrices::default() };
        PastPrices {
            low: t.low(now),
            verdict: Some(price_verdict(raw.fin, &t.year(now), now)),
            judged: (raw.discount > 0).then(|| t.judge(raw.fin, raw.initial, raw.discount, now)),
        }
    }

    pub fn deals(&self, owned: &Owned, network: bool) -> Vec<Deal> {
        self.with_ctx(network, |ctx| self.deals_inner(ctx, owned, network))
    }

    /// Tags of what the user plays most (from the library) and wants. One request a week.
    fn taste(&self, ctx: &Ctx, owned: &Owned, network: bool) -> Taste {
        let c: Cached<Taste> = ctx.cache.get("taste", TTL_TASTE, ctx.now);
        if !network || (c.value.is_some() && !c.stale) {
            return c.value.unwrap_or_default();
        }
        let mut ids: Vec<u32> = owned.taste.iter().copied().take(30).collect();
        ids.extend(self.lock().items.iter().rev().filter_map(|e| crate::steam_app_id(&e.key)).take(10));
        let games = if ids.is_empty() { vec![] } else { catalog::games_by_id(ctx, &ids, &ctx.settings.region, "en", true) };
        // too few games say nothing about a taste; asked again on the next pass
        if games.len() < 3 {
            return c.value.unwrap_or_default();
        }
        let t = Taste::of(&games);
        ctx.cache.put("taste", &t, ctx.now);
        t
    }

    /// Well-reviewed discounted games beyond Steam's short list of specials.
    fn deal_pool(&self, ctx: &Ctx, network: bool) -> Cached<Vec<RawGame>> {
        let region = &ctx.settings.region;
        crate::providers::cached_fetch(ctx, &format!("deal-pool-{}", crate::offers::steam_cc(region)), TTL_PRICE, network, || {
            let q = CatalogQuery { min_discount: 20, min_rating: 75, lang: "en".into(), ..Default::default() };
            let p = catalog::page(ctx, &q, region, true, &deals::is_filler);
            (!p.offline && !p.stale).then_some(p.games)
        })
    }

    pub(crate) fn deals_inner(&self, ctx: &Ctx, owned: &Owned, network: bool) -> Vec<Deal> {
        struct Candidate {
            deal: Deal,
            raw: Option<Raw>,
            sig: Signals,
        }
        let region = &ctx.settings.region;
        let currency = expected_currency(region);
        let wl = self.lock().clone();
        let mut list: Vec<Candidate> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for w in self.wish_items(ctx, owned, false) {
            let Some(p) = w.price_now.clone().filter(|p| p.discount_percent > 0 && currency.is_some_and(|c| c == p.money.currency)) else { continue };
            seen.insert(w.item.key.clone());
            let raw = p.initial.as_ref().map(|i| Raw {
                currency: p.money.currency.clone(),
                initial: i.minor,
                fin: p.money.minor,
                discount: p.discount_percent,
                ends_at: p.ends_at,
            });
            let sig = Signals { wish: true, target_hit: w.target_hit, ..Default::default() };
            list.push(Candidate { deal: Deal::new(w.item, DealSource::Wishlist, None), raw, sig });
        }
        let specials = steam::specials(ctx, region, network);
        let (at, stale) = (specials.fetched_at, specials.stale);
        for s in specials.value.unwrap_or_default() {
            let key = format!("steam:{}", s.id);
            if currency.is_none_or(|c| c != s.raw.currency) || s.ends_at.is_some_and(|t| t <= ctx.now) || !seen.insert(key.clone()) {
                // a wishlist game that is also a special: the special knows when the sale ends
                if let Some(c) = list.iter_mut().find(|c| c.deal.item.key == key) {
                    c.deal.ends_at = s.ends_at.filter(|&t| t > ctx.now);
                }
                continue;
            }
            let mut item = steam_item(s.id, &s.name, Some(steam::to_price(&s.raw, ctx, at, stale)), owned, wl.contains(&key));
            // the addresses Steam gave with the special beat the guessed plain ones (404 for newer apps)
            if let Some(u) = catalog::tile_image(&s.art) {
                item.image = Some(u.clone());
            }
            list.push(Candidate { deal: Deal::new(item, DealSource::SteamSpecial, s.ends_at), raw: Some(s.raw), sig: Signals::default() });
        }
        let pool = self.deal_pool(ctx, network);
        if hex_core::age_secs(ctx.now, pool.fetched_at) <= POOL_MAX_AGE {
            for g in pool.value.unwrap_or_default() {
                let key = format!("steam:{}", g.id);
                let Some(raw) = g.price.clone().filter(|r| r.discount > 0 && currency.is_some_and(|c| c == r.currency)) else { continue };
                if !seen.insert(key.clone()) {
                    continue;
                }
                let item = steam_item(g.id, &g.name, Some(steam::to_price(&raw, ctx, pool.fetched_at, pool.stale)), owned, wl.contains(&key));
                list.push(Candidate { deal: Deal::new(item, DealSource::Pick, None), raw: Some(raw), sig: Signals::default() });
            }
        }
        list.retain(|c| !c.deal.item.ownership.owned && !wl.is_ignored(&c.deal.item.key));

        // the price the game page will show; it also feeds the price book
        let ids: Vec<u32> = list.iter().filter_map(|c| c.deal.item.steam_app_id).collect();
        let prices = steam::prices(ctx, &ids, region, network);
        if network {
            self.note_prices(region, &prices);
        }
        for c in &mut list {
            let Some(p) = c.deal.item.steam_app_id.and_then(|id| prices.get(&id)) else { continue };
            let newer = p.fetched_at >= c.deal.item.price.as_ref().map_or(0, |x| x.fetched_at);
            if let Some(r) = p.value.as_ref().and_then(|v| v.price.clone()).filter(|r| newer && currency.is_some_and(|c| c == r.currency)) {
                c.deal.item.price = Some(steam::to_price(&r, ctx, p.fetched_at, p.stale));
                c.raw = Some(r);
            }
            c.deal.ends_at = c.deal.ends_at.or(c.deal.item.price.as_ref().and_then(|p| p.ends_at));
        }
        list.retain(|c| c.raw.as_ref().is_some_and(|r| r.discount > 0));

        // real (hashed) art, reviews and tags come from the same cached GetItems answer
        let mut items: Vec<StoreItem> = list.iter().map(|c| c.deal.item.clone()).collect();
        self.resolve_art(ctx, &mut items, network);
        let taste = self.taste(ctx, owned, network);
        let ids: Vec<u32> = list.iter().filter_map(|c| c.deal.item.steam_app_id).collect();
        let facts: HashMap<u32, RawGame> = catalog::games_by_id(ctx, &ids, region, "en", false).into_iter().map(|g| (g.id, g)).collect();
        let mut out: Vec<(f64, Deal)> = Vec::new();
        for (mut c, it) in list.into_iter().zip(items) {
            c.deal.item.image = it.image;
            c.deal.item.hero = it.hero;
            let Some(raw) = c.raw else { continue };
            let past = self.past_prices(region, &c.deal.item.key, &raw, ctx.now);
            let judged = past.judged.unwrap_or(Judged { real_discount: raw.discount, inflated: false });
            // never a "deal" when it is the usual price in disguise
            if judged.inflated {
                continue;
            }
            if let Some(g) = c.deal.item.steam_app_id.and_then(|id| facts.get(&id)) {
                if !c.sig.wish && deals::is_filler(g) {
                    continue;
                }
                c.sig.score = g.score;
                c.sig.reviews = g.score_count;
                c.sig.affinity = taste.affinity(g);
            }
            c.sig.real_discount = judged.real_discount;
            c.sig.at_low = past.verdict == Some(Verdict::AtLow);
            c.deal.discount_percent = raw.discount;
            c.deal.score = c.sig.score;
            c.deal.reason = deals::reason(&c.sig);
            c.deal.real_discount = judged.real_discount;
            out.push((deals::rank(&c.sig), c.deal));
        }
        out.sort_by(|a, b| b.0.total_cmp(&a.0));
        out.truncate(deals::MAX_DEALS);
        out.into_iter().map(|d| d.1).collect()
    }
}
