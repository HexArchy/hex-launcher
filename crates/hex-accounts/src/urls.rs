//! Install URIs. Data only; the app opens them through the launch service / default browser.
use hex_core::{LaunchCmd, Source};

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
}
