//! Everything a phone can ask for. This list is the whole of it: an unknown command, an unknown field or a value out of range is refused
//! before anything looks at it.
use serde::{Deserialize, Serialize};

pub const MAX_ID: usize = 200;
/// The longest field of Hex is the text of a bug report.
pub const MAX_TEXT: usize = 2000;
pub const MAX_QUERY: usize = 80;
pub const MAX_PAGE: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    Up,
    Down,
    Left,
    Right,
    Ok,
    Back,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Sleep,
    Shutdown,
}

/// A parent's answer to a child.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reply {
    #[serde(rename = "15")]
    Quarter,
    #[serde(rename = "30")]
    Half,
    #[serde(rename = "game")]
    Game,
    #[serde(rename = "no")]
    No,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "c", rename_all = "lowercase", deny_unknown_fields)]
pub enum Command {
    Wait {
        #[serde(default)]
        rev: Option<u64>,
    },
    Nav {
        d: Step,
    },
    Text {
        field: u64,
        v: String,
        #[serde(default)]
        done: bool,
    },
    Games {
        #[serde(default)]
        q: String,
        #[serde(default)]
        installed: bool,
        #[serde(default)]
        from: usize,
        n: usize,
    },
    Game {
        id: String,
    },
    Cover {
        id: String,
        #[serde(default)]
        wide: bool,
    },
    Play {
        id: String,
    },
    /// The "Play next" list.
    Next {},
    /// Puts a game into it, before the game `before` or last, or takes it off.
    Place {
        id: String,
        on: bool,
        #[serde(default)]
        before: Option<String>,
    },
    Volume {
        v: u8,
    },
    Mute {
        on: bool,
    },
    Power {
        a: Action,
        /// The number of the question this is the yes to.
        #[serde(default)]
        yes: Option<u32>,
    },
    /// A piece of something that was sent to this phone from the PC.
    Sent {
        n: u32,
        #[serde(default)]
        part: u32,
    },
    /// It is not needed any more.
    Got {
        n: u32,
    },
    Leave {},
    Answer {
        n: String,
        a: Reply,
    },
}

/// Why a command was not done. The wire names are texts of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Refusal {
    /// Not a command of the list.
    Bad,
    /// A game is running.
    Game,
    /// Hex is not in front.
    Away,
    /// This screen is not for the phone.
    Closed,
    /// The game or the field is not there (any more).
    Gone,
    /// "Play next" has all the games it takes.
    Full,
    /// Too many commands.
    Slow,
    /// The PC could not do it.
    Failed,
}

impl Command {
    pub fn parse(plain: &[u8]) -> Result<Command, Refusal> {
        let c: Command = serde_json::from_slice(plain).map_err(|_| Refusal::Bad)?;
        let id_ok = |id: &str| !id.is_empty() && id.len() <= MAX_ID && !id.chars().any(char::is_control);
        let ok = match &c {
            Command::Text { v, .. } => v.chars().count() <= MAX_TEXT && !v.chars().any(|c| c.is_control() && c != '\n'),
            Command::Games { q, n, .. } => q.chars().count() <= MAX_QUERY && (1..=MAX_PAGE).contains(n),
            Command::Game { id } | Command::Cover { id, .. } | Command::Play { id } => id_ok(id),
            Command::Place { id, before, .. } => id_ok(id) && before.as_deref().is_none_or(id_ok),
            Command::Volume { v } => *v <= 100,
            Command::Answer { n, .. } => id_ok(n),
            _ => true,
        };
        if ok {
            Ok(c)
        } else {
            Err(Refusal::Bad)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_list_is_understood() {
        assert_eq!(Command::parse(br#"{"c":"nav","d":"up"}   "#), Ok(Command::Nav { d: Step::Up }), "padding is allowed");
        assert_eq!(Command::parse(br#"{"c":"power","a":"sleep"}"#), Ok(Command::Power { a: Action::Sleep, yes: None }));
        let long = format!(r#"{{"c":"text","field":1,"v":"{}"}}"#, "я".repeat(MAX_TEXT + 1));
        for bad in [
            "",
            "[]",
            r#"{"c":"nav","d":"menu"}"#,
            r#"{"c":"nav","d":"up","x":1}"#,
            r#"{"c":"power","a":"restart"}"#,
            r#"{"c":"run","exe":"calc.exe"}"#,
            r#"{"c":"set_settings"}"#,
            r#"{"c":"answer","a":"15"}"#,
            r#"{"c":"answer","n":"x","a":"600"}"#,
            r#"{"c":"answer","n":"x","a":15}"#,
            r#"{"c":"answer","n":"","a":"no"}"#,
            r#"{"c":"volume","v":101}"#,
            r#"{"c":"volume","v":-1}"#,
            r#"{"c":"games","n":61}"#,
            r#"{"c":"games","n":0}"#,
            r#"{"c":"play","id":""}"#,
            r#"{"c":"sent"}"#,
            r#"{"c":"sent","n":-1}"#,
            r#"{"c":"sent","n":1,"path":"C:/a.png"}"#,
            r#"{"c":"place","id":"steam:1"}"#,
            r#"{"c":"place","id":"steam:1","on":true,"before":""}"#,
            r#"{"c":"next","hidden":true}"#,
            "{\"c\":\"play\",\"id\":\"a\\u0000b\"}",
            "{\"c\":\"text\",\"field\":1,\"v\":\"a\\u001b[\"}",
            long.as_str(),
        ] {
            assert_eq!(Command::parse(bad.as_bytes()), Err(Refusal::Bad), "{bad:.60}");
        }
    }
}
