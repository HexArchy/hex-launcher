//! Tool arguments. Strict: unknown fields are errors, every string and number has a bound that is also in the JSON schema.
use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Sort {
    Title,
    Playtime,
    LastPlayed,
    Added,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListGames {
    /// Only games installed on this PC.
    pub installed: Option<bool>,
    /// Only favourites.
    pub favorite: Option<bool>,
    /// Launcher: steam, epic, gog, xbox, ea, ubisoft, battlenet, custom ...
    #[schemars(length(max = 24))]
    pub source: Option<String>,
    /// Play status set by the user: playing, done, planned, dropped.
    pub status: Option<Status>,
    /// Name of a user collection.
    #[schemars(length(max = 60))]
    pub collection: Option<String>,
    /// Part of the title (case-insensitive).
    #[schemars(length(max = 80))]
    pub text: Option<String>,
    /// Order of the list (default: title).
    pub sort: Option<Sort>,
    /// How many games to return (default 25).
    #[schemars(range(min = 1, max = 100))]
    pub limit: Option<u32>,
    /// Skip this many games (paging).
    #[schemars(range(max = 100000))]
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Playing,
    Done,
    Planned,
    Dropped,
}
impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Playing => "playing",
            Status::Done => "done",
            Status::Planned => "planned",
            Status::Dropped => "dropped",
        }
    }
}

impl ListGames {
    pub fn check(&self) -> Result<(), String> {
        if let Some(s) = &self.source {
            if s.is_empty() || s.len() > 24 || !s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-') {
                return Err("source: lowercase launcher id, up to 24 characters".into());
            }
        }
        bounded("collection", self.collection.as_deref(), 60)?;
        bounded("text", self.text.as_deref(), 80)?;
        range("limit", self.limit, 1, 100)?;
        range("offset", self.offset, 0, 100_000)
    }
    pub fn limit(&self) -> usize {
        self.limit.unwrap_or(25) as usize
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GameId {
    /// Game id as returned by list_games (for example "steam:1245620").
    #[schemars(length(min = 1, max = 120))]
    pub id: String,
}
impl GameId {
    pub fn check(&self) -> Result<(), String> {
        if self.id.is_empty() || self.id.len() > 120 || self.id.chars().any(|c| c.is_control()) {
            return Err("id: the game id from list_games".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Recent {
    /// How many games (default 10).
    #[schemars(range(min = 1, max = 50))]
    pub limit: Option<u32>,
}
impl Recent {
    pub fn check(&self) -> Result<(), String> {
        range("limit", self.limit, 1, 50)
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NotPlayed {
    /// Not played for at least this many days (never played games always count).
    #[schemars(range(min = 1, max = 3650))]
    pub days: u32,
    /// Only installed games (default true).
    pub installed: Option<bool>,
    /// How many games (default 20).
    #[schemars(range(min = 1, max = 100))]
    pub limit: Option<u32>,
}
impl NotPlayed {
    pub fn check(&self) -> Result<(), String> {
        range("days", Some(self.days), 1, 3650)?;
        range("limit", self.limit, 1, 100)
    }
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StatsArgs {
    /// Calendar year of the by-month breakdown (default: the current year).
    #[schemars(range(min = 2000, max = 2100))]
    pub year: Option<i32>,
    /// Minutes east of UTC for day borders (default 0 = UTC).
    #[schemars(range(min = -840, max = 840))]
    pub tz_offset_min: Option<i32>,
}
impl StatsArgs {
    pub fn check(&self) -> Result<(), String> {
        range("year", self.year, 2000, 2100)?;
        range("tz_offset_min", self.tz_offset_min, -840, 840)
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SearchStore {
    /// What to look for in the store.
    #[schemars(length(min = 1, max = 80))]
    pub term: String,
    /// How many results (default 10).
    #[schemars(range(min = 1, max = 20))]
    pub limit: Option<u32>,
}
impl SearchStore {
    pub fn check(&self) -> Result<(), String> {
        let t = self.term.trim();
        if t.is_empty() || self.term.chars().count() > 80 || self.term.chars().any(|c| c.is_control()) {
            return Err("term: 1 to 80 characters of plain text".into());
        }
        range("limit", self.limit, 1, 20)
    }
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NoArgs {}

fn bounded(name: &str, v: Option<&str>, max: usize) -> Result<(), String> {
    match v {
        Some(s) if s.chars().count() > max || s.chars().any(|c| c.is_control()) => Err(format!("{name}: plain text, up to {max} characters")),
        _ => Ok(()),
    }
}

fn range<T: PartialOrd + std::fmt::Display + Copy>(name: &str, v: Option<T>, min: T, max: T) -> Result<(), String> {
    match v {
        Some(x) if x < min || x > max => Err(format!("{name}: must be between {min} and {max}")),
        _ => Ok(()),
    }
}
