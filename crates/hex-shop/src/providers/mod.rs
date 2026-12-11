//! Data providers. Every provider degrades to "no data" (empty result), never to an error.

pub mod catalog;
pub mod cbr;
pub mod epic;
pub mod gog;
pub mod plati;
pub mod steam;

use crate::cache::Cache;
use crate::money::Rates;
use crate::net::Http;
use crate::types::{FreeGame, Offer, ShopSettings, StoreItem};

/// Everything a provider call needs.
pub struct Ctx<'a> {
    pub http: &'a dyn Http,
    pub cache: &'a Cache,
    pub now: i64,
    pub rates: Option<&'a Rates>,
    pub settings: &'a ShopSettings,
}

#[derive(Debug, Clone, Default)]
pub struct Query {
    pub steam_app_id: Option<u32>,
    pub title: String,
    pub gog_slug: Option<String>,
}

pub trait PriceProvider: Send + Sync {
    fn id(&self) -> &'static str;
    /// Offers for the game in the user's region; empty = no data.
    fn quote(&self, ctx: &Ctx, q: &Query, region: &str) -> Vec<Offer>;
}

pub trait FreeProvider: Send + Sync {
    fn free_games(&self, ctx: &Ctx, country: &str, lang: &str) -> Vec<FreeGame>;
}

pub trait CatalogSearch: Send + Sync {
    fn search(&self, ctx: &Ctx, term: &str, region: &str) -> Vec<StoreItem>;
}

pub fn default_providers() -> Vec<Box<dyn PriceProvider>> {
    vec![Box::new(steam::SteamProvider), Box::new(gog::GogProvider), Box::new(plati::PlatiProvider)]
}
