//! hex-sources: one isolated adapter per launcher, all implementing `hex_core::LibrarySource`.
//!
//! Rules for adapters: read-only access to launcher files/registry, copy databases before opening,
//! never read tokens/cookies/passwords, never execute anything (return `LaunchCmd` data instead).

use hex_core::{LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use std::panic::{catch_unwind, AssertUnwindSafe};

pub mod amazon;
pub mod battlenet;
pub mod bottles;
pub mod ea;
pub mod emulators;
pub mod epic;
pub mod external;
pub mod galaxylocks;
pub mod gog;
pub mod heroic;
pub mod hydra;
pub mod itch;
pub mod more;
pub use hex_platform::reg;
pub mod removal;
pub mod report;
pub mod riot;
pub mod rockstar;
pub mod sqlite;
pub mod steam;
pub mod steamtwin;
pub mod thirdparty;
pub mod tls;
pub mod ubisoft;
pub mod util;
pub use hex_platform::vdf;
pub mod xbox;

pub use util::normalize_title;

pub use amazon::AmazonSource;
pub use battlenet::BattleNetSource;
pub use ea::EaSource;
pub use emulators::EmulatorSource;
pub use epic::EpicSource;
pub use external::ExternalSource;
pub use gog::GogSource;
pub use hydra::HydraSource;
pub use itch::ItchSource;
pub use riot::RiotSource;
pub use rockstar::RockstarSource;
pub use steam::{is_non_game_name, SteamSource};
pub use thirdparty::ThirdPartySource;
pub use ubisoft::UbisoftSource;
pub use xbox::XboxSource;

/// All built-in adapters, in launcher-bar order. (Source::Custom has no adapter: the store owns it.)
pub fn all_sources() -> Vec<Box<dyn LibrarySource>> {
    all_sources_with(&SourceOptions::default())
}

/// Per-install settings for the adapters (all optional).
#[derive(Debug, Clone, Default)]
pub struct SourceOptions {
    /// File remembering EA offer ids found in the EA app's logs (`<data root>\ea-offers.json`).
    pub ea_offer_cache: Option<std::path::PathBuf>,
    /// File remembering the launcher picked per third-party group (`<data root>\thirdparty-choice.json`).
    pub thirdparty_choice: Option<std::path::PathBuf>,
    /// Folders of games the user pointed at (`<profile>/gamefolders.json`), with the emulators in them.
    pub game_folders: Option<std::path::PathBuf>,
    /// Hex's own itch.io library (`<profile>/itch/library.json`, see [`itch::HexLibrary`]).
    pub itch_library: Option<std::path::PathBuf>,
}

/// [`all_sources`] with options.
pub fn all_sources_with(opts: &SourceOptions) -> Vec<Box<dyn LibrarySource>> {
    let ea = match &opts.ea_offer_cache {
        Some(p) => EaSource::new().with_offer_cache(p.clone()),
        None => EaSource::new(),
    };
    let tp = match &opts.thirdparty_choice {
        Some(p) => ThirdPartySource::new().with_choice_file(p.clone()),
        None => ThirdPartySource::new(),
    };
    let mut v: Vec<Box<dyn LibrarySource>> = vec![
        Box::new(SteamSource::new()),
        Box::new(EpicSource::new()),
        Box::new(ea),
        Box::new(RiotSource::new()),
        Box::new(GogSource::new()),
        Box::new(BattleNetSource::new()),
        Box::new(UbisoftSource::new()),
        Box::new(XboxSource::new()),
        Box::new(opts.itch_library.clone().map_or_else(ItchSource::default, ItchSource::with_hex_library)),
        Box::new(AmazonSource),
        Box::new(RockstarSource),
    ];
    v.extend(more::sources());
    let others: [Box<dyn LibrarySource>; 6] = [
        Box::new(HydraSource::new()),
        Box::new(ExternalSource::heroic()),
        Box::new(ExternalSource::lutris()),
        Box::new(bottles::BottlesSource::new()),
        Box::new(tp),
        Box::new(opts.game_folders.clone().map_or_else(EmulatorSource::new, |f| EmulatorSource::new().with_folders(f))),
    ];
    v.extend(others);
    v
}

/// Outcome of probing and scanning one source.
#[derive(Debug, Clone)]
pub struct ScanReport {
    pub source: Source,
    pub info: LauncherInfo,
    pub result: Result<Vec<ScannedGame>, SourceError>,
}

/// Probe and scan one source, isolating failures: an `Err` or even a panic becomes the report's `result`.
pub fn scan_one(s: &dyn LibrarySource) -> ScanReport {
    let source = s.id();
    report::begin();
    let (info, result) = reg::UninstallList::current().share(|| {
        let info = catch_unwind(AssertUnwindSafe(|| s.detect())).unwrap_or_default();
        (info, catch_unwind(AssertUnwindSafe(|| s.scan())).unwrap_or_else(|_| Err(SourceError::Other("adapter panicked".into()))))
    });
    let result = result.map(|games| marked(games, now()));
    report::finish(source, &info, &result);
    ScanReport { source, info, result }
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Marks the installed games whose drive is not connected. The adapters keep them by the store's own record.
fn marked(mut games: Vec<ScannedGame>, now: i64) -> Vec<ScannedGame> {
    for g in games.iter_mut().filter(|g| g.installed) {
        g.away = g.install_dir.as_deref().is_some_and(util::is_away).then_some(now);
    }
    // the drive came back while the source was read
    games.retain(|g| g.away.is_some() || !(g.native_id.is_empty() || g.title.is_empty()));
    games
}

/// Probe and scan every source, isolating failures: an `Err` or even a panic in one adapter becomes
/// that source's `result` and never affects the others.
pub fn scan_all(sources: &[Box<dyn LibrarySource>]) -> Vec<ScanReport> {
    let list: Vec<&dyn LibrarySource> = sources.iter().map(|s| s.as_ref()).collect();
    scan_each(&list, |_| {})
}

/// [`scan_all`] for a chosen set. The sources are read at the same time (each on its own thread), the reports come back in the
/// order given. `on_done` hears about every source as it finishes, on that source's thread.
pub fn scan_each(sources: &[&dyn LibrarySource], on_done: impl Fn(Source) + Sync) -> Vec<ScanReport> {
    // most sources look through the list of installed programs, some of them twice: one reading serves the whole scan
    let installed = reg::UninstallList::default();
    let one = |s: &dyn LibrarySource| {
        let r = installed.share(|| scan_one(s));
        on_done(r.source);
        r
    };
    std::thread::scope(|sc| {
        let hs: Vec<_> = sources.iter().map(|s| sc.spawn(|| one(*s))).collect();
        hs.into_iter()
            .zip(sources)
            .map(|(h, s)| {
                h.join().unwrap_or_else(|_| ScanReport {
                    source: s.id(),
                    info: LauncherInfo::default(),
                    result: Err(SourceError::Other("scan thread panicked".into())),
                })
            })
            .collect()
    })
}

#[cfg(test)]
mod away_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use hex_core::{Game, LaunchCmd};

    struct Boom;
    impl LibrarySource for Boom {
        fn id(&self) -> Source {
            Source::Gog
        }
        fn detect(&self) -> LauncherInfo {
            panic!("detect")
        }
        fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
            panic!("scan")
        }
        fn launch_cmd(&self, _: &Game) -> Result<LaunchCmd, SourceError> {
            Err(SourceError::NotInstalled)
        }
        fn install_cmd(&self, _: &Game) -> Result<LaunchCmd, SourceError> {
            Err(SourceError::NotInstalled)
        }
        fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
            Err(SourceError::NotInstalled)
        }
    }

    #[test]
    fn panic_is_isolated() {
        let v: Vec<Box<dyn LibrarySource>> = vec![Box::new(Boom), Box::new(SteamSource::new())];
        let r = scan_all(&v);
        assert_eq!(r.len(), 2);
        assert!(r[0].result.is_err());
        assert!(r[1].result.is_ok());
    }

    #[test]
    fn a_game_on_a_missing_drive_is_marked() {
        let Some(root) = hex_platform::drives::unused_root() else { return };
        let game = |id: &str, dir: &std::path::Path| {
            let mut g = ScannedGame::new(Source::Epic, id, id, true);
            g.install_dir = Some(dir.to_path_buf());
            g
        };
        let here = std::env::temp_dir();
        let got = marked(vec![game("away", &root.join("Games")), game("here", &here), util::unseen(Source::Epic, &root), util::unseen(Source::Epic, &here)], 7);
        assert_eq!(got.iter().map(|g| (g.native_id.as_str(), g.away)).collect::<Vec<_>>(), [("away", Some(7)), ("here", None), ("", Some(7))]);
    }

    #[test]
    fn ids_unique_and_ordered() {
        let ids: Vec<_> = all_sources().iter().map(|s| s.id()).collect();
        assert_eq!(
            ids,
            vec![
                Source::Steam,
                Source::Epic,
                Source::Ea,
                Source::Riot,
                Source::Gog,
                Source::BattleNet,
                Source::Ubisoft,
                Source::Xbox,
                Source::Itch,
                Source::Amazon,
                Source::Rockstar,
                Source::VkPlay,
                Source::Wargaming,
                Source::Lesta,
                Source::Hoyoplay,
                Source::Humble,
                Source::Indiegala,
                Source::Gamejolt,
                Source::Legacy,
                Source::Prism,
                Source::Hydra,
                Source::Heroic,
                Source::Lutris,
                Source::Crossover,
                Source::Thirdparty,
                Source::Emulators
            ]
        );
    }
}
