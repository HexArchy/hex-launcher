//! Play statistics from the session log (every finished session is stored with the game: start time and seconds).
//!
//! `build` is pure: it takes the sessions, "now" and the UI's time zone, so the day, week and month borders are
//! tested without a clock. A session that crosses local midnight counts on both days, each with its own part of the time.

use crate::state::AppState;
use hex_core::Session;
use hex_store::playlog::{self, GameSessions, PlayHistory};
use hex_store::wrapup;
use hex_store::zone::{civil, date_text, first_day, month_after, parse_date, parse_month, Zone};
use hex_store::PlayLog;
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};
use tauri::{AppHandle, Manager};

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
    /// Years that can be told as "Your year in games" (yearreview.rs), newest first.
    pub years: Vec<i32>,
    /// The month in `monthly` can be told that way too.
    pub month_told: bool,
}

/// A session's share of one local day.
#[derive(Clone, Copy)]
struct Part {
    game: usize,
    /// Index of the session, so its parts count as one session.
    n: usize,
    day: i64,
    secs: u64,
}

fn parts_of(log: &PlayLog, zone: &Zone) -> Vec<Part> {
    let mut out = Vec::with_capacity(log.rows.len() + log.rows.len() / 16);
    for (n, r) in log.rows.iter().enumerate() {
        out.extend(playlog::split_days(Session { start: r.start, secs: r.secs }, zone).into_iter().map(|p| Part { game: r.game, n, day: p.day, secs: p.secs }));
    }
    out
}

/// Sessions in `parts`: the parts of one follow each other.
fn sessions_in(parts: &[Part]) -> u32 {
    parts.len() as u32 - parts.windows(2).filter(|w| w[0].n == w[1].n).count() as u32
}

/// Games nobody knows the name of any more are in the sums, not in this list.
fn top_of(log: &PlayLog, parts: &[Part], n: usize) -> Vec<TopGame> {
    let mut by: HashMap<usize, (u64, u32, usize)> = HashMap::new();
    for p in parts.iter().filter(|p| !log.games[p.game].title.is_empty()) {
        let e = by.entry(p.game).or_insert((0, 0, usize::MAX));
        e.0 += p.secs;
        e.1 += u32::from(e.2 != p.n);
        e.2 = p.n;
    }
    let mut v: Vec<TopGame> =
        by.into_iter().map(|(g, (secs, sessions, _))| TopGame { id: log.games[g].id.clone(), title: log.games[g].title.clone(), secs, sessions }).collect();
    v.sort_by(|a, b| b.secs.cmp(&a.secs).then_with(|| a.title.cmp(&b.title)));
    v.truncate(n);
    v
}

fn period(parts: &[Part]) -> Period {
    Period { secs: parts.iter().map(|p| p.secs).sum(), sessions: sessions_in(parts), games: parts.iter().map(|p| p.game).collect::<BTreeSet<_>>().len() as u32 }
}

fn bars(parts: &[Part], days: std::ops::Range<i64>) -> Vec<DayBar> {
    let mut per_day: HashMap<i64, u64> = HashMap::new();
    for p in parts {
        *per_day.entry(p.day).or_default() += p.secs;
    }
    days.map(|d| DayBar { date: date_text(d), secs: per_day.get(&d).copied().unwrap_or(0) }).collect()
}

pub fn build(log: &PlayLog, now: i64, zone: &Zone, month: Option<&str>) -> Stats {
    let today = zone.day(now);
    let parts = parts_of(log, zone);
    let last = |n: i64| parts.iter().filter(|p| p.day <= today && p.day > today - n).copied().collect::<Vec<_>>();
    let thirty = last(30);
    let mut s = Stats {
        total_secs: log.rows.iter().map(|r| r.secs).sum(),
        total_sessions: log.rows.len() as u32,
        today: period(&last(1)),
        week: period(&last(7)),
        month: period(&thirty),
        days: bars(&thirty, today - 29..today + 1),
        top: top_of(log, &thirty, 8),
        ..Default::default()
    };
    s.recent = log
        .rows
        .iter()
        .rev()
        .take(8)
        .map(|r| SessionOut { id: log.games[r.game].id.clone(), title: log.games[r.game].title.clone(), start: r.start, secs: r.secs })
        .collect();

    let days: BTreeSet<i64> = parts.iter().map(|p| p.day).collect();
    let month_of = |d: i64| {
        let c = civil(d);
        (c.0, c.1)
    };
    let months: BTreeSet<(i32, u32)> = days.into_iter().chain([today]).map(month_of).collect();
    s.months = months.iter().rev().map(|(y, m)| format!("{y:04}-{m:02}")).collect();
    let (y, m) = month.and_then(parse_month).unwrap_or(month_of(today));
    s.monthly = month_view(log, &parts, y, m);
    s
}

/// The last seven days: the sum, and the names of the games, most played first.
pub fn week(log: &PlayLog, now: i64, zone: &Zone, names: usize) -> (Period, Vec<String>) {
    let today = zone.day(now);
    let parts: Vec<Part> = parts_of(log, zone).into_iter().filter(|p| p.day <= today && p.day > today - 7).collect();
    (period(&parts), top_of(log, &parts, names).into_iter().map(|g| g.title).collect())
}

/// The twelve months of a year.
pub fn year_months(log: &PlayLog, zone: &Zone, y: i32) -> Vec<MonthView> {
    let parts = parts_of(log, zone);
    (1..=12).map(|m| month_view(log, &parts, y, m)).collect()
}

fn month_view(log: &PlayLog, parts: &[Part], y: i32, m: u32) -> MonthView {
    let first = first_day(y, m);
    let (ny, nm) = month_after(y, m);
    let days = first..first_day(ny, nm);
    let mine: Vec<Part> = parts.iter().filter(|p| days.contains(&p.day)).copied().collect();
    let p = period(&mine);
    let days = bars(&mine, days);
    MonthView {
        month: format!("{y:04}-{m:02}"),
        secs: p.secs,
        sessions: p.sessions,
        games: p.games,
        active_days: days.iter().filter(|d| d.secs > 0).count() as u32,
        days,
        top: top_of(log, &mine, 8),
    }
}

/// Seconds one tile was played today and in the last seven days, finished sessions only.
pub fn of_game(app: &AppHandle, id: &str, now: i64, offset: i32) -> Option<(u64, u64)> {
    let ids: Vec<String> = app.state::<AppState>().store.lock().ok()?.copies(id).into_iter().map(|g| g.id).collect();
    Some(sums(&log_of(app).ok()?, &ids, now, &Zone::new(vec![], offset)))
}

fn sums(log: &PlayLog, ids: &[String], now: i64, zone: &Zone) -> (u64, u64) {
    let today = zone.day(now);
    let parts = parts_of(log, zone);
    let of = |days: i64| parts.iter().filter(|p| (today - days + 1..=today).contains(&p.day) && ids.contains(&log.games[p.game].id)).map(|p| p.secs).sum();
    (of(1), of(7))
}

/// The log as the statistics see it. The lock is held only while it is copied.
pub fn log_of(app: &AppHandle) -> Result<PlayLog, String> {
    Ok(app.state::<AppState>().store.lock().map_err(|e| e.to_string())?.play_log())
}

#[tauri::command]
pub async fn get_stats(app: AppHandle, tz_offset_min: i32, zones: Option<Vec<(i64, i32)>>, month: Option<String>) -> Result<Stats, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (log, zone, now) = (log_of(&app)?, Zone::new(zones.unwrap_or_default(), tz_offset_min), hex_store::now_unix());
        let mut s = build(&log, now, &zone, month.as_deref());
        s.years = wrapup::years(&log, &zone, now);
        s.month_told = wrapup::Period::parse(&s.monthly.month).is_some_and(|p| wrapup::review(&log, &zone, now, p).is_some());
        Ok(s)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Days the history screen gets at a time.
const HISTORY_DAYS: usize = 60;
/// Sessions taken out that can be brought back from the history; a game's own screen has the rest.
const REMOVED: usize = 20;
/// Sessions a game's second screen shows.
const GAME_SESSIONS: usize = 20;

/// What was played, day by day, newest first. `to` (`YYYY-MM-DD`): all days down to that one and as many before it as usual.
#[tauri::command]
pub async fn play_history(app: AppHandle, tz_offset_min: i32, zones: Option<Vec<(i64, i32)>>, to: Option<String>) -> Result<PlayHistory, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut h = playlog::history(&log_of(&app)?, &Zone::new(zones.unwrap_or_default(), tz_offset_min), HISTORY_DAYS, to.as_deref().and_then(parse_date));
        h.removed = app.state::<AppState>().store.lock().map_err(|e| e.to_string())?.sessions_of(None).1;
        h.removed.truncate(REMOVED);
        Ok(h)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The latest sessions of one game, all its copies together.
#[tauri::command]
pub async fn game_sessions(app: AppHandle, id: String) -> Result<GameSessions, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let st = state.store.lock().map_err(|e| e.to_string())?;
        let ids = st.copies(&id).into_iter().map(|g| g.id).collect::<BTreeSet<_>>();
        Ok(playlog::game_sessions(st.sessions_of(Some(&ids)), GAME_SESSIONS))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Corrects a session that is wrong (the PC was left on): it counts `secs` from now on, 0 takes it out, its real length brings it back.
/// `id` is the copy it was played on. In a child profile with a parent's PIN; the time a child has left does not change by it.
#[tauri::command(async)]
pub fn session_fix(app: AppHandle, id: String, start: i64, secs: u64, pin: Option<String>) -> Result<(), String> {
    crate::family::may_correct(pin.as_deref())?;
    app.state::<AppState>().store.lock().map_err(|e| e.to_string())?.fix_session(&id, start, secs).map_err(|e| e.to_string())?;
    crate::commands::emit_library_changed(&app)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_store::{LogGame, LogRow};

    const DAY: i64 = playlog::DAY;

    #[derive(Clone)]
    struct Row {
        id: String,
        title: String,
        start: i64,
        secs: u64,
    }

    /// The old shape of the log: titles tell which rows are one game.
    fn build(rows: &[Row], now: i64, tz: i32, month: Option<&str>) -> Stats {
        super::build(&log(rows), now, &Zone::fixed(tz), month)
    }

    fn log(rows: &[Row]) -> PlayLog {
        let mut l = PlayLog::default();
        let mut at = HashMap::new();
        for r in rows {
            let game = *at.entry(r.title.to_lowercase()).or_insert_with(|| {
                l.games.push(LogGame { id: r.id.clone(), title: r.title.clone(), ..Default::default() });
                l.games.len() - 1
            });
            l.rows.push(LogRow { game, start: r.start, secs: r.secs, ..Default::default() });
        }
        l.rows.sort_by_key(|r| r.start);
        l
    }

    #[test]
    fn one_game_today_and_this_week() {
        let l = log(&[row("a", 0, 1, 600), row("a", 0, 5, 60), row("a", 6, 1, 1000), row("a", 7, 1, 5000), row("b", 0, 2, 7)]);
        let of = |id: &str| sums(&l, &[id.to_string()], NOW, &Zone::fixed(0));
        assert_eq!((of("steam:a"), of("steam:b"), of("epic:a")), ((660, 1660), (7, 7), (0, 0)));
    }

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

    /// Not a check: prints how long one opening of the screen takes. `cargo test -p hex-app -- --ignored --nocapture bench_stats`
    #[test]
    #[ignore]
    fn bench_stats() {
        let rows: Vec<Row> = (0..20_000i64)
            .map(|n| Row {
                id: format!("steam:{}", (n * 7919) % 600),
                title: format!("Game number {}", (n * 7919) % 600),
                start: NOW - n * 1800 - 7200,
                secs: 1500,
            })
            .collect();
        let (l, zone) = (log(&rows), Zone::fixed(180));
        let mut v: Vec<u128> = (0..9)
            .map(|_| {
                let t = std::time::Instant::now();
                std::hint::black_box(super::build(&l, NOW, &zone, None));
                t.elapsed().as_micros()
            })
            .collect();
        v.sort_unstable();
        println!("stats::build, 20 000 sessions: median {} us", v[4]);
    }
}
