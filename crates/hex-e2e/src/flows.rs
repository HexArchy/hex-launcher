//! tests/e2e/flows.toml: which screens and flows to run.
use serde::Deserialize;

fn yes() -> bool {
    true
}

#[derive(Deserialize, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct Flows {
    #[serde(default)]
    pub defaults: Defaults,
    /// Findings that are intended (a carousel that peeks out of its row, a fixed-width title with an ellipsis ...).
    #[serde(default)]
    pub allow: Vec<Allow>,
    #[serde(default)]
    pub screen: Vec<Screen>,
    #[serde(default)]
    pub flow: Vec<Flow>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Defaults {
    /// UI languages every screen is run in
    #[serde(default = "d_langs")]
    pub langs: Vec<String>,
    /// hash flags: "" mouse, "&kbd" keyboard, "&pad" gamepad
    #[serde(default = "d_variants")]
    pub variants: Vec<String>,
    /// wait after the route is loaded (ms)
    #[serde(default = "d_settle")]
    pub settle_ms: u64,
    /// percent of 8x8 blocks that may differ from the baseline
    #[serde(default = "d_threshold")]
    pub visual_threshold: f64,
    /// layout snapshot: rects may move this many px
    #[serde(default = "d_tol")]
    pub layout_tolerance_px: f64,
    /// layout snapshot: how many elements may differ
    #[serde(default)]
    pub layout_max_changed: usize,
    /// CSS selector list of what the app uses to mark the focused element (besides DOM focus); default is built into the harness
    pub focus_markers: Option<String>,
    /// arrow keys pressed in the focus walk
    #[serde(default = "d_walk")]
    pub walk: Vec<String>,
}

fn d_langs() -> Vec<String> {
    vec!["ru".into()]
}
fn d_variants() -> Vec<String> {
    vec![String::new()]
}
fn d_settle() -> u64 {
    700
}
fn d_threshold() -> f64 {
    0.1
}
fn d_tol() -> f64 {
    2.0
}
fn d_walk() -> Vec<String> {
    ["ArrowRight", "ArrowRight", "ArrowDown", "ArrowLeft", "ArrowUp", "ArrowDown", "ArrowDown", "ArrowUp", "ArrowUp", "ArrowLeft"]
        .iter()
        .map(ToString::to_string)
        .collect()
}

impl Default for Defaults {
    fn default() -> Self {
        Defaults {
            langs: d_langs(),
            variants: d_variants(),
            settle_ms: d_settle(),
            visual_threshold: d_threshold(),
            layout_tolerance_px: d_tol(),
            layout_max_changed: 0,
            focus_markers: None,
            walk: d_walk(),
        }
    }
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Allow {
    /// clip | text | ellipsis | textsize | i18n | focus | *
    pub check: String,
    /// CSS selector; the element itself or an ancestor must match
    pub selector: String,
    /// screen name this applies to (default: all)
    pub screen: Option<String>,
    #[allow(dead_code)] // documentation for the reader of flows.toml
    pub why: String,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Screen {
    pub name: String,
    /// hash route without '#', see ui/js/hashstate.js
    pub route: String,
    pub variants: Option<Vec<String>>,
    pub langs: Option<Vec<String>>,
    /// selector that must be visible before the checks start
    pub wait_for: Option<String>,
    /// Back (Esc / B) must return here: "home" (screen home, nothing open) or "menu" (Home: Esc opens the exit dialog, Esc closes it again)
    pub back: Option<String>,
    /// checks to skip: clip text ellipsis textsize i18n focus walk back console
    #[serde(default)]
    pub skip: Vec<String>,
    /// screenshot + layout compared to the baseline (off for screens that show live network data)
    #[serde(default = "yes")]
    pub visual: bool,
    pub walk: Option<Vec<String>>,
    pub settle_ms: Option<u64>,
    /// reachability graph search in the "&kbd" (keyboard) and "&pad" (gamepad) variants; `skip = ["reach"]` turns it off for a screen,
    /// "wheel" / "stick" / "reachback" skip the mouse-wheel, right-stick and Back-closes-the-overlay probes
    #[serde(default = "yes")]
    pub reach: bool,
}

#[derive(Deserialize, Debug, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// key press: "ArrowDown", "Enter", "Escape", "ctrl+k" (pad variants press the matching gamepad button)
    pub key: Option<String>,
    /// wait until this selector is visible
    pub wait: Option<String>,
    /// wait until this selector is gone / hidden
    pub gone: Option<String>,
    pub sleep: Option<u64>,
    /// screenshot + layout under this name (compared to the baseline)
    pub shot: Option<String>,
    /// run the checks on the current state
    pub check: Option<bool>,
    /// the selector must be visible right now
    pub expect: Option<String>,
    /// the app's current screen (app[data-screen]) must be this
    pub screen: Option<String>,
    /// click the first visible match of this selector
    pub click: Option<String>,
    /// the focused element must match this selector
    pub focused: Option<String>,
    /// reachability search of the layer that is open now (keyboard, or the gamepad in "&pad" variants)
    pub reach: Option<bool>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Flow {
    pub name: String,
    pub route: String,
    pub variants: Option<Vec<String>>,
    pub langs: Option<Vec<String>>,
    #[serde(default)]
    pub skip: Vec<String>,
    pub steps: Vec<Step>,
}

pub fn parse(text: &str) -> Result<Flows, String> {
    let f: Flows = toml::from_str(text).map_err(|e| e.to_string())?;
    let mut seen = std::collections::HashSet::new();
    for n in f.screen.iter().map(|s| &s.name).chain(f.flow.iter().map(|s| &s.name)) {
        if !seen.insert(n.clone()) {
            return Err(format!("duplicate name '{n}'"));
        }
    }
    Ok(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_flows_file_parses() {
        let f = parse(include_str!("../../../tests/e2e/flows.toml")).unwrap();
        assert!(!f.screen.is_empty() && !f.flow.is_empty());
    }

    #[test]
    fn unknown_keys_and_duplicate_names_are_rejected() {
        assert!(parse("[[screen]]\nname='a'\nroute='home'\nbogus=1").is_err());
        assert!(parse("[[screen]]\nname='a'\nroute='x'\n[[screen]]\nname='a'\nroute='y'").is_err());
        let f = parse("[[screen]]\nname='a'\nroute='home/0'").unwrap();
        assert!(f.screen[0].visual && f.defaults.langs == ["ru"]);
    }
}
