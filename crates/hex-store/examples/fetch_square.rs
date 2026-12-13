//! Run the square-art pass once in the foreground and print how many games got which source.
//!
//!   cargo run -p hex-store --example fetch_square -- [data-root] [--local] [--refresh]
use hex_store::{squareart, Paths, Store};
use std::sync::{Arc, Mutex};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let local = args.iter().any(|a| a == "--local");
    let root = args.iter().find(|a| !a.starts_with("--")).map(std::path::PathBuf::from).unwrap_or_else(Paths::default_root);
    let store = Arc::new(Mutex::new(Store::open(Paths::new(&root)).expect("open store")));
    println!("data root: {}", root.display());
    let net: Option<Arc<dyn squareart::Net>> = if local { None } else { Some(Arc::new(squareart::HttpNet::new().expect("http client"))) };
    let refresh = args.iter().any(|a| a == "--refresh");
    let opts = squareart::Options { network: !local, refresh, heroes_only: args.iter().any(|a| a == "--heroes-only"), ..Default::default() };
    let rep = squareart::run_pass(&store, net, &opts, &|| eprint!("."));
    println!("\n{rep:#?}");
    let st = store.lock().unwrap();
    let (mut xbox, mut comp, mut none, mut inst_none) = (0, 0, 0, Vec::new());
    for g in st.games().iter().filter(|g| g.installed) {
        match g.square.as_deref().and_then(|p| p.file_name()).and_then(|n| n.to_str()) {
            Some(n) if n == squareart::XBOX => xbox += 1,
            Some(_) => comp += 1,
            None => {
                none += 1;
                inst_none.push(g.title.clone());
            }
        }
    }
    println!("installed tiles: xbox {xbox}, composed {comp}, none {none}  {inst_none:?}");
}
