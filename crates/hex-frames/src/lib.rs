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
//! * **Stutter**: a frame at least 1.5 times and at least [`LONGER`] longer than the median of the last second. The median follows a frame
//!   cap and a variable refresh rate, so a steady 40 is smooth. Stutters less than [`ONE`] apart are one.
//! * **Lost time**: the length of all stutter frames against the counted time. Not the "stall %" of Stuttometer, which is a share among causes.
//! * Many long frames after which the game goes on at that pace are a new pace (another scene, a menu), not stutters.

mod meter;
mod timeline;

pub use meter::{Meter, Numbers};
pub use timeline::{Api, Present, Timeline};

use serde::{Deserialize, Serialize};

const MS: u64 = 1_000;
const SEC: u64 = 1_000 * MS;

/// No frame for this long is no slow frame: the game loads or shows nothing.
pub const GAP: u64 = 2 * SEC;
/// The start of a game: first pictures, menus that appear, everything read for the first time.
pub const WARM: u64 = 30 * SEC;
pub const BACK: u64 = 3 * SEC;
/// How much longer than usual a stutter is at least. Below that few people see it, and at 144 Hz one missed refresh is 7 ms.
pub const LONGER: u64 = 8 * MS;
pub const ONE: u64 = 250 * MS;
/// Less counted time than this says nothing about an evening.
pub const ENOUGH_SECS: u64 = 5 * 60;
/// One frame in a hundred of fewer than these is a handful of frames.
const ENOUGH_FRAMES: u64 = 1_000;
/// Lost time: below the first it "ran smoothly", up to the second it stuttered "now and then".
pub const SMOOTH: f64 = 0.001;
pub const SOMETIMES: f64 = 0.01;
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

fn word(fps: f64, lost: f64) -> Word {
    match lost {
        l if l > SOMETIMES => Word::Often,
        l if l >= SMOOTH => Word::Sometimes,
        _ if fps < SLOW_FPS => Word::Slow,
        _ => Word::Smooth,
    }
}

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
        if secs < ENOUGH_SECS || n.frames < ENOUGH_FRAMES {
            return Summary::unknown(Why::Short, secs);
        }
        let (counted, frames) = (n.counted as f64, n.frames as f64);
        let (fps, lost) = (frames * SEC as f64 / counted, (n.lost as f64 / counted).min(1.0));
        Summary { secs, word: Some(word(fps, lost)), why: None, fps: Some(fps), low: Some(SEC as f64 / n.slowest.max(1) as f64), stutters: n.stutters, lost }
    }
}
