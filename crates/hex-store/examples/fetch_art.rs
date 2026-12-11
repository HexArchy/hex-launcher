//! Run the high-resolution Steam art pass once, in the foreground (the app does the same in the background).
//!
//!   cargo run -p hex-store --example fetch_art -- [data-root]
use hex_store::{steamart, Paths, Store};
use std::sync::{Arc, Mutex};

fn main() {
    let root = std::env::args().nth(1).map(std::path::PathBuf::from).unwrap_or_else(Paths::default_root);
    let store = Arc::new(Mutex::new(Store::open(Paths::new(&root)).expect("open store")));
    let sources = hex_sources::all_sources();
    let steam = steamart::steam_root_from(&sources);
    println!("data root: {}\nsteam: {:?}", root.display(), steam);
    let f = steamart::HttpFetcher::new().expect("http client");
    let rep = steamart::run_pass(&store, steam, Arc::new(f), &steamart::Options::default(), &|| eprint!("."));
    println!("\n{rep:#?}");
}
