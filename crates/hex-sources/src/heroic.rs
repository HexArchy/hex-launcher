//! Heroic Games Launcher (Linux, macOS): its Epic and GOG games show up under the Epic and GOG sources and start through Heroic.
//! The reader lives in hex-platform (`stores::heroic`); this is the thin bridge to the library types. On Windows Heroic is not read.

use hex_core::{LaunchCmd, ScannedGame, Source};
use hex_platform::{ExternalGame, Platform, StoreId};

/// Heroic's installed games that belong to `source` (Epic or GOG), with how to start them.
pub fn games(source: Source) -> Vec<(ScannedGame, LaunchCmd)> {
    if cfg!(windows) {
        return Vec::new();
    }
    let origin = match source {
        Source::Epic => "epic",
        Source::Gog => "gog",
        _ => return Vec::new(),
    };
    let Some(loc) = Platform::shared().store(StoreId::Heroic) else { return Vec::new() };
    // what cannot be read is told once, by the scan of Heroic itself (`external.rs`)
    let all: Vec<ExternalGame> = loc.games(&mut |_, _| {}).unwrap_or_default();
    all.into_iter().filter(|g| g.origin == origin).filter_map(|g| g.to_scanned()).collect()
}

/// The Heroic launch of a game of `source`, when Heroic has it.
pub fn launch_cmd(source: Source, native_id: &str) -> Option<LaunchCmd> {
    games(source).into_iter().find(|(g, _)| g.native_id == native_id).map(|(_, c)| c)
}

/// Is Heroic installed here (its client or its data folder)?
pub fn installed() -> Option<std::path::PathBuf> {
    if cfg!(windows) {
        return None;
    }
    let i = Platform::shared().store(StoreId::Heroic)?.locate().ok().flatten()?;
    // an exe for the launcher button when we know it; the data folder alone still proves the install
    Some(i.client.or(i.root).unwrap_or_default())
}

/// Merges Heroic's games into `scanned` (an entry the launcher's own files already gave wins).
pub fn merge_into(source: Source, scanned: &mut Vec<ScannedGame>) {
    for (g, _) in games(source) {
        if !scanned.iter().any(|s| s.native_id == g.native_id) {
            scanned.push(g);
        }
    }
    scanned.sort_by_key(|g| g.title.to_lowercase());
}
