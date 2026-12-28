use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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
    /// Games the user hid.
    Hidden,
}

/// Library sort: Недавние, По имени, Время, Размер, Недавно добавленные.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortKey {
    Recent,
    Name,
    Time,
    Size,
    /// Hex up to 0.4.9 does not know this one: `hex_store::settings_for_disk` keeps it apart.
    Added,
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
    /// Hidden games in the lists: 0.4 and older. Read once, to say that they are in their own tab now, then off.
    pub show_hidden: bool,
    pub start_fullscreen: bool,
    pub rescan_on_start: bool,
    pub reduce_motion: bool,
    /// Opt-in: enlarge low-resolution background art with the optional AI upscaler component (needs it installed).
    pub ai_upscale: bool,
    /// The first-run setup wizard was completed or skipped. Older files call it "onboarded".
    #[serde(alias = "onboarded")]
    pub setup_done: bool,
    /// The optional setup steps (accounts, friends, pictures, window) that the short first run left out: "" = nothing to offer,
    /// "new" = not offered yet, "seen" = the user saw the offer and has not answered it.
    pub setup_offer: String,
    /// UI language: "auto" (system) or a code of [`crate::Lang`].
    pub language: String,
    /// Download high-resolution art from the Steam image CDN in the background (opt-out in the wizard / settings).
    pub download_art: bool,
    /// Also ask Steam, the Microsoft Store and the PlayStation Store for pictures by the names of the games. Works only with `download_art`.
    pub art_by_title: bool,
    /// Start with Windows (per-user Run key). `set_settings` applies it; reads report the real state.
    pub autostart: bool,
    /// Launchers the user switched off: not scanned, their games are hidden from the library.
    #[serde(rename = "disabledLaunchers", alias = "disabledSources")]
    pub disabled_sources: Vec<Source>,
    /// Interface size in percent (UI_SCALE_MIN..=UI_SCALE_MAX); 100 = the design size.
    pub ui_scale: u32,
    /// Text size: one of TEXT_SIZES. "auto" follows the text size set in the OS.
    pub text_size: String,
    /// Higher contrast: "auto" (follows the OS), "on" or "off".
    pub contrast: String,
    /// A voice of the system reads what has the focus (off by default).
    pub read_aloud: bool,
    /// Keep running in the notification area when the window is closed (the tray icon quits for real).
    pub tray: bool,
    /// Start hidden (in the tray when it is on, else minimised).
    pub start_minimized: bool,
    /// Always open in big-screen (full screen) mode.
    pub big_screen: bool,
    /// The display Hex goes full screen on; `None`: the one its window is on. Kept while that display is away.
    pub full_screen_on: Option<DisplayName>,
    /// Games and the windows of stores open on the display Hex is on.
    pub same_screen: bool,
    /// How far everything but pictures stays away from the edges of the screen, in tenths of a percent on every side (TVs that cut the picture).
    pub screen_edges: u32,
    /// Open big-screen mode (fullscreen, Home) when a game pad is plugged in. Off by default.
    pub big_screen_on_pad: bool,
    /// Gamepad vibration for the interface: "off", "soft", "normal" or "strong".
    pub vibration: String,
    /// Quiet sounds of the interface (off by default).
    pub ui_sounds: bool,
    /// Which face button of a pad means "yes": "auto" (the right one on Nintendo pads, the bottom one on every other), "bottom", "right".
    pub pad_confirm: String,
    /// How far a stick has to go before it counts, in percent.
    pub pad_dead_zone: u32,
    /// The pad works as a mouse in a store's window that Hex has brought to the front.
    pub pad_mouse: bool,
    /// How fast the pointer moves then: "slow", "standard" or "fast".
    pub pad_mouse_speed: String,
    /// Its short explanation was shown.
    pub pad_mouse_hint: bool,
    /// DualSense / DualShock 4 light bar and player LED: "keep" (do not touch), "dim" (dim white) or "off".
    pub light_bar: String,
    /// Colour theme: "dark", "graphite" or "black".
    pub theme: String,
    /// Accent of focus rings and switches: one of ACCENTS.
    pub accent: String,
    /// Idle screen (the user's pictures, one at a time) after this many minutes without input: one of IDLE_MINUTES, 0 = off.
    pub idle_screen: u32,
    /// The idle screen also shows the user's own screenshots.
    pub idle_shots: bool,
    /// The idle screen shows the user's favourites of the gallery and nothing else (when there are none: as if this was off).
    pub idle_favs: bool,
    /// Count games that were started elsewhere (their store, a shortcut) while Hex runs. Only games of the library, only on this PC.
    pub notice_outside: bool,
    /// "Download finished" also for updates a store made by itself.
    pub notify_updates: bool,
    /// GOG games start through GOG Galaxy, which then syncs their saves (off by default; Windows with Galaxy).
    pub gog_galaxy: bool,
    /// Custom wallpaper: a file inside `<data>/wallpapers` (absolute path); None = game art only.
    pub wallpaper: Option<String>,
    /// Home rows under the hero (collections, add-on rows): the order the user chose and which ones are on.
    /// Empty = the built-in defaults; ids the UI does not know (a deleted collection) are ignored there.
    pub home_rows: Vec<HomeRowPref>,
    /// Games pinned to the front of Home's tile row, in the user's order. Ids that are not in the library right now are kept.
    pub home_pins: Vec<String>,
    /// Fields from a newer build, kept and written back so switching versions never drops a setting. Not part of the UI contract.
    #[serde(flatten, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_json::Value>,
}

/// One Home row in the user's order: `col:<collection>`, `addon:<id>:<section>` or an id another feature registered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HomeRowPref {
    pub id: String,
    pub on: bool,
}

/// A display of this PC, with its name for the time it is away.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplayName {
    pub id: String,
    pub name: String,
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
            setup_offer: String::new(),
            language: "auto".into(),
            download_art: true,
            art_by_title: true,
            autostart: false,
            disabled_sources: Vec::new(),
            ui_scale: 100,
            text_size: "auto".into(),
            contrast: "auto".into(),
            read_aloud: false,
            tray: false,
            start_minimized: false,
            big_screen: false,
            full_screen_on: None,
            same_screen: true,
            screen_edges: 0,
            big_screen_on_pad: false,
            vibration: "soft".into(),
            ui_sounds: false,
            pad_confirm: "auto".into(),
            pad_dead_zone: 15,
            pad_mouse: true,
            pad_mouse_speed: "standard".into(),
            pad_mouse_hint: false,
            light_bar: "keep".into(),
            theme: "dark".into(),
            accent: "white".into(),
            idle_screen: 0,
            idle_shots: false,
            idle_favs: false,
            notice_outside: true,
            notify_updates: false,
            gog_galaxy: false,
            wallpaper: None,
            home_rows: Vec::new(),
            home_pins: Vec::new(),
            extra: BTreeMap::new(),
        }
    }
}

impl Settings {
    pub const COVER_MIN: u32 = 120;
    pub const COVER_MAX: u32 = 360;
    pub const UI_SCALE_MIN: u32 = 80;
    pub const UI_SCALE_MAX: u32 = 150;
    pub const SCREEN_EDGES_MAX: u32 = 50;
    pub const DEAD_ZONE_MIN: u32 = 5;
    pub const DEAD_ZONE_MAX: u32 = 40;
    pub const TEXT_SIZES: [&'static str; 4] = ["auto", "standard", "large", "largest"];
    pub const IDLE_MINUTES: [u32; 4] = [0, 3, 5, 10];
    pub const HOME_ROWS_MAX: usize = 80;
    pub const HOME_PINS_MAX: usize = 60;
    pub const THEMES: [&'static str; 3] = ["dark", "graphite", "black"];
    pub const ACCENTS: [&'static str; 3] = ["white", "silver", "grey"];

    /// Returns a copy with out-of-range values fixed.
    pub fn clamped(mut self) -> Self {
        self.cover_size = self.cover_size.clamp(Self::COVER_MIN, Self::COVER_MAX);
        self.ui_scale = self.ui_scale.clamp(Self::UI_SCALE_MIN, Self::UI_SCALE_MAX);
        self.screen_edges = self.screen_edges.min(Self::SCREEN_EDGES_MAX);
        if self.full_screen_on.as_ref().is_some_and(|d| d.id.is_empty() || d.id.chars().count() > 400 || d.name.chars().count() > 200) {
            self.full_screen_on = None;
        }
        if !Self::TEXT_SIZES.contains(&self.text_size.as_str()) {
            self.text_size = "auto".into();
        }
        if !matches!(self.setup_offer.as_str(), "" | "new" | "seen") {
            self.setup_offer.clear();
        }
        if !matches!(self.contrast.as_str(), "auto" | "on" | "off") {
            self.contrast = "auto".into();
        }
        self.disabled_sources.retain(|s| *s != Source::Custom);
        self.disabled_sources.sort_by_key(|s| s.as_str());
        self.disabled_sources.dedup();
        if self.language != "auto" && !crate::Lang::ALL.iter().any(|l| l.code() == self.language) {
            self.language = "auto".into();
        }
        if !matches!(self.pad_confirm.as_str(), "auto" | "bottom" | "right") {
            self.pad_confirm = "auto".into();
        }
        if !matches!(self.pad_mouse_speed.as_str(), "slow" | "standard" | "fast") {
            self.pad_mouse_speed = "standard".into();
        }
        self.pad_dead_zone = self.pad_dead_zone.clamp(Self::DEAD_ZONE_MIN, Self::DEAD_ZONE_MAX);
        if !matches!(self.vibration.as_str(), "off" | "soft" | "normal" | "strong") {
            self.vibration = "soft".into();
        }
        if !matches!(self.light_bar.as_str(), "keep" | "dim" | "off") {
            self.light_bar = "keep".into();
        }
        if !Self::THEMES.contains(&self.theme.as_str()) {
            self.theme = "dark".into();
        }
        if !Self::ACCENTS.contains(&self.accent.as_str()) {
            self.accent = "white".into();
        }
        if !Self::IDLE_MINUTES.contains(&self.idle_screen) {
            self.idle_screen = 0;
        }
        if self.wallpaper.as_deref().is_some_and(|w| w.trim().is_empty()) {
            self.wallpaper = None;
        }
        let mut seen = std::collections::HashSet::new();
        self.home_rows.retain(|r| !r.id.trim().is_empty() && r.id.chars().count() <= 120 && seen.insert(r.id.clone()));
        self.home_rows.truncate(Self::HOME_ROWS_MAX);
        let mut seen = std::collections::HashSet::new();
        self.home_pins.retain(|id| !id.trim().is_empty() && id.chars().count() <= 300 && seen.insert(id.clone()));
        self.home_pins.truncate(Self::HOME_PINS_MAX);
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
    fn unknown_fields_of_a_newer_build_survive_a_round_trip() {
        let s: Settings = serde_json::from_str(r#"{"theme":"black","futureThing":{"a":1},"futureFlag":true}"#).unwrap();
        assert_eq!(s.theme, "black");
        let back = serde_json::to_value(&s).unwrap();
        assert_eq!(back["futureThing"]["a"], 1);
        assert_eq!(back["futureFlag"], true);
        assert!(serde_json::to_value(Settings::default()).unwrap().get("extra").is_none(), "no empty stand-in key");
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
        for k in [
            "view",
            "segment",
            "sort",
            "launcher",
            "coverSize",
            "showHidden",
            "startFullscreen",
            "rescanOnStart",
            "reduceMotion",
            "aiUpscale",
            "setupDone",
            "language",
            "downloadArt",
            "artByTitle",
            "autostart",
            "disabledLaunchers",
            "uiScale",
            "textSize",
            "contrast",
            "tray",
            "startMinimized",
            "bigScreen",
            "fullScreenOn",
            "sameScreen",
            "screenEdges",
            "bigScreenOnPad",
            "vibration",
            "uiSounds",
            "padConfirm",
            "padDeadZone",
            "padMouse",
            "padMouseSpeed",
            "padMouseHint",
            "lightBar",
            "theme",
            "accent",
            "idleScreen",
            "idleShots",
            "idleFavs",
            "noticeOutside",
            "gogGalaxy",
        ] {
            assert!(v.get(k).is_some(), "missing {k}");
        }
    }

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

    #[test]
    fn text_size_and_contrast_are_validated() {
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!((old.text_size.as_str(), old.contrast.as_str()), ("auto", "auto"));
        let ok: Settings = serde_json::from_str(r#"{"textSize":"largest","contrast":"on"}"#).unwrap();
        let ok = ok.clamped();
        assert_eq!((ok.text_size.as_str(), ok.contrast.as_str()), ("largest", "on"));
        let bad = Settings { text_size: "huge".into(), contrast: "yes".into(), ..Default::default() }.clamped();
        assert_eq!((bad.text_size.as_str(), bad.contrast.as_str()), ("auto", "auto"));
    }

    #[test]
    fn the_display_and_the_edges() {
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!((old.full_screen_on.clone(), old.screen_edges), (None, 0));
        let ok: Settings = serde_json::from_str(r#"{"fullScreenOn":{"id":"tv","name":"TV"},"screenEdges":35}"#).unwrap();
        let ok = ok.clamped();
        assert_eq!((ok.full_screen_on.unwrap().name.as_str(), ok.screen_edges), ("TV", 35));
        let bad = Settings { full_screen_on: Some(DisplayName::default()), screen_edges: 900, ..Default::default() }.clamped();
        assert_eq!((bad.full_screen_on, bad.screen_edges), (None, Settings::SCREEN_EDGES_MAX));
    }

    #[test]
    fn idle_screen_is_off_until_chosen() {
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!((old.idle_screen, old.idle_shots), (0, false));
        let ok: Settings = serde_json::from_str(r#"{"idleScreen":10,"idleShots":true}"#).unwrap();
        let ok = ok.clamped();
        assert_eq!((ok.idle_screen, ok.idle_shots), (10, true));
        assert_eq!(Settings { idle_screen: 1, ..Default::default() }.clamped().idle_screen, 0);
    }

    #[test]
    fn ui_scale_default_and_clamp() {
        assert_eq!(Settings::default().ui_scale, 100);
        let old: Settings = serde_json::from_str(r#"{"view":"home"}"#).unwrap();
        assert_eq!(old.ui_scale, 100);
        assert_eq!(Settings { ui_scale: 5, ..Default::default() }.clamped().ui_scale, Settings::UI_SCALE_MIN);
        assert_eq!(Settings { ui_scale: 900, ..Default::default() }.clamped().ui_scale, Settings::UI_SCALE_MAX);
        assert_eq!(Settings { ui_scale: 120, ..Default::default() }.clamped().ui_scale, 120);
    }

    #[test]
    fn system_defaults_old_files_and_clamp() {
        let old: Settings = serde_json::from_str(r#"{"view":"home"}"#).unwrap();
        assert!(!old.tray && !old.start_minimized && !old.big_screen);
        assert_eq!((old.theme.as_str(), old.accent.as_str(), old.wallpaper.clone()), ("dark", "white", None));
        let s = Settings { theme: "neon".into(), accent: "pink".into(), wallpaper: Some("  ".into()), ..Default::default() }.clamped();
        assert_eq!((s.theme.as_str(), s.accent.as_str(), s.wallpaper), ("dark", "white", None));
        let s = Settings { theme: "black".into(), accent: "grey".into(), ..Default::default() }.clamped();
        assert_eq!((s.theme.as_str(), s.accent.as_str()), ("black", "grey"));
    }

    #[test]
    fn home_rows_default_clamp_and_wire() {
        assert!(Settings::default().home_rows.is_empty());
        let old: Settings = serde_json::from_str(r#"{"view":"home"}"#).unwrap();
        assert!(old.home_rows.is_empty(), "settings files from before the Home rows still load");
        let s: Settings = serde_json::from_str(
            r#"{"homeRows":[{"id":"favorites","on":false},{"id":"favorites","on":true},{"id":" ","on":true},{"id":"col:Coop","on":true}]}"#,
        )
        .unwrap();
        let s = s.clamped();
        assert_eq!(s.home_rows, vec![HomeRowPref { id: "favorites".into(), on: false }, HomeRowPref { id: "col:Coop".into(), on: true }]);
        assert!(serde_json::to_value(&s).unwrap().get("homeRows").is_some());
    }

    #[test]
    fn home_pins_load_clamp_and_survive_an_unknown_row() {
        let old: Settings = serde_json::from_str(r#"{"homeRows":[{"id":"continue","on":true}]}"#).unwrap();
        assert!(old.home_pins.is_empty(), "settings files from before pinned games still load");
        let s: Settings = serde_json::from_str(r#"{"homePins":["steam:1","epic:x"," ","steam:1"],"homeRows":[{"id":"future:row","on":true}]}"#).unwrap();
        let s = s.clamped();
        assert_eq!(s.home_pins, ["steam:1", "epic:x"]);
        assert_eq!(s.home_rows[0].id, "future:row", "a row of a newer version is not dropped");
        assert_eq!(serde_json::to_value(&s).unwrap()["homePins"][1], "epic:x");
    }

    #[test]
    fn pad_settings_are_validated() {
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!((old.pad_confirm.as_str(), old.pad_dead_zone, old.pad_mouse, old.pad_mouse_hint), ("auto", 15, true, false));
        let s: Settings = serde_json::from_str(r#"{"padConfirm":"left","padDeadZone":90,"padMouseSpeed":"warp"}"#).unwrap();
        let s = s.clamped();
        assert_eq!((s.pad_confirm.as_str(), s.pad_dead_zone, s.pad_mouse_speed.as_str()), ("auto", 40, "standard"));
        assert_eq!(Settings { pad_confirm: "right".into(), pad_dead_zone: 0, ..Default::default() }.clamped().pad_dead_zone, 5);
    }

    #[test]
    fn vibration_defaults_and_clamp() {
        let s = Settings::default();
        assert_eq!((s.vibration.as_str(), s.light_bar.as_str()), ("soft", "keep"));
        let old: Settings = serde_json::from_str(r#"{"view":"home"}"#).unwrap();
        assert_eq!(old.vibration, "soft");
        let bad = Settings { vibration: "loud".into(), light_bar: "red".into(), ..Default::default() }.clamped();
        assert_eq!((bad.vibration.as_str(), bad.light_bar.as_str()), ("soft", "keep"));
        assert_eq!(Settings { vibration: "off".into(), ..Default::default() }.clamped().vibration, "off");
    }
}
