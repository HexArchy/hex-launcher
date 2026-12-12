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

    pub fn risk(&self) -> Risk {
        match self {
            Permission::LaunchExe | Permission::Override(_) => Risk::High,
            Permission::Net(_) | Permission::GamesRead | Permission::LaunchHooks | Permission::Background | Permission::Metadata => Risk::Medium,
            _ => Risk::Low,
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
        "games.list" => Need::One(Permission::GamesRead),
        "net.fetch" => Need::AnyNet,
        "settings.get" | "log" | "host.info" | "i18n.t" => Need::Nothing,
        _ => return None,
    })
}

/// The messages the host sends INTO an addon (the addon registers handlers with `hex.on`). Used to refuse anything else.
pub const HOST_METHODS: [&str; 15] = [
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
];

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
