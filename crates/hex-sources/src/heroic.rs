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

/// legendary with the sign-in of Heroic, where Heroic stands in for Epic's own client.
pub fn legendary() -> Option<hex_platform::stores::heroic::Legendary> {
    let app = installed().filter(|_| stands_in(Source::Epic))?;
    hex_platform::stores::heroic::legendary(&app, &root()?)
}

/// legendary as a command: it takes its folder from the environment only.
fn legendary_cmd(args: &[&str]) -> Option<LaunchCmd> {
    let l = legendary()?;
    let mut all = vec![format!("LEGENDARY_CONFIG_PATH={}", l.config.display()), l.exe.display().to_string()];
    all.extend(args.iter().map(|a| (*a).to_string()));
    Some(LaunchCmd::exe("/usr/bin/env", all))
}

/// Mac versions of Epic games that Heroic (or Hex with its tool) has installed: Hex starts and removes them by itself.
pub fn own_games() -> Vec<String> {
    let Some(loc) = Platform::shared().store(StoreId::Heroic) else { return Vec::new() };
    let all = loc.games(&mut |_, _| {}).unwrap_or_default();
    let mut ids: Vec<String> = all.into_iter().filter(|g| g.origin == "epic" && g.platform.as_deref() == Some("mac")).map(|g| g.id).collect();
    if !ids.is_empty() && legendary().is_none() {
        ids.clear();
    }
    ids
}

/// One of `own_games`.
pub fn is_own(source: Source, native_id: &str) -> bool {
    source == Source::Epic && own_games().iter().any(|id| id == native_id)
}

/// The Heroic launch of a game of `source`, when Heroic has it. A Mac version of an Epic game needs nothing of Heroic but its tool, so not
/// even its icon shows up.
pub fn launch_cmd(source: Source, native_id: &str) -> Option<LaunchCmd> {
    if let Some(c) = is_own(source, native_id).then(|| legendary_cmd(&["launch", native_id, "--skip-version-check"])).flatten() {
        return Some(c);
    }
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

/// Merges Heroic's games into `scanned` (an entry the launcher's own files already gave wins), and what its account owns besides.
pub fn merge_into(source: Source, scanned: &mut Vec<ScannedGame>) {
    for (g, _) in games(source) {
        if !scanned.iter().any(|s| s.native_id == g.native_id) {
            scanned.push(g);
        }
    }
    let bought = runner(source).zip(root()).map(|(r, at)| hex_platform::stores::heroic::owned(&at, r)).unwrap_or_default();
    for (id, title) in bought {
        if !scanned.iter().any(|s| s.native_id == id) {
            scanned.push(ScannedGame::new(source, id, title, false));
        }
    }
    scanned.sort_by_key(|g| g.title.to_lowercase());
}

/// The name of `source` in Heroic.
pub fn runner(source: Source) -> Option<&'static str> {
    match source {
        Source::Epic => Some("legendary"),
        Source::Gog => Some("gog"),
        _ => None,
    }
}

/// Heroic's config folder.
pub fn root() -> Option<std::path::PathBuf> {
    crate::util::unix_store_root(StoreId::Heroic)
}

/// Heroic stands in for the store's own client, which is not on this computer.
pub fn stands_in(source: Source) -> bool {
    let own = match source {
        Source::Epic => StoreId::Epic,
        Source::Gog => StoreId::Gog,
        _ => return false,
    };
    installed().is_some() && crate::util::client_app(own).is_none() && crate::util::unix_store_root(own).is_none()
}

/// The question whether to install the game, in Heroic's window. A game that Heroic does not know opens Heroic alone: somebody has to sign
/// in there first. `None`: the store's own client is asked.
pub fn install_cmd(source: Source, native_id: &str) -> Option<LaunchCmd> {
    let runner = runner(source).filter(|_| stands_in(source))?;
    if root().is_some_and(|r| hex_platform::stores::heroic::has_in_library(&r, runner, native_id)) {
        return Some(LaunchCmd::uri(hex_platform::stores::heroic::install_uri(native_id, runner)));
    }
    open_cmd()
}

/// Opens Heroic.
pub fn open_cmd() -> Option<LaunchCmd> {
    let p = installed()?;
    if p.extension().is_some_and(|e| e == "app") {
        return Some(crate::util::open_app(&p));
    }
    p.is_file().then(|| LaunchCmd::exe(p.to_string_lossy(), vec![]))
}
