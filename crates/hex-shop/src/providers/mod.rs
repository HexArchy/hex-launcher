//! Data providers. Every provider degrades to "no data" (empty result), never to an error.

pub mod catalog;
pub mod cbr;
pub mod epic;
pub mod gog;
pub mod plati;
pub mod steam;

use crate::cache::{Cache, Cached};
use crate::money::Rates;
use crate::net::Http;
use crate::types::ShopSettings;
use serde::{de::DeserializeOwned, Serialize};

/// Everything a provider call needs.
pub struct Ctx<'a> {
    pub http: &'a dyn Http,
    pub cache: &'a Cache,
    pub now: i64,
    pub rates: Option<&'a Rates>,
    pub settings: &'a ShopSettings,
}

/// Cache-first fetch. The cached value is returned when offline or still fresh. Otherwise `fetch` runs and a `Some` replaces the
/// cache entry; on `None` the old (stale) entry is returned.
pub(crate) fn cached_fetch<T: Serialize + DeserializeOwned>(ctx: &Ctx, key: &str, ttl: i64, network: bool, fetch: impl FnOnce() -> Option<T>) -> Cached<T> {
    let c: Cached<T> = ctx.cache.get(key, ttl, ctx.now);
    if !network || (c.value.is_some() && !c.stale) {
        return c;
    }
    match fetch() {
        Some(v) => {
            ctx.cache.put(key, &v, ctx.now);
            Cached { value: Some(v), fetched_at: ctx.now, stale: false }
        }
        None => c,
    }
}

/// `url` answered with JSON that has `pointer` in it (a broken or error page must never replace good cached data).
pub(crate) fn get_json_with(ctx: &Ctx, url: &str, pointer: &str) -> Option<Vec<u8>> {
    let body = ctx.http.get(url).ok()?;
    serde_json::from_slice::<serde_json::Value>(&body).is_ok_and(|v| v.pointer(pointer).is_some()).then_some(body)
}
