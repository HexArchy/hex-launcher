//! "Your year in games" (and the same for one month): which facts the play log really carries, worst case none at all.
//!
//! Pure: the log, the time zone and "now" come in, pages come out; the UI words them. Everything here is Hex's own count. A store's
//! number is a total without days, so it is only used to keep an old favourite from being called a new find.

use crate::playlog::{split_days, DAY};
use crate::zone::{civil, date_text, first_day, month_after, parse_month, Zone};
use crate::{LogGame, PlayLog};
use hex_core::Session;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};

const HOUR: u64 = 3600;
/// A day of play begins at five in the morning: what follows midnight belongs to the evening before.
const NIGHT: i32 = 5;
/// So long without a game before coming back to it is worth a page.
const LONG_BREAK: i64 = 120 * DAY;
/// Hex has to have watched this long before a first start means anything.
const KNOWS_AFTER: i64 = 30 * DAY;
/// Pages of facts at most. With the trophies and the picture at the end a year has nine (the UI leaves out the least telling one).
const MOST_PAGES: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    Year(i32),
    Month(i32, u32),
}

impl Period {
    /// `2026` or `2026-12`.
    pub fn parse(s: &str) -> Option<Period> {
        if let Some((y, m)) = parse_month(s) {
            return Some(Period::Month(y, m));
        }
        s.parse().ok().filter(|y| (1970..=9999).contains(y)).map(Period::Year)
    }

    /// First day and the day after the last one.
    fn days(self) -> (i64, i64) {
        match self {
            Period::Year(y) => (first_day(y, 1), first_day(y + 1, 1)),
            Period::Month(y, m) => {
                let (ny, nm) = month_after(y, m);
                (first_day(y, m), first_day(ny, nm))
            }
        }
    }

    /// The unix times between which it lies.
    pub fn bounds(self, zone: &Zone) -> (i64, i64) {
        let (a, b) = self.days();
        (zone.midnight(a), zone.midnight(b))
    }

    /// A year is told from December on, a month when it is over.
    fn told(self, today: i64) -> bool {
        match self {
            Period::Year(y) => today >= first_day(y, 12),
            Period::Month(..) => today >= self.days().1,
        }
    }

    /// (hours, days with games, pages) without which there is nothing to tell.
    fn least(self) -> (u64, usize, usize) {
        match self {
            Period::Year(_) => (5, 5, 5),
            Period::Month(..) => (3, 3, 3),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Hours,
    /// The game of the year (month).
    Top,
    /// The month played most.
    Month,
    /// The longest evening.
    Evening,
    /// A new find.
    Find,
    /// Back after a long break.
    Back,
    /// Marked as finished, and last played in this period.
    Finished,
    /// How many different games.
    Games,
}

/// One page: one fact. What a kind does not use stays empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub kind: Kind,
    /// The game the fact is about; for `hours` and `games` only its picture is used.
    pub id: String,
    pub title: String,
    pub secs: u64,
    /// `YYYY-MM-DD`, for `month` `YYYY-MM`.
    pub date: String,
    /// Days played (`top`), days away (`back`), games (`games`), other finished games (`finished`).
    pub count: u32,
    /// `evening`: most of it really was in the evening or at night.
    pub late: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Named {
    pub id: String,
    pub title: String,
    pub secs: u64,
}

/// The year before, for one line of comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Before {
    pub year: i32,
    pub secs: u64,
    pub games: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    /// `2026` or `2026-12`.
    pub period: String,
    /// The day of the first session Hex has at all: nothing before it is counted.
    pub since: String,
    /// The period is not over.
    pub so_far: bool,
    pub secs: u64,
    pub games: u32,
    pub active_days: u32,
    /// Only for a year, and only when Hex counted through the whole one before it.
    pub before: Option<Before>,
    /// The five most played ones, for the picture.
    pub top: Vec<Named>,
    pub pages: Vec<Page>,
}

struct Part {
    game: usize,
    day: i64,
    start: i64,
    secs: u64,
}

fn parts(log: &PlayLog, zone: &Zone, (from, to): (i64, i64)) -> Vec<Part> {
    let mut v: Vec<Part> = log
        .rows
        .iter()
        // cheap: far away sessions are not cut into days at all
        .filter(|r| r.start < (to + 2) * DAY && r.start.saturating_add_unsigned(r.secs) > (from - 2) * DAY)
        .flat_map(|r| split_days(Session { start: r.start, secs: r.secs }, zone).into_iter().map(|p| Part { game: r.game, day: p.day, start: p.start, secs: p.secs }))
        .filter(|p| (from..to).contains(&p.day))
        .collect();
    v.sort_by_key(|p| p.start);
    v
}

/// Time per game, most played first.
fn ranking<'a>(log: &PlayLog, parts: impl Iterator<Item = &'a Part>) -> Vec<(usize, u64)> {
    let mut by: HashMap<usize, u64> = HashMap::new();
    for p in parts {
        *by.entry(p.game).or_default() += p.secs;
    }
    let mut v: Vec<(usize, u64)> = by.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| log.games[a.0].title.cmp(&log.games[b.0].title)).then(a.0.cmp(&b.0)));
    v
}

/// The day with the longest play, two games at once counted as one stretch of time: (day, seconds, mostly in the evening).
fn longest_day(parts: &[Part], zone: &Zone) -> Option<(i64, u64, bool)> {
    let mut days: BTreeMap<i64, (u64, u64)> = BTreeMap::new();
    let mut busy_until = i64::MIN;
    for p in parts {
        let end = p.start.saturating_add_unsigned(p.secs);
        let start = p.start.max(busy_until);
        busy_until = busy_until.max(end);
        if end <= start {
            continue;
        }
        let evening = zone.midnight(p.day).saturating_add((17 - NIGHT as i64) * HOUR as i64);
        let d = days.entry(p.day).or_default();
        d.0 += (end - start) as u64;
        d.1 += (end - start.max(evening)).max(0) as u64;
    }
    days.into_iter().max_by_key(|(day, d)| (d.0, -day)).map(|(day, (secs, late))| (day, secs, late * 2 > secs))
}

struct First {
    start: i64,
    total: u64,
}

/// Nothing speaks against this being the first time the user played it.
fn is_new(g: &LogGame, f: &First, log_start: i64, from: i64) -> bool {
    let arrived = g.added_at.is_some_and(|t| t >= from && t <= f.start + DAY);
    let watched = f.start >= log_start + KNOWS_AFTER;
    // a store that counts much more than Hex saw knows of earlier play
    !g.imported && (arrived || watched) && g.store_secs <= f.total + f.total / 4 + HOUR
}

/// The year before `year`, when Hex was there from its first day on and enough was played in it to tell something.
fn before(log: &PlayLog, zone: &Zone, year: i32) -> Option<Before> {
    let last = Period::Year(year - 1);
    let days = last.days();
    let begin = zone.midnight(days.0);
    // a broken date from long ago proves nothing
    let sane = first_day(1990, 1) * DAY;
    if !log.rows.iter().any(|r| (sane..=begin).contains(&r.start)) {
        return None;
    }
    let parts = parts(log, zone, days);
    let secs: u64 = parts.iter().map(|p| p.secs).sum();
    let active = parts.iter().map(|p| p.day).collect::<BTreeSet<_>>().len();
    let (least_hours, least_days, _) = last.least();
    (secs >= least_hours * HOUR && active >= least_days).then(|| Before { year: year - 1, secs, games: ranking(log, parts.iter()).len() as u32 })
}

/// `None`: not enough was played, or it is too early to tell.
pub fn review(log: &PlayLog, zone: &Zone, now: i64, period: Period) -> Option<Review> {
    let today = zone.day(now);
    let log_start = log.rows.first()?.start;
    if !period.told(today) {
        return None;
    }
    let (from, to) = period.days();
    // a session "from the future" is a clock that was wrong
    let to_known = to.min(today + 1);
    let parts = parts(log, zone, (from, to_known));
    let secs: u64 = parts.iter().map(|p| p.secs).sum();
    let active = parts.iter().map(|p| p.day).collect::<BTreeSet<_>>().len();
    let (least_hours, least_days, least_pages) = period.least();
    if secs < least_hours * HOUR || active < least_days {
        return None;
    }

    let rank = ranking(log, parts.iter());
    let named: Vec<(usize, u64)> = rank.iter().copied().filter(|(g, _)| !log.games[*g].title.is_empty()).collect();
    let played: HashMap<usize, u64> = rank.iter().copied().collect();
    let page = |kind, game: usize| {
        let g = &log.games[game];
        Page { kind, id: g.id.clone(), title: g.title.clone(), secs: 0, date: String::new(), count: 0, late: false }
    };
    let blank = |kind| Page { kind, id: String::new(), title: String::new(), secs: 0, date: String::new(), count: 0, late: false };
    let mut used: BTreeSet<usize> = BTreeSet::new();

    let hours = Page { secs, count: active as u32, ..blank(Kind::Hours) };
    let mut pages = Vec::new();

    let top = named.first().copied();
    if let Some((g, s)) = top {
        let days = parts.iter().filter(|p| p.game == g).map(|p| p.day).collect::<BTreeSet<_>>().len() as u32;
        pages.push(Page { secs: s, count: days, ..page(Kind::Top, g) });
        used.insert(g);
    }

    if let Period::Year(_) = period {
        let mut months: BTreeMap<(i32, u32), u64> = BTreeMap::new();
        for p in &parts {
            let c = civil(p.day);
            *months.entry((c.0, c.1)).or_default() += p.secs;
        }
        // of two months one is always "the most": that says nothing
        if let Some((&(y, m), &s)) = months.iter().max_by_key(|(_, s)| **s).filter(|_| months.len() >= 3) {
            let mine = |p: &&Part| {
                let c = civil(p.day);
                (c.0, c.1) == (y, m)
            };
            let best = ranking(log, parts.iter().filter(mine)).into_iter().find(|(g, _)| !log.games[*g].title.is_empty());
            let base = best.map_or_else(|| blank(Kind::Month), |(g, _)| page(Kind::Month, g));
            pages.push(Page { secs: s, date: format!("{y:04}-{m:02}"), ..base });
        }
    }

    let evenings = zone.day_starts_at(NIGHT);
    let by_evening = self::parts(log, &evenings, (from, to_known));
    if let Some((day, s, late)) = longest_day(&by_evening, &evenings).filter(|d| d.1 >= 2 * HOUR) {
        let best = ranking(log, by_evening.iter().filter(|p| p.day == day)).into_iter().find(|(g, _)| !log.games[*g].title.is_empty());
        let base = best.map_or_else(|| blank(Kind::Evening), |(g, _)| page(Kind::Evening, g));
        pages.push(Page { secs: s, date: date_text(day), late, ..base });
    }

    let (begin, end) = (zone.midnight(from), zone.midnight(to_known));
    let mut first: HashMap<usize, First> = HashMap::new();
    let mut last_end: HashMap<usize, i64> = HashMap::new();
    let mut back: HashMap<usize, (i64, i64)> = HashMap::new();
    for r in &log.rows {
        let f = first.entry(r.game).or_insert(First { start: r.start, total: 0 });
        f.total = f.total.saturating_add(r.secs);
        let before = last_end.entry(r.game).or_insert(i64::MAX);
        let gap = r.start.saturating_sub(*before);
        if *before != i64::MAX && gap >= LONG_BREAK && (begin..end).contains(&r.start) && back.get(&r.game).is_none_or(|b| gap > b.0) {
            back.insert(r.game, (gap, r.start));
        }
        let e = r.start.saturating_add_unsigned(r.secs);
        *before = if *before == i64::MAX { e } else { (*before).max(e) };
    }

    let find = named.iter().copied().filter(|(g, s)| {
        let f = &first[g];
        !used.contains(g) && *s >= 2 * HOUR && (begin..end).contains(&f.start) && is_new(&log.games[*g], f, log_start, begin)
    });
    if let Some((g, s)) = find.clone().next() {
        pages.push(Page { secs: s, date: date_text(zone.day(first[&g].start)), ..page(Kind::Find, g) });
        used.insert(g);
    }

    let after = |g: usize, at: i64| parts.iter().filter(|p| p.game == g && p.start >= at).map(|p| p.secs).sum::<u64>();
    let returned = named.iter().filter_map(|(g, _)| Some((*g, *back.get(g)?))).filter(|(g, (_, at))| after(*g, *at) >= HOUR);
    if let Some((g, (gap, at))) = returned.max_by_key(|(g, (gap, _))| (!used.contains(g), *gap)) {
        pages.push(Page { secs: after(g, at), date: date_text(zone.day(at)), count: (gap / DAY) as u32, ..page(Kind::Back, g) });
        used.insert(g);
    }

    // no store and no user says when a game was finished; the last evening with it is known
    let finished: Vec<usize> =
        named.iter().map(|x| x.0).filter(|g| log.games[*g].done && played[g] >= HOUR && (begin..end).contains(&(last_end[g] - 1))).collect();
    if let Some(&g) = finished.iter().find(|g| !used.contains(g)).or(finished.first()) {
        pages.push(Page { secs: first[&g].total, date: date_text(zone.day(last_end[&g] - 1)), count: finished.len() as u32 - 1, ..page(Kind::Finished, g) });
        used.insert(g);
    }

    let mut out = vec![hours];
    out.append(&mut pages);
    if rank.len() >= 3 {
        out.push(Page { count: rank.len() as u32, ..blank(Kind::Games) });
    }
    // facts about no single game stand on pictures the other pages do not show
    let mut spare = named.iter().map(|x| x.0).filter(|g| !out.iter().any(|p| p.id == log.games[*g].id)).collect::<Vec<_>>().into_iter();
    for p in out.iter_mut().filter(|p| p.id.is_empty()) {
        if let Some(g) = spare.next().or(top.map(|t| t.0)) {
            p.id = log.games[g].id.clone();
        }
    }
    if out.len() < least_pages {
        return None;
    }
    out.truncate(MOST_PAGES);
    let before = match period {
        Period::Year(y) => before(log, zone, y),
        Period::Month(..) => None,
    };
    let period = match period {
        Period::Year(y) => format!("{y:04}"),
        Period::Month(y, m) => format!("{y:04}-{m:02}"),
    };
    Some(Review {
        period,
        since: date_text(zone.day(log_start)),
        so_far: today < to,
        secs,
        games: rank.len() as u32,
        active_days: active as u32,
        before,
        top: named.iter().take(5).map(|(g, s)| Named { id: log.games[*g].id.clone(), title: log.games[*g].title.clone(), secs: *s }).collect(),
        pages: out,
    })
}

/// The years that can be told, newest first.
pub fn years(log: &PlayLog, zone: &Zone, now: i64) -> Vec<i32> {
    let (Some(a), Some(b)) = (log.rows.first(), log.rows.last()) else { return Vec::new() };
    let year = |t: i64| civil(zone.day(t.min(now))).0;
    // a session with a broken date must not make this walk through centuries
    let last = year(b.start.saturating_add_unsigned(b.secs));
    (year(a.start).max(last - 30)..=last).rev().filter(|y| review(log, zone, now, Period::Year(*y)).is_some()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LogRow;

    const H: i64 = 3600;

    fn at(y: i32, m: u32, d: i64, hour: i64) -> i64 {
        (first_day(y, m) + d - 1) * DAY + hour * H
    }

    /// Rows: (title, start, hours * 60 as minutes).
    fn log(rows: &[(&str, i64, u64)]) -> PlayLog {
        let mut l = PlayLog::default();
        for (title, start, mins) in rows {
            let game = l.games.iter().position(|g| g.title == *title).unwrap_or_else(|| {
                l.games.push(LogGame { id: format!("steam:{title}"), title: (*title).into(), ..Default::default() });
                l.games.len() - 1
            });
            l.rows.push(LogRow { game, start: *start, secs: mins * 60, ..Default::default() });
        }
        l.rows.sort_by_key(|r| r.start);
        l
    }

    fn game<'a>(l: &'a mut PlayLog, title: &str) -> &'a mut LogGame {
        l.games.iter_mut().find(|g| g.title == title).unwrap()
    }

    fn of(r: &Review, k: Kind) -> Option<&Page> {
        r.pages.iter().find(|p| p.kind == k)
    }

    /// 2026: Alpha in March to May, Beta new in June, Gamma back in September after ten months.
    fn full() -> PlayLog {
        let mut v = vec![("Gamma", at(2025, 11, 1, 18), 120)];
        for d in 1..=6 {
            v.push(("Alpha", at(2026, 3, d, 18), 180));
            v.push(("Alpha", at(2026, 5, d, 18), 60));
            v.push(("Beta", at(2026, 6, d, 18), 90));
        }
        v.push(("Beta", at(2026, 6, 20, 20), 420)); // until 03:00 of the 21st
        v.push(("Gamma", at(2026, 9, 3, 12), 200));
        log(&v)
    }

    const UTC: i32 = 0;

    fn year(l: &PlayLog, now: i64) -> Option<Review> {
        review(l, &Zone::fixed(UTC), now, Period::Year(2026))
    }

    #[test]
    fn a_full_year() {
        let mut l = full();
        game(&mut l, "Gamma").done = true;
        let r = year(&l, at(2027, 1, 5, 12)).unwrap();
        assert_eq!((r.secs, r.games, r.so_far, r.since.as_str()), ((18 + 6 + 9 + 7) * 3600 + 200 * 60, 3, false, "2025-11-01"));
        let kinds: Vec<Kind> = r.pages.iter().map(|p| p.kind).collect();
        assert_eq!(kinds, [Kind::Hours, Kind::Top, Kind::Month, Kind::Evening, Kind::Find, Kind::Back, Kind::Finished, Kind::Games]);
        let p = |k| of(&r, k).unwrap();
        assert_eq!((p(Kind::Top).title.as_str(), p(Kind::Top).secs, p(Kind::Top).count), ("Alpha", 24 * 3600, 12));
        assert_eq!((p(Kind::Month).date.as_str(), p(Kind::Month).title.as_str()), ("2026-03", "Alpha"));
        assert_eq!((p(Kind::Evening).date.as_str(), p(Kind::Evening).secs, p(Kind::Evening).late), ("2026-06-20", 7 * 3600, true));
        assert_eq!((p(Kind::Find).title.as_str(), p(Kind::Find).date.as_str()), ("Beta", "2026-06-01"));
        assert_eq!((p(Kind::Back).title.as_str(), p(Kind::Back).count, p(Kind::Back).date.as_str()), ("Gamma", 305, "2026-09-03"));
        assert_eq!((p(Kind::Finished).title.as_str(), p(Kind::Finished).date.as_str(), p(Kind::Finished).count), ("Gamma", "2026-09-03", 0));
        assert_eq!(p(Kind::Games).count, 3);
        assert!(r.pages.iter().all(|p| !p.id.is_empty()), "every page has a picture to ask for");
        assert_eq!(r.top[0].title, "Alpha");
    }

    #[test]
    fn too_little_or_too_early_is_not_offered() {
        let l = full();
        assert!(year(&l, at(2026, 11, 30, 23)).is_none(), "not before December");
        assert!(year(&l, at(2026, 12, 1, 0)).unwrap().so_far);
        assert!(year(&PlayLog::default(), at(2027, 1, 1, 0)).is_none());
        let few = log(&[("A", at(2026, 3, 1, 18), 600), ("B", at(2026, 4, 1, 18), 600)]);
        assert!(year(&few, at(2027, 1, 1, 0)).is_none(), "two days are no year");
        let short: Vec<_> = (1..=20).map(|d| ("A", at(2026, 3, d, 18), 5)).collect();
        assert!(year(&log(&short), at(2027, 1, 1, 0)).is_none(), "an hour or so in all");
        assert_eq!(years(&l, &Zone::fixed(0), at(2027, 1, 1, 0)), [2026]);
    }

    #[test]
    fn the_year_before_counts_only_when_hex_saw_all_of_it() {
        let now = at(2027, 1, 5, 12);
        let l = |rows: &[(&'static str, i64, u64)]| {
            let mut v: Vec<_> = (1..=6).flat_map(|d| [("A", at(2026, 3, d, 18), 60), ("B", at(2026, 7, d, 18), 50), ("C", at(2026, 9, d, 18), 40)]).collect();
            v.extend_from_slice(rows);
            log(&v)
        };
        let of_2025: Vec<_> = (1..=6).flat_map(|d| [("A", at(2025, 2, d, 18), 60), ("B", at(2025, 11, d, 18), 60)]).collect();
        let before = |l: &PlayLog| year(l, now).unwrap().before;
        assert_eq!(before(&l(&of_2025)), None, "Hex came in February 2025");
        let mut whole = of_2025.clone();
        whole.push(("A", at(2024, 12, 30, 18), 30));
        assert_eq!(before(&l(&whole)), Some(Before { year: 2025, secs: 12 * 3600, games: 2 }));
        let mut broken = l(&of_2025);
        broken.rows.insert(0, LogRow { start: 0, secs: 60, ..Default::default() });
        assert_eq!(before(&broken), None, "a session of 1970 is a broken date");
        assert_eq!(before(&l(&[("A", at(2024, 12, 30, 18), 30), ("A", at(2025, 5, 1, 18), 600)])), None, "one day is no year to compare with");
        assert_eq!(review(&l(&whole), &Zone::fixed(0), now, Period::Month(2026, 3)).and_then(|r| r.before), None);
    }

    #[test]
    fn a_session_over_new_year_is_shared_and_its_evening_stays_whole() {
        let mut v: Vec<_> = (1..=6).flat_map(|d| [("A", at(2026, 3, d, 18), 60), ("B", at(2026, 7, d, 18), 50), ("C", at(2026, 9, d, 18), 40)]).collect();
        v.push(("A", at(2026, 12, 31, 21), 5 * 60)); // until 02:00 on 1 January
        let l = log(&v);
        let r = year(&l, at(2027, 2, 1, 0)).unwrap();
        assert_eq!(r.secs, 6 * 150 * 60 + 3 * 3600, "three hours of it are 2026");
        let e = of(&r, Kind::Evening).unwrap();
        assert_eq!((e.date.as_str(), e.secs), ("2026-12-31", 5 * 3600));
        // in Moscow the year is over three hours earlier
        let msk = review(&l, &Zone::fixed(180), at(2027, 2, 1, 0), Period::Year(2026)).unwrap();
        assert_eq!(msk.secs, r.secs - 3 * 3600);
    }

    #[test]
    fn a_new_find_needs_proof() {
        let now = at(2027, 1, 5, 12);
        let title = |l: &PlayLog| year(l, now).and_then(|r| of(&r, Kind::Find).map(|p| p.title.clone()));
        let mut l = full();
        assert_eq!(title(&l).as_deref(), Some("Beta"));
        game(&mut l, "Beta").store_secs = 500 * 3600;
        assert_eq!(title(&l), None, "the store knows of 500 hours");
        game(&mut l, "Beta").store_secs = 17 * 3600;
        assert_eq!(title(&l).as_deref(), Some("Beta"), "the store agrees with Hex");
        game(&mut l, "Beta").imported = true;
        assert_eq!(title(&l), None, "played before Hex");
        // Hex itself is new: its first weeks are no finds, unless the game arrived later
        let mut v = Vec::new();
        for d in 1..=6 {
            v.extend([
                ("Alpha", at(2026, 3, d, 10), 200),
                ("Beta", at(2026, 3, d, 18), 90),
                ("Gamma", at(2026, 4, d, 1), 60),
                ("Alpha", at(2026, 5, d, 1), 60),
            ]);
        }
        let mut l = log(&v);
        assert_eq!(title(&l).as_deref(), Some("Gamma"), "a month after the start Hex can tell");
        game(&mut l, "Beta").added_at = Some(at(2026, 3, 1, 12));
        assert_eq!(title(&l).as_deref(), Some("Beta"));
    }

    #[test]
    fn a_game_without_a_name_counts_but_is_never_shown() {
        let mut l = full();
        game(&mut l, "Alpha").title.clear();
        let r = year(&l, at(2027, 1, 5, 12)).unwrap();
        assert_eq!((r.secs, r.games), ((18 + 6 + 9 + 7) * 3600 + 200 * 60, 3));
        assert!(r.pages.iter().all(|p| p.id != "steam:Alpha") && r.top.iter().all(|t| !t.title.is_empty()));
        assert_eq!(of(&r, Kind::Top).unwrap().title, "Beta");
        assert_eq!(of(&r, Kind::Month).unwrap().title, "");
    }

    #[test]
    fn two_games_at_once_are_one_long_evening_not_two() {
        let mut v: Vec<_> = (1..=6).flat_map(|d| [("A", at(2026, 3, d, 9), 60), ("B", at(2026, 7, d, 9), 50), ("C", at(2026, 9, d, 9), 40)]).collect();
        v.extend([("A", at(2026, 10, 1, 9), 180), ("B", at(2026, 10, 1, 10), 180)]);
        let r = year(&log(&v), at(2027, 1, 1, 0)).unwrap();
        let e = of(&r, Kind::Evening).unwrap();
        assert_eq!((e.secs, e.late), (4 * 3600, false), "and it was a morning");
    }

    #[test]
    fn months_and_period_names() {
        let l = full();
        let z = Zone::fixed(0);
        let r = review(&l, &z, at(2026, 7, 1, 0), Period::Month(2026, 6)).unwrap();
        assert_eq!((r.period.as_str(), of(&r, Kind::Month), r.pages.len()), ("2026-06", None, 3));
        assert!(review(&l, &z, at(2026, 6, 30, 12), Period::Month(2026, 6)).is_none(), "the month is not over");
        assert_eq!(
            (Period::parse("2026"), Period::parse("2026-06"), Period::parse("nonsense")),
            (Some(Period::Year(2026)), Some(Period::Month(2026, 6)), None)
        );
        assert!(Period::parse("99999").is_none());
    }

    #[test]
    fn broken_dates_do_no_harm() {
        let mut l = full();
        l.rows.insert(0, LogRow { start: i64::MIN / 4, secs: 60, ..Default::default() });
        l.rows.push(LogRow { start: i64::MAX - 10, secs: u64::MAX, ..Default::default() });
        let _ = years(&l, &Zone::fixed(0), at(2027, 1, 1, 0));
    }
}
