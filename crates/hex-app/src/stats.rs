//! Play statistics from the session log (every finished session is stored with the game: start time and seconds).
//!
//! `build` is pure: it takes the sessions, "now" and the UI's time zone offset, so the day, week and month borders are
//! tested without a clock. A session that crosses local midnight counts on both days, each with its own part of the time.

use crate::state::AppState;
use hex_core::Session;
use hex_store::playlog::{self, GameSessions, PlayHistory};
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

/// One calendar month ("По месяцам").
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthView {
    /// `YYYY-MM`.
    pub month: String,
    pub secs: u64,
    pub sessions: u32,
    pub games: u32,
    pub active_days: u32,
    /// Every day of the month, first to last.
    pub days: Vec<DayBar>,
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
    pub monthly: MonthView,
    /// Months (`YYYY-MM`) with any session plus the current one, newest first.
    pub months: Vec<String>,
}

/// A session's share of one local day.
struct Part<'a> {
    row: &'a Row,
    /// Index of the session, so its parts count as one session.
    n: usize,
    day: i64,
    secs: u64,
}

fn parts_of(rows: &[Row], tz_min: i32) -> Vec<Part<'_>> {
    let split = |row: &Row| playlog::split_days(Session { start: row.start, secs: row.secs }, tz_min);
    rows.iter().enumerate().flat_map(|(n, row)| split(row).into_iter().map(move |p| Part { row, n, day: p.day, secs: p.secs })).collect()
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

fn top_of<'a>(parts: impl Iterator<Item = &'a Part<'a>>, n: usize) -> Vec<TopGame> {
    let mut seen = BTreeSet::new();
    let mut by: HashMap<String, TopGame> = HashMap::new();
    for p in parts {
        let r = p.row;
        let key = r.title.trim().to_lowercase();
        let e = by.entry(key).or_insert_with(|| TopGame { id: r.id.clone(), title: r.title.clone(), secs: 0, sessions: 0 });
        e.secs += p.secs;
        e.sessions += u32::from(seen.insert(p.n));
    }
    let mut v: Vec<TopGame> = by.into_values().collect();
    v.sort_by(|a, b| b.secs.cmp(&a.secs).then(a.title.cmp(&b.title)));
    v.truncate(n);
    v
}

fn period<'a>(parts: impl Iterator<Item = &'a Part<'a>>) -> Period {
    let mut p = Period::default();
    let mut seen = BTreeSet::new();
    let mut games = BTreeSet::new();
    for x in parts {
        p.secs += x.secs;
        p.sessions += u32::from(seen.insert(x.n));
        games.insert(x.row.title.trim().to_lowercase());
    }
    p.games = games.len() as u32;
    p
}

fn out(r: &Row) -> SessionOut {
    SessionOut { id: r.id.clone(), title: r.title.clone(), start: r.start, secs: r.secs }
}

pub fn build(rows: &[Row], now: i64, tz_min: i32, month: Option<&str>) -> Stats {
    let today = day_of(now, tz_min);
    let parts = parts_of(rows, tz_min);
    let in_last = |p: &&Part, n: i64| p.day <= today && p.day > today - n;
    let mut s = Stats {
        total_secs: rows.iter().map(|r| r.secs).sum(),
        total_sessions: rows.len() as u32,
        today: period(parts.iter().filter(|p| in_last(p, 1))),
        week: period(parts.iter().filter(|p| in_last(p, 7))),
        month: period(parts.iter().filter(|p| in_last(p, 30))),
        ..Default::default()
    };
    let mut per_day: BTreeMap<i64, u64> = BTreeMap::new();
    for p in parts.iter().filter(|p| in_last(p, 30)) {
        *per_day.entry(p.day).or_default() += p.secs;
    }
    s.days = (today - 29..=today).map(|d| DayBar { date: date_text(d), secs: per_day.get(&d).copied().unwrap_or(0) }).collect();
    s.top = top_of(parts.iter().filter(|p| in_last(p, 30)), 8);
    let mut latest: Vec<&Row> = rows.iter().collect();
    latest.sort_by_key(|r| std::cmp::Reverse(r.start));
    s.recent = latest.iter().take(8).map(|r| out(r)).collect();

    let mut months: BTreeSet<(i32, u32)> = parts
        .iter()
        .map(|p| {
            let c = civil(p.day);
            (c.0, c.1)
        })
        .collect();
    let now_c = civil(today);
    months.insert((now_c.0, now_c.1));
    s.months = months.iter().rev().map(|(y, m)| format!("{y:04}-{m:02}")).collect();
    let (y, m) = month.and_then(parse_month).unwrap_or((now_c.0, now_c.1));
    s.monthly = month_view(&parts, y, m);
    s
}

/// `YYYY-MM` -> (year, month 1..=12).
pub fn parse_month(s: &str) -> Option<(i32, u32)> {
    let (y, m) = s.split_once('-')?;
    let (y, m) = (y.parse::<i32>().ok()?, m.parse::<u32>().ok()?);
    ((1970..=9999).contains(&y) && (1..=12).contains(&m)).then_some((y, m))
}

/// Days since 1970-01-01 of the first day of a month.
fn first_day(y: i32, m: u32) -> i64 {
    let y = (y - if m <= 2 { 1 } else { 0 }) as i64;
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn month_view(parts: &[Part], y: i32, m: u32) -> MonthView {
    let first = first_day(y, m);
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    let len = first_day(ny, nm) - first;
    let mine: Vec<&Part> = parts.iter().filter(|p| (first..first + len).contains(&p.day)).collect();
    let mut per_day: BTreeMap<i64, u64> = BTreeMap::new();
    for p in &mine {
        *per_day.entry(p.day).or_default() += p.secs;
    }
    let p = period(mine.iter().copied());
    MonthView {
        month: format!("{y:04}-{m:02}"),
        secs: p.secs,
        sessions: p.sessions,
        games: p.games,
        active_days: per_day.len() as u32,
        days: (first..first + len).map(|d| DayBar { date: date_text(d), secs: per_day.get(&d).copied().unwrap_or(0) }).collect(),
        top: top_of(mine.iter().copied(), 8),
    }
}

#[tauri::command]
pub async fn get_stats(app: AppHandle, tz_offset_min: i32, month: Option<String>) -> Result<Stats, String> {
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
        Ok(build(&rows, hex_store::now_unix(), tz, month.as_deref()))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Days the history screen shows; older ones are in the month view.
const HISTORY_DAYS: usize = 60;
/// Sessions a game's second screen shows.
const GAME_SESSIONS: usize = 20;

/// What was played, day by day, newest first.
#[tauri::command]
pub async fn play_history(app: AppHandle, tz_offset_min: i32) -> Result<PlayHistory, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let rows = app.state::<AppState>().store.lock().map_err(|e| e.to_string())?.all_sessions();
        Ok(playlog::history(&rows, tz_offset_min.clamp(-14 * 60, 14 * 60), HISTORY_DAYS, date_text))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The latest sessions of one game, all its copies together.
#[tauri::command]
pub async fn game_sessions(app: AppHandle, id: String) -> Result<GameSessions, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let (rows, ids) = {
            let st = state.store.lock().map_err(|e| e.to_string())?;
            (st.all_sessions(), st.copies(&id).into_iter().map(|g| g.id).collect::<BTreeSet<_>>())
        };
        Ok(playlog::game_sessions(&rows, &ids, GAME_SESSIONS))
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
    fn a_session_over_midnight_counts_on_both_days() {
        let r = Row { id: "a".into(), title: "A".into(), start: NOW / DAY * DAY - 1800, secs: 5400 };
        let s = build(std::slice::from_ref(&r), NOW, 0, None);
        assert_eq!((s.today.secs, s.today.sessions), (3600, 1));
        assert_eq!((s.week.secs, s.week.sessions, s.total_secs), (5400, 1, 5400));
        assert_eq!((s.days[28].secs, s.days[29].secs, s.top[0].secs, s.top[0].sessions), (1800, 3600, 5400, 1));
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
    fn monthly_view() {
        let rows = vec![row("A", 0, 1, 3600), row("A", 1, 1, 7200), row("B", 2, 1, 600), row("B", 5, 1, 600), row("A", 400, 1, 999)];
        let s = build(&rows, NOW, 0, None);
        assert_eq!(s.monthly.month, "2026-12");
        assert_eq!((s.monthly.secs, s.monthly.sessions, s.monthly.games, s.monthly.active_days), (12_000, 4, 2, 4));
        assert_eq!(s.monthly.days.len(), 31);
        assert_eq!(s.monthly.days[11], DayBar { date: "2026-12-12".into(), secs: 3600 });
        assert_eq!(s.monthly.top[0].title, "A");
        assert_eq!(s.months, vec!["2026-12", "2025-11"]);
        let old = build(&rows, NOW, 0, Some("2025-11"));
        assert_eq!((old.monthly.secs, old.monthly.sessions, old.monthly.days.len()), (999, 1, 30));
        // a month without data and a bad value still give a full, empty month / the current one
        assert_eq!(build(&rows, NOW, 0, Some("2024-02")).monthly.days.len(), 29);
        assert_eq!(build(&rows, NOW, 0, Some("nonsense")).monthly.month, "2026-12");
    }

    #[test]
    fn month_edges_follow_local_time() {
        // 23:30 UTC on 30 Nov is already 1 Dec at UTC+3
        let dec1 = (NOW / DAY - 11) * DAY;
        let r = Row { id: "a".into(), title: "A".into(), start: dec1 - 1800, secs: 60 };
        assert_eq!(build(std::slice::from_ref(&r), NOW, 0, Some("2026-11")).monthly.secs, 60);
        assert_eq!(build(std::slice::from_ref(&r), NOW, 180, Some("2026-12")).monthly.secs, 60);
        assert_eq!(first_day(2026, 12), NOW / DAY - 11);
        assert_eq!(first_day(2024, 3) - first_day(2024, 2), 29);
        assert_eq!(first_day(1970, 1), 0);
    }

    #[test]
    fn empty_log() {
        let s = build(&[], NOW, 0, None);
        assert_eq!(s.total_secs, 0);
        assert!(s.top.is_empty() && s.recent.is_empty() && s.monthly.top.is_empty());
        assert_eq!(s.days.len(), 30);
        assert_eq!(s.months, vec!["2026-12"]);
        assert_eq!(s.monthly.days.len(), 31);
    }
}
