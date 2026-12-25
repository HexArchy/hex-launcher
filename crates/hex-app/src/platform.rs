//! The OS adapter the app talks to: one [`hex_platform::Platform`] for the whole process, plus the `platform_capabilities` command.
//!
//! Everything that differs between Windows, Linux and macOS goes through this value (data root, processes, folders and links,
//! sealing, autostart, system facts). The UI asks `platform_capabilities` once at start and hides what is not usable here.

use hex_platform::{Capability, CapabilityStatus, Os, Platform, Support};
use serde::Serialize;

/// The process-wide platform (built on first use).
pub fn get() -> &'static Platform {
    Platform::shared()
}

/// What the UI needs to know: the OS, one status per capability, and the few app-level features that depend on the OS.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlatformInfo {
    pub os: Os,
    pub capabilities: Vec<CapabilityStatus>,
    pub features: Features,
}

/// App features that are tied to an OS rather than to a capability trait. `true` = usable here.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Features {
    /// Per-game HDR and resolution (`displayControl`).
    pub display: bool,
    /// Controller vibration and light bar through the OS (the browser Gamepad API stays as the fallback).
    pub haptics: bool,
    /// System notifications.
    pub notifications: bool,
    /// The tray icon and "start minimized".
    pub tray: bool,
    /// A Moonlight host to add Hex to (Vibepollo / Apollo / Sunshine).
    pub streaming: bool,
    /// The AI assistants server (a Windows named pipe).
    pub mcp: bool,
    /// Playnite import (a Windows program).
    pub playnite: bool,
    /// WebView2 repair and the antivirus help (the Windows web component).
    pub webview_repair: bool,
    /// Custom games from `.exe` / `.lnk` / `.url` files.
    pub windows_games: bool,
    /// The store accounts sign in through the app's own windows (all OSes).
    pub accounts: bool,
    /// Steam account switching. Not where Steam runs the session (Game Mode) or started Hex: it cannot be closed there.
    pub steam_switch: bool,
    /// Big-screen mode when a controller is connected.
    pub pad_watch: bool,
    /// The system has a page to pair a game pad that Hex can open.
    pub bluetooth: bool,
    /// The system can show a dialog to choose a file or a folder (not in Steam Deck's Game Mode).
    pub dialogs: bool,
    /// Hex on the phone: a page for the home network.
    pub phone: bool,
    /// Hex has a window beside others and may start with the session (not in Steam Deck's Game Mode).
    pub windowed: bool,
    /// A game can have a shortcut on the desktop.
    pub shortcuts: bool,
    /// The system tells how a running game shows its frames.
    pub frames: bool,
    /// Hex may lie over a running game (`overlay/ingame.rs`).
    pub ingame: bool,
}

/// Pure: the answer for a platform value (tests build it from fakes).
pub fn info_for(p: &Platform) -> PlatformInfo {
    let caps = p.capabilities();
    let usable = |c: Capability| caps.iter().any(|s| s.capability == c && s.support.is_usable());
    let windows = p.os() == Os::Windows;
    let features = Features {
        display: usable(Capability::DisplayControl),
        haptics: usable(Capability::Gamepad),
        notifications: usable(Capability::Notifier),
        tray: usable(Capability::Tray) && p.system().tray_ready(),
        streaming: usable(Capability::StreamingHost),
        mcp: windows,
        playnite: windows,
        webview_repair: windows,
        windows_games: windows,
        accounts: usable(Capability::SecretStore),
        steam_switch: !p.steam().is_our_host(),
        pad_watch: p.gamepad().plugged().is_some(),
        bluetooth: usable(Capability::BluetoothPage),
        dialogs: usable(Capability::Dialogs),
        phone: usable(Capability::Lan) && usable(Capability::SecretStore),
        windowed: !hex_platform::host::game_mode(),
        shortcuts: usable(Capability::Shortcuts),
        frames: usable(Capability::Frames),
        ingame: usable(Capability::Overlay) && crate::overlay::ingame::is_usable(),
    };
    let mut caps = caps;
    if windows {
        // hex-sources reads the Windows registry for every store: hex-platform cannot depend on it, so the app vouches for it here
        for c in &mut caps {
            if c.capability == Capability::StoreLocator {
                c.support = Support::Full;
            }
        }
    }
    PlatformInfo { os: p.os(), capabilities: caps, features }
}

#[tauri::command(async)]
pub fn platform_capabilities() -> PlatformInfo {
    info_for(get())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only the owner switches it on (`READY` in `overlay/ingame.rs`); then this test goes.
    #[test]
    fn the_overlay_is_not_offered() {
        assert!(!info_for(get()).features.ingame && !crate::overlay::ingame::is_usable());
    }

    #[test]
    fn this_os_reports_its_features() {
        let i = info_for(get());
        assert_eq!(i.os, get().os());
        assert_eq!(i.capabilities.len(), Capability::ALL.len());
        if cfg!(windows) {
            // everything Windows has today stays on
            assert!(
                i.features.display
                    && i.features.haptics
                    && i.features.notifications
                    && i.features.streaming
                    && i.features.mcp
                    && i.features.playnite
                    && i.features.webview_repair
                    && i.features.steam_switch
                    && i.features.pad_watch
                    && i.features.bluetooth
                    && i.features.tray
            );
        } else {
            assert!(!i.features.mcp && !i.features.playnite && !i.features.webview_repair && !i.features.windows_games);
        }
        let json = serde_json::to_value(&i).unwrap();
        assert!(json["features"]["webviewRepair"].is_boolean() && json["capabilities"].is_array());
    }
}
