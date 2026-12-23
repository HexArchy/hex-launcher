//! Permissions: what a manifest may ask for, how risky each is, and which one every `hex.*` method needs.

use serde::Serialize;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Permission {
    /// `hex.storage.*`: a small key-value store of its own.
    Storage,
    /// `hex.notify`, `hex.toast`.
    Notifications,
    /// `hex.games.list`: titles of the library, and the game handed to a game action.
    GamesRead,
    /// Contribute a row of tiles to Home.
    HomeSections,
    /// Contribute an item to "Управление игрой".
    GameActions,
    /// Provide games to the library.
    LibrarySource,
    /// Contribute colour themes (CSS variables only).
    Theme,
    /// Let a library source start a program (an .exe path) on this PC. The only permission that reaches outside the sandbox.
    LaunchExe,
    /// `hex.net.fetch` to this exact host (https only), or `*.host`.
    Net(String),
    /// Replace the built-in integration `<id>` (steam, epic, ea ...) while the user has switched the override on. Granted one by one.
    Override(String),
    /// Declarative panels on the game page.
    GamePanels,
    /// Store data sources (prices, deals).
    StoreData,
    /// Metadata / art providers: extra info and pictures for a game (the game is handed over, so it needs `games.read` too).
    Metadata,
    /// Wallpapers (images of the package).
    Wallpapers,
    /// Code that runs right before / after a game starts (with a timeout).
    LaunchHooks,
    /// Commands shown on the addon page.
    Commands,
    /// Scheduled background tasks (rate-limited, at most one run per 15 minutes).
    Background,
    /// When and how much a game was played, and which are favourites (extra fields of `hex.games.*`, needs `games.read` too).
    GamesActivity,
    /// Be told that the library changed.
    EventsLibrary,
    /// Be told that a game started or stopped.
    EventsGames,
    /// Be told how downloads are going.
    EventsDownloads,
    /// Add a store: its games, installs, downloads and launches.
    StoreProvider,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Risk {
    Low,
    Medium,
    High,
}

impl Permission {
    pub fn parse(s: &str) -> Option<Permission> {
        Some(match s {
            "storage" => Permission::Storage,
            "notifications" => Permission::Notifications,
            "games.read" => Permission::GamesRead,
            "home.sections" => Permission::HomeSections,
            "game.actions" => Permission::GameActions,
            "library.source" => Permission::LibrarySource,
            "theme" => Permission::Theme,
            "launch.exe" => Permission::LaunchExe,
            "game.panels" => Permission::GamePanels,
            "store.data" => Permission::StoreData,
            "metadata" => Permission::Metadata,
            "wallpapers" => Permission::Wallpapers,
            "launch.hooks" => Permission::LaunchHooks,
            "commands" => Permission::Commands,
            "background" => Permission::Background,
            "games.activity" => Permission::GamesActivity,
            "events.library" => Permission::EventsLibrary,
            "events.games" => Permission::EventsGames,
            "events.downloads" => Permission::EventsDownloads,
            "store.provider" => Permission::StoreProvider,
            _ if s.starts_with("override:") => {
                let id = &s["override:".len()..];
                if !crate::providers::is_builtin(id) {
                    return None;
                }
                Permission::Override(id.to_string())
            }
            _ => {
                let host = s.strip_prefix("net:")?;
                if !crate::net::valid_host_rule(host) {
                    return None;
                }
                Permission::Net(host.to_ascii_lowercase())
            }
        })
    }

    /// The two that reach outside the addon, starting programs and replacing an integration: never part of an "allow all", each has its own yes.
    pub fn alone(&self) -> bool {
        matches!(self, Permission::LaunchExe | Permission::Override(_))
    }

    pub fn risk(&self) -> Risk {
        match self {
            Permission::LaunchExe | Permission::Override(_) => Risk::High,
            Permission::Net(_)
            | Permission::GamesRead
            | Permission::LaunchHooks
            | Permission::Background
            | Permission::Metadata
            | Permission::GamesActivity
            | Permission::EventsGames
            | Permission::EventsDownloads
            | Permission::StoreProvider => Risk::Medium,
            _ => Risk::Low,
        }
    }

    /// The `apiVersion` a manifest needs to ask for this permission (an older Hex then says "needs a newer Hex Launcher", not "unknown").
    pub fn since(&self) -> u32 {
        match self {
            Permission::GamesActivity | Permission::EventsLibrary | Permission::EventsGames | Permission::EventsDownloads | Permission::StoreProvider => 2,
            _ => 1,
        }
    }

    /// Key the UI translates (`perm.<key>`); `net:` permissions share one key and show the host next to it.
    pub fn key(&self) -> &'static str {
        match self {
            Permission::Storage => "storage",
            Permission::Notifications => "notifications",
            Permission::GamesRead => "games.read",
            Permission::HomeSections => "home.sections",
            Permission::GameActions => "game.actions",
            Permission::LibrarySource => "library.source",
            Permission::Theme => "theme",
            Permission::LaunchExe => "launch.exe",
            Permission::Net(_) => "net",
            Permission::Override(_) => "override",
            Permission::GamePanels => "game.panels",
            Permission::StoreData => "store.data",
            Permission::Metadata => "metadata",
            Permission::Wallpapers => "wallpapers",
            Permission::LaunchHooks => "launch.hooks",
            Permission::Commands => "commands",
            Permission::Background => "background",
            Permission::GamesActivity => "games.activity",
            Permission::EventsLibrary => "events.library",
            Permission::EventsGames => "events.games",
            Permission::EventsDownloads => "events.downloads",
            Permission::StoreProvider => "store.provider",
        }
    }
}

impl fmt::Display for Permission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Permission::Net(h) => write!(f, "net:{h}"),
            Permission::Override(id) => write!(f, "override:{id}"),
            p => f.write_str(p.key()),
        }
    }
}

/// What a method needs before it may run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Need {
    Nothing,
    One(Permission),
    /// Some `net:` permission whose host rule matches the url's host (checked with the url in hand).
    AnyNet,
}

/// The messages an addon may send (`hex.*` calls), with what each needs. `None` = no such method.
pub fn method_need(method: &str) -> Option<Need> {
    Some(match method {
        "storage.get" | "storage.set" | "storage.remove" | "storage.keys" => Need::One(Permission::Storage),
        "notify" | "toast" => Need::One(Permission::Notifications),
        "games.list" | "games.get" => Need::One(Permission::GamesRead),
        "net.fetch" => Need::AnyNet,
        "settings.get" | "log" | "host.info" | "i18n.t" | "permissions.list" | "refresh" => Need::Nothing,
        _ => return None,
    })
}

/// The `apiVersion` a method needs. API 2 added `games.get`, `refresh`, `permissions.*`, `log` and the events.
pub fn method_since(method: &str) -> u32 {
    match method {
        "games.get" | "refresh" | "permissions.list" | "log" => 2,
        _ => 1,
    }
}

/// Every method an addon can call, for the documents and the tests that keep them in step.
pub const METHODS: [&str; 15] = [
    "storage.get",
    "storage.set",
    "storage.remove",
    "storage.keys",
    "notify",
    "toast",
    "games.list",
    "games.get",
    "net.fetch",
    "settings.get",
    "log",
    "host.info",
    "i18n.t",
    "permissions.list",
    "refresh",
];

/// The messages the host sends INTO an addon (the addon registers handlers with `hex.on`). Used to refuse anything else.
pub const HOST_METHODS: [&str; 25] = [
    "home.section",
    "game.action",
    "library.games",
    "tile.activate",
    "provider.library",
    "provider.launch",
    "provider.art",
    "provider.storeData",
    "game.panel",
    "store.data",
    "metadata.get",
    "launch.before",
    "launch.after",
    "command.run",
    "task.run",
    "store.library",
    "store.launch",
    "store.install",
    "store.update",
    "store.uninstall",
    "store.pause",
    "store.resume",
    "store.cancel",
    "store.move",
    "store.downloads",
];

/// What an addon can be told about (`contributes.events`, `hex.events.on`), with the permission each needs.
pub const EVENTS: [(&str, Permission); 4] = [
    ("library.changed", Permission::EventsLibrary),
    ("game.started", Permission::EventsGames),
    ("game.stopped", Permission::EventsGames),
    ("download.changed", Permission::EventsDownloads),
];

pub fn event_need(name: &str) -> Option<Permission> {
    EVENTS.iter().find(|(n, _)| *n == name).map(|(_, p)| p.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_roundtrip() {
        for s in [
            "storage",
            "notifications",
            "games.read",
            "home.sections",
            "game.actions",
            "library.source",
            "theme",
            "launch.exe",
            "net:api.example.com",
            "net:*.example.com",
            "games.activity",
            "events.library",
            "events.games",
            "events.downloads",
            "store.provider",
        ] {
            assert_eq!(Permission::parse(s).unwrap().to_string(), s);
        }
        for s in ["", "fs", "net:", "net:localhost", "net:127.0.0.1", "net:exa mple.com", "net:*", "net:http://a.com", "STORAGE"] {
            assert!(Permission::parse(s).is_none(), "{s}");
        }
        assert_eq!(Permission::parse("net:API.Example.com").unwrap().to_string(), "net:api.example.com");
    }

    #[test]
    fn risks() {
        assert_eq!(Permission::LaunchExe.risk(), Risk::High);
        assert_eq!(Permission::parse("net:a.example.com").unwrap().risk(), Risk::Medium);
        assert_eq!(Permission::Storage.risk(), Risk::Low);
    }

    #[test]
    fn methods() {
        assert_eq!(method_need("storage.get"), Some(Need::One(Permission::Storage)));
        assert_eq!(method_need("net.fetch"), Some(Need::AnyNet));
        assert!(method_need("fs.read").is_none());
        assert!(method_need("__proto__").is_none());
    }
}
