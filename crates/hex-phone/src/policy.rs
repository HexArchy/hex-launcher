//! Where the phone may steer. The page of Hex says which screen is open, the decision is made here. Lists of what is allowed: a screen nobody
//! has thought about is closed.
use crate::command::{Refusal, Step};
use serde::{Deserialize, Serialize};

/// The text field that has the focus in Hex.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Field {
    /// Another number for every focus: a text typed for one field never lands in the next.
    pub id: u64,
    pub label: String,
    pub value: String,
    pub max: u32,
    pub lines: bool,
}

/// What Hex's own page reports (`phone_report`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Ui {
    /// The window is in front of the others.
    pub front: bool,
    pub screen: String,
    /// The full-screen page over it ("" = none).
    pub overlay: String,
    /// The small thing on top of both: a menu, a question... ("" = none).
    pub layer: String,
    /// A hidden game, or the list of hidden games, is what the focus is on.
    pub hidden: bool,
    pub field: Option<Field>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Zone {
    /// Every step.
    Open,
    /// Only Back, and text into a field without seeing it.
    Closed,
    /// Hex is not in front.
    Away,
    /// A game is starting or running.
    Game,
}

const SCREENS: [&str; 5] = ["home", "library", "page", "store", "storepage"];
const OVERLAYS: [&str; 7] = ["", "search", "stats", "trophies", "gametro", "whatplay", "patchnotes"];
/// The question for a line of text is as open as the screen it came from; "review", a text to agree to, is not in the list on purpose. Filters only change what a list shows.
const LAYERS: [&str; 4] = ["", "ask", "keys", "filters"];
/// Not even Back: these ask for a decision, and Back is one.
const DECISIONS: [&str; 3] = ["prompt", "update", "stage"];

pub fn zone(ui: &Ui, game: bool) -> Zone {
    if game {
        Zone::Game
    } else if !ui.front {
        Zone::Away
    } else if !ui.hidden && SCREENS.contains(&ui.screen.as_str()) && OVERLAYS.contains(&ui.overlay.as_str()) && LAYERS.contains(&ui.layer.as_str()) {
        Zone::Open
    } else {
        Zone::Closed
    }
}

pub fn may_step(ui: &Ui, game: bool, step: Step) -> Result<(), Refusal> {
    match zone(ui, game) {
        Zone::Open => Ok(()),
        Zone::Closed if step == Step::Back && !DECISIONS.contains(&ui.layer.as_str()) => Ok(()),
        Zone::Closed => Err(Refusal::Closed),
        Zone::Away => Err(Refusal::Away),
        Zone::Game => Err(Refusal::Game),
    }
}

/// `Ok(true)`: the text may also be confirmed.
pub fn may_type(ui: &Ui, game: bool, field: u64) -> Result<bool, Refusal> {
    let z = zone(ui, game);
    match z {
        Zone::Away => Err(Refusal::Away),
        Zone::Game => Err(Refusal::Game),
        _ if ui.field.as_ref().is_none_or(|f| f.id != field) => Err(Refusal::Gone),
        _ => Ok(z == Zone::Open),
    }
}

/// The field as the phone gets it: on a closed screen without its content, which may be a key or a name of an account.
pub fn shown_field(ui: &Ui, game: bool) -> Option<Field> {
    let f = ui.field.clone()?;
    match zone(ui, game) {
        Zone::Open => Some(f),
        Zone::Closed => Some(Field { value: String::new(), ..f }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ui(screen: &str, overlay: &str, layer: &str) -> Ui {
        Ui {
            front: true,
            screen: screen.into(),
            overlay: overlay.into(),
            layer: layer.into(),
            field: Some(Field { id: 7, value: "secret".into(), ..Field::default() }),
            ..Ui::default()
        }
    }

    #[test]
    fn screens_are_closed_unless_listed() {
        for (s, o, l) in [("home", "", ""), ("library", "", "filters"), ("page", "", ""), ("home", "search", "keys"), ("store", "", "ask")] {
            assert_eq!(zone(&ui(s, o, l), false), Zone::Open, "{s} {o} {l}");
        }
        for (s, o, l) in [
            ("home", "settings", ""),
            ("home", "wizard", ""),
            ("page", "manage", ""),
            ("home", "", "menu"),
            ("home", "friends", ""),
            ("home", "somethingnew", ""),
            ("new", "", ""),
            ("home", "", "couch"),
            ("home", "settings", "ask"),
            ("home", "", "review"),
        ] {
            let u = ui(s, o, l);
            assert_eq!(zone(&u, false), Zone::Closed, "{s} {o} {l}");
            assert_eq!(may_step(&u, false, Step::Ok), Err(Refusal::Closed));
            assert_eq!(may_step(&u, false, Step::Back), Ok(()));
            assert_eq!(may_type(&u, false, 7), Ok(false), "typed, not confirmed");
            assert_eq!(shown_field(&u, false).unwrap().value, "");
        }
        for l in DECISIONS {
            assert_eq!(may_step(&ui("home", "", l), false, Step::Back), Err(Refusal::Closed), "{l}");
        }
        assert_eq!(zone(&Ui { hidden: true, ..ui("page", "", "") }, false), Zone::Closed);
    }

    #[test]
    fn a_game_or_another_window_in_front_ends_steering() {
        let u = ui("home", "", "");
        for s in [Step::Up, Step::Ok, Step::Back] {
            assert_eq!(may_step(&u, true, s), Err(Refusal::Game));
            assert_eq!(may_step(&Ui { front: false, ..u.clone() }, false, s), Err(Refusal::Away));
        }
        assert_eq!(may_type(&u, true, 7), Err(Refusal::Game));
        assert_eq!(may_type(&u, false, 8), Err(Refusal::Gone), "the focus moved on");
        assert_eq!(may_type(&u, false, 7), Ok(true));
        assert!(shown_field(&u, true).is_none());
        assert_eq!(zone(&Ui::default(), false), Zone::Away, "nothing reported yet");
    }
}
