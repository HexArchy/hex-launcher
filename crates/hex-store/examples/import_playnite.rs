//! Import a Playnite export into the Hex Launcher data folder.
//!
//!   cargo run -p hex-store --example import_playnite -- <export.json> [data-root]
//!
//! `data-root` defaults to `Paths::default_root()` (HEX_DATA, else %USERPROFILE%\.hex-launcher). Produce the export with `tools\export-playnite.ps1`.
use hex_store::{playnite, Paths, Store};
use std::path::PathBuf;

fn main() {
    let mut args = std::env::args().skip(1);
    let export = PathBuf::from(args.next().expect("usage: import_playnite <export.json> [data-root]"));
    let root = args.next().map(PathBuf::from).unwrap_or_else(Paths::default_root);
    let mut store = Store::open(Paths::new(&root)).expect("open store");
    for w in store.open_warnings() {
        eprintln!("warning: {w}");
    }
    let r = playnite::import_export_file(&mut store, &export, &playnite::ImportOptions::default()).expect("import");
    println!("data root: {}", root.display());
    println!("{r:#?}");
    let lib = store.library();
    println!("tiles: {}", lib.games.len());
    for l in lib.launchers {
        println!("  {:<10} games {:>3} installed {:>3} launcher_installed {}", l.name, l.game_count, l.installed_count, l.installed);
    }
}
