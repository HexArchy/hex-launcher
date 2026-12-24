//! Games whose anti-cheat blocks them under Proton, from a community list that is part of Hex (`anticheat.txt`, made by
//! `tools/anticheat.mjs`; source and licence are named in it). Nothing is fetched.
//!
//! A list ages, so it speaks only when it is sure: not when it is old itself, not against Valve, who tried the game on a Deck, and for a
//! game that merely "does not work" only when the entry is recent or the reports of the players agree.

use crate::extras::days_from_civil;
use serde::Serialize;

const LIST: &str = include_str!("anticheat.txt");
const DAY: i64 = 24 * 3600;
/// After this Hex says nothing about anti-cheat until a version with a newer list.
const LIST_KEEPS: i64 = 18 * 30 * DAY;
/// How long before the day of the list an entry may have changed last to count without a second source.
const RECENT: i64 = 24 * 30 * DAY;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Blocks {
    /// The game does not run at all.
    All,
    /// It may start, but nobody from Linux gets into the online part.
    Online,
}

/// `2026-12-03` or `2026-12`, as Unix seconds.
fn unix(date: &str) -> Option<i64> {
    let mut p = date.split('-').map(|n| n.parse::<i64>().ok());
    let (y, m) = (p.next()??, p.next()??);
    Some(days_from_civil(y, m, p.next().flatten().unwrap_or(1)) * DAY)
}

/// The day of the list.
pub fn listed_at() -> &'static str {
    LIST.lines().next().unwrap_or("").trim_start_matches(['#', ' ']).trim()
}

/// Whether the developer refuses Linux, and whether the entry is recent.
fn entry(list: &str, appid: u32, day: i64) -> Option<(bool, bool)> {
    let mut row =
        list.lines().filter(|l| !l.starts_with('#')).map(str::split_whitespace).find(|r| r.clone().next().and_then(|a| a.parse().ok()) == Some(appid))?;
    let (kind, at) = (row.nth(1)?, unix(row.next()?)?);
    Some((kind == "D", day - at < RECENT))
}

/// `tier`: ProtonDB's, `deck`: Valve's rating (1 not supported, 2 playable, 3 verified), `now`: Unix seconds.
pub fn blocks(appid: u32, tier: Option<&str>, deck: Option<u8>, now: i64) -> Option<Blocks> {
    judge(LIST, unix(listed_at())?, appid, tier, deck, now)
}

fn judge(list: &str, day: i64, appid: u32, tier: Option<&str>, deck: Option<u8>, now: i64) -> Option<Blocks> {
    if now - day > LIST_KEEPS || deck.is_some_and(|d| d > 1) {
        return None;
    }
    let (refused, recent) = entry(list, appid, day)?;
    let fails = tier == Some("borked");
    let runs = matches!(tier, Some("platinum" | "gold" | "silver"));
    if !refused && !fails && (runs || !recent) {
        return None;
    }
    Some(if fails { Blocks::All } else { Blocks::Online })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: &str = "# 2026-12-03\n10 D 2024-01\n20 B 2024-01\n30 B 2026-01\n";

    #[test]
    fn only_a_sure_entry_speaks() {
        let day = unix("2026-12-03").unwrap();
        let ask = |id, tier, deck| judge(SMALL, day, id, tier, deck, day + 30 * DAY);
        assert_eq!(ask(10, None, None), Some(Blocks::Online), "refused by the developer");
        assert_eq!(ask(10, Some("gold"), None), Some(Blocks::Online), "it starts, but nobody plays online");
        assert_eq!(ask(10, Some("borked"), None), Some(Blocks::All));
        assert_eq!((ask(10, None, Some(1)), ask(10, None, Some(2)), ask(10, None, Some(3))), (Some(Blocks::Online), None, None));
        assert_eq!((ask(20, None, None), ask(20, Some("gold"), None)), (None, None), "an old entry alone");
        assert_eq!(ask(20, Some("borked"), None), Some(Blocks::All), "two sources agree");
        assert_eq!((ask(30, None, None), ask(30, Some("silver"), None)), (Some(Blocks::Online), None), "players say otherwise");
        assert_eq!(ask(1, Some("borked"), None), None);
        assert_eq!(judge(SMALL, day, 10, None, None, day + LIST_KEEPS + DAY), None, "an old list");
    }

    #[test]
    fn the_list_in_hex_is_whole() {
        let day = unix(listed_at()).unwrap();
        assert!(day > unix("2026-12-01").unwrap());
        assert!(LIST.contains("MIT licence, Copyright"));
        let rows: Vec<&str> = LIST.lines().filter(|l| !l.starts_with('#')).collect();
        assert!(rows.len() > 200);
        for r in &rows {
            let id = r.split(' ').next().unwrap().parse().unwrap();
            assert!(entry(LIST, id, day).is_some(), "{r}");
        }
        assert_eq!(blocks(271590, Some("gold"), None, day), Some(Blocks::Online), "Grand Theft Auto V");
        assert_eq!(blocks(1145360, Some("platinum"), None, day), None);
    }
}
