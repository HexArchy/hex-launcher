//! Times what the Store tab asks for, on a THROW-AWAY data root: a cold run (empty cache) and a warm one.
//!   cargo run --release -p hex-shop --example store_timing -- <empty-temp-dir>
use hex_shop::{CatalogQuery, Owned, ShopService};
use hex_store::Paths;
use std::time::Instant;

fn t<R>(name: &str, f: impl FnOnce() -> R) -> R {
    let s = Instant::now();
    let r = f();
    println!("{name:<28} {:>7} ms", s.elapsed().as_millis());
    r
}

fn main() {
    let root = std::path::PathBuf::from(std::env::args().nth(1).expect("empty temp dir"));
    let svc = ShopService::open(&Paths::new(root));
    let owned = Owned::default();
    if std::env::args().any(|a| a == "--refresh") {
        let _ = t("refresh_all (background)", || svc.refresh_all(&owned));
    }
    for pass in ["cold", "warm"] {
        println!("--- {pass}");
        let h = t("store_home", || svc.store_home(&owned, false));
        println!("    rows: free={} deals={}", h.free.len(), h.deals.len());
        let _ = t("free_games(net)", || svc.free_games(&owned, true));
        let _ = t("deals(net)", || svc.deals(&owned, true));
        let _ = t("catalog_meta", || svc.catalog_meta("ru").map(|m| m.tags.len()));
        let f = t("store_front", || svc.store_front("ru", &owned, true));
        if let Ok(f) = &f {
            println!("    top={} new={} soon={} genres={}", f.top_sellers.len(), f.new_releases.len(), f.coming_soon.len(), f.genres.len());
        }
        let _ = t("catalog(default)", || svc.catalog(&CatalogQuery::default(), &owned).map(|p| p.items.len()));
        println!("    {:?}", t("game_page(730)", || svc.game_page_lang("steam:730", None, "ru", &owned).map(|p| p.title)));
    }
}
