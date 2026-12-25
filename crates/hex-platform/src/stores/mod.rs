//! Store clients per OS: where they live, and readers for the Linux/macOS launchers that hex-sources does not know
//! (Heroic for Epic / GOG / Amazon, Lutris). Everything here is pure or plain file IO, tested on any OS.
//!
//! Windows keeps hex-sources (registry based) as the source of truth; `crate::windows` wraps it.

pub mod bottles;
pub mod heroic;
pub mod lutris;

use crate::caps::{StoreLocator, Support};
use crate::error::Result;
use crate::platform::Os;
use hex_core::{LaunchCmd, ScannedGame, Source};
use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StoreId {
    Steam,
    Epic,
    Ea,
    Riot,
    Gog,
    Ubisoft,
    BattleNet,
    Hydra,
    /// Heroic Games Launcher (Linux, macOS): Epic, GOG and Amazon games.
    Heroic,
    /// Lutris (Linux): wine / native / emulator games.
    Lutris,
}

impl StoreId {
    pub fn from_source(s: Source) -> Option<StoreId> {
        Some(match s {
            Source::Steam => StoreId::Steam,
            Source::Epic => StoreId::Epic,
            Source::Ea => StoreId::Ea,
            Source::Riot => StoreId::Riot,
            Source::Gog => StoreId::Gog,
            Source::Ubisoft => StoreId::Ubisoft,
            Source::BattleNet => StoreId::BattleNet,
            Source::Hydra => StoreId::Hydra,
            Source::Heroic => StoreId::Heroic,
            Source::Lutris => StoreId::Lutris,
            Source::Thirdparty | Source::Emulators | Source::Custom | Source::Crossover | Source::Xbox | Source::Rockstar | Source::Amazon | Source::Itch => {
                return None
            }
            Source::VkPlay
            | Source::Wargaming
            | Source::Lesta
            | Source::Hoyoplay
            | Source::Humble
            | Source::Indiegala
            | Source::Gamejolt
            | Source::Legacy
            | Source::Prism => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum InstallVariant {
    /// Found through the Windows registry (hex-sources).
    Registry,
    Native,
    Flatpak,
    Snap,
    /// A `.app` bundle in /Applications.
    AppBundle,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreInstall {
    pub store: StoreId,
    /// The client's data folder (Steam root with `steamapps`, Heroic config folder, Epic `Data`...).
    pub root: Option<PathBuf>,
    /// The client program or app bundle, when known.
    pub client: Option<PathBuf>,
    pub variant: InstallVariant,
}

/// A game read from a launcher hex-sources does not cover on this OS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalGame {
    /// The launcher that starts it (Heroic, Lutris).
    pub store: StoreId,
    /// Where it was bought / which runner: `epic`, `gog`, `amazon`, `sideload` (Heroic); `wine`, `linux`, `steam`... (Lutris).
    pub origin: String,
    /// Id inside that launcher (Heroic appName, Lutris game id or slug).
    pub id: String,
    pub title: String,
    pub install_dir: Option<PathBuf>,
    /// `windows`, `linux`, `mac` when the launcher says.
    pub platform: Option<String>,
    pub size_bytes: Option<u64>,
    /// Play time that launcher counted (0 = none).
    pub playtime_secs: u64,
    /// When that launcher last started it (unix s).
    pub last_played: Option<i64>,
    /// A picture that launcher keeps on this disk.
    pub cover: Option<PathBuf>,
    /// URI that starts the game through its launcher (`heroic://launch?...`, `lutris:rungameid/3`).
    pub launch_uri: String,
}

impl ExternalGame {
    /// Heroic's Epic and GOG games map onto the existing sources, so the library merges them with what accounts
    /// sync reports (owned-not-installed); its Amazon and sideloaded games are `Source::Heroic`, every Lutris game `Source::Lutris`. The launch goes through the launcher.
    pub fn to_scanned(&self) -> Option<(ScannedGame, LaunchCmd)> {
        let source = match (self.store, self.origin.as_str()) {
            (StoreId::Heroic, "epic") => Source::Epic,
            (StoreId::Heroic, "gog") => Source::Gog,
            (StoreId::Heroic, "amazon" | "sideload") => Source::Heroic,
            // Lutris's Steam-runner entries are Steam games: the Steam source already lists them
            (StoreId::Lutris, "steam") => return None,
            (StoreId::Lutris, _) => Source::Lutris,
            _ => return None,
        };
        let mut g = ScannedGame::new(source, self.id.clone(), self.title.clone(), true);
        g.install_dir = self.install_dir.clone();
        g.size_bytes = self.size_bytes;
        g.playtime_secs = self.playtime_secs;
        g.last_played = self.last_played;
        g.cover = self.cover.clone();
        Some((g, LaunchCmd::Uri { uri: self.launch_uri.clone() }))
    }
}

/// A time another launcher wrote down: ISO text ("2026-01-02T03:04:05.000Z", "2026-01-02 03:04:05") or a number (seconds or
/// milliseconds), as unix seconds. An offset in the text is not looked at.
pub fn parse_time(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => {
            let x = n.as_f64()?;
            (x > 0.0).then(|| if x > 1e11 { (x / 1000.0) as i64 } else { x as i64 })
        }
        Value::String(s) => {
            let s = s.trim();
            let (date, time) = s.split_once(['T', ' ']).unwrap_or((s, "00:00:00"));
            let mut d = date.split('-');
            let (y, m, day): (i64, i64, i64) = (d.next()?.parse().ok()?, d.next()?.parse().ok()?, d.next()?.parse().ok()?);
            let time = time.trim_end_matches('Z');
            let time = time.split(['+', '.']).next().unwrap_or("");
            let mut t = time.split(':');
            let (hh, mm, ss): (i64, i64, i64) = (t.next()?.parse().ok()?, t.next().unwrap_or("0").parse().ok()?, t.next().unwrap_or("0").parse().ok()?);
            if !(1970..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&day) {
                return None;
            }
            if !(0..24).contains(&hh) || !(0..60).contains(&mm) || !(0..=60).contains(&ss) {
                return None;
            }
            // days from civil (Hinnant)
            let y2 = if m <= 2 { y - 1 } else { y };
            let era = y2.div_euclid(400);
            let yoe = y2.rem_euclid(400);
            let doy = (153 * ((m + 9) % 12) + 2) / 5 + day - 1;
            let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
            let days = era * 146_097 + doe - 719_468;
            Some(days * 86_400 + hh * 3600 + mm * 60 + ss)
        }
        _ => None,
    }
}

/// When a game was last started. A clock that was wrong once would keep it on top for ever: more than a day ahead is no date.
fn played_at(v: Option<&Value>, zone_min: i32, now: i64) -> Option<i64> {
    parse_time(v?).map(|t| t - i64::from(zone_min) * 60).filter(|t| (1..=now + 86_400).contains(t))
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Percent-encoding for URI query values (RFC 3986 unreserved kept).
pub(crate) fn uri_component(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

// ---- where clients live --------------------------------------------------------------------------------------------------------------

/// Candidate data folders of a store, most likely first, with what must exist inside to accept one.
pub fn candidates(store: StoreId, os: Os, home: &Path, xdg_config: Option<&Path>) -> Vec<(PathBuf, InstallVariant)> {
    use InstallVariant::*;
    let cfg = xdg_config.map(Path::to_path_buf).unwrap_or_else(|| home.join(".config"));
    let app_support = home.join("Library").join("Application Support");
    match (store, os) {
        (StoreId::Steam, Os::Linux) => vec![
            // ~/.steam/steam is the symlink every Steam (and Steam Deck) maintains; the real folders follow.
            (home.join(".steam").join("steam"), Native),
            (home.join(".local/share/Steam"), Native),
            (home.join(".steam").join("root"), Native),
            (home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"), Flatpak),
            (home.join("snap/steam/common/.local/share/Steam"), Snap),
        ],
        (StoreId::Steam, Os::Macos) => vec![(app_support.join("Steam"), AppBundle)],
        (StoreId::Heroic, Os::Linux) => vec![(cfg.join("heroic"), Native), (home.join(".var/app/com.heroicgameslauncher.hgl/config/heroic"), Flatpak)],
        (StoreId::Heroic, Os::Macos) => vec![(app_support.join("heroic"), AppBundle)],
        (StoreId::Lutris, Os::Linux) => vec![
            (home.join(".local/share/lutris"), Native),
            (cfg.join("lutris"), Native),
            (home.join(".var/app/net.lutris.Lutris/data/lutris"), Flatpak),
            (home.join(".var/app/net.lutris.Lutris/config/lutris"), Flatpak),
        ],
        // Same manifest format as %ProgramData%\Epic\EpicGamesLauncher\Data on Windows.
        (StoreId::Epic, Os::Macos) => vec![(app_support.join("Epic/EpicGamesLauncher/Data"), AppBundle)],
        (StoreId::Gog, Os::Macos) => vec![(PathBuf::from("/Users/Shared/GOG.com/Galaxy"), AppBundle)],
        (StoreId::BattleNet, Os::Macos) => vec![(PathBuf::from("/Users/Shared/Battle.net"), AppBundle)],
        // the same files as in %ProgramData%\Riot Games
        (StoreId::Riot, Os::Macos) => vec![(PathBuf::from("/Users/Shared/Riot Games"), AppBundle)],
        _ => Vec::new(),
    }
}

/// What has to exist inside a candidate for it to count (an empty leftover folder does not).
pub fn marker(store: StoreId) -> &'static [&'static str] {
    match store {
        StoreId::Steam => &["steamapps"],
        StoreId::Heroic => &["config.json", "legendaryConfig", "gog_store", "store_cache"],
        StoreId::Lutris => &["games", "pga.db"],
        StoreId::Epic => &["Manifests"],
        StoreId::Gog => &["Storage"],
        StoreId::BattleNet => &["Agent"],
        StoreId::Riot => &["RiotClientInstalls.json", "Metadata"],
        _ => &[],
    }
}

/// Client app bundles / programs that prove the store is installed even before its data folder exists.
pub fn clients(store: StoreId, os: Os, home: &Path) -> Vec<(PathBuf, InstallVariant)> {
    use InstallVariant::*;
    let apps = |name: &str| vec![(PathBuf::from("/Applications").join(name), AppBundle), (home.join("Applications").join(name), AppBundle)];
    // Flatpak writes a small start script for every app, for the whole system or for one user
    let with_flatpak = |native: [&str; 2], id: &str| {
        let mut v: Vec<_> = native.iter().map(|p| (PathBuf::from(p), Native)).collect();
        v.push((home.join(".local/share/flatpak/exports/bin").join(id), Flatpak));
        v.push((PathBuf::from("/var/lib/flatpak/exports/bin").join(id), Flatpak));
        v
    };
    match (store, os) {
        (StoreId::Steam, Os::Macos) => apps("Steam.app"),
        (StoreId::Epic, Os::Macos) => apps("Epic Games Launcher.app"),
        (StoreId::Gog, Os::Macos) => apps("GOG Galaxy.app"),
        (StoreId::BattleNet, Os::Macos) => apps("Battle.net.app"),
        (StoreId::Ea, Os::Macos) => apps("EA app.app"),
        (StoreId::Heroic, Os::Macos) => apps("Heroic.app"),
        (StoreId::Steam, Os::Linux) => vec![(PathBuf::from("/usr/bin/steam"), Native), (PathBuf::from("/usr/games/steam"), Native)],
        (StoreId::Heroic, Os::Linux) => with_flatpak(["/usr/bin/heroic", "/opt/Heroic/heroic"], "com.heroicgameslauncher.hgl"),
        (StoreId::Lutris, Os::Linux) => with_flatpak(["/usr/bin/lutris", "/usr/games/lutris"], "net.lutris.Lutris"),
        _ => Vec::new(),
    }
}

/// The data folder in use: the first candidate with a marker. Two Steams (a distribution package and a Flatpak) may both be there:
/// the one somebody signed in to wins, so everything in Hex talks to the same one.
pub fn data_root(store: StoreId, os: Os, home: &Path, xdg_config: Option<&Path>, exists: impl Fn(&Path) -> bool) -> Option<(PathBuf, InstallVariant)> {
    let marks = marker(store);
    let mut found = candidates(store, os, home, xdg_config);
    found.retain(|(p, _)| marks.is_empty() || marks.iter().any(|m| exists(&p.join(m))));
    let used = |p: &Path| store == StoreId::Steam && exists(&p.join("config").join("loginusers.vdf"));
    let at = found.iter().position(|(p, _)| used(p)).unwrap_or(0);
    (at < found.len()).then(|| found.swap_remove(at))
}

/// The program (and its first arguments) of the Steam whose data folder is `root` on Linux.
pub fn steam_command(root: &Path) -> Vec<std::ffi::OsString> {
    let s = root.to_string_lossy().replace('\\', "/");
    if s.contains("/.var/app/com.valvesoftware.Steam/") {
        return ["flatpak", "run", "com.valvesoftware.Steam"].map(Into::into).to_vec();
    }
    if s.contains("/snap/steam/") {
        return ["snap", "run", "steam"].map(Into::into).to_vec();
    }
    let script = root.join("steam.sh");
    let on_path = std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join("steam").is_file()));
    vec![if !on_path && script.is_file() { script.into_os_string() } else { "steam".into() }]
}

/// Pure decision over an `exists` probe: first candidate with a marker wins; otherwise a client alone counts.
pub fn locate_with(store: StoreId, os: Os, home: &Path, xdg_config: Option<&Path>, exists: impl Fn(&Path) -> bool) -> Option<StoreInstall> {
    let root = data_root(store, os, home, xdg_config, &exists);
    let mut found: Vec<_> = clients(store, os, home).into_iter().filter(|(p, _)| exists(p)).collect();
    // the program that goes with the data folder, when there are two
    let at = root.as_ref().and_then(|(_, v)| found.iter().position(|(_, c)| c == v)).unwrap_or(0);
    let client = (!found.is_empty()).then(|| found.swap_remove(at));
    match (root, client) {
        (Some((root, variant)), client) => Some(StoreInstall { store, root: Some(root), client: client.map(|c| c.0), variant }),
        (None, Some((client, variant))) => Some(StoreInstall { store, root: None, client: Some(client), variant }),
        (None, None) => None,
    }
}

/// [`StoreLocator`] over the file system for Linux / macOS.
pub struct FsLocator {
    pub store: StoreId,
    pub os: Os,
    pub home: PathBuf,
    pub xdg_config: Option<PathBuf>,
}

impl FsLocator {
    pub fn new(store: StoreId, os: Os, home: PathBuf, xdg_config: Option<PathBuf>) -> Self {
        FsLocator { store, os, home, xdg_config }
    }
}

impl StoreLocator for FsLocator {
    fn store(&self) -> StoreId {
        self.store
    }

    fn support(&self) -> Support {
        match (self.store, self.os) {
            (StoreId::Gog, Os::Macos) => Support::Partial("client detected; game list not read yet"),
            (StoreId::BattleNet, Os::Macos) => Support::Partial("written from the client's known files, not tried on a Mac yet"),
            _ => Support::Full,
        }
    }

    fn locate(&self) -> Result<Option<StoreInstall>> {
        Ok(locate_with(self.store, self.os, &self.home, self.xdg_config.as_deref(), |p| p.exists()))
    }

    fn games(&self, problem: &mut dyn FnMut(&str, &str)) -> Result<Vec<ExternalGame>> {
        use crate::error::{Capability, PlatformError, Reason};
        let (root, client) = self.locate()?.map(|i| (i.root, i.client)).unwrap_or_default();
        match self.store {
            StoreId::Heroic => Ok(root.map(|r| heroic::read_library(&r, problem)).unwrap_or_default()),
            StoreId::Lutris => Ok(lutris::installed_games(root.as_deref(), client.as_deref(), problem)),
            // Steam, Epic and Battle.net libraries are read by hex-sources.
            _ => Err(PlatformError::unsupported(Capability::StoreLocator, Reason::NotImplemented)),
        }
    }
}

/// The stores worth probing on an OS (Windows uses `crate::windows::stores`).
pub fn stores_for(os: Os) -> &'static [StoreId] {
    match os {
        Os::Linux => &[StoreId::Steam, StoreId::Heroic, StoreId::Lutris],
        Os::Macos => &[StoreId::Steam, StoreId::Epic, StoreId::Gog, StoreId::BattleNet, StoreId::Heroic],
        Os::Windows => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn probe(set: &[&str]) -> impl Fn(&Path) -> bool {
        let s: HashSet<PathBuf> = set.iter().map(PathBuf::from).collect();
        move |p: &Path| s.iter().any(|x| x.as_path() == p)
    }

    #[test]
    fn a_flatpak_launcher_has_a_program_to_start() {
        let home = Path::new("/home/u");
        let (data, script) = ("/home/u/.var/app/net.lutris.Lutris/data/lutris/pga.db", "/var/lib/flatpak/exports/bin/net.lutris.Lutris");
        let i = locate_with(StoreId::Lutris, Os::Linux, home, None, probe(&[data, script, "/usr/bin/lutris"])).unwrap();
        assert_eq!((i.variant, i.client.as_deref()), (InstallVariant::Flatpak, Some(Path::new(script))));
        let i = locate_with(StoreId::Lutris, Os::Linux, home, None, probe(&["/home/u/.local/share/lutris/pga.db", script, "/usr/bin/lutris"])).unwrap();
        assert_eq!(i.client.as_deref(), Some(Path::new("/usr/bin/lutris")));
    }

    #[test]
    fn steam_on_linux_prefers_the_symlink_then_flatpak() {
        let home = Path::new("/home/u");
        let i = locate_with(StoreId::Steam, Os::Linux, home, None, probe(&["/home/u/.local/share/Steam/steamapps"])).unwrap();
        assert_eq!(i.root.unwrap(), Path::new("/home/u/.local/share/Steam"));
        assert_eq!(i.variant, InstallVariant::Native);
        let i = locate_with(StoreId::Steam, Os::Linux, home, None, probe(&["/home/u/.var/app/com.valvesoftware.Steam/.local/share/Steam/steamapps"])).unwrap();
        assert_eq!(i.variant, InstallVariant::Flatpak);
        // an empty leftover folder without steamapps does not count
        assert!(locate_with(StoreId::Steam, Os::Linux, home, None, probe(&["/home/u/.local/share/Steam"])).is_none());
    }

    #[test]
    fn of_two_steams_the_signed_in_one_is_used() {
        let (home, flat) = (Path::new("/home/u"), "/home/u/.var/app/com.valvesoftware.Steam/.local/share/Steam");
        let (native, flat_apps, users) = ("/home/u/.local/share/Steam/steamapps", format!("{flat}/steamapps"), format!("{flat}/config/loginusers.vdf"));
        let i = locate_with(StoreId::Steam, Os::Linux, home, None, probe(&[native, &flat_apps])).unwrap();
        assert_eq!(i.variant, InstallVariant::Native);
        let i = locate_with(StoreId::Steam, Os::Linux, home, None, probe(&[native, &flat_apps, &users])).unwrap();
        assert_eq!(i.variant, InstallVariant::Flatpak);
        assert_eq!(steam_command(&i.root.unwrap())[0], "flatpak");
        assert_eq!(steam_command(Path::new("/home/u/snap/steam/common/.local/share/Steam"))[0], "snap");
        assert_eq!(steam_command(Path::new("/nowhere/Steam")), ["steam"]);
    }

    #[test]
    fn mac_store_with_only_the_app_bundle_is_installed_without_root() {
        let i = locate_with(StoreId::Epic, Os::Macos, Path::new("/Users/u"), None, probe(&["/Applications/Epic Games Launcher.app"])).unwrap();
        assert!(i.root.is_none());
        assert_eq!(i.client.unwrap(), Path::new("/Applications/Epic Games Launcher.app"));
        let i = locate_with(
            StoreId::Steam,
            Os::Macos,
            Path::new("/Users/u"),
            None,
            probe(&["/Users/u/Library/Application Support/Steam/steamapps", "/Applications/Steam.app"]),
        )
        .unwrap();
        assert_eq!(i.root.unwrap(), Path::new("/Users/u/Library/Application Support/Steam"));
        assert!(i.client.is_some());
    }

    #[test]
    fn heroic_honours_xdg_config_home() {
        let i = locate_with(StoreId::Heroic, Os::Linux, Path::new("/home/u"), Some(Path::new("/cfg")), probe(&["/cfg/heroic/config.json"])).unwrap();
        assert_eq!(i.root.unwrap(), Path::new("/cfg/heroic"));
    }

    #[test]
    fn heroic_epic_and_gog_map_to_existing_sources() {
        let g = ExternalGame {
            store: StoreId::Heroic,
            origin: "epic".into(),
            id: "Fortnite".into(),
            title: "Fortnite".into(),
            install_dir: None,
            platform: Some("windows".into()),
            size_bytes: Some(10),
            playtime_secs: 0,
            last_played: Some(1_700_000_000),
            cover: Some("/home/u/c.jpg".into()),
            launch_uri: "heroic://launch?appName=Fortnite&runner=legendary&gui=false".into(),
        };
        let (s, cmd) = g.to_scanned().unwrap();
        assert_eq!(s.source, Source::Epic);
        assert_eq!(s.native_id, "Fortnite");
        assert_eq!(cmd, LaunchCmd::Uri { uri: g.launch_uri.clone() });
        assert_eq!((s.last_played, s.cover.as_deref()), (Some(1_700_000_000), Some(Path::new("/home/u/c.jpg"))));
        let played = |at| hex_core::Game::merge(s.clone(), &hex_core::UserState { last_played: Some(at), ..Default::default() }).last_played;
        assert_eq!(
            (played(1_700_000_500), played(1_600_000_000)),
            (Some(1_700_000_500), Some(1_700_000_000)),
            "the later start counts, Hex's own or the launcher's"
        );
        let mut amazon = g.clone();
        amazon.origin = "amazon".into();
        assert_eq!(amazon.to_scanned().unwrap().0.source, Source::Heroic);
        let mut side = g.clone();
        side.origin = "sideload".into();
        assert_eq!(side.to_scanned().unwrap().0.source, Source::Heroic);
        let mut lutris = g.clone();
        lutris.store = StoreId::Lutris;
        lutris.origin = "wine".into();
        assert_eq!(lutris.to_scanned().unwrap().0.source, Source::Lutris);
        lutris.origin = "steam".into();
        assert!(lutris.to_scanned().is_none());
        let mut gog_other = g.clone();
        gog_other.origin = "unknown".into();
        assert!(gog_other.to_scanned().is_none());
    }

    #[test]
    fn uri_component_escapes_reserved() {
        assert_eq!(uri_component("a b&c/d"), "a%20b%26c%2Fd");
        assert_eq!(uri_component("Fortnite_1.0-x~"), "Fortnite_1.0-x~");
    }
}
