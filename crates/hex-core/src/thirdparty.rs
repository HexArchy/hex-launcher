//! "Launcher groups": one game family played through several third-party launchers (Minecraft: the official launcher, TLauncher,
//! Prism, ...). The detection lives in `hex-sources::thirdparty`; these are the types the UI and the library share.
//!
//! A group becomes ONE library game (`thirdparty:<group id>`, titled with the group name). Starting it runs the launcher the
//! user picked last, or the only one found.

use serde::{Deserialize, Serialize};

/// One launcher found on this PC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupLauncher {
    /// Stable id inside its group (`prism`, `tlauncher`).
    pub id: String,
    pub name: String,
    /// Found, but it is a `.jar` and no Java is installed: shown as "requires Java", cannot be started.
    #[serde(default)]
    pub needs_java: bool,
}

/// A family of games with the launchers found for it. Never contains an empty group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherGroup {
    /// Stable id (`minecraft`); also the native id of the library game.
    pub id: String,
    /// Display name (`Minecraft`).
    pub name: String,
    pub launchers: Vec<GroupLauncher>,
    /// The launcher that starts when the tile is played: the remembered choice, else the first found. Always one of `launchers`.
    pub current: String,
    /// The user picked `current` himself (shown as "last used", and the picker is skipped).
    pub chosen: bool,
}
