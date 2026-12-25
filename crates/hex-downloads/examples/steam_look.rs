//! What Hex sees of the Steam on this computer: its folder, the client, the account, the downloads. Reads only.
//! `cargo run -p hex-downloads --example steam_look [appid]`; with an app id also how Hex would install it.

use hex_core::{DownloadAction, DownloadBackend, DownloadRequest, Source};
use hex_downloads::steam::SteamBackend;

fn main() {
    let sources: Vec<Box<dyn hex_core::LibrarySource>> = vec![Box::new(hex_sources::SteamSource::new())];
    let Some(root) = hex_store::steamart::steam_root_from(&sources) else { return println!("no Steam") };
    let steam = hex_platform::Platform::shared().steam();
    println!("root {}\nrunning {}  signed in {}  game {:?}", root.display(), steam.running(&root), steam.active_user(&root) != 0, steam.running_app());
    let b = SteamBackend::new(Some(root));
    for d in b.watch(true).unwrap_or_default() {
        println!("{} {:?}: {:?} {:?} {:?}/{:?} {:?} B/s wait {:?}", d.native_id, d.title, d.kind, d.state, d.bytes_done, d.bytes_total, d.speed_bps, d.wait);
    }
    for id in std::env::args().skip(1) {
        let req = |action| DownloadRequest {
            id: format!("steam:{id}"),
            source: Source::Steam,
            native_id: id.clone(),
            title: String::new(),
            action,
            target: None,
            owned: true,
            install_dir: None,
            size_bytes: None,
            variant: None,
            at: 0,
        };
        println!("{id}: install {:?}, resume {:?}", b.route(&req(DownloadAction::Install)), b.route(&req(DownloadAction::Resume)));
    }
}
