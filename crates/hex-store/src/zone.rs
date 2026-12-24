//! Local days of the past. One offset for "now" puts last summer's evenings on the wrong day where clocks change, so the page
//! sends every change of its time zone and days are cut with the offset that was in force.

use crate::playlog::DAY;

/// Farthest a place is from UTC, in minutes.
const MOST: i32 = 14 * 60;

/// Minutes ahead of UTC, from a moment on. The first entry also counts for everything before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zone(Vec<(i64, i32)>);

impl Zone {
    pub fn fixed(minutes: i32) -> Zone {
        Zone(vec![(0, minutes.clamp(-MOST, MOST))])
    }

    /// `steps`: (unix time, minutes) as the page found them. Without any, `now_min` counts always.
    pub fn new(mut steps: Vec<(i64, i32)>, now_min: i32) -> Zone {
        steps.truncate(400);
        steps.sort_unstable();
        if steps.is_empty() {
            return Zone::fixed(now_min);
        }
        Zone(steps.into_iter().map(|(t, m)| (t, m.clamp(-MOST, MOST))).collect())
    }

    /// The same place with days that begin `hours` later: the night after midnight still belongs to the evening before.
    pub fn day_starts_at(&self, hours: i32) -> Zone {
        Zone(self.0.iter().map(|(t, m)| (*t, m - hours * 60)).collect())
    }

    /// Seconds ahead of UTC at this moment.
    fn ahead(&self, ts: i64) -> i64 {
        let n = self.0.partition_point(|(from, _)| *from <= ts);
        self.0[n.saturating_sub(1)].1 as i64 * 60
    }

    /// Days since 1970-01-01, local.
    pub fn day(&self, ts: i64) -> i64 {
        ts.saturating_add(self.ahead(ts)).div_euclid(DAY)
    }

    /// Seconds since local midnight as the clock on the wall shows them.
    pub fn time_of_day(&self, ts: i64) -> i64 {
        ts.saturating_add(self.ahead(ts)).rem_euclid(DAY)
    }

    /// Unix time a local day begins at. Where the clock jumps over midnight, the first moment after the jump.
    pub fn midnight(&self, day: i64) -> i64 {
        let wall = day.saturating_mul(DAY);
        let near = wall.saturating_sub(self.ahead(wall));
        let mut t = wall.saturating_sub(self.ahead(near));
        for _ in 0..4 {
            if self.day(t) >= day {
                break;
            }
            t += 1800;
        }
        t
    }
}

/// (year, month 1..=12, day) of a day number (Hinnant's civil_from_days).
pub fn civil(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    ((y + i64::from(m <= 2)) as i32, m, d)
}

/// `YYYY-MM-DD` of a day number.
pub fn date_text(days: i64) -> String {
    let (y, m, d) = civil(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Days since 1970-01-01 of the first day of a month.
pub fn first_day(y: i32, m: u32) -> i64 {
    let y = y as i64 - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The day after the last one of a month is the first of the next.
pub fn month_after(y: i32, m: u32) -> (i32, u32) {
    if m == 12 {
        (y + 1, 1)
    } else {
        (y, m + 1)
    }
}

/// `YYYY-MM-DD` as a day number; `None` for anything else.
pub fn parse_date(s: &str) -> Option<i64> {
    let (month, d) = s.rsplit_once('-')?;
    let ((y, m), d) = (parse_month(month)?, d.parse::<i64>().ok().filter(|d| (1..=31).contains(d))?);
    let (ny, nm) = month_after(y, m);
    let day = first_day(y, m) + d - 1;
    (day < first_day(ny, nm)).then_some(day)
}

/// `YYYY-MM` -> (year, month 1..=12).
pub fn parse_month(s: &str) -> Option<(i32, u32)> {
    let (y, m) = s.split_once('-')?;
    let (y, m) = (y.parse::<i32>().ok()?, m.parse::<u32>().ok()?);
    ((1970..=9999).contains(&y) && (1..=12).contains(&m)).then_some((y, m))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Berlin 2026: summer time from 29 March 01:00 UTC to 25 October 01:00 UTC.
    fn berlin() -> Zone {
        let at = |d: i64, h: i64| d * DAY + h * 3600;
        let (spring, autumn) = (first_day(2026, 3) + 28, first_day(2026, 10) + 24);
        Zone::new(vec![(0, 60), (at(spring, 1), 120), (at(autumn, 1), 60)], 60)
    }

    #[test]
    fn a_date_is_read_or_refused() {
        assert_eq!(parse_date("1970-01-02"), Some(1));
        assert_eq!(parse_date("2024-02-29").map(date_text).as_deref(), Some("2024-02-29"));
        for bad in ["", "2026", "2026-02-29", "2026-13-01", "2026-01-00", "2026-01--5", "2026-01-99999999999999999999", "2026-01-9223372036854775807", "x-y-z"]
        {
            assert_eq!(parse_date(bad), None, "{bad}");
        }
    }

    #[test]
    fn calendar() {
        assert_eq!((date_text(0), first_day(1970, 1)), ("1970-01-01".into(), 0));
        assert_eq!(civil(first_day(2024, 3) - 1), (2024, 2, 29));
        assert_eq!(date_text(first_day(2027, 1) - 1), "2026-12-31");
        assert_eq!((parse_month("2026-12"), parse_month("2026-13"), parse_month("x")), (Some((2026, 12)), None, None));
        assert_eq!((month_after(2026, 12), month_after(2026, 1)), ((2027, 1), (2026, 2)));
    }

    #[test]
    fn a_summer_evening_keeps_its_day_in_winter() {
        let z = berlin();
        // 22:30 UTC on 1 July is half past midnight in Berlin; the winter offset alone would say 23:30
        let t = (first_day(2026, 7)) * DAY + 22 * 3600 + 1800;
        assert_eq!(date_text(z.day(t)), "2026-07-02");
        assert_eq!(date_text(Zone::fixed(60).day(t)), "2026-07-01");
        assert_eq!(z.time_of_day(t), 1800);
    }

    #[test]
    fn days_with_a_clock_change_are_23_and_25_hours_long() {
        let z = berlin();
        let len = |d: i64| (z.midnight(d + 1) - z.midnight(d)) / 3600;
        assert_eq!((len(first_day(2026, 3) + 28), len(first_day(2026, 10) + 24), len(first_day(2026, 6))), (23, 25, 24));
        for d in first_day(2026, 1)..first_day(2027, 1) {
            assert_eq!((z.day(z.midnight(d)), z.day(z.midnight(d) - 1)), (d, d - 1));
        }
    }

    #[test]
    fn a_midnight_that_does_not_exist_still_starts_the_day() {
        // the clock jumps from 00:00 to 01:00
        let d = first_day(2026, 4);
        let z = Zone::new(vec![(0, 120), (d * DAY - 7200, 180)], 120);
        assert_eq!((z.day(z.midnight(d)), z.day(z.midnight(d) - 1)), (d, d - 1));
    }

    #[test]
    fn odd_input_from_the_page_is_harmless() {
        assert_eq!(Zone::new(vec![], 180), Zone::fixed(180));
        assert_eq!(Zone::new(vec![(5, 99_999)], 0).ahead(0), MOST as i64 * 60);
        assert_eq!(Zone::fixed(180).day_starts_at(5).day(DAY + 3600), 0);
    }
}
