//! Hex on the phone: a page for the home network and the server behind it. The design, the threats and what is not promised: docs/phone.md.
//!
//! [`Phone`] is the whole server. It knows nothing about Tauri: what Hex shows and does comes through [`Backend`].

pub mod command;
pub mod crypto;
pub mod devices;
mod files;
mod http;
pub mod pairing;
pub mod policy;
pub mod sent;
mod server;
mod session;

pub use command::{Action, Command, Refusal, Reply, Step};
pub use policy::{Field, Ui, Zone};
pub use server::{Limits, Phone, View};

use serde::Serialize;

/// The port Hex asks for first. Kept in `phone.json` afterwards: the browser of the phone knows the page by its address and port.
pub const DEFAULT_PORT: u16 = 47815;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Playing {
    /// Empty for a hidden game: it is said that something runs, not what.
    pub id: String,
    pub title: String,
    /// Not running yet.
    pub starting: bool,
    pub secs: u64,
    pub note: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameCard {
    pub id: String,
    pub title: String,
    pub installed: bool,
    /// Not `installed` only because its drive is not connected to the PC.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub away: bool,
    pub favorite: bool,
    pub minutes: u64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// A page of the web the user chose on the TV ("Guides and maps"). The phone shows it as a link and never opens it by itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Link {
    /// Another number for every link.
    pub n: u64,
    /// What it is, a word the page has a text for.
    pub what: String,
    /// The game.
    pub title: String,
    pub url: String,
}

/// What a child asks a parent. Shown only to a phone that may answer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Question {
    /// Random, another one for every question; the answer has to name it.
    pub n: String,
    /// The child's profile.
    pub who: String,
    /// The game that is wished for; None: more time.
    pub game: Option<String>,
    /// Minutes played today.
    pub used: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Volume {
    pub level: u8,
    pub muted: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct PowerCan {
    pub sleep: bool,
    pub shutdown: bool,
}

/// What the app answers. Every list and every id lookup leaves hidden games out; the server checks who asks and when.
pub trait Backend: Send + Sync {
    fn ui(&self) -> Ui;
    /// "ru" or "en".
    fn lang(&self) -> String;
    /// A game is starting or running.
    fn game_active(&self) -> bool;
    fn playing(&self) -> Vec<Playing>;
    /// (how many fit, the asked part of them)
    fn games(&self, text: &str, installed: bool, from: usize, count: usize) -> (usize, Vec<GameCard>);
    fn game(&self, id: &str) -> Option<GameCard>;
    /// (MIME type, picture)
    fn picture(&self, id: &str, wide: bool) -> Option<(&'static str, Vec<u8>)>;
    /// The "Play next" list, in order.
    fn next(&self) -> Vec<GameCard>;
    fn link(&self) -> Option<Link>;
    fn volume(&self) -> Option<Volume>;
    fn power(&self) -> PowerCan;

    /// `at`: the screen the step was allowed on. It is dropped when another one is open by the time it arrives.
    fn step(&self, step: Step, at: &Ui);
    fn text(&self, field: u64, text: &str, done: bool);
    fn play(&self, id: &str) -> bool;
    /// Changes "Play next". Both ids are games a phone may know of: the server has looked.
    fn place(&self, id: &str, on: bool, before: Option<&str>) -> Result<(), Refusal>;
    /// Writes the note of a game a phone may know of. `Changed` when it is not `was` any more; looked at and written in one go.
    fn set_note(&self, id: &str, was: &str, text: &str) -> Result<(), Refusal>;
    fn set_volume(&self, level: u8) -> bool;
    fn set_muted(&self, muted: bool) -> bool;
    fn run_power(&self, action: Action, with_game: bool) -> bool;

    /// The list of phones or the code changed. `paired`: the name of a phone that has just been let in.
    fn changed(&self, paired: Option<&str>);
    fn now(&self) -> i64;

    /// A child's profile is open: the server answers with nothing but its question, lets no new phone in and writes nothing.
    fn only_questions(&self) -> bool {
        false
    }
    fn question(&self) -> Option<Question> {
        None
    }
    /// False: that question is over, or this is no answer to it.
    fn reply(&self, _n: &str, _a: Reply) -> bool {
        false
    }
}
