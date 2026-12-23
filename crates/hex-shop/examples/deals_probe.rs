//! Live check of the Store -> Deals art against a data root (copy): prints the image of every deal before and after a network refresh.
//!   cargo run -p hex-shop --example deals_probe -- <data-root> [title substring]
use hex_shop::{Owned, ShopService};
use hex_store::Paths;

fn show(tag: &str, deals: &[hex_shop::Deal], filter: &str) {
    for d in deals.iter().filter(|d| d.item.title.to_lowercase().contains(filter)) {
        println!(
            "{tag}: {} -{}% (real {}%) score={:?} why={:?} {:?} ends={:?} image={:?} hero={:?}",
            d.item.title, d.discount_percent, d.real_discount, d.score, d.reason, d.source, d.ends_at, d.item.image, d.item.hero
        );
    }
}

fn main() {
    let root = std::env::args().nth(1).expect("data root");
    let filter = std::env::args().nth(2).unwrap_or_default().to_lowercase();
    let svc = ShopService::open(&Paths::new(std::path::PathBuf::from(root)));
    let mut owned = Owned::default();
    // a made-up library for the taste ranking: Hades, Hollow Knight, Dead Cells
    owned.taste = vec![1145360, 367520, 588650];
    show("cache-only", &svc.deals(&owned, false), &filter);
    if std::env::args().any(|a| a == "--refresh") {
        svc.refresh_all(&owned);
        show("after refresh_all (cache-only)", &svc.deals(&owned, false), &filter);
        return;
    }
    show("network   ", &svc.deals(&owned, true), &filter);
    show("cache-only after", &svc.deals(&owned, false), &filter);
}
