//! Install URIs and official download pages. Data only; the app opens them through the launch service / default browser.
use hex_core::{LaunchCmd, Source};

/// Page that opens in the default browser for "Скачать" (launcher not installed on this PC).
pub fn download_url(s: Source) -> Option<&'static str> {
    Some(match s {
        Source::Steam => "https://store.steampowered.com/about",
        Source::Epic => "https://store.epicgames.com/download",
        Source::Gog => "https://www.gog.com/galaxy",
        Source::Ea => "https://www.ea.com/ea-app",
        Source::Ubisoft => "https://www.ubisoft.com/en-us/ubisoft-connect",
        Source::BattleNet => "https://download.battle.net",
        Source::Riot => "https://playvalorant.com",
        Source::Xbox => "https://www.xbox.com/apps/xbox-app-for-pc",
        Source::Custom
        | Source::Hydra
        | Source::Thirdparty
        | Source::Emulators
        | Source::Heroic
        | Source::Lutris
        | Source::Rockstar
        | Source::Amazon
        | Source::Itch
        | Source::Crossover
        | Source::VkPlay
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

/// Opens the store launcher's install dialog for an owned game. Launchers without a stable install URI return None
/// (the app then opens the launcher itself through the source adapter).
pub fn install_cmd(s: Source, native_id: &str) -> Option<LaunchCmd> {
    let safe = !native_id.is_empty() && native_id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if !safe {
        return None;
    }
    match s {
        Source::Steam if native_id.chars().all(|c| c.is_ascii_digit()) => Some(LaunchCmd::uri(format!("steam://install/{native_id}"))),
        Source::Epic => Some(LaunchCmd::uri(format!("com.epicgames.launcher://apps/{native_id}?action=install"))),
        Source::Gog if native_id.chars().all(|c| c.is_ascii_digit()) => Some(LaunchCmd::uri(format!("goggalaxy://openGameView/{native_id}"))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_uris() {
        assert_eq!(install_cmd(Source::Steam, "578080"), Some(LaunchCmd::uri("steam://install/578080")));
        assert_eq!(install_cmd(Source::Epic, "Sugar"), Some(LaunchCmd::uri("com.epicgames.launcher://apps/Sugar?action=install")));
        assert_eq!(install_cmd(Source::Gog, "1207658930"), Some(LaunchCmd::uri("goggalaxy://openGameView/1207658930")));
        assert_eq!(install_cmd(Source::Ea, "Origin.OFR.50.0002694"), None);
        // ids are never trusted into a URI
        assert_eq!(install_cmd(Source::Steam, "1/../x"), None);
        assert_eq!(install_cmd(Source::Epic, "a&b=c"), None);
        assert_eq!(install_cmd(Source::Steam, "abc"), None);
    }

    #[test]
    fn every_launcher_has_an_official_download_page() {
        for s in Source::ALL.iter().filter(|s| {
            !s.is_small()
                && !matches!(
                    **s,
                    Source::Custom
                        | Source::Hydra
                        | Source::Thirdparty
                        | Source::Emulators
                        | Source::Heroic
                        | Source::Lutris
                        | Source::Rockstar
                        | Source::Amazon
                        | Source::Itch
                        | Source::Crossover
                )
        }) {
            assert!(download_url(*s).unwrap().starts_with("https://"), "{s:?}");
        }
        assert!(download_url(Source::Custom).is_none() && download_url(Source::Hydra).is_none() && download_url(Source::Thirdparty).is_none());
    }
}
