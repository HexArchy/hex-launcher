use serde::{Deserialize, Serialize};

use crate::Source;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum View {
    Home,
    Library,
}

/// Segmented control: Установленные / Все / Избранное.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Segment {
    Installed,
    All,
    Favorites,
}

/// Library sort: Недавние, По имени, Время, Размер.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortKey {
    Recent,
    Name,
    Time,
    Size,
}

/// User-facing settings, persisted by the store, edited through get_settings / set_settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub view: View,
    pub segment: Segment,
    pub sort: SortKey,
    /// Active launcher filter; None = "Все".
    pub launcher: Option<Source>,
    /// Library cover width in CSS px (clamped 120..=360 by `clamped`).
    pub cover_size: u32,
    pub show_hidden: bool,
    pub start_fullscreen: bool,
    pub rescan_on_start: bool,
    pub reduce_motion: bool,
    /// Opt-in: enlarge low-resolution background art with the optional AI upscaler component (needs it installed).
    pub ai_upscale: bool,
    /// The first-run setup wizard has been completed (or skipped). The brief calls it "onboarded": that key is accepted on read.
    #[serde(alias = "onboarded")]
    pub setup_done: bool,
    /// UI language: "auto" (system), "ru" or "en".
    pub language: String,
    /// Download high-resolution art from the Steam image CDN in the background (opt-out in the wizard / settings).
    pub download_art: bool,
    /// Start with Windows (per-user Run key). `set_settings` applies it; reads report the real state.
    pub autostart: bool,
    /// Launchers the user switched off: not scanned, their games are hidden from the library.
    #[serde(rename = "disabledLaunchers", alias = "disabledSources")]
    pub disabled_sources: Vec<Source>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            view: View::Home,
            segment: Segment::Installed,
            sort: SortKey::Recent,
            launcher: None,
            cover_size: 200,
            show_hidden: false,
            start_fullscreen: false,
            rescan_on_start: true,
            reduce_motion: false,
            ai_upscale: false,
            setup_done: false,
            language: "auto".into(),
            download_art: true,
            autostart: false,
            disabled_sources: Vec::new(),
        }
    }
}

impl Settings {
    pub const COVER_MIN: u32 = 120;
    pub const COVER_MAX: u32 = 360;

    /// Returns a copy with out-of-range values fixed.
    pub fn clamped(mut self) -> Self {
        self.cover_size = self.cover_size.clamp(Self::COVER_MIN, Self::COVER_MAX);
        self.disabled_sources.retain(|s| *s != Source::Custom);
        self.disabled_sources.sort_by_key(|s| s.as_str());
        self.disabled_sources.dedup();
        if !matches!(self.language.as_str(), "auto" | "ru" | "en") {
            self.language = "auto".into();
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_partial_json() {
        let s: Settings = serde_json::from_str(r#"{"view":"library","launcher":"steam"}"#).unwrap();
        assert_eq!(s.view, View::Library);
        assert_eq!(s.launcher, Some(Source::Steam));
        assert_eq!(s.cover_size, 200);
        assert_eq!(s.segment, Segment::Installed);
    }

    #[test]
    fn clamp() {
        let s = Settings { cover_size: 9999, ..Default::default() }.clamped();
        assert_eq!(s.cover_size, 360);
        let s = Settings { cover_size: 1, ..Default::default() }.clamped();
        assert_eq!(s.cover_size, 120);
    }

    #[test]
    fn wire_keys() {
        let v = serde_json::to_value(Settings::default()).unwrap();
        for k in ["view", "segment", "sort", "launcher", "coverSize", "showHidden", "startFullscreen", "rescanOnStart", "reduceMotion", "aiUpscale", "setupDone", "language", "downloadArt", "autostart", "disabledLaunchers"] {
            assert!(v.get(k).is_some(), "missing {k}");
        }
    }
}

#[cfg(test)]
mod more_tests {
    use super::*;

    #[test]
    fn onboarded_alias_and_disabled_sources() {
        let s: Settings = serde_json::from_str(r#"{"onboarded":true,"disabledLaunchers":["gog","steam","gog","custom"]}"#).unwrap();
        assert!(s.setup_done);
        let s = s.clamped();
        assert_eq!(s.disabled_sources, vec![Source::Gog, Source::Steam]);
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["setupDone"], true);
        assert!(v.get("onboarded").is_none());
    }
}
