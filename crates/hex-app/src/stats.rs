//! Play statistics from the session log (every finished session is stored with the game: start time and seconds).
//!
//! Pure: `build` takes the sessions, "now" and the UI's time zone offset, so day / week / month borders and the
//! year in review are tested without a clock. A session counts for the local day it started on.

use crate::state::AppState;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use tauri::{AppHandle, Manager};

const DAY: i64 = 86_400;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub title: String,
    pub start: i64,
    pub secs: u64,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Period {
    pub secs: u64,
    pub sessions: u32,
    pub games: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayBar {
    /// Local date, `YYYY-MM-DD`.
    pub date: String,
    pub secs: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopGame {
    pub id: String,
    pub title: String,
    pub secs: u64,
    pub sessions: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionOut {
    pub id: String,
    pub title: String,
    pub start: i64,
    pub secs: u64,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YearReview {
    pub year: i32,
    pub secs: u64,
    pub sessions: u32,
    pub games: u32,
    pub active_days: u32,
    pub longest_streak: u32,
    pub longest_session: Option<SessionOut>,
    /// 0 = Monday .. 6 = Sunday.
    pub busiest_weekday: Option<u8>,
    pub by_month: Vec<u64>,
    pub top: Vec<TopGame>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub total_secs: u64,
    pub total_sessions: u32,
    pub today: Period,
    pub week: Period,
    pub month: Period,
    /// The last 30 days, oldest first (today is the last bar).
    pub days: Vec<DayBar>,
    /// Most played in the last 30 days.
    pub top: Vec<TopGame>,
    /// The latest sessions, newest first.
    pub recent: Vec<SessionOut>,
    pub year: YearReview,
    /// Years that have any session, newest first.
    pub years: Vec<i32>,
}

/// Days since 1970-01-01 (local) of a unix time.
fn day_of(ts: i64, tz_min: i32) -> i64 {
    (ts + tz_min as i64 * 60).div_euclid(DAY)
}

/// (year, month 1..=12, day) of a day number (Hinnant's civil_from_days).
fn civil(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    ((y + if m <= 2 { 1 } else { 0 }) as i32, m, d)
}

fn date_text(days: i64) -> String {
    let (y, m, d) = civil(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// 0 = Monday (1970-01-01 was a Thursday).
fn weekday(days: i64) -> u8 {
    (days + 3).rem_euclid(7) as u8
}

fn top_of<'a>(rows: impl Iterator<Item = &'a Row>, n: usize) -> Vec<TopGame> {
    let mut by: HashMap<String, TopGame> = HashMap::new();
    for r in rows {
        let key = r.title.trim().to_lowercase();
        let e = by.entry(key).or_insert_with(|| TopGame { id: r.id.clone(), title: r.title.clone(), secs: 0, sessions: 0 });
        e.secs += r.secs;
        e.sessions += 1;
    }
    let mut v: Vec<TopGame> = by.into_values().collect();
    v.sort_by(|a, b| b.secs.cmp(&a.secs).then(a.title.cmp(&b.title)));
    v.truncate(n);
    v
}

fn period<'a>(rows: impl Iterator<Item = &'a Row>) -> Period {
    let mut p = Period::default();
    let mut games = BTreeSet::new();
    for r in rows {
        p.secs += r.secs;
        p.sessions += 1;
        games.insert(r.title.trim().to_lowercase());
    }
    p.games = games.len() as u32;
    p
}

fn out(r: &Row) -> SessionOut {
    SessionOut { id: r.id.clone(), title: r.title.clone(), start: r.start, secs: r.secs }
}

pub fn build(rows: &[Row], now: i64, tz_min: i32, year: Option<i32>) -> Stats {
    let today = day_of(now, tz_min);
    let in_last = |r: &&Row, n: i64| {
        let d = day_of(r.start, tz_min);
        d <= today && d > today - n
    };
    let mut s = Stats {
        total_secs: rows.iter().map(|r| r.secs).sum(),
        total_sessions: rows.len() as u32,
        today: period(rows.iter().filter(|r| in_last(r, 1))),
        week: period(rows.iter().filter(|r| in_last(r, 7))),
        month: period(rows.iter().filter(|r| in_last(r, 30))),
        ..Default::default()
    };
    let mut per_day: BTreeMap<i64, u64> = BTreeMap::new();
    for r in rows.iter().filter(|r| in_last(r, 30)) {
        *per_day.entry(day_of(r.start, tz_min)).or_default() += r.secs;
    }
    s.days = (today - 29..=today).map(|d| DayBar { date: date_text(d), secs: per_day.get(&d).copied().unwrap_or(0) }).collect();
    s.top = top_of(rows.iter().filter(|r| in_last(r, 30)), 8);
    let mut latest: Vec<&Row> = rows.iter().collect();
    latest.sort_by(|a, b| b.start.cmp(&a.start));
    s.recent = latest.iter().take(8).map(|r| out(r)).collect();

    let years: BTreeSet<i32> = rows.iter().map(|r| civil(day_of(r.start, tz_min)).0).collect();
    s.years = years.iter().rev().copied().collect();

    let y = year.unwrap_or_else(|| civil(today).0);
    let mine: Vec<&Row> = rows.iter().filter(|r| civil(day_of(r.start, tz_min)).0 == y).collect();
    let mut yr = YearReview { year: y, by_month: vec![0; 12], ..Default::default() };
    let mut days: BTreeSet<i64> = BTreeSet::new();
    let mut weekdays = [0u64; 7];
    for r in &mine {
        let d = day_of(r.start, tz_min);
        yr.secs += r.secs;
        yr.sessions += 1;
        days.insert(d);
        yr.by_month[(civil(d).1 - 1) as usize] += r.secs;
        weekdays[weekday(d) as usize] += r.secs;
    }
    yr.games = period(mine.iter().copied()).games;
    yr.active_days = days.len() as u32;
    let (mut run, mut best, mut prev) = (0u32, 0u32, None::<i64>);
    for &d in &days {
        run = if prev == Some(d - 1) { run + 1 } else { 1 };
        best = best.max(run);
        prev = Some(d);
    }
    yr.longest_streak = best;
    yr.longest_session = mine.iter().max_by_key(|r| (r.secs, std::cmp::Reverse(r.start))).map(|r| out(r));
    yr.busiest_weekday = weekdays.iter().enumerate().filter(|(_, v)| **v > 0).max_by_key(|(i, v)| (**v, std::cmp::Reverse(*i))).map(|(i, _)| i as u8);
    yr.top = top_of(mine.iter().copied(), 5);
    s.year = yr;
    s
}

#[tauri::command]
pub async fn get_stats(app: AppHandle, tz_offset_min: i32, year: Option<i32>) -> Result<Stats, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let rows: Vec<Row> = state
            .store
            .lock()
            .map_err(|e| e.to_string())?
            .all_sessions()
            .into_iter()
            .map(|(id, title, s)| Row { id, title, start: s.start, secs: s.secs })
            .collect();
        let tz = tz_offset_min.clamp(-14 * 60, 14 * 60);
        Ok(build(&rows, hex_store::now_unix(), tz, year))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    // 2026-12-12 12:00 UTC (a Saturday)
    const NOW: i64 = 1_797_076_800;

    fn row(title: &str, days_ago: i64, hour: i64, secs: u64) -> Row {
        let start = (NOW / DAY - days_ago) * DAY + hour * 3600;
        Row { id: format!("steam:{title}"), title: title.into(), start, secs }
    }

    #[test]
    fn calendar_helpers() {
        assert_eq!(date_text(0), "1970-01-01");
        assert_eq!(date_text(NOW / DAY), "2026-12-12");
        assert_eq!(weekday(NOW / DAY), 5, "2026-12-12 is a Saturday");
        assert_eq!(weekday(0), 3, "1970-01-01 is a Thursday");
        assert_eq!(civil(day_of(1_767_225_600, 0)), (2026, 1, 1));
        assert_eq!(civil(day_of(1_767_225_599, 0)), (2025, 12, 31));
    }

    #[test]
    fn periods_use_local_midnight() {
        // 23:30 UTC on the 11th is already the 12th at UTC+3
        let late = Row { id: "a".into(), title: "A".into(), start: (NOW / DAY - 1) * DAY + 23 * 3600 + 1800, secs: 600 };
        let rows = vec![late.clone(), row("A", 0, 1, 100)];
        assert_eq!(build(&rows, NOW, 0, None).today.secs, 100);
        assert_eq!(build(&rows, NOW, 180, None).today.secs, 700);
    }

    #[test]
    fn today_week_month_borders() {
        let rows = vec![row("A", 0, 1, 60), row("A", 6, 1, 60), row("B", 7, 1, 60), row("B", 29, 1, 60), row("C", 30, 1, 60)];
        let s = build(&rows, NOW, 0, None);
        assert_eq!((s.today.secs, s.today.sessions), (60, 1));
        assert_eq!((s.week.secs, s.week.sessions, s.week.games), (120, 2, 1));
        assert_eq!((s.month.secs, s.month.sessions, s.month.games), (240, 4, 2));
        assert_eq!(s.total_secs, 300);
        assert_eq!(s.days.len(), 30);
        assert_eq!(s.days.last().unwrap(), &DayBar { date: "2026-12-12".into(), secs: 60 });
        assert_eq!(s.days[0].date, "2026-11-13");
        assert_eq!(s.days[0].secs, 60, "day 29 days ago is the first bar");
    }

    #[test]
    fn top_games_group_copies_by_title() {
        let rows = vec![row("Hades", 1, 1, 100), Row { id: "epic:h".into(), ..row("hades", 2, 1, 50) }, row("Celeste", 1, 2, 120)];
        let s = build(&rows, NOW, 0, None);
        assert_eq!(s.top.len(), 2);
        assert_eq!((s.top[0].title.as_str(), s.top[0].secs, s.top[0].sessions), ("Hades", 150, 2));
        assert_eq!(s.recent[0].title, "Celeste", "newest first");
    }

    #[test]
    fn year_in_review() {
        let rows = vec![
            row("A", 0, 1, 3600),
            row("A", 1, 1, 7200),
            row("B", 2, 1, 600),
            row("B", 5, 1, 600),
            row("A", 400, 1, 999),
        ];
        let s = build(&rows, NOW, 0, None);
        assert_eq!(s.year.year, 2026);
        assert_eq!((s.year.secs, s.year.sessions, s.year.games, s.year.active_days), (12_000, 4, 2, 4));
        assert_eq!(s.year.longest_streak, 3);
        assert_eq!(s.year.longest_session.as_ref().unwrap().secs, 7200);
        assert_eq!(s.year.by_month[11], 12_000);
        assert_eq!(s.year.top[0].title, "A");
        assert_eq!(s.years, vec![2026, 2025]);
        let old = build(&rows, NOW, 0, Some(2025));
        assert_eq!((old.year.secs, old.year.sessions), (999, 1));
    }

    #[test]
    fn empty_log() {
        let s = build(&[], NOW, 0, None);
        assert_eq!(s.total_secs, 0);
        assert!(s.top.is_empty() && s.recent.is_empty() && s.year.longest_session.is_none() && s.year.busiest_weekday.is_none());
        assert_eq!(s.days.len(), 30);
        assert_eq!(s.year.by_month.len(), 12);
    }
}
