//! Price book, deal quality, wishlist giveaways and failure notes through the service, with a fake network.

use hex_shop::net::FakeHttp;
use hex_shop::providers::epic::parse_iso;
use hex_shop::*;
use hex_store::Paths;
use std::sync::Arc;

const DAY: i64 = 86400;

fn fx(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn price(id: u32, fin: i64, initial: i64, pct: u32) -> Vec<u8> {
    format!(r#"{{"{id}":{{"success":true,"data":{{"price_overview":{{"currency":"RUB","initial":{initial},"final":{fin},"discount_percent":{pct}}}}}}}}}"#)
        .into_bytes()
}

fn start(name: &str, http: Arc<FakeHttp>) -> (ShopService, std::path::PathBuf, i64) {
    let d = std::env::temp_dir().join(format!("hex-shop-deals-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let s = ShopService::with_http(&Paths::new(&d), http);
    let now = parse_iso("2026-12-12T12:00:00Z").unwrap();
    s.set_fixed_now(now);
    (s, d, now)
}

#[test]
fn a_page_remembers_prices_of_any_game() {
    let http = Arc::new(FakeHttp::new().with_contains("appdetails?appids=7&cc=ru", price(7, 100_000, 100_000, 0)));
    let (s, d, now) = start("page", http.clone());
    let p = s.game_page("steam:7", Some("Seven"), &Owned::default()).unwrap();
    assert_eq!((p.history.len(), p.low.clone(), p.history_seen_at), (1, None, now), "one price is no history yet");
    http.set_contains("appdetails?appids=7&cc=ru", price(7, 50_000, 100_000, 50));
    s.set_fixed_now(now + 20 * DAY);
    let p = s.game_page("steam:7", Some("Seven"), &Owned::default()).unwrap();
    assert_eq!((p.history.len(), p.low.unwrap().minor, p.low_at, p.inflated), (2, 50_000, Some(now + 20 * DAY), false));
    // still on "sale" two months later: that is simply its price
    s.set_fixed_now(now + 100 * DAY);
    assert!(s.game_page("steam:7", Some("Seven"), &Owned::default()).unwrap().inflated);
    drop(s);
    let again = ShopService::with_http(&Paths::new(&d), http);
    again.set_fixed_now(now + 100 * DAY);
    assert_eq!(again.game_page("steam:7", None, &Owned::default()).unwrap().history.len(), 2, "kept on disk");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_wished_game_that_is_free_leads_and_is_told_once() {
    let http = Arc::new(FakeHttp::new().with_contains("freeGamesPromotions", fx("epic_free.json")));
    let (s, d, _) = start("wishfree", http);
    s.wishlist_add("steam:7", "Free Now Game", &Owned::default()).unwrap();
    let r = s.refresh_all(&Owned::default()).unwrap();
    assert_eq!(r.wish_free.len(), 1);
    assert_eq!(r.wish_free[0].to.minor, 0);
    let h = s.store_home(&Owned::default(), false);
    assert_eq!(h.hero.unwrap().kind, HeroKind::WishFree);
    assert!(h.wishlist[0].free_now.as_ref().unwrap().url.starts_with("https://store.epicgames.com/"));
    assert!(h.free[0].in_wishlist);
    assert_eq!((h.failed, h.offline), (vec!["steam".to_string()], false), "Epic answered, Steam did not");
    assert!(s.refresh_all(&Owned::default()).unwrap().wish_free.is_empty());
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn picks_come_from_well_reviewed_discounts_without_owned_or_hidden_games() {
    let http = Arc::new(FakeHttp::new().with_contains("IStoreQueryService", fx("steam_query.json")));
    let (s, d, _) = start("picks", http);
    let deals = s.deals(&Owned::default(), true);
    assert!(!deals.is_empty() && deals.iter().all(|x| x.discount_percent >= 20 && x.source == DealSource::Pick), "{deals:?}");
    let first = deals[0].item.clone();
    let owned = Owned::new(vec![OwnedRef { id: first.key.clone(), title: first.title.clone(), installed: false }]);
    assert!(s.deals(&owned, false).iter().all(|x| x.item.key != first.key));
    s.set_ignored(&first.key, true).unwrap();
    assert!(s.deals(&Owned::default(), false).iter().all(|x| x.item.key != first.key));
    let _ = std::fs::remove_dir_all(d);
}
