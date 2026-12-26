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
    /// The call alone: who speaks changes far more often than the rest of the page. None: there is no call.
    Call(Option<Card>),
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
    /// Say that the game hears the pad too: for the first times.
    pub warn: bool,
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
            warn: false,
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
    pub shot: String,
    pub pictures: String,
    pub sound: String,
    pub quit: String,
    /// What left and right do to the volume.
    pub louder: String,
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
    /// In place of `write`, below an invitation that waits to be sent.
    pub to_chat: String,
    /// The microphone or the sound of a call, the other way round.
    pub switch: String,
    pub leave: String,
    /// Which one of how many: `{n}` and `{m}`.
    pub of: String,
    pub wait: String,
    /// The game hears the pad as well.
    pub hears: String,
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

/// What can be done with a line: a friend, the call, or a window beside the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Can {
    Join,
    Invite,
    Write,
    /// The microphone of the call.
    Mic,
    /// What the others say.
    Ear,
    Leave,
    Open,
}

impl Can {
    /// It is done where the person stands: the line itself says what became of it.
    pub fn is_switch(self) -> bool {
        matches!(self, Can::Mic | Can::Ear | Can::Leave)
    }
}

/// One line behind a card.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    pub name: String,
    pub note: String,
    /// A friend's number of the day, or that of a window or a switch: Hex knows what it means.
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
    /// What the person has written about the game.
    Note,
    /// The browser, and windows of Discord and Steam beside the game.
    Beside,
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
    /// Takes a picture of the game.
    Shot,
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

impl Page {
    /// Another card for the call, after the friends. False: nothing is different.
    pub fn call(&mut self, c: Option<Card>) -> bool {
        let at = self.cards.iter().position(|o| o.kind == Kind::Call);
        if at.map(|i| &self.cards[i]) == c.as_ref() {
            return false;
        }
        match (at, c) {
            (Some(i), Some(c)) => self.cards[i] = c,
            (Some(i), None) => _ = self.cards.remove(i),
            (None, Some(c)) => {
                let i = usize::from(self.cards.first().is_some_and(|f| f.kind == Kind::Friends));
                self.cards.insert(i, c);
            }
            (None, None) => {}
        }
        true
    }
}

/// Who waits for the answer to [`Said::Shot`]: no friend has this number.
pub const SHOT: u64 = u64::MAX;

/// From the helper, while the game runs. Its last line is the summary and has no `say`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "say", rename_all = "camelCase")]
pub enum Said {
    /// It is about to open: a fresh page is welcome, and right away.
    Soon,
    Opened,
    /// It has gone: nobody looks any more.
    Closed,
    /// Called over a game that has the screen for itself: nothing could be seen there, so nothing was opened.
    Covered,
    /// Called while something else is in front of the game. Is it a window Hex has put there, the person wants the game back.
    Away,
    Home,
    /// Takes a picture of this screen, which shows the game alone by now. The answer goes to [`SHOT`].
    Shot {
        left: i32,
        top: i32,
        width: u32,
        height: u32,
    },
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
    Open {
        who: u64,
    },
    /// The microphone of the call, what the others say, and the end of it.
    Mic,
    Ear,
    Leave,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_call_comes_changes_and_goes() {
        let card = |kind, head: &str| Card { kind, title: String::new(), head: head.into(), note: String::new(), ran: false, lines: vec![] };
        let heads = |p: &Page| p.cards.iter().map(|c| c.head.clone()).collect::<Vec<_>>();
        let mut p = Page { cards: vec![card(Kind::Friends, "f"), card(Kind::Today, "t")], ..Page::default() };
        assert!(!p.call(None) && p.call(Some(card(Kind::Call, "a"))));
        assert_eq!(heads(&p), ["f", "a", "t"]);
        assert!(!p.call(Some(card(Kind::Call, "a"))) && p.call(Some(card(Kind::Call, "b"))));
        assert!(heads(&p) == ["f", "b", "t"] && p.call(None) && p.cards.len() == 2);
        let mut p = Page { cards: vec![card(Kind::Today, "t")], ..Page::default() };
        assert!(p.call(Some(card(Kind::Call, "a"))) && heads(&p) == ["a", "t"]);
    }
}
