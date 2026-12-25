//! Catalogue side of [`ShopService`]: paged catalogue with filters, store-front rows, tag lists, facts and related games of one
//! game, and the local "не интересует" list.

use crate::cache::Cached;
use crate::offers::expected_currency;
use crate::providers::catalog::{self, RawGame, GENRE_IDS, HIDDEN_TAGS, MAX_TAGS};
use crate::providers::{steam, Ctx};
use crate::service::{steam_app_id, steam_item, ShopService};
use crate::types::*;
use crate::wishlist::Wishlist;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// How long the front page goes on asking for its smaller parts.
const FRONT_PATIENCE: Duration = Duration::from_secs(15);

/// Fewer similar games than this are no row.
const MIN_ROW: usize = 4;

fn lang_ok(l: &str) -> bool {
    hex_core::Lang::ALL.iter().any(|x| x.code() == l)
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
        return Err("unknown lang".into());
    }
    Ok(())
}

/// What a rating of Valve is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rated {
    Deck,
    Machine,
    /// SteamOS on any other computer.
    SteamOs,
}

impl ShopService {
    fn catalog_item(&self, ctx: &Ctx, g: &RawGame, owned: &Owned, wl: &Wishlist, at: i64, stale: bool) -> CatalogItem {
        let key = format!("steam:{}", g.id);
        let price = g
            .price
            .as_ref()
            .filter(|r| expected_currency(&ctx.settings.region).is_none_or(|c| c == r.currency) && r.fin > 0)
            .map(|r| steam::to_price(r, ctx, at, stale));
        let mut item = steam_item(g.id, &g.name, price, owned, wl.contains(&key));
        item.free = g.free && !g.coming_soon && item.price.is_none();
        item.release_by = g.release_by.clone();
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

    /// Swaps the guessed `apps/<id>/header.jpg` addresses for the real hashed-path ones (the plain ones 404 for newer apps).
    /// An add-on with no art gets its base game's. With `network` false only the cache is used.
    pub(crate) fn resolve_art(&self, ctx: &Ctx, items: &mut [StoreItem], network: bool) {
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
            return Err("unknown lang".into());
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
            return Err("unknown lang".into());
        }
        let wl = self.lock().clone();
        // three requests in a row, each with its own long timeout: after a slow one the rest comes from the cache, so the rows that arrived are shown
        let began = Instant::now();
        let more = || network && began.elapsed() < FRONT_PATIENCE;
        Ok(self.with_ctx(network, |ctx| {
            let region = ctx.settings.region.clone();
            let f = catalog::featured(ctx, &region, lang, network);
            let (at, stale) = (f.fetched_at, f.stale);
            let offline = f.value.is_none();
            let f = f.value.unwrap_or_default();
            // Russian rows: Steam's Russian name can be an unrelated Latin title (see `prefer_english_name`); the English list is cached too
            let en: HashMap<u32, String> = if lang == "ru" {
                let e = catalog::featured(ctx, &region, "en", more()).value.unwrap_or_default();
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
                let tags = catalog::tag_list(ctx, lang, more()).value.unwrap_or_default();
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
        // the player's own first: it is the one that matters
        let own = catalog::language_name(catalog::wanted_language(lang) as u16, lang).unwrap_or("");
        languages.sort_by_key(|l| l != own);
        languages.truncate(12);
        GameInfo {
            genres,
            tags: other,
            score: g.score,
            score_label: g.score_label.clone(),
            score_count: g.score_count,
            release_at: g.release_at,
            release_text: if g.release_at.is_none() { g.release_text.clone() } else { None },
            release_by: g.release_by.clone(),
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

    /// Valve's own rating of a Steam game: 0 unknown, 1 unsupported, 2 playable, 3 verified (never given for [`Rated::SteamOs`]). Cached with
    /// the facts of the store page; without `network` only what is there already.
    pub fn valve_rating(&self, appid: u32, on: Rated, network: bool) -> u8 {
        self.with_ctx(network, |ctx| {
            let region = ctx.settings.region.clone();
            catalog::game_info(ctx, appid, &region, "en", network).value.map_or(0, |g| match on {
                Rated::Deck => g.deck,
                Rated::Machine => g.machine,
                Rated::SteamOs => g.steam_os,
            })
        })
    }

    /// DLC, demo and similar games of a Steam game (second screen of the store page).
    pub fn related(&self, key: &str, lang: &str, owned: &Owned) -> Result<Related, String> {
        let appid = steam_app_id(key).ok_or("only steam:<appid> has related games")?;
        if !lang_ok(lang) {
            return Err("unknown lang".into());
        }
        let wl = self.lock().clone();
        Ok(self.with_ctx(true, |ctx| {
            let region = ctx.settings.region.clone();
            let add_ons = || {
                let ids = catalog::related_ids(ctx, appid, &region, lang, true);
                let rel = ids.value.clone().unwrap_or_default();
                let mut want: Vec<u32> = rel.dlc.iter().copied().take(12).collect();
                let demo_id = rel.demos.first().copied();
                want.extend(demo_id);
                (ids, demo_id, catalog::games_by_id(ctx, &want, &region, lang, true))
            };
            let makers_games = |developer: &str| {
                let makers = catalog::developer_ids(ctx, developer, &region, true).value.unwrap_or_default();
                let wanted: Vec<u32> = makers.iter().copied().filter(|id| *id != appid).take(25).collect();
                let games = if wanted.is_empty() { vec![] } else { catalog::games_by_id(ctx, &wanted, &region, lang, true) };
                (makers, games)
            };
            let hidden = |g: &RawGame| g.id == appid || wl.is_ignored(&format!("steam:{}", g.id)) || owned.check(&format!("steam:{}", g.id), &g.name).owned;
            let tagged = |tags: Vec<u32>| {
                let q = CatalogQuery { tags, lang: lang.to_string(), ..Default::default() };
                catalog::page(ctx, &q, &region, true, &hidden).games
            };
            // three branches side by side: the add-ons, the makers' other games, and games with the same tags; the last two need the facts first
            let ((ids, demo_id, games), info, developer, (makers, mut by_makers), alike) = std::thread::scope(|sc| {
                let add_ons = sc.spawn(add_ons);
                let info = catalog::game_info(ctx, appid, &region, lang, true).value;
                let developer = info.as_ref().and_then(|g| g.developers.first().cloned()).filter(|d| !d.trim().is_empty());
                let makers = developer.clone().map(|d| sc.spawn(move || makers_games(&d)));
                // similar: what shares two of the game's three most telling tags, put in order by all of them
                let tags = info.as_ref().map(catalog::similar_tags).unwrap_or_default();
                let pairs: Vec<Vec<u32>> = match tags[..] {
                    [a, b, c] => vec![vec![a, b], vec![a, c], vec![b, c]],
                    [] => vec![],
                    _ => vec![tags],
                };
                let alike: Vec<_> = pairs.into_iter().map(|p| sc.spawn(|| tagged(p))).collect();
                let alike: Vec<RawGame> = alike.into_iter().flat_map(|j| j.join().unwrap_or_default()).collect();
                let makers = makers.and_then(|j| j.join().ok()).unwrap_or_default();
                let add_ons = add_ons.join().unwrap_or_else(|_| (Cached::none(), None, vec![]));
                (add_ons, info, developer, makers, alike)
            });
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
            let row = |v: Vec<RawGame>| -> Vec<CatalogItem> { v.iter().map(|g| self.catalog_item(ctx, g, owned, &wl, ctx.now, false)).collect() };
            // the makers' other games have a row of their own and are left out of the similar ones
            by_makers.retain(|g| !hidden(g));
            let by_developer = row(catalog::rank_makers(info.as_ref(), by_makers));
            let mut found: Vec<RawGame> = Vec::new();
            for g in alike {
                if !makers.contains(&g.id) && !found.iter().any(|f| f.id == g.id) {
                    found.push(g);
                }
            }
            let best = info.as_ref().map(|g| catalog::rank_similar(g, found)).unwrap_or_default();
            // one or two leftovers say more about the search than about the game
            let similar = if best.len() < MIN_ROW { vec![] } else { row(best) };
            let offline = ids.value.is_none() && info.is_none() && similar.is_empty();
            let developer = developer.filter(|_| !by_developer.is_empty());
            Related { dlc, demo, similar, by_developer, developer, offline }
        }))
    }

    pub fn set_ignored(&self, key: &str, on: bool) -> Result<(), String> {
        steam_app_id(key).ok_or("only steam:<appid> can be hidden")?;
        self.change(|w| w.set_ignored(key, on)).map(drop)
    }

    pub fn ignored(&self) -> Vec<String> {
        self.lock().ignored.clone()
    }

    /// Cache fill for the background pass: store rows and the tag list in both UI languages.
    pub(crate) fn prefetch_catalog(&self, ctx: &Ctx) {
        for lang in ["ru", "en", "de", "pt-BR"] {
            let _ = catalog::featured(ctx, &ctx.settings.region, lang, true);
            let _ = catalog::tag_list(ctx, lang, true);
        }
    }
}
