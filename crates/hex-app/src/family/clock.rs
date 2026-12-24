//! How much a child may still play today. Pure: the caller brings the time.
//!
//! The day belongs to Hex, not to the clock: it counts forward only (`high`), and a new day begins at the first midnight of the time
//! zone the last one began in, at least 16 hours after that. So a clock set back gives nothing, a clock set forward only borrows from the
//! next day, and a flight costs no day and brings no second one.

use serde::{Deserialize, Serialize};

const DAY: i64 = 86_400;
const MIN_DAY: i64 = 16 * 3600;
/// A block in the evening lasts until this hour of the morning.
const MORNING: i64 = 6 * 3600;
/// A clock this much behind was set back; less is an ordinary correction.
const BACK: i64 = 10 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Now {
    pub utc: i64,
    /// Minutes the local clock is ahead of UTC.
    pub offset: i32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Limits {
    /// Minutes a day.
    pub minutes: Option<u32>,
    /// Minute of the local day after which nothing starts.
    pub until: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Why {
    Day,
    Evening,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Ledger {
    /// Midnight (UTC seconds) this day began at; 0 = nothing counted yet.
    day: i64,
    /// Time zone the day is counted in, and the one the computer said last.
    offset: i32,
    zone: i32,
    /// The zone followed a change of an hour (summer time) today already.
    followed: bool,
    pub used: u64,
    extra: u64,
    /// A parent let the evening run until here.
    open_until: i64,
    /// The latest moment seen, moved on by the steady clock.
    high: i64,
    /// Notices given: 1 = ten minutes, 2 = one minute.
    told: u8,
    /// The clock was set back / the time zone changed at this moment: shown to a parent.
    pub back_at: Option<i64>,
    pub zone_at: Option<i64>,
    /// A game runs. Still set when the file is read again: Hex was ended in the middle of it, and `cut_at` keeps the moment.
    playing: bool,
    pub cut_at: Option<i64>,
    /// A game was started outside Hex, which nothing can refuse there, when the time was over already: when, and how many seconds were
    /// played like that. Shown to a parent.
    pub late_at: Option<i64>,
    pub late: u64,
    /// Such a game runs.
    late_now: bool,
}

fn midnight(utc: i64, offset: i32) -> i64 {
    let o = i64::from(offset) * 60;
    (utc + o).div_euclid(DAY) * DAY - o
}

impl Ledger {
    fn next_day(&self) -> i64 {
        let least = self.day + MIN_DAY;
        let m = midnight(least, self.offset);
        if m < least {
            m + DAY
        } else {
            m
        }
    }

    /// Takes in the time: `passed` seconds went by on the steady clock since the last call.
    pub fn sync(&mut self, now: Now, passed: u64) {
        if self.day == 0 {
            *self = Ledger { day: midnight(now.utc, now.offset), offset: now.offset, zone: now.offset, high: now.utc, ..Default::default() };
            return;
        }
        let own = self.high.saturating_add_unsigned(passed);
        if now.utc + BACK < own {
            self.back_at.get_or_insert(now.utc);
        }
        self.high = own.max(now.utc);
        if now.offset != self.zone {
            self.zone = now.offset;
            self.zone_at = Some(now.utc);
        }
        if now.offset != self.offset && (now.offset - self.offset).abs() <= 60 && !self.followed {
            (self.offset, self.followed) = (now.offset, true);
        }
        if self.high >= self.next_day() {
            *self = Ledger {
                day: midnight(self.high, self.offset),
                offset: now.offset,
                zone: self.zone,
                high: self.high,
                open_until: self.open_until,
                back_at: self.back_at,
                zone_at: self.zone_at,
                playing: self.playing,
                cut_at: self.cut_at,
                late_at: self.late_at,
                late: self.late,
                ..Default::default()
            };
        }
    }

    /// Hex starts and reads what the last one left.
    pub fn wake(&mut self) {
        self.late_now = false;
        if std::mem::take(&mut self.playing) {
            self.cut_at = Some(self.high);
        }
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// A game started or ended. True when that is news.
    pub fn set_playing(&mut self, on: bool) -> bool {
        self.late_now &= on;
        std::mem::replace(&mut self.playing, on) != on
    }

    /// The days are ahead of the computer's clock: it was wrong before, or is now. Until when they are.
    pub fn ahead(&self, now: Now) -> Option<i64> {
        (self.high > now.utc + BACK).then_some(self.high)
    }

    /// The day of the week that counts for the minutes, and the one for the evening: until six in the morning that is still the day
    /// before. 0 is Monday. By the days counted here, so another clock or time zone does not make a weekend.
    pub fn weekdays(&self) -> (u8, u8) {
        let of = |t: i64| ((t + i64::from(self.offset) * 60).div_euclid(DAY) + 3).rem_euclid(7) as u8;
        (of(self.high), of(self.high - MORNING))
    }

    /// A game was noticed that Hex did not start.
    pub fn noticed(&mut self, l: Limits) {
        if self.left(l).is_some_and(|x| x.0 == 0) {
            self.late_now = true;
            self.late_at = Some(self.high);
            self.told = self.told.min(2);
        }
    }

    pub fn spend(&mut self, secs: u64) {
        if self.late_now {
            self.late = self.late.saturating_add(secs);
        }
        self.used = self.used.saturating_add(secs);
    }

    fn day_left(&self, minutes: u32) -> u64 {
        (u64::from(minutes) * 60 + self.extra).saturating_sub(self.used)
    }

    fn evening_left(&self, until: u32) -> u64 {
        let local = (self.high + i64::from(self.offset) * 60).rem_euclid(DAY);
        let end = i64::from(until) * 60;
        let plain = if local >= end || local < MORNING { 0 } else { end - local };
        plain.max(self.open_until - self.high).max(0) as u64
    }

    /// Seconds left and what ends them; `None` without a limit.
    pub fn left(&self, l: Limits) -> Option<(u64, Why)> {
        let day = l.minutes.map(|m| (self.day_left(m), Why::Day));
        let evening = l.until.map(|u| (self.evening_left(u), Why::Evening));
        [day, evening].into_iter().flatten().min_by_key(|x| x.0)
    }

    /// A parent gives more: from now on, whatever was used up before.
    pub fn grant(&mut self, minutes: u32, l: Limits) {
        let more = u64::from(minutes) * 60;
        if let Some(m) = l.minutes {
            self.extra = self.extra.max(self.used.saturating_sub(u64::from(m) * 60)) + more;
        }
        if let Some(u) = l.until {
            self.open_until = self.high.saturating_add_unsigned(self.evening_left(u) + more);
        }
        self.told = 0;
        self.late_now = false;
    }

    /// A parent is at the computer and vouches for its clock. Never by an answer from a phone: from there nobody sees it.
    pub fn trust(&mut self, now: Now) {
        if self.high > now.utc + BACK || self.offset != now.offset {
            self.day = midnight(now.utc, now.offset);
            self.open_until = 0;
        }
        (self.high, self.offset, self.zone) = (now.utc, now.offset, now.offset);
        (self.back_at, self.zone_at, self.cut_at) = (None, None, None);
        (self.late_at, self.late) = (None, 0);
    }

    /// The minutes to tell the player about, once for ten and once for one. None left: only for a game Hex could not refuse.
    pub fn notice(&mut self, l: Limits) -> Option<(u64, Why)> {
        let (left, why) = self.left(l).filter(|x| x.0 > 0 || self.late_now)?;
        let step = match left {
            0 => 3,
            1..=60 => 2,
            61..=600 => 1,
            _ => return None,
        };
        if self.told >= step {
            return None;
        }
        self.told = step;
        Some((left.div_ceil(60), why))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: i64 = 3600;
    /// 2026-12-12 00:00 UTC, a Saturday.
    const D0: i64 = 1_797_033_600;
    const HOUR_A_DAY: Limits = Limits { minutes: Some(60), until: None };
    const TILL_21: Limits = Limits { minutes: None, until: Some(21 * 60) };

    fn at(h: i64, offset: i32) -> Now {
        Now { utc: D0 + h * H, offset }
    }
    fn start(h: i64, offset: i32) -> Ledger {
        let mut l = Ledger::default();
        l.sync(at(h, offset), 0);
        l
    }
    fn left(l: &Ledger) -> u64 {
        l.left(HOUR_A_DAY).unwrap().0
    }
    /// A parent at the computer.
    fn give(l: &mut Ledger, minutes: u32, limits: Limits, now: Now) {
        l.trust(now);
        l.grant(minutes, limits);
    }

    #[test]
    fn the_day_of_the_week_is_the_one_counted_here() {
        let days = |l: &Ledger| l.weekdays();
        assert_eq!(days(&start(12, 0)), (5, 5), "Saturday");
        assert_eq!(days(&start(26, 0)), (6, 5), "the night to Sunday is still Saturday's evening");
        assert_eq!(days(&start(30, 0)), (6, 6));
        assert_eq!(days(&start(-1, 180)), (5, 4), "02:00 in Moscow");
        assert_eq!(days(&start(48, 0)), (0, 6), "Monday");
        // Friday evening, and a time zone where it is Saturday already
        let mut l = start(-6, 0);
        l.sync(at(-6, 840), 0);
        assert_eq!(days(&l), (4, 4));
        // Saturday played, then the clock set back to it on Sunday
        let mut l = start(12, 0);
        l.sync(at(36, 0), 0);
        l.sync(at(13, 0), 0);
        assert_eq!(days(&l), (6, 6));
    }

    #[test]
    fn a_cut_and_a_clock_ahead_are_remembered_until_a_parent_looks() {
        let mut l = start(12, 0);
        l.wake();
        assert_eq!(l.cut_at, None);
        assert!(l.set_playing(true) && !l.set_playing(true));
        l.sync(at(13, 0), 0);
        let mut read: Ledger = serde_json::from_str(&serde_json::to_string(&l).unwrap()).unwrap();
        read.wake();
        assert_eq!(read.cut_at, Some(at(13, 0).utc));
        assert!(l.set_playing(false));
        l.wake();
        assert_eq!(l.cut_at, None, "the game had ended before");
        assert_eq!(read.ahead(at(13, 0)), None);
        read.sync(at(24 * 300, 0), 0);
        read.sync(at(14, 0), 0);
        assert_eq!((read.ahead(at(14, 0)), read.cut_at.is_some()), (Some(at(24 * 300, 0).utc), true));
        read.trust(at(14, 0));
        assert_eq!((read.ahead(at(14, 0)), read.cut_at), (None, None));
    }

    #[test]
    fn a_game_started_past_hex_after_the_time_is_counted_told_and_shown() {
        let mut l = start(12, 0);
        // with time left it is a game like any other
        l.set_playing(true);
        l.noticed(HOUR_A_DAY);
        l.spend(3600);
        assert_eq!((l.late_at, l.late, l.notice(HOUR_A_DAY)), (None, 0, None));
        l.set_playing(false);
        // now the time is up
        for n in 1..3 {
            l.set_playing(true);
            l.noticed(HOUR_A_DAY);
            assert_eq!((l.notice(HOUR_A_DAY), l.notice(HOUR_A_DAY)), (Some((0, Why::Day)), None), "once a game");
            l.spend(600);
            l.set_playing(false);
            assert_eq!((l.late, l.used), (n * 600, 3600 + n * 600));
        }
        // the next day a parent can still see it, until the clock and the day are settled with the PIN
        l.sync(at(30, 0), 0);
        assert_eq!((left(&l), l.late, l.late_at), (3600, 1200, Some(at(12, 0).utc)));
        l.trust(at(30, 0));
        assert_eq!((l.late, l.late_at), (0, None));
        // more time given while it runs: it is allowed now
        l.spend(3600);
        l.set_playing(true);
        l.noticed(HOUR_A_DAY);
        l.grant(30, HOUR_A_DAY);
        l.spend(60);
        assert_eq!((l.late, l.late_at.is_some()), (0, true));
        l.sync(at(31, 0), 0);
        l.noticed(Limits::default());
        assert_eq!(l.notice(Limits::default()), None, "no limit, nothing to tell");
    }

    #[test]
    fn an_answer_from_afar_does_not_vouch_for_the_clock() {
        // ten in the evening; the clock is set back to noon and more time is asked for
        let mut l = start(22, 0);
        l.sync(at(12, 0), 0);
        l.grant(15, TILL_21);
        assert_eq!(l.left(TILL_21).unwrap().0, 900, "a quarter of an hour, not the whole afternoon");
        assert!(l.back_at.is_some());
        let mut l = start(12, 0);
        l.spend(3600);
        l.sync(at(-12, 0), 0);
        l.grant(30, HOUR_A_DAY);
        l.sync(at(1, 0), 0);
        assert_eq!(left(&l), 1800);
    }

    #[test]
    fn a_day_is_used_up_and_midnight_brings_the_next() {
        let mut l = start(18, 180);
        l.spend(3000);
        assert_eq!(l.left(HOUR_A_DAY), Some((600, Why::Day)));
        l.spend(9000);
        assert_eq!(left(&l), 0);
        l.sync(at(20, 180), 0);
        assert_eq!(left(&l), 0, "23:00 local");
        l.sync(at(21, 180), 0);
        assert_eq!(left(&l), 3600, "midnight local");
        assert_eq!(l.left(Limits::default()), None);
        // the first play was late in the evening: the next day comes at midnight all the same
        let mut l = start(23, 0);
        l.spend(3600);
        l.sync(at(24, 0), 0);
        assert_eq!(left(&l), 3600);
    }

    #[test]
    fn a_clock_set_back_or_forward_gives_no_time() {
        let mut l = start(18, 0);
        l.spend(3600);
        for back in [-24, -48, 1, 12] {
            l.sync(at(back, 0), 5);
            assert_eq!(left(&l), 0, "{back}");
        }
        assert!(l.back_at.is_some());
        // Hex kept running with the wrong clock: its own time goes on, the next day comes when it is due
        let mut own = l.clone();
        own.sync(at(-20, 0), (6 * H) as u64);
        assert_eq!(left(&own), 3600);
        // tomorrow borrowed
        l.sync(at(25, 0), 0);
        assert_eq!(left(&l), 3600);
        l.spend(3600);
        // the clock is right again: tomorrow is gone, the day after comes
        for h in [19, 24, 30, 47] {
            l.sync(at(h, 0), 0);
            assert_eq!(left(&l), 0, "{h}");
        }
        l.sync(at(48, 0), 0);
        assert_eq!(left(&l), 3600);
    }

    #[test]
    fn a_flight_costs_no_day_and_flipping_the_zone_brings_no_second_one() {
        for to in [480, -480, 840, -720] {
            let mut l = start(10, 0);
            l.spend(3600);
            let mut days = 0;
            for h in 10..(10 + 24 * 6) {
                l.sync(at(h, to), 0);
                if left(&l) == 3600 {
                    days += 1;
                    l.spend(3600);
                }
            }
            assert!((5..=6).contains(&days), "zone {to}: {days} new days in six");
            assert!(l.zone_at.is_some());
        }
        // every hour another zone
        let mut l = start(0, 0);
        l.spend(3600);
        let mut days = 0;
        for h in 0..240 {
            l.sync(at(h, [840, -720, 0, 480][h as usize % 4]), 0);
            if left(&l) == 3600 {
                days += 1;
                l.spend(3600);
            }
        }
        assert!(days <= 10, "{days}");
    }

    #[test]
    fn the_evening_ends_play_and_another_zone_does_not_move_it_today() {
        let mut l = start(15, 180);
        assert_eq!(l.left(TILL_21), Some((3 * H as u64, Why::Evening)));
        l.sync(at(18, 180), 0);
        assert_eq!(l.left(TILL_21), Some((0, Why::Evening)));
        l.sync(at(18, -300), 0);
        assert_eq!(l.left(TILL_21).unwrap().0, 0, "a zone where it is still noon");
        // an hour at a time
        for (n, z) in [120, 60, 0, -60].into_iter().enumerate() {
            l.sync(at(19, z), 0);
            assert_eq!(l.left(TILL_21).unwrap().0, 0, "{n}");
        }
        l.sync(at(26, 180), 0);
        assert_eq!(l.left(TILL_21).unwrap().0, 0, "05:00");
        l.sync(at(27, 180), 0);
        assert_eq!(l.left(TILL_21).unwrap().0, 15 * H as u64, "06:00");
        // summer time moves with the clock at once
        let mut l = start(12, 60);
        l.sync(at(13, 120), 0);
        assert_eq!(l.left(TILL_21).unwrap().0, 6 * H as u64);
    }

    #[test]
    fn a_parent_gives_more_from_now_on() {
        let mut l = start(12, 0);
        l.spend(5000);
        give(&mut l, 15, HOUR_A_DAY, at(13, 0));
        assert_eq!(left(&l), 900, "what was played over the limit does not eat it");
        give(&mut l, 30, HOUR_A_DAY, at(13, 0));
        assert_eq!(left(&l), 2700);
        let both = Limits { minutes: Some(60), until: Some(21 * 60) };
        let mut l = start(22, 0);
        l.spend(3600);
        assert_eq!(l.left(both).unwrap().0, 0);
        give(&mut l, 30, both, at(22, 0));
        assert_eq!(l.left(both).unwrap().0, 1800);
        // before the evening it moves the end
        let mut l = start(20, 0);
        give(&mut l, 30, TILL_21, at(20, 0));
        assert_eq!(l.left(TILL_21).unwrap().0, 5400);
        // the clock was in the future once: a parent sets it right
        let mut l = start(12, 0);
        l.sync(at(24 * 300, 0), 0);
        l.sync(at(13, 0), 0);
        l.spend(3600);
        l.sync(at(37, 0), 0);
        assert_eq!(left(&l), 0);
        give(&mut l, 15, HOUR_A_DAY, at(37, 0));
        assert_eq!((left(&l), l.back_at), (900, None));
        l.sync(at(48, 0), 0);
        assert_eq!(left(&l), 3600);
    }

    #[test]
    fn two_notices_each_once() {
        let mut l = start(12, 0);
        l.spend(2900);
        assert_eq!(l.notice(HOUR_A_DAY), None);
        l.spend(100);
        assert_eq!(l.notice(HOUR_A_DAY), Some((10, Why::Day)));
        l.spend(100);
        assert_eq!(l.notice(HOUR_A_DAY), None);
        l.spend(440);
        assert_eq!(l.notice(HOUR_A_DAY), Some((1, Why::Day)));
        l.spend(60);
        assert_eq!(l.notice(HOUR_A_DAY), None);
        l.grant(15, HOUR_A_DAY);
        l.spend(300);
        assert_eq!(l.notice(HOUR_A_DAY), Some((10, Why::Day)), "again after more time");
        // a file from the disk is the same ledger
        let back: Ledger = serde_json::from_str(&serde_json::to_string(&l).unwrap()).unwrap();
        assert_eq!(back, l);
    }
}
