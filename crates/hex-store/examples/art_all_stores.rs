//! Design-time check of the art pipeline across every store, on a THROW-AWAY data folder (never the real one).
//! Seeds a library with well-known games of Steam, Epic, EA, Riot, GOG, Ubisoft and Battle.net (no pictures of their own, as
//! the scans deliver them), runs the same passes as the app (Steam title link, Steam art, Xbox / PlayStation square and wide
//! art), then prints per game: the background candidates with their sizes, the square and the cover.
//!
//!   cargo run -p hex-store --example art_all_stores -- <empty-temp-dir> [--report-only]
use hex_core::{ScannedGame, Source};
use hex_sources::ScanReport;
use hex_store::{squareart, steamart, Paths, Store};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const GAMES: &[(Source, &str, &str)] = &[
    (Source::Steam, "730", "Counter-Strike 2"),
    (Source::Steam, "1086940", "Baldur's Gate 3"),
    (Source::Steam, "292030", "The Witcher 3: Wild Hunt"),
    (Source::Steam, "1245620", "ELDEN RING"),
    (Source::Epic, "Fortnite", "Fortnite"),
    (Source::Epic, "AlanWake2", "Alan Wake 2"),
    (Source::Epic, "HogwartsLegacy", "Hogwarts Legacy"),
    (Source::Epic, "Control", "Control"),
    (Source::Epic, "RocketLeague", "Rocket League"),
    (Source::Epic, "GTAV", "Grand Theft Auto V"),
    (Source::Ea, "FC25", "EA SPORTS FC 25"),
    (Source::Ea, "Apex", "Apex Legends"),
    (Source::Ea, "Battlefield2042", "Battlefield 2042"),
    (Source::Ea, "DeadSpace", "Dead Space"),
    (Source::Ea, "Sims4", "The Sims 4"),
    (Source::Riot, "valorant", "VALORANT"),
    (Source::Riot, "league_of_legends", "League of Legends"),
    (Source::Riot, "bacon", "Legends of Runeterra"),
    (Source::Gog, "1423049311", "Cyberpunk 2077"),
    (Source::Gog, "1771589310", "Disco Elysium"),
    (Source::Ubisoft, "5595", "Assassin's Creed Valhalla"),
    (Source::Ubisoft, "635", "Tom Clancy's Rainbow Six Siege"),
    (Source::BattleNet, "Fen", "Diablo IV"),
    (Source::BattleNet, "Pro", "Overwatch"),
    (Source::BattleNet, "WoW", "World of Warcraft"),
    (Source::BattleNet, "WTCG", "Hearthstone"),
];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = std::path::PathBuf::from(args.iter().find(|a| !a.starts_with("--")).expect("usage: art_all_stores <empty-temp-dir>"));
    let real = Paths::default_root();
    assert!(root != real, "refusing to touch the real data folder");
    let store = Arc::new(Mutex::new(Store::open(Paths::new(&root)).expect("open store")));
    if !args.iter().any(|a| a == "--report-only") {
        let mut by: std::collections::BTreeMap<Source, Vec<ScannedGame>> = Default::default();
        for (s, id, t) in GAMES {
            by.entry(*s).or_default().push(ScannedGame::new(*s, *id, *t, true));
        }
        let reports = by
            .into_iter()
            .map(|(source, games)| ScanReport { source, info: hex_core::LauncherInfo { installed: true, exe: None }, result: Ok(games) })
            .collect();
        store.lock().unwrap().apply_scan(reports).expect("scan");
        let f = steamart::HttpFetcher::new().expect("http");
        eprintln!("linked by title: {}", hex_store::artlink::auto_link_pass(&store, &f, Duration::from_millis(300)));
        let rep = steamart::run_pass(&store, None, Arc::new(f), &steamart::Options::default(), &|| eprint!("."));
        eprintln!("\nsteam art: {rep:?}");
        let net: Arc<dyn squareart::Net> = Arc::new(squareart::HttpNet::new().expect("http"));
        let opts = squareart::Options { network: true, heroes: true, ..Default::default() };
        eprintln!("square / store art: {:?}", squareart::run_pass(&store, Some(net), &opts, &|| eprint!(".")));
    }
    let st = store.lock().unwrap();
    for g in st.games() {
        let name =
            |p: &Option<std::path::PathBuf>| p.as_deref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "-".into());
        let heroes: Vec<String> = g.heroes.iter().map(|h| format!("{}:{}x{}", h.kind, h.width, h.height)).collect();
        println!(
            "{:<34} {:<9} sq={:<16} cover={:<18} logo={:<10} heroes=[{}]",
            g.title,
            format!("{:?}", g.source),
            name(&g.square),
            name(&g.cover),
            name(&g.logo),
            heroes.join(" ")
        );
    }
}
