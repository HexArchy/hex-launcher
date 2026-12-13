//! Catalogue side of [`ShopService`]: paged catalogue with filters, store-front rows, tag lists, facts and related games of one
//! game, and the local "не интересует" list.

use crate::offers::expected_currency;
use crate::providers::catalog::{self, RawGame, GENRE_IDS, HIDDEN_TAGS};
use crate::providers::{steam, Ctx};
use crate::service::{steam_app_id, ShopService};
use crate::types::*;
use crate::wishlist::Wishlist;
use std::collections::HashMap;

use crate::providers::catalog::MAX_TAGS;

fn lang_ok(l: &str) -> bool {
    matches!(l, "ru" | "en")
}

pub fn validate(q: &CatalogQuery) -> Result<(), String> {
    if q.start > 200_000 {
        return Err("start out of range".into());
    }
    if q.tags.len() > MAX_TAGS || q.tags.iter().any(|&t| t == 0 || t > 100_000_000) {
        return Err("bad tag list".into());
    }
    if q.max_price.is_some_and(|m| !(0..=1_000_000_000).contains(&m)) || q.min_discount > 100 || q.min_rating > 100 {
        return Err("bad filter value".into());
    }
    if !lang_ok(&q.lang) {
        return Err("lang must be ru or en".into());
    }
    Ok(())
}

impl ShopService {
    fn catalog_item(&self, ctx: &Ctx, g: &RawGame, owned: &Owned, wl: &Wishlist, at: i64, stale: bool) -> CatalogItem {
        let key = format!("steam:{}", g.id);
        let price = g
            .price
            .as_ref()
            .filter(|r| expected_currency(&ctx.settings.region).is_none_or(|c| c == r.currency) && r.fin > 0)
            .map(|r| steam::to_price(r, ctx, at, stale));
        let mut item = self.steam_item_nolock(ctx, g.id, &g.name, price, owned, wl.contains(&key));
        item.free = g.free && !g.coming_soon && item.price.is_none();
        if let Some(u) = catalog::tile_image(&g.art) {
            item.image = Some(u.clone());
        }
        if let Some(u) = g.art.get(2) {
            item.hero = Some(u.clone());
        }
        if g.art.is_empty() {
            if let Some(p) = g.parent_appid {
                let (img, hero) = self.parent_art(ctx, p);
                item.image = Some(img);
                item.hero = Some(hero);
            }
        }
        CatalogItem { ignored: wl.is_ignored(&key), item, score: g.score, release_at: g.release_at, coming_soon: g.coming_soon }
    }

    /// Art of the base game for an add-on that has none of its own: (header, library hero), hashed asset paths first.
    fn parent_art(&self, ctx: &Ctx, parent: u32) -> (String, String) {
        let region = ctx.settings.region.clone();
        let g = catalog::games_by_id(ctx, &[parent], &region, "en", true).into_iter().next();
        match g.as_ref().filter(|g| !g.art.is_empty()) {
            Some(g) => (catalog::tile_image(&g.art).unwrap_or(&g.art[0]).clone(), g.art.get(2).cloned().unwrap_or_else(|| steam::hero_image(parent))),
            None => (steam::header_image(parent), steam::hero_image(parent)),
        }
    }

    /// Real picture addresses for Steam items built from the plain `apps/<id>/header.jpg` paths (newer apps keep their art under hashed
    /// paths, so the plain ones answer 404 and the tile would be a grey box): the store assets of one cached `GetItems` call; an add-on
    /// with no art at all gets its base game's header.
    pub(crate) fn resolve_art(&self, ctx: &Ctx, items: &mut [StoreItem]) {
        self.resolve_art_net(ctx, items, true);
    }

    /// `resolve_art` for lists of any length (40 ids per call); with `network` false only what is already cached is used.
    pub(crate) fn resolve_art_net(&self, ctx: &Ctx, items: &mut [StoreItem], network: bool) {
        let ids: Vec<u32> = items.iter().filter_map(|i| i.steam_app_id).collect();
        if ids.is_empty() {
            return;
        }
        let region = ctx.settings.region.clone();
        let mut games = Vec::new();
        for part in ids.chunks(40) {
            games.extend(catalog::games_by_id(ctx, part, &region, "en", network));
        }
        for it in items.iter_mut() {
            let Some(g) = it.steam_app_id.and_then(|id| games.iter().find(|g| g.id == id)) else { continue };
            if let Some(u) = catalog::tile_image(&g.art) {
                it.image = Some(u.clone());
                if let Some(h) = g.art.get(2) {
                    it.hero = Some(h.clone());
                }
            } else if let Some(p) = g.parent_appid {
                let (img, hero) = self.parent_art(ctx, p);
                it.image = Some(img);
                it.hero = Some(hero);
            }
        }
    }

    /// One page of the catalogue. Never fails because of the network: `offline` is set when nothing is cached either.
    pub fn catalog(&self, q: &CatalogQuery, owned: &Owned) -> Result<CatalogPage, String> {
        validate(q)?;
        let wl = self.lock().clone();
        Ok(self.with_ctx(true, |ctx| {
            let region = ctx.settings.region.clone();
            let hidden = |g: &RawGame| {
                let key = format!("steam:{}", g.id);
                (q.hide_ignored && wl.is_ignored(&key)) || (q.hide_owned && owned.check(&key, &g.name).owned)
            };
            let p = catalog::page(ctx, q, &region, true, &hidden);
            let items: Vec<CatalogItem> = p.games.iter().map(|g| self.catalog_item(ctx, g, owned, &wl, p.fetched_at, p.stale)).collect();
            CatalogPage { items, next_start: p.next_start, has_more: p.has_more, total: p.total, offline: p.offline, stale: p.stale }
        }))
    }

    /// Genres, tags and price steps for the filter sheet.
    pub fn catalog_meta(&self, lang: &str) -> Result<CatalogMeta, String> {
        if !lang_ok(lang) {
            return Err("lang must be ru or en".into());
        }
        Ok(self.with_ctx(true, |ctx| {
            let list = catalog::tag_list(ctx, lang, true);
            let all = list.value.clone().unwrap_or_default();
            let by_id: HashMap<u32, &Tag> = all.iter().map(|t| (t.id, t)).collect();
            let genres: Vec<Tag> = GENRE_IDS.iter().filter_map(|id| by_id.get(id).map(|t| (*t).clone())).collect();
            let mut tags: Vec<Tag> = all.iter().filter(|t| !HIDDEN_TAGS.contains(&t.id)).cloned().collect();
            tags.sort_by_key(|t| t.name.to_lowercase());
            let currency = catalog::currency_of(&ctx.settings.region).to_string();
            CatalogMeta { price_steps: catalog::price_steps(&currency), currency, genres, tags, offline: list.value.is_none() }
        }))
    }

    /// Rows of the catalogue front: top sellers, new releases, coming soon, and genres.
    pub fn store_front(&self, lang: &str, owned: &Owned, network: bool) -> Result<StoreFront, String> {
        if !lang_ok(lang) {
            return Err("lang must be ru or en".into());
        }
        let wl = self.lock().clone();
        Ok(self.with_ctx(network, |ctx| {
            let region = ctx.settings.region.clone();
            let f = catalog::featured(ctx, &region, lang, network);
            let (at, stale) = (f.fetched_at, f.stale);
            let offline = f.value.is_none();
            let f = f.value.unwrap_or_default();
            // Russian rows: Steam's Russian name can be an unrelated Latin title (see `prefer_english_name`); the English list is cached too
            let en: HashMap<u32, String> = if lang == "ru" {
                let e = catalog::featured(ctx, &region, "en", network).value.unwrap_or_default();
                e.top_sellers.iter().chain(&e.new_releases).chain(&e.coming_soon).map(|i| (i.id, i.name.clone())).collect()
            } else {
                HashMap::new()
            };
            let row = |list: &[catalog::FeaturedItem], soon: bool| -> Vec<CatalogItem> {
                list.iter()
                    .filter(|i| !wl.is_ignored(&format!("steam:{}", i.id)))
                    .map(|i| {
                        let name = catalog::prefer_english_name(&i.name, en.get(&i.id).map(String::as_str)).to_string();
                        let g = RawGame {
                            id: i.id,
                            name,
                            price: i.price.clone(),
                            free: !soon && i.free,
                            coming_soon: soon,
                            art: i.art.clone(),
                            ..Default::default()
                        };
                        self.catalog_item(ctx, &g, owned, &wl, at, stale)
                    })
                    .take(10)
                    .collect()
            };
            let genres = {
                let tags = catalog::tag_list(ctx, lang, network).value.unwrap_or_default();
                GENRE_IDS.iter().take(8).filter_map(|id| tags.iter().find(|t| t.id == *id).cloned()).collect()
            };
            StoreFront {
                top_sellers: row(&f.top_sellers, false),
                new_releases: row(&f.new_releases, false),
                coming_soon: row(&f.coming_soon, true),
                genres,
                updated_at: at,
                offline,
            }
        }))
    }

    /// Facts for the game page from Steam's own data.
    pub(crate) fn build_info(&self, ctx: &Ctx, g: &RawGame, lang: &str) -> GameInfo {
        let tags = catalog::tag_list(ctx, lang, true).value.unwrap_or_default();
        let name = |id: u32| tags.iter().find(|t| t.id == id).map(|t| t.name.clone());
        let visible = g.tags.iter().copied().filter(|t| !HIDDEN_TAGS.contains(t));
        let genres: Vec<String> = visible.clone().filter(|t| GENRE_IDS.contains(t)).filter_map(name).take(4).collect();
        let other: Vec<String> = visible.filter(|t| !GENRE_IDS.contains(t)).filter_map(name).take(6).collect();
        let mut languages: Vec<String> = Vec::new();
        for id in &g.languages {
            if let Some(n) = catalog::language_name(*id, lang) {
                if !languages.iter().any(|l| l == n) {
                    languages.push(n.to_string());
                }
            }
        }
        // Russian first: it is the one that matters here
        let ru = catalog::language_name(catalog::LANG_RUSSIAN as u16, lang).unwrap_or("");
        languages.sort_by_key(|l| l != ru);
        languages.truncate(12);
        GameInfo {
            genres,
            tags: other,
            score: g.score,
            score_label: g.score_label.clone(),
            score_count: g.score_count,
            release_at: g.release_at,
            release_text: if g.release_at.is_none() { g.release_text.clone() } else { None },
            coming_soon: g.coming_soon,
            ru: RuSupport { interface: g.ru_interface, voice: g.ru_voice, subtitles: g.ru_subs },
            languages,
            language_count: g.languages.len() as u32,
            deck: g.deck,
            controller: match g.controller {
                2 => Some("full".into()),
                1 => Some("partial".into()),
                _ => None,
            },
            developers: g.developers.clone(),
            publishers: g.publishers.clone(),
        }
    }

    /// DLC, demo and similar games of a Steam game (second screen of the store page).
    pub fn related(&self, key: &str, lang: &str, owned: &Owned) -> Result<Related, String> {
        let appid = steam_app_id(key).ok_or("only steam:<appid> has related games")?;
        if !lang_ok(lang) {
            return Err("lang must be ru or en".into());
        }
        let wl = self.lock().clone();
        Ok(self.with_ctx(true, |ctx| {
            let region = ctx.settings.region.clone();
            let ids = catalog::related_ids(ctx, appid, &region, lang, true);
            let rel = ids.value.clone().unwrap_or_default();
            let mut want: Vec<u32> = rel.dlc.iter().copied().take(12).collect();
            let demo_id = rel.demos.first().copied();
            want.extend(demo_id);
            let games = catalog::games_by_id(ctx, &want, &region, lang, true);
            let to_item = |g: &RawGame| {
                let c = self.catalog_item(ctx, g, owned, &wl, ctx.now, false);
                let mut it = c.item;
                it.free = g.free || g.price.as_ref().is_some_and(|p| p.fin == 0);
                it
            };
            let dlc: Vec<StoreItem> = games.iter().filter(|g| Some(g.id) != demo_id).map(to_item).collect();
            let demo = games.iter().find(|g| Some(g.id) == demo_id).map(|g| {
                let mut it = to_item(g);
                it.free = true;
                it
            });
            // similar: the game's own two most telling tags, then one if that is too narrow
            let info = catalog::game_info(ctx, appid, &region, lang, true).value;
            let tags = info.as_ref().map(catalog::similar_tags).unwrap_or_default();
            let mut similar: Vec<CatalogItem> = Vec::new();
            let hidden = |g: &RawGame| g.id == appid || wl.is_ignored(&format!("steam:{}", g.id)) || owned.check(&format!("steam:{}", g.id), &g.name).owned;
            for n in [2usize, 1] {
                if tags.len() < n || (n == 1 && tags.len() == 1 && !similar.is_empty()) {
                    continue;
                }
                let q = CatalogQuery { tags: tags.iter().copied().take(n).collect(), lang: lang.to_string(), ..Default::default() };
                let p = catalog::page(ctx, &q, &region, true, &hidden);
                similar = p.games.iter().take(12).map(|g| self.catalog_item(ctx, g, owned, &wl, p.fetched_at, p.stale)).collect();
                if similar.len() >= 4 {
                    break;
                }
            }
            // more of the same developer: its other games, without this one, the hidden ones and those already among the similar
            let developer = info.as_ref().and_then(|g| g.developers.first().cloned()).filter(|d| !d.trim().is_empty());
            let mut by_developer: Vec<CatalogItem> = Vec::new();
            if let Some(dev) = developer.as_deref() {
                let ids: Vec<u32> =
                    catalog::developer_ids(ctx, dev, &region, true).value.unwrap_or_default().into_iter().filter(|id| *id != appid).take(16).collect();
                let in_similar: std::collections::HashSet<String> = similar.iter().map(|c| c.item.key.clone()).collect();
                by_developer = catalog::games_by_id(ctx, &ids, &region, lang, true)
                    .iter()
                    .filter(|g| !hidden(g) && !in_similar.contains(&format!("steam:{}", g.id)))
                    .take(12)
                    .map(|g| self.catalog_item(ctx, g, owned, &wl, ctx.now, false))
                    .collect();
            }
            let offline = ids.value.is_none() && info.is_none() && similar.is_empty();
            let developer = developer.filter(|_| !by_developer.is_empty());
            Related { dlc, demo, similar, by_developer, developer, offline }
        }))
    }

    // ---- "не интересует" -----------------------------------------------------------------------------------------------

    pub fn set_ignored(&self, key: &str, on: bool) -> Result<(), String> {
        steam_app_id(key).ok_or("only steam:<appid> can be hidden")?;
        let mut w = self.lock();
        if w.set_ignored(key, on) {
            self.save(&w);
        }
        Ok(())
    }

    pub fn ignored(&self) -> Vec<String> {
        self.lock().ignored.clone()
    }

    /// Cache fill for the background pass: store rows and the tag list in both UI languages.
    pub(crate) fn prefetch_catalog(&self, ctx: &Ctx) {
        for lang in ["ru", "en"] {
            let _ = catalog::featured(ctx, &ctx.settings.region, lang, true);
            let _ = catalog::tag_list(ctx, lang, true);
        }
    }
}
