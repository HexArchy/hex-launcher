//! Open a data root read-only and print what the app would see: `cargo run -p hex-store --example check_open -- <data-root>`.
use hex_store::{Paths, Store};

fn main() {
    let root = std::env::args().nth(1).expect("data root");
    let st = Store::open(Paths::new(root)).expect("open");
    let s = st.settings();
    let games = st.games();
    println!(
        "games={} installed={} setupDone={} aiUpscale={} downloadArt={}",
        games.len(),
        games.iter().filter(|g| g.installed).count(),
        s.setup_done,
        s.ai_upscale,
        s.download_art
    );
    println!("warnings={:?}", st.open_warnings());
    for g in games.iter().filter(|g| g.title.to_lowercase().contains("apex")) {
        println!("{} {} playtime={} installed={}", g.id, g.title, g.playtime_secs, g.installed);
    }
    println!("ea ids: {:?}", st.copy_ids().into_iter().filter(|i| i.starts_with("ea:")).collect::<Vec<_>>());
}
