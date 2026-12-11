//! Central Bank of Russia daily rates (cached 12 h).

use super::Ctx;
use crate::cache::{Cached, TTL_RATES};
use crate::money::{parse_cbr, Rates};

pub const URL: &str = "https://www.cbr.ru/scripts/XML_daily.asp";

/// Cached rates; refreshed when older than 12 h. A failed refresh returns the old value (stale).
pub fn rates(ctx: &Ctx, network: bool) -> Cached<Rates> {
    let c: Cached<Rates> = ctx.cache.get("rates", TTL_RATES, ctx.now);
    if !c.stale || !network {
        return c;
    }
    match ctx.http.get(URL).ok().and_then(|b| parse_cbr(&b, ctx.now)) {
        Some(r) => {
            ctx.cache.put("rates", &r, ctx.now);
            Cached { value: Some(r), fetched_at: ctx.now, stale: false }
        }
        None => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::temp_cache;
    use crate::net::FakeHttp;
    use crate::types::ShopSettings;

    #[test]
    fn fetch_cache_and_failure_keeps_old() {
        let body = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/cbr_xml_daily.xml")).unwrap();
        let http = FakeHttp::new().with(URL, body);
        let cache = temp_cache("cbr");
        let s = ShopSettings::default();
        let ctx = Ctx { http: &http, cache: &cache, now: 1000, rates: None, settings: &s };
        let r = rates(&ctx, true);
        assert_eq!(r.value.as_ref().unwrap().date, "12.12.2026");
        assert!(!r.stale);
        // fresh: no second request
        let ctx2 = Ctx { now: 1100, ..ctx };
        rates(&ctx2, true);
        assert_eq!(http.count(), 1);
        // later, endpoint broken: old value, stale
        http.set(URL, b"<html>nope</html>".to_vec());
        let ctx3 = Ctx { now: 1000 + TTL_RATES + 5, ..ctx2 };
        let r = rates(&ctx3, true);
        assert!(r.stale && r.value.is_some());
        // cache-only mode never touches the network
        let n = http.count();
        rates(&ctx3, false);
        assert_eq!(http.count(), n);
        let _ = std::fs::remove_dir_all(&cache.root);
    }
}
