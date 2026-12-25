//! What Hex and the helper tell each other, one JSON object in a line. Every sentence comes finished and in the person's language: the
//! helper knows no words of its own.

use hex_frames::Word;
use serde::{Deserialize, Serialize};

/// From Hex. A line of plain numbers besides these names the processes of the game.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "camelCase")]
pub enum Tell {
    /// Comes before the first processes, and again when a setting changes.
    Setup(Box<Setup>),
    /// What the open overlay shows from now on.
    Page(Page),
    /// To [`Said::Join`] and [`Said::Invite`].
    Answer(Answer),
}

/// What became of something that was asked for a friend.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Answer {
    /// The friend it was asked for: an answer that comes too late is no answer to the next question.
    pub who: u64,
    /// Empty: it is done and there is nothing to read, so the overlay goes and the game goes on.
    pub head: String,
    pub note: String,
    /// "Yes" opens the chat with this friend.
    pub write: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Setup {
    /// Read the frames and hand back a summary at the end. Counts only before the first processes.
    pub stats: bool,
    /// The overlay can be opened.
    pub open: bool,
    pub call: Call,
    /// Only with `stats`, and only where the system lets frames be seen.
    pub counter: Option<Corner>,
    pub confirm: Confirm,
    /// The overlay asks for the keyboard while it is open. Which of the two the games bear is for the trial to say; Hex sends `false`.
    pub focus: bool,
    /// The size of text a person has chosen, 1 to 1.25.
    pub text: f32,
    /// 9:47 PM instead of 21:47.
    pub half_day: bool,
    /// Minutes between the clock on the wall and UTC.
    pub offset: i32,
    pub words: Words,
}

impl Default for Setup {
    fn default() -> Setup {
        Setup {
            stats: true,
            open: false,
            call: Call::Both,
            counter: None,
            confirm: Confirm::Auto,
            focus: false,
            text: 1.0,
            half_day: false,
            offset: 0,
            words: Words::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Call {
    /// View and Menu held together.
    #[default]
    Both,
    Middle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Corner {
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// Which button of a pad means "yes", as chosen in Hex.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Confirm {
    /// The right one on a Nintendo pad, the bottom one on every other.
    #[default]
    Auto,
    Bottom,
    Right,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Words {
    /// `{n}` stands for the number.
    pub fps: String,
    pub stutters: String,
    /// Between the whole number and the rest.
    pub comma: String,
    pub smooth: String,
    pub slow: String,
    pub sometimes: String,
    pub often: String,

    pub open: String,
    pub to_game: String,
    pub back: String,
    pub choose: String,
    pub home: String,
    pub chat: String,
    pub pictures: String,
    pub sound: String,
    pub quit: String,
    pub mute: String,
    pub unmute: String,
    /// The number of the volume.
    pub percent: String,
    pub quit_ask: String,
    pub quit_note: String,
    pub quit_stay: String,

    pub join: String,
    pub invite: String,
    pub write: String,
    /// Which one of how many: `{n}` and `{m}`.
    pub of: String,
    pub wait: String,
    /// Nobody has answered.
    pub silent: String,
}

impl Words {
    pub fn ran(&self, w: Word) -> &str {
        match w {
            Word::Smooth => &self.smooth,
            Word::Slow => &self.slow,
            Word::Sometimes => &self.sometimes,
            Word::Often => &self.often,
        }
    }
}

/// What can be done with a friend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Can {
    Join,
    Invite,
    Write,
}

/// One line behind a card.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    pub name: String,
    pub note: String,
    /// A friend's number of the day: Hex knows whom it means.
    pub who: u64,
    pub can: Vec<Can>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Friends,
    Call,
    Trophies,
    Today,
}

/// What has nothing to say is not sent, so it is not there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub kind: Kind,
    pub title: String,
    pub head: String,
    #[serde(default)]
    pub note: String,
    /// The note gives way to a word on how the game runs, as soon as there is one.
    #[serde(default)]
    pub ran: bool,
    /// What "yes" shows. Empty: there is no more to it.
    #[serde(default)]
    pub lines: Vec<Line>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Button {
    Home,
    Chat,
    Pictures,
    Sound,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sound {
    pub percent: u8,
    pub muted: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Page {
    /// The first four are shown.
    pub cards: Vec<Card>,
    pub buttons: Vec<Button>,
    /// Without it the sound button does nothing, so it is not sent either.
    pub sound: Option<Sound>,
}

/// From the helper, while the game runs. Its last line is the summary and has no `say`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "say", rename_all = "camelCase")]
pub enum Said {
    /// It is about to open: a fresh page is welcome, and right away.
    Soon,
    Opened,
    /// Called over a game that has the screen for itself: nothing could be seen there, so nothing was opened.
    Covered,
    Home,
    Chat,
    Pictures,
    /// Asked for and confirmed.
    Quit,
    Volume {
        percent: u8,
    },
    Mute {
        on: bool,
    },
    Join {
        who: u64,
    },
    Invite {
        who: u64,
    },
    Write {
        who: u64,
    },
}
