//! Real endpoints, a handful of requests. Not run by default: `cargo test -p hex-shop --test live -- --ignored --nocapture`.

use hex_shop::*;
use hex_store::Paths;

#[test]
#[ignore]
fn live_smoke() {
    let d = std::env::temp_dir().join(format!("hex-shop-live-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let s = ShopService::open(&Paths::new(&d));
    let none = Owned::default();
    let hits = s.search("elden ring", &none);
    println!("search: {} hits, first {:?}", hits.len(), hits.first().map(|h| (&h.title, h.price.as_ref().map(|p| p.money.minor))));
    assert!(!hits.is_empty());
    let p = s.game_page("steam:1245620", None, &none).unwrap();
    println!("page: {} steam={:?} best={:?}", p.title, p.steam.as_ref().map(|o| o.price.rub), p.best.as_ref().map(|o| (o.provider, o.kind, o.price.rub)));
    println!("plati: note={:?} offers={} hidden={}", p.plati.note, p.plati.offers.len(), p.plati.hidden_count);
    for o in p.plati.offers.iter().take(4) {
        println!("  {:?} {} {:?} buyable={} regions={:?}", o.kind, o.title, o.price.rub, o.buyable, o.regions);
    }
    println!("gog: {:?}", p.official[0].offer.as_ref().map(|o| o.price.rub));
    println!("regions: {:?}", p.regions.iter().map(|r| (&r.region, r.price.rub)).collect::<Vec<_>>());
    println!("rates: {:?}", p.rates_date);
    let g = s.free_games(&none, true);
    println!("free: {:?}", g.iter().map(|g| (&g.title, g.state, &g.url)).collect::<Vec<_>>());
    let deals = s.deals(&none, true);
    println!("deals: {}", deals.len());
    assert!(!p.ownership.owned);
    let g = s.game_page("gog:the_witcher_3_wild_hunt", Some("The Witcher 3: Wild Hunt"), &none).unwrap();
    println!("gog page: official gog {:?}", g.official[0].offer.as_ref().map(|o| (o.price.rub, &o.url)));
    let _ = std::fs::remove_dir_all(&d);
}

/// What the "similar" and "same makers" rows of the store page look like for games of different kinds.
#[test]
#[ignore]
fn live_related() {
    let d = std::env::temp_dir().join(format!("hex-shop-related-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let s = ShopService::open(&Paths::new(&d));
    for id in [1245620, 413150, 1091500, 730, 292030, 105600, 367520, 227300, 620, 1174180, 1086940, 1145360] {
        let r = s.related(&format!("steam:{id}"), "en", &Owned::default()).unwrap();
        let row = |v: &[CatalogItem]| v.iter().map(|c| format!("{} ({})", c.item.title, c.score.unwrap_or(0))).collect::<Vec<_>>().join(" | ");
        println!("{id}\n  similar: {}\n  {:?}: {}", row(&r.similar), r.developer, row(&r.by_developer));
    }
    let _ = std::fs::remove_dir_all(&d);
}
