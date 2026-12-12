//! Prints what the UI would show: cargo run -p hex-store --example summary [data-root]
use hex_store::{Paths, Store};
fn main() {
    let root = std::env::args().nth(1).map(Into::into).unwrap_or_else(Paths::default_root);
    let st = Store::open(Paths::new(root)).unwrap();
    let lib = st.library();
    println!("tiles: {}", lib.games.len());
    println!("installed tiles: {}", lib.games.iter().filter(|g| g.installed).count());
    println!("no cover: {}  no hero: {}", lib.games.iter().filter(|g| g.cover.is_none()).count(), lib.games.iter().filter(|g| g.hero.is_none()).count());
    for l in &lib.launchers {
        println!("{:?} installed={} games={} installedCount={}", l.source, l.installed, l.game_count, l.installed_count);
    }
    for g in lib.games.iter().filter(|g| g.installed) {
        println!("INSTALLED {} {} cover={} hero={} logo={}", g.id, g.title, g.cover.is_some(), g.hero.is_some(), g.logo.is_some());
    }
    for g in lib.games.iter().filter(|g| !g.installed && (g.cover.is_none() || g.hero.is_none())).take(40) {
        println!("MISSING {} {} cover={} hero={}", g.id, g.title, g.cover.is_some(), g.hero.is_some());
    }
    for (s, e) in st.scan_errors() {
        println!("ERR {:?}: {}", s, e);
    }
}
