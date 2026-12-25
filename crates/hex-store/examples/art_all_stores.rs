//! Checks the art pipeline across every store on a throw-away data folder (never the real one).
//! Seeds well-known games of each store without pictures, runs the app's art passes (Steam title link, Steam art, Xbox and
//! PlayStation square and wide art), then prints per game the background candidates, the square and the cover.
//!
//!   cargo run -p hex-store --example art_all_stores -- <empty-temp-dir> [--report-only]
//!
//! `--check` instead asks every source directly about a few games, without a data folder, and says in one line each whether it still
//! answers (docs/testing.md). Exit code 1: a source found nothing, or a cover of Steam is too small.
use hex_core::{ScannedGame, Source};
use hex_sources::ScanReport;
use hex_store::steamart::{FetchError, Fetcher, HttpFetcher};
use hex_store::{squareart, steamart, EditField, Paths, Store};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const GAMES: &[(Source, &str, &str)] = &[
    (Source::Steam, "730", "Counter-Strike 2"),
    (Source::Steam, "1086940", "Baldur's Gate 3"),
    (Source::Steam, "292030", "The Witcher 3: Wild Hunt"),
    (Source::Steam, "1245620", "ELDEN RING"),
    // their pictures are only at addresses with a hash
    (Source::Steam, "3764200", "Resident Evil Requiem"),
    (Source::Steam, "3527290", "PEAK"),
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

const PAUSE: Duration = Duration::from_millis(350);

/// One source: how often it was asked, how often it had something, the smallest width of its pictures.
#[derive(Default)]
struct Tally {
    asked: u32,
    found: u32,
    least: Option<u32>,
}

impl Tally {
    fn picture(&mut self, bytes: Option<Vec<u8>>) {
        self.asked += 1;
        if let Some(img) = bytes.and_then(|b| hex_store::images::decode_bytes(&b).ok()) {
            self.found += 1;
            self.least = Some(self.least.map_or(img.width(), |w| w.min(img.width())));
        }
    }
    fn say(&self, name: &str) {
        println!("{name:<20} {} / {}, smallest width {}", self.found, self.asked, self.least.map_or("-".into(), |w| w.to_string()));
    }
}

/// Counts the answers of the service that says where Steam's pictures are.
struct Watched(HttpFetcher, Mutex<Tally>);
impl Fetcher for Watched {
    fn get(&self, host: &str, appid: u32, file: &str) -> Result<Vec<u8>, FetchError> {
        std::thread::sleep(PAUSE);
        self.0.get(host, appid, file)
    }
    fn get_url(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        std::thread::sleep(PAUSE);
        let r = self.0.get_url(url);
        let mut t = self.1.lock().unwrap();
        t.asked += 1;
        t.found += u32::from(r.as_ref().is_ok_and(|b| String::from_utf8_lossy(b).contains("\"library_capsule")));
        r
    }
}

/// Whether every source still answers.
fn check() -> bool {
    let steam = Watched(HttpFetcher::new().expect("http"), Mutex::default());
    let (mut cover, mut hero, mut logo) = (Tally::default(), Tally::default(), Tally::default());
    for id in GAMES.iter().filter(|g| g.0 == Source::Steam).map(|g| g.1.parse::<u32>().expect("app number")) {
        cover.picture(steamart::picture_of(&steam, EditField::Cover, id, None).ok());
        hero.picture(steamart::picture_of(&steam, EditField::Hero, id, None).ok());
        // of a new game only Steam's app list knows where the logo is
        if id < 3_000_000 {
            logo.picture(steamart::picture_of(&steam, EditField::Logo, id, None).ok());
        }
    }
    let net = squareart::HttpNet::new().expect("http");
    let get = |url: &str| {
        std::thread::sleep(PAUSE);
        squareart::Net::get(&net, url).ok()
    };
    let (mut xbox, mut package, mut psn) = (Tally::default(), Tally::default(), Tally::default());
    for title in ["ELDEN RING", "Alan Wake 2", "Hogwarts Legacy", "Control", "Dead Space", "Cyberpunk 2077", "Disco Elysium", "Diablo IV"] {
        let xbox_art = || {
            let list = squareart::parse_suggest(&get(&squareart::suggest_url(title))?);
            let hit = squareart::pick_match(title, &list, false)?;
            get(&squareart::parse_box_art_for(&get(&squareart::product_url(&hit.id))?, title, false)?)
        };
        xbox.picture(xbox_art());
        psn.picture(get(&squareart::psn_search_url(title)).and_then(|b| squareart::parse_psn(&b, title)).and_then(|u| get(&u)));
    }
    package.asked = 1;
    let id = get(&squareart::family_url("Microsoft.MinecraftUWP_8wekyb3d8bbwe")).and_then(|b| squareart::parse_product_id(&b));
    package.found = u32::from(id.is_some());
    let items = steam.1.into_inner().unwrap();
    let all = [
        ("Steam cover", &cover),
        ("Steam hero", &hero),
        ("Steam logo", &logo),
        ("Steam GetItems", &items),
        ("Xbox square", &xbox),
        ("Xbox by package", &package),
        ("PlayStation square", &psn),
    ];
    all.iter().for_each(|(name, t)| t.say(name));
    println!("{:<20} skipped: no public pictures", "Epic");
    if psn.found == 0 {
        println!("warning: the PlayStation Store answers no more; the other squares do without it");
    }
    all.iter().all(|(_, t)| t.found > 0 || std::ptr::eq(*t, &psn)) && cover.least.is_some_and(|w| w >= 600)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--check") {
        std::process::exit(i32::from(!check()));
    }
    let root = std::path::PathBuf::from(args.iter().find(|a| !a.starts_with("--")).expect("usage: art_all_stores <empty-temp-dir>"));
    let real = Paths::default_root();
    assert!(root != real, "refusing to touch the real data folder");
    let store = Arc::new(Mutex::new(Store::open(Paths::new(&root)).expect("open store")));
    if !args.iter().any(|a| a == "--report-only") {
        let mut by: std::collections::BTreeMap<Source, Vec<ScannedGame>> = std::collections::BTreeMap::new();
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
        let name = |p: &Option<std::path::PathBuf>| p.as_deref().and_then(|p| p.file_name()).map_or_else(|| "-".into(), |n| n.to_string_lossy().into_owned());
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
