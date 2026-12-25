use crate::{HeroArt, Source};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::path::PathBuf;

/// Play statuses a user can set (wire values).
pub const STATUSES: [&str; 4] = ["playing", "done", "planned", "dropped"];

/// Highest rating a user can give a game (whole steps from 1).
pub const RATING_MAX: u8 = 5;
/// Longest private note, in characters.
pub const NOTE_MAX: usize = 1000;
/// Marked trophies of one game.
pub const TROPHY_PINS_MAX: usize = 5;
/// Games the "Play next" list takes. Two PCs that sync may bring more together; nothing is dropped then.
pub const PLAY_NEXT_MAX: usize = 10;
/// Places in that list stay within what a JavaScript number holds.
pub const PLAY_NEXT_LIMIT: i64 = 1 << 52;

/// A rating this build can not show counts as none: one odd value must not make the whole library unreadable.
fn lenient_rating<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u8>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_u64().and_then(|n| u8::try_from(n).ok()).filter(|n| (1..=RATING_MAX).contains(n)))
}
fn lenient_note<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_str().filter(|s| !s.trim().is_empty()).map(str::to_string))
}

/// Trophies the user marked: at most [`TROPHY_PINS_MAX`] ids, whatever a file or another PC says.
fn lenient_pins<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    let mut out: Vec<String> = Vec::new();
    for id in v.as_array().into_iter().flatten().filter_map(|x| x.as_str()).filter(|x| trophy_id_ok(x)) {
        if out.len() < TROPHY_PINS_MAX && !out.iter().any(|o| o == id) {
            out.push(id.to_string());
        }
    }
    Ok(out)
}

/// The id of a trophy, as its source gives it (a Steam api name, a number).
pub fn trophy_id_ok(id: &str) -> bool {
    !id.is_empty() && id.len() <= 300 && !id.chars().any(char::is_control)
}

fn lenient_place<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_i64().filter(|n| *n != 0 && (-PLAY_NEXT_LIMIT..PLAY_NEXT_LIMIT).contains(n)))
}

/// Stable id string, `"<source>:<native id>"`.
pub type GameId = String;

/// What a source adapter reports about one game. No user state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedGame {
    pub source: Source,
    /// Launcher-native id (Steam appid, Epic AppName, ...). Final id = `source.make_id(native_id)`.
    pub native_id: String,
    pub title: String,
    pub installed: bool,
    /// Since when (unix s) the drive of this installed game is not connected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub away: Option<i64>,
    #[serde(default)]
    pub install_dir: Option<PathBuf>,
    #[serde(default)]
    pub size_bytes: Option<u64>,
    /// Playtime the launcher itself reports; 0 = it reports none (see [`Hours`]).
    #[serde(default)]
    pub playtime_secs: u64,
    /// Unix seconds.
    #[serde(default)]
    pub last_played: Option<i64>,
    /// Absolute paths of local images (never URLs).
    #[serde(default)]
    pub cover: Option<PathBuf>,
    #[serde(default)]
    pub hero: Option<PathBuf>,
    #[serde(default)]
    pub logo: Option<PathBuf>,
    #[serde(default)]
    pub icon: Option<PathBuf>,
    /// Executable file name or relative path inside install_dir that identifies the running game.
    #[serde(default)]
    pub exe_hint: Option<String>,
    /// Console of an emulated game, as shown (`PlayStation 2`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    /// What an emulated game consists of on the disk: files (all discs), or its folder.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<PathBuf>,
    /// The emulator that starts it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner: Option<PathBuf>,
    /// The account plays it through its Steam family, somebody else there bought it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub family: bool,
}

impl ScannedGame {
    pub fn new(source: Source, native_id: impl Into<String>, title: impl Into<String>, installed: bool) -> Self {
        ScannedGame {
            source,
            native_id: native_id.into(),
            title: title.into(),
            installed,
            away: None,
            install_dir: None,
            size_bytes: None,
            playtime_secs: 0,
            last_played: None,
            cover: None,
            hero: None,
            logo: None,
            icon: None,
            exe_hint: None,
            system: None,
            files: Vec::new(),
            runner: None,
            family: false,
        }
    }

    pub fn id(&self) -> GameId {
        self.source.make_id(&self.native_id)
    }
}

/// One played session recorded by the launch service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub start: i64,
    pub secs: u64,
}

/// Everything the user (or tracking) owns about a game. Survives rescans.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserState {
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub hidden: bool,
    /// Play status: one of `STATUSES` (None = not set).
    #[serde(default)]
    pub status: Option<String>,
    /// Names of the user collections this game is in.
    #[serde(default)]
    pub collections: Vec<String>,
    /// The user's own rating, 1..=[`RATING_MAX`] (None = not rated).
    #[serde(default, deserialize_with = "lenient_rating", skip_serializing_if = "Option::is_none")]
    pub rating: Option<u8>,
    /// The user's private note, plain text. It is on purpose not part of [`Game`]: assistants and add-ons are answered from that.
    #[serde(default, deserialize_with = "lenient_note", skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// In the "Play next" list, and where: smaller comes first, never 0. A place of its own per game (not one saved list), so two PCs
    /// that reorder at the same time merge game by game.
    #[serde(default, deserialize_with = "lenient_place", skip_serializing_if = "Option::is_none")]
    pub play_next: Option<i64>,
    /// Trophies the user marked in this game, in that order. Not part of [`Game`]: only the trophy screens ask.
    #[serde(default, deserialize_with = "lenient_pins", skip_serializing_if = "Vec::is_empty")]
    pub trophy_pins: Vec<String>,
    /// Playtime tracked by Hex Launcher itself (sum of sessions plus imported).
    #[serde(default)]
    pub playtime_secs: u64,
    #[serde(default)]
    pub last_played: Option<i64>,
    #[serde(default)]
    pub sessions: Vec<Session>,
    /// Fields of a newer build, kept and written back (see `Settings::extra`).
    #[serde(flatten, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub extra: std::collections::BTreeMap<String, serde_json::Value>,
}

/// Before a session's start in [`UserState::extra`]: seconds the player took off it.
const CUT: &str = "cut:";
/// A log this long may have merged a day into one entry, or dropped old ones whose time stays in the total.
const MAYBE_COMPACTED: usize = 1000;

/// Corrections of the play log. A session keeps its recorded length and the correction stands beside it: it can be taken back, it can
/// never make a session longer, and the merge rules of sync and backup (sessions only add up) need no exception. Each one is a field of
/// its own, so two PCs merge them one by one, and a version of Hex that does not know them carries them along.
impl UserState {
    /// Start of the session and the seconds taken off it.
    pub fn cuts(&self) -> impl Iterator<Item = (i64, u64)> + '_ {
        self.extra.range(CUT.to_string()..).map_while(|(k, v)| Some((k.strip_prefix(CUT)?, v))).filter_map(|(k, v)| Some((k.parse().ok()?, v.as_u64()?)))
    }

    /// 0: the session is again as long as it was.
    pub fn set_cut(&mut self, start: i64, secs: u64) {
        let key = format!("{CUT}{start}");
        if secs == 0 {
            self.extra.remove(&key);
        } else {
            self.extra.insert(key, secs.into());
        }
    }

    /// The state with the corrections worked in: what everything that shows or adds up play time reads.
    pub fn corrected(&self) -> Cow<'_, UserState> {
        const DAY: i64 = 86_400;
        if self.cuts().next().is_none() {
            return Cow::Borrowed(self);
        }
        let mut u = self.clone();
        for (start, secs) in self.cuts() {
            // the entry a long log merged this session into stands at the start of the first one of that (UTC) day
            let day = start.div_euclid(DAY);
            let mut same: Vec<&mut Session> = u.sessions.iter_mut().filter(|s| s.start.div_euclid(DAY) == day).collect();
            same.sort_by_key(|s| s.start);
            let Some(at) = same.iter().rposition(|s| s.start <= start) else {
                if self.sessions.len() >= MAYBE_COMPACTED {
                    u.playtime_secs = u.playtime_secs.saturating_sub(secs);
                }
                continue;
            };
            // merged there, separate here: what the first one cannot give comes from the others of the day
            let mut left = secs;
            for s in &mut same[at..] {
                let n = left.min(s.secs);
                s.secs -= n;
                left -= n;
            }
            u.playtime_secs = u.playtime_secs.saturating_sub(secs - left);
        }
        u.sessions.retain(|s| s.secs > 0);
        // the last session is gone: the one before it was the last
        let newest = |v: &[Session]| v.iter().map(|s| s.start).max();
        if self.last_played.is_some() && self.last_played == newest(&self.sessions) {
            u.last_played = newest(&u.sessions);
        }
        Cow::Owned(u)
    }
}

/// Who counted the play time a game shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlayedFrom {
    /// The game's own launcher or store account.
    Store,
    /// Taken over from Playnite, with what Hex saw since.
    Playnite,
    #[default]
    Hex,
}

/// The counts behind [`Game::playtime_secs`]. Counts of different clients are never added together: Steam also counts while
/// the EA app it opened is running.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Hours {
    /// What the launcher or the store account says.
    pub store: u64,
    /// The counter in [`UserState`]: Hex's sessions, on top of an imported number if there was one.
    pub counter: u64,
    /// The recorded sessions of Hex alone.
    pub sessions: u64,
    pub imported: bool,
}

impl Hours {
    /// The number to show and whose it is: the larger one. The store's normally is; Hex's is while the store lags behind or is offline.
    pub fn shown(self) -> (u64, PlayedFrom) {
        let own = self.counter.max(self.sessions);
        if self.store > 0 && self.store >= own {
            (self.store, PlayedFrom::Store)
        } else if self.imported && self.counter > self.sessions {
            (own, PlayedFrom::Playnite)
        } else {
            (own, PlayedFrom::Hex)
        }
    }
}

/// One copy behind a tile that has several (see [`Game::copies`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyRef {
    pub id: GameId,
    pub source: Source,
    pub installed: bool,
    /// See [`Game::away`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub away: bool,
}

/// The merged game record sent to the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub id: GameId,
    pub source: Source,
    pub title: String,
    pub installed: bool,
    /// Installed OR bought on a signed-in account (see "Accounts" in docs/ARCHITECTURE.md). Always true when `installed`.
    #[serde(default)]
    pub owned: bool,
    /// Played through the Steam family, and no copy of it is bought: `owned` then only says that it is installed. Left out otherwise.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub family: bool,
    /// Installed, but on a drive that is not connected: it can be neither started nor removed now. Left out otherwise.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub away: bool,
    pub install_dir: Option<PathBuf>,
    pub size_bytes: Option<u64>,
    pub playtime_secs: u64,
    #[serde(default)]
    pub playtime_from: PlayedFrom,
    #[serde(skip)]
    pub hours: Hours,
    pub last_played: Option<i64>,
    pub cover: Option<PathBuf>,
    /// Square key art with the logo (Xbox box art, or composed from hero + logo) for the home-row tiles; the library keeps `cover`.
    #[serde(default)]
    pub square: Option<PathBuf>,
    pub hero: Option<PathBuf>,
    /// Every background candidate with its size, best first (`hero` is the first one). Empty when none is known.
    #[serde(default)]
    pub heroes: Vec<HeroArt>,
    pub logo: Option<PathBuf>,
    pub icon: Option<PathBuf>,
    pub favorite: bool,
    pub hidden: bool,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub collections: Vec<String>,
    /// The user's own rating, 1..=[`RATING_MAX`].
    #[serde(default)]
    pub rating: Option<u8>,
    /// Place in the "Play next" list (smaller = sooner); left out when it is not there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub play_next: Option<i64>,
    /// When the launcher first saw this game (unix s); None = unknown or it was already there.
    #[serde(default)]
    pub added_at: Option<i64>,
    /// When it was installed on this PC (unix s); left out when that is unknown or was before Hex looked, and while it is not installed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installed_at: Option<i64>,
    pub exe_hint: Option<String>,
    /// Console of an emulated game, as shown (`PlayStation 2`); left out for every other game.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    /// Every copy of a tile that has more than one, the one that starts (this record's id) first; left out otherwise.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub copies: Vec<CopyRef>,
    /// The launcher's title when `title` is the user's own name for the game; left out otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_title: Option<String>,
    /// What the user changed: "title", "cover", "hero", "logo", "icon"; left out when nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edited: Vec<String>,
}

impl Game {
    /// Installed, and on a drive that is connected: it can be played now.
    pub fn is_ready(&self) -> bool {
        self.installed && !self.away
    }

    /// Merge scan data with user state. Playtime and last_played take the larger value.
    pub fn merge(scanned: ScannedGame, user: &UserState) -> Game {
        let user = user.corrected();
        let hours = Hours {
            store: scanned.playtime_secs,
            counter: user.playtime_secs,
            sessions: user.sessions.iter().fold(0, |a, s| a.saturating_add(s.secs)),
            imported: false,
        };
        let (playtime_secs, playtime_from) = hours.shown();
        Game {
            id: scanned.id(),
            source: scanned.source,
            title: scanned.title,
            installed: scanned.installed,
            owned: scanned.installed,
            family: scanned.family,
            away: scanned.installed && scanned.away.is_some(),
            install_dir: scanned.install_dir,
            size_bytes: scanned.size_bytes,
            playtime_secs,
            playtime_from,
            hours,
            last_played: match (scanned.last_played, user.last_played) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (a, b) => a.or(b),
            },
            cover: scanned.cover,
            square: None,
            hero: scanned.hero,
            heroes: Vec::new(),
            logo: scanned.logo,
            icon: scanned.icon,
            favorite: user.favorite,
            hidden: user.hidden,
            status: user.status.clone(),
            collections: user.collections.clone(),
            rating: user.rating,
            play_next: user.play_next,
            added_at: None,
            installed_at: None,
            exe_hint: scanned.exe_hint,
            system: scanned.system,
            copies: Vec::new(),
            original_title: None,
            edited: Vec::new(),
        }
    }

    /// An account bought it, or it is installed without anybody knowing better: what a store calls owned.
    pub fn is_bought(&self) -> bool {
        self.owned && !self.family
    }

    /// Native (launcher-side) id: the part after the first colon.
    pub fn native_id(&self) -> &str {
        self.id.split_once(':').map(|x| x.1).unwrap_or(&self.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_takes_max_and_keeps_flags() {
        let mut s = ScannedGame::new(Source::Steam, "578080", "PUBG", true);
        s.playtime_secs = 100;
        s.last_played = Some(50);
        let u = UserState { favorite: true, playtime_secs: 300, last_played: Some(40), ..Default::default() };
        let g = Game::merge(s, &u);
        assert_eq!(g.id, "steam:578080");
        assert_eq!(g.native_id(), "578080");
        assert_eq!(g.playtime_secs, 300);
        assert_eq!(g.last_played, Some(50));
        assert!(g.favorite && !g.hidden);
    }

    #[test]
    fn marked_trophies_load_leniently() {
        for (text, n) in
            [("[\"a\",\"a\",3,\"\",\"b\"]", 2), ("\"a\"", 0), ("null", 0), ("[1,2]", 0), ("[\"1\",\"2\",\"3\",\"4\",\"5\",\"6\"]", TROPHY_PINS_MAX)]
        {
            let u: UserState = serde_json::from_str(&format!("{{\"trophyPins\":{text}}}")).unwrap();
            assert_eq!(u.trophy_pins.len(), n, "{text}");
        }
        assert!(!serde_json::to_string(&UserState::default()).unwrap().contains("trophyPins"));
    }

    #[test]
    fn rating_and_note_load_leniently_and_the_note_stays_out_of_the_game_record() {
        let old: UserState = serde_json::from_str(r#"{"favorite":true}"#).unwrap();
        assert_eq!((old.rating, old.note.as_deref(), old.play_next), (None, None, None));
        for odd in [r#"{"playNext":0}"#, r#"{"playNext":"first"}"#, r#"{"playNext":1.5}"#, r#"{"playNext":9223372036854775807}"#] {
            assert_eq!(serde_json::from_str::<UserState>(odd).unwrap().play_next, None, "{odd}");
        }
        let text = serde_json::to_string(&old).unwrap();
        assert!(!text.contains("rating") && !text.contains("note"), "an unused field is not written");
        let u: UserState = serde_json::from_str(r#"{"rating":4,"note":"stopped at the bridge","mood":"calm"}"#).unwrap();
        assert_eq!((u.rating, u.note.as_deref(), u.extra["mood"].as_str()), (Some(4), Some("stopped at the bridge"), Some("calm")));
        assert_eq!(serde_json::from_str::<UserState>(&serde_json::to_string(&u).unwrap()).unwrap(), u);
        let g = serde_json::to_string(&Game::merge(ScannedGame::new(Source::Steam, "1", "T", true), &u)).unwrap();
        assert!(g.contains(r#""rating":4"#) && !g.contains("note") && !g.contains("bridge"));
        for odd in [r#"{"rating":9,"note":"  "}"#, r#"{"rating":"good","note":[1]}"#, r#"{"rating":0,"note":null}"#, r#"{"rating":-3}"#] {
            let u: UserState = serde_json::from_str(odd).unwrap();
            assert_eq!((u.rating, u.note), (None, None), "{odd}");
        }
    }

    #[test]
    fn native_id_keeps_inner_colons() {
        let g = Game::merge(ScannedGame::new(Source::Custom, "a:b", "x", false), &UserState::default());
        assert_eq!(g.native_id(), "a:b");
    }

    #[test]
    fn camel_case_wire() {
        let g = Game::merge(ScannedGame::new(Source::Epic, "Fortnite", "Fortnite", false), &UserState::default());
        let v = serde_json::to_value(&g).unwrap();
        for k in ["installDir", "sizeBytes", "playtimeSecs", "lastPlayed", "exeHint", "favorite", "hidden"] {
            assert!(v.get(k).is_some(), "missing {k}");
        }
        assert_eq!(v["source"], "epic");
        let back: Game = serde_json::from_value(v).unwrap();
        assert_eq!(back, g);
    }

    #[test]
    fn scanned_minimal_json() {
        let s: ScannedGame = serde_json::from_str(r#"{"source":"gog","nativeId":"1","title":"T","installed":true}"#).unwrap();
        assert_eq!(s.id(), "gog:1");
        assert_eq!(s.playtime_secs, 0);
    }
}
