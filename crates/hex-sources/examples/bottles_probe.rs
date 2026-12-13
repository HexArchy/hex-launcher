//! Prints what the CrossOver / Whisky source finds and how each game would start (runs nothing).
//!   HOME=<fake home> cargo run -p hex-sources --example bottles_probe
use hex_core::{Game, LibrarySource};

fn main() {
    let s = hex_sources::bottles::BottlesSource::new();
    println!("detect: {:?}", s.detect());
    for g in s.scan().unwrap_or_default() {
        let game = Game::merge(g.clone(), &Default::default());
        println!("{} | {} | {:?}", g.title, game.id, s.launch_cmd(&game).ok());
    }
}
