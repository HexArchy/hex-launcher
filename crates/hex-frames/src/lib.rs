//! From the moments a game showed its frames to a few honest numbers. No system calls, no clock: every time comes in as microseconds of
//! one steady clock, so each rule is tested with made-up frames.
//!
//! [`Timeline`] takes what the system tells (frames, a little late) and what the helper sees (whose window is in front) and hands the
//! frames of the game, only while it is in front, to a [`Meter`]. The meter keeps no frames, so a long evening takes no more memory
//! than a short one. [`Summary`] is all that stays.
//!
//! What counts, and why the numbers are what they are:
//! * **Counted time**: the game is in front and frames keep coming. Left out: a gap of [`GAP`] or more (loading, a pause), the first
//!   [`WARM`] after the first frame, [`BACK`] after a gap or after coming back to the game.
//! * **Stutter**: a frame at least 1.5 times and at least [`LONGER`] longer than the median of the last second, and no shorter than [`SEEN`].
//!   The median follows a frame cap and a variable refresh rate, so a steady 40 is smooth. Stutters less than [`ONE`] apart are one.
//! * **No stutter**, although a frame is that long: the frames beside it are as long and still move (a slower stretch); the frames beside it
//!   make it good, so that the queue in front of the screen took it; the game goes on at that length (another scene, a menu, an idle
//!   picture); a scene was loaded around it; it stands between frames the card draws.
//! * **Lost time**: what stutter frames took longer than usual, against the counted time. Not the "stall %" of Stuttometer, a share among causes.
//! * **In doubt the game is smooth.** One jerk in five minutes is no evening of jerks, so a word needs [`FEW`] of them.
//!
//! [Stuttometer](https://github.com/xdr0p/stuttometer) (GPL-3.0-only, like Hex) had the ideas first: time lost instead of an average, frames
//! judged by their own recent pace, a ceiling for loading, frames that go on at another pace. No code of it is used. It wants to miss
//! nothing for somebody who looks for a cause; one line after an evening must rather not cry wolf, so what counts here is stricter: no
//! millisecond steps at high refresh rates, no words about single frames.

mod meter;
mod timeline;

pub use meter::{Meter, Numbers};
pub use timeline::{Api, Present, Timeline};

use serde::{Deserialize, Serialize};

const MS: u64 = 1_000;
const SEC: u64 = 1_000 * MS;

/// No frame for this long is no slow frame: a door, a quick journey, a video that starts. Stuttometer takes two seconds; a game that is
/// smooth otherwise would then stutter "noticeably" after a handful of doors.
pub const GAP: u64 = SEC;
/// The start of a game: first pictures, menus that appear, everything read for the first time.
pub const WARM: u64 = 30 * SEC;
pub const BACK: u64 = 3 * SEC;
/// How much longer than usual a stutter is at least. Below that few people see it, and one missed refresh is 7 ms at 144 Hz, 8.3 ms at 120.
pub const LONGER: u64 = 10 * MS;
/// A frame shorter than this is one of more than fifty a second, however fast the others are: most screens show nothing of it.
pub const SEEN: u64 = 20 * MS;
/// Frames in a row up to this long still move, so they are a slower stretch.
pub const EVEN: u64 = 30 * MS;
/// Nobody plays at ten pictures a second. A program that shows them for a good part of the time waits for its reader.
pub const IDLE: u64 = 100 * MS;
pub const ONE: u64 = 250 * MS;
/// Less counted time than this says nothing about an evening.
pub const ENOUGH_SECS: u64 = 5 * 60;
/// One frame in a hundred of fewer than these is a handful of frames.
const ENOUGH_FRAMES: u64 = 1_000;
/// Lost time: below the first it "ran smoothly", up to the second it stuttered "now and then".
pub const SMOOTH: f64 = 0.001;
pub const SOMETIMES: f64 = 0.01;
/// Fewer stutters than this are no "now and then", and fewer than one a minute are no "noticeably".
pub const FEW: u32 = 3;
/// Even frames, but too few of them to call it smooth. A console game at a steady 30 is smooth.
pub const SLOW_FPS: f64 = 25.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Word {
    Smooth,
    /// Without stutters, but slow all the time.
    Slow,
    Sometimes,
    Often,
}

/// Why nothing can be said.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Why {
    /// Too little play without loading and pauses.
    Short,
    /// The game was mostly not in front.
    Away,
    /// The system reported no frames of this game.
    NoFrames,
    /// Part of the frames was drawn in between by the graphics card, or it looks like it.
    Generated,
    /// The game draws only when something changes: a still picture is no jerk.
    OnDemand,
    /// The system lost events, so gaps may be ours.
    Lost,
    /// The system does not let Hex see frames.
    NoRight,
    /// Beside a protection against cheating Hex does not measure.
    Guarded,
    /// The measuring itself broke.
    Failed,
}

/// While the game still runs, for a counter beside it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Live {
    /// Of the last second that is known.
    pub fps: f64,
    /// Share of the counted time that went into stutters; not before there is [`SHARE_AFTER`] of it.
    pub lost: Option<f64>,
    /// Not before there is as much as a [`Summary`] asks for.
    pub word: Option<Word>,
}

/// The first stutter after a second of play is no "8 %".
const SHARE_AFTER: u64 = 30 * SEC;

/// One time of playing, in a few numbers.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Summary {
    /// Counted time.
    pub secs: u64,
    /// Exactly one of `word` and `why` is there; the numbers come only with `word`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub word: Option<Word>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<Why>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<f64>,
    /// "1 % low": how fast the slowest hundredth of the frames came.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub low: Option<f64>,
    pub stutters: u32,
    /// Share of the counted time that went into stutters, 0 to 1.
    pub lost: f64,
}

impl Summary {
    pub fn unknown(why: Why, secs: u64) -> Summary {
        Summary { secs, why: Some(why), ..Summary::default() }
    }

    pub fn of(n: &Numbers) -> Summary {
        let secs = n.counted / SEC;
        if n.made * 5 > n.frames {
            return Summary::unknown(Why::Generated, secs);
        }
        if secs < ENOUGH_SECS || n.frames < ENOUGH_FRAMES {
            return Summary::unknown(Why::Short, secs);
        }
        // a fifth of the time and more, and quick in between: a PC that is too weak for a game draws slowly all the time
        let moving = n.counted - n.still;
        if n.still * 5 > n.counted && moving * 10 > n.counted && moving < (n.frames - n.still_frames) * IDLE / 2 {
            return Summary::unknown(Why::OnDemand, secs);
        }
        let (counted, frames) = (n.counted as f64, n.frames as f64);
        let (fps, lost) = (frames * SEC as f64 / counted, (n.lost as f64 / counted).min(1.0));
        let word = match lost {
            l if l > SOMETIMES && u64::from(n.stutters) * 60 >= secs => Word::Often,
            l if l >= SMOOTH && n.stutters >= FEW => Word::Sometimes,
            _ if fps < SLOW_FPS => Word::Slow,
            _ => Word::Smooth,
        };
        Summary { secs, word: Some(word), why: None, fps: Some(fps), low: Some(SEC as f64 / n.slowest.max(1) as f64), stutters: n.stutters, lost }
    }
}
