//! Design-time: optionally runs the square-art pass on a COPY of the data folder and lists, per installed game, which square it ends up with.
//!   cargo run -p hex-store --example art_report -- <data-root-copy> [--run] [--local] [--refresh] [--all]
use hex_store::{squareart, Paths, Store};
use std::sync::{Arc, Mutex};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = std::path::PathBuf::from(args.iter().find(|a| !a.starts_with("--")).expect("usage: art_report <data-root-copy> [--run]"));
    let has = |f: &str| args.iter().any(|a| a == f);
    let store = Arc::new(Mutex::new(Store::open(Paths::new(&root)).expect("open store")));
    if has("--run") {
        let net: Option<Arc<dyn squareart::Net>> = if has("--local") { None } else { Some(Arc::new(squareart::HttpNet::new().expect("http"))) };
        let opts = squareart::Options { network: !has("--local"), refresh: has("--refresh"), ..Default::default() };
        eprintln!("{:#?}", squareart::run_pass(&store, net, &opts, &|| eprint!(".")));
    }
    let st = store.lock().unwrap();
    for g in st.games().iter().filter(|g| has("--all") || g.installed) {
        let src = g.square.as_deref().and_then(|p| p.file_name()).and_then(|n| n.to_str()).unwrap_or("-");
        println!("{}\t{}\t{}\t{}\t{}", g.id, g.title, g.installed, src, g.square.as_deref().map(|p| p.display().to_string()).unwrap_or_default());
    }
}
