//! Live state of Steam's downloads from `logs\content_log.txt`. Steam writes there each phase of an update and, about once a minute,
//! the download rate; the manifests only change at the start and the end. Bytes done are therefore an estimate: rate × time.

use crate::steam::{flag, verdict, Verdict};
use hex_core::{DownloadIssue, DownloadState};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// How much of an existing log is read at the first look.
const FIRST_READ: u64 = 2 << 20;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AppLog {
    /// What Steam does with this app now. `None`: nothing.
    pub phase: Option<DownloadState>,
    pub total: u64,
    /// Bytes at the start of this run plus rate × time since.
    pub done: f64,
    /// The text of an error Steam gave up with.
    pub error: Option<String>,
    /// Stopped by the user or by Steam's queue.
    pub suspended: bool,
    /// The game itself was worked on in this run, not only its workshop items: only then is a bad result about the game.
    app_run: bool,
    /// Steam starts the waiting update at this moment, on the log's own clock, and the same moment in Unix seconds once `settle` ran.
    due_log: Option<i64>,
    pub due_at: Option<i64>,
    downloading_since: Option<i64>,
}

#[derive(Debug, Default)]
pub struct Log {
    path: PathBuf,
    offset: u64,
    rest: String,
    pub apps: HashMap<u32, AppLog>,
    /// Workshop items are being updated.
    pub workshop: bool,
    /// Bytes per second, and the log time it was written at.
    rate: Option<(f64, i64)>,
    last_ts: i64,
    written: Option<SystemTime>,
}

/// `[2026-12-05 23:37:52] rest` -> (seconds on the log's own clock, rest)
fn stamp(line: &str) -> Option<(i64, &str)> {
    let (t, rest) = line.strip_prefix('[')?.split_once(']')?;
    let mut n = t.split(['-', ' ', ':']).map(|x| x.parse::<i64>().ok());
    let mut next = || n.next().flatten();
    let (y, m, d, h, mi, s) = (next()?, next()?, next()?, next()?, next()?, next()?);
    // days since 1970 (civil calendar)
    let (yy, mm) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let days = 365 * yy + yy / 4 - yy / 100 + yy / 400 + (153 * mm + 2) / 5 + d - 1 - 719_468;
    Some((days * 86400 + h * 3600 + mi * 60 + s, rest.trim()))
}

fn phase(text: &str) -> Option<DownloadState> {
    let has = |w: &str| text.split(',').any(|p| p.trim() == w);
    if has("Downloading") {
        Some(DownloadState::Downloading)
    } else if has("Committing") || has("Staging") {
        Some(DownloadState::Installing)
    } else if has("Verifying Installed") || has("Validating") {
        Some(DownloadState::Verifying)
    } else if has("Running Update") {
        Some(DownloadState::Preparing)
    } else {
        None
    }
}

/// `download 12/345, store ...` -> (12, 345)
fn pair(text: &str, word: &str) -> Option<(u64, u64)> {
    let t = &text[text.find(&format!("{word} "))? + word.len() + 1..];
    let (a, b) = t.split([',', ' ']).next()?.split_once('/')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

/// `Update Required,Update Started, (Update delayed for 30 secs)` -> 30
fn delay(text: &str) -> Option<i64> {
    let secs = text.contains("Update Required").then(|| text.split("(Update delayed for ").nth(1))??.split(' ').next()?.parse().ok()?;
    (1..=14 * 86_400).contains(&secs).then_some(secs)
}

/// `... (result No Error, state 0xc)` -> 12, the app's `StateFlags`
fn state_of(text: &str) -> Option<u32> {
    let hex = text.split("state 0x").nth(1)?;
    u32::from_str_radix(hex.split(|c: char| !c.is_ascii_hexdigit()).next()?, 16).ok()
}

impl Log {
    pub fn new(path: PathBuf) -> Log {
        Log { path, ..Default::default() }
    }

    /// Steam is not running: whatever the log said last is over.
    pub fn stopped(&mut self) {
        self.workshop = false;
        self.rate = None;
        for a in self.apps.values_mut() {
            a.phase = None;
            a.downloading_since = None;
        }
    }

    /// A new Steam tries everything again: what the last one gave up with is history.
    fn started(&mut self) {
        self.stopped();
        for a in self.apps.values_mut() {
            a.error = None;
            a.app_run = false;
            (a.due_log, a.due_at) = (None, None);
        }
    }

    /// Reads what was added since the last call. A missing log is not an error (it appears with the first download).
    pub fn refresh(&mut self) {
        let Ok(m) = std::fs::metadata(&self.path) else { return };
        let len = m.len();
        if len < self.offset {
            // Steam started a new file
            let path = std::mem::take(&mut self.path);
            *self = Log::new(path);
        }
        if len == self.offset {
            return;
        }
        let first = self.offset == 0;
        let from = if first { len.saturating_sub(FIRST_READ) } else { self.offset };
        let Ok(bytes) = read_from(&self.path, from, len - from) else { return };
        self.offset = from + bytes.len() as u64;
        self.written = m.modified().ok();
        let mut text = std::mem::take(&mut self.rest) + &String::from_utf8_lossy(&bytes);
        self.rest = text.split_off(text.rfind('\n').map_or(0, |i| i + 1));
        for line in text.lines().skip(usize::from(first && from > 0)) {
            self.line(line);
        }
        self.settle();
    }

    /// Turns the start times just read into Unix time, once: worked out at every look they would wander by seconds, and with them the list.
    /// The file's own time stands for its last line, so the log's clock (local time) needs no time zone.
    fn settle(&mut self) {
        let Some(written) = self.written.and_then(|w| w.duration_since(SystemTime::UNIX_EPOCH).ok()) else { return };
        for a in self.apps.values_mut() {
            if let Some(due) = a.due_log.take() {
                let at = written.as_secs() as i64 + due - self.last_ts;
                a.due_at = Some((at + 30).div_euclid(60) * 60);
            }
        }
    }

    pub fn line(&mut self, line: &str) {
        let Some((ts, t)) = stamp(line) else { return };
        self.last_ts = ts;
        if let Some(r) = t.strip_prefix("Current download rate:") {
            let Some(mbps) = r.split_whitespace().next().and_then(|x| x.parse::<f64>().ok()) else { return };
            let bps = mbps * 125_000.0;
            self.count(ts, bps);
            self.rate = Some((bps, ts));
        } else if t.starts_with("Client version:") {
            self.started();
        } else if let Some(r) = t.strip_prefix("AppID ") {
            let Some((id, r)) = r.split_once(' ') else { return };
            let Ok(id) = id.parse::<u32>() else { return };
            if let Some(p) = r.strip_prefix("Workshop update changed :") {
                self.workshop = phase(p).is_some();
                return;
            }
            self.app_line(id, r, ts);
        }
    }

    fn app_line(&mut self, id: u32, r: &str, ts: i64) {
        let rate = self.rate;
        let a = self.apps.entry(id).or_default();
        if let Some(p) = r.strip_prefix("App update changed :") {
            a.app_run |= p.contains("Running Update");
            if p.contains("Stopping") {
                return;
            }
            let was = a.phase;
            a.phase = phase(p);
            if a.phase == Some(DownloadState::Downloading) {
                a.downloading_since.get_or_insert(ts);
            } else if let Some(since) = a.downloading_since.take() {
                if let Some((bps, at)) = rate {
                    a.done += bps * (ts - at.max(since)).max(0) as f64;
                }
                if was == Some(DownloadState::Downloading) && a.phase == Some(DownloadState::Installing) {
                    a.done = a.total as f64;
                }
            }
        } else if let Some(p) = r.strip_prefix("update started :") {
            // nothing to fetch: the work is unpacking
            let (done, total) = pair(p, "download").filter(|x| x.1 > 0).or(pair(p, "stage")).unwrap_or_default();
            *a = AppLog { phase: a.phase.or(Some(DownloadState::Preparing)), total, done: done as f64, app_run: true, ..Default::default() };
        } else if let Some(p) = r.strip_prefix("scheduler finished :") {
            a.phase = None;
            a.downloading_since = None;
            let result = p.split("(result ").nth(1).and_then(|x| x.split([',', ')']).next()).unwrap_or("").trim();
            a.suspended = result == "Suspended";
            let ours = std::mem::take(&mut a.app_run)
                || matches!(verdict(result), Verdict::Bad(DownloadIssue::NoSpace | DownloadIssue::DiskError))
                || state_of(p).is_some_and(|s| s & flag::UPDATE_REQUIRED != 0);
            a.error = (ours && !matches!(result, "" | "No Error" | "Suspended" | "Canceled")).then(|| result.to_string());
        } else if let Some(p) = r.strip_prefix("state changed :") {
            (a.due_log, a.due_at) = (delay(p).map(|n| ts + n), None);
        } else if r.starts_with("scheduler update :") {
            (a.due_log, a.due_at) = (None, None);
            a.suspended = false;
            a.error = None;
        }
    }

    /// The rate line speaks about the time since the one before it.
    fn count(&mut self, ts: i64, bps: f64) {
        let last = self.rate.map_or(i64::MIN, |r| r.1);
        for a in self.apps.values_mut() {
            if let Some(since) = a.downloading_since {
                a.done += bps * (ts - since.max(last)).max(0) as f64;
            }
        }
    }

    /// (bytes done, total, bytes per second) of an app, up to this moment.
    pub fn progress(&self, id: u32, now: SystemTime) -> (Option<u64>, Option<u64>, Option<u64>) {
        let Some(a) = self.apps.get(&id).filter(|a| a.total > 0) else { return (None, None, None) };
        let (mut done, mut speed) = (a.done, None);
        if let (Some(since), Some((bps, at)), Some(w)) = (a.downloading_since, self.rate, self.written) {
            let after = now.duration_since(w).map_or(0, |d| d.as_secs() as i64) + self.last_ts;
            // a rate older than three minutes says nothing about now
            if after - at < 180 {
                done += bps * (after - at.max(since)).max(0) as f64;
                speed = Some(bps as u64);
            }
        }
        // an estimate never claims to be finished
        let cap = if a.phase == Some(DownloadState::Downloading) { a.total as f64 * 0.99 } else { a.total as f64 };
        (Some(done.min(cap) as u64), Some(a.total), speed)
    }
}

fn read_from(p: &Path, from: u64, len: u64) -> std::io::Result<Vec<u8>> {
    let mut f = std::fs::File::open(p)?;
    f.seek(SeekFrom::Start(from))?;
    let mut v = Vec::new();
    f.take(len).read_to_end(&mut v)?;
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn feed(l: &mut Log, s: &str) {
        s.lines().for_each(|x| l.line(x));
    }

    #[test]
    fn follows_one_download() {
        let mut l = Log::default();
        feed(
            &mut l,
            "[2026-12-23 04:00:00] AppID 570 App update changed : Running Update,\n\
             [2026-12-23 04:00:01] AppID 570 update started : download 0/100000000, store 0/0, reuse 0/0, delta 0/0, stage 0/300000000 \n\
             [2026-12-23 04:00:02] AppID 570 App update changed : Running Update,Preallocating,",
        );
        assert_eq!(l.apps[&570].phase, Some(DownloadState::Preparing));
        feed(
            &mut l,
            "[2026-12-23 04:00:10] AppID 570 App update changed : Running Update,Downloading,Staging,\n[2026-12-23 04:00:20] Current download rate: 8.000 Mbps",
        );
        // 10 s at 1 MB/s, then 5 s on
        l.written = Some(SystemTime::UNIX_EPOCH);
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(5);
        assert_eq!(l.progress(570, now), (Some(15_000_000), Some(100_000_000), Some(1_000_000)));
        assert_eq!(l.progress(570, now + Duration::from_secs(9999)).2, None, "an old rate is not shown");
        feed(&mut l, "[2026-12-23 04:01:00] AppID 570 App update changed : Running Update,Committing,");
        assert_eq!((l.apps[&570].phase, l.progress(570, now).0), (Some(DownloadState::Installing), Some(100_000_000)));
        feed(&mut l, "[2026-12-23 04:01:02] AppID 570 App update changed : None\n[2026-12-23 04:01:02] AppID 570 scheduler finished : removed from schedule (result No Error, state 0xc) ");
        assert_eq!((l.apps[&570].phase, l.apps[&570].error.clone()), (None, None));
    }

    #[test]
    fn suspended_failed_and_restarted() {
        let mut l = Log::default();
        feed(&mut l, "[2026-12-05 23:38:06] AppID 1 App update changed : Running Update,Stopping,\n[2026-12-05 23:38:06] AppID 1 scheduler finished : staying in schedule (result Suspended, state 0x1a) ");
        assert!(l.apps[&1].suspended && l.apps[&1].error.is_none());
        feed(&mut l, "[2026-12-05 23:39:00] AppID 1 scheduler finished : staying in schedule (result Not enough disk space, state 0x1a) ");
        assert_eq!(l.apps[&1].error.as_deref(), Some("Not enough disk space"));
        feed(&mut l, "[2026-12-05 23:40:00] AppID 1 App update changed : Running Update,Downloading,\n[2026-12-05 23:41:00] Client version: 1700000000");
        assert_eq!(l.apps[&1].phase, None);
    }

    #[test]
    fn a_bad_result_is_the_games_own_only_when_the_game_was_worked_on() {
        let mut l = Log::default();
        let result = |l: &mut Log, id: u32, r: &str| {
            feed(l, &format!("[2026-12-05 23:39:00] AppID {id} scheduler finished : removed from schedule (result {r})"));
            l.apps[&id].error.clone()
        };
        for state in ["0x0", "0xc", "0x4"] {
            assert_eq!(result(&mut l, 1, &format!("No connection, state {state}")), None, "workshop items only");
        }
        assert_eq!(result(&mut l, 1, "Disk write failure, state 0x4").as_deref(), Some("Disk write failure"));
        assert_eq!(result(&mut l, 1, "Something new, state 0x6").as_deref(), Some("Something new"));
        feed(&mut l, "[2026-12-05 23:40:00] AppID 1 App update changed : Running Update,");
        assert_eq!(result(&mut l, 1, "No connection, state 0x4").as_deref(), Some("No connection"));
        assert_eq!(result(&mut l, 1, "No connection, state 0x4"), None, "the next run is another one");
        feed(&mut l, "[2026-12-05 23:41:00] AppID 1 update started : download 0/10, store 0/0, stage 0/3");
        assert!(result(&mut l, 1, "Corrupt disk, state 0x4").is_some());
        feed(&mut l, "[2026-12-05 23:42:00] Client version: 1700000000");
        assert_eq!(l.apps[&1].error, None, "a new Steam begins anew");
    }

    #[test]
    fn the_start_of_a_waiting_update_is_worked_out_once() {
        const WAITS: &str = "[2026-12-23 04:00:00] AppID 7 state changed : Update Required,Update Optional,Update Started, (Update delayed for 18000 secs)";
        let mut l = Log::default();
        let at = |l: &mut Log, unix: u64, lines: &str| {
            feed(l, lines);
            l.written = Some(SystemTime::UNIX_EPOCH + Duration::from_secs(unix));
            l.settle();
            l.apps[&7].due_at
        };
        // ten seconds of the log came after that line
        assert_eq!(at(&mut l, 1_000_010, &format!("{WAITS}\n[2026-12-23 04:00:10] something")), Some(1_018_020), "a full minute");
        assert_eq!(at(&mut l, 1_000_100, "[2026-12-23 04:01:55] something"), Some(1_018_020), "later lines do not move it");
        for ends in [
            "AppID 7 scheduler update : Priority First, 0 seconds",
            "AppID 7 state changed : Fully Installed,",
            "AppID 7 update started : download 0/10, store 0/0, stage 0/3",
            "Client version: 1700000000",
        ] {
            assert!(at(&mut l, 1_000_000, WAITS).is_some());
            assert_eq!(at(&mut l, 1_000_200, &format!("[2026-12-23 04:05:00] {ends}")), None, "{ends}");
        }
        for n in ["0", "-5", "1209601", "soon"] {
            assert_eq!(at(&mut l, 1_000_000, &WAITS.replace("18000", n)), None, "{n}");
        }
        assert_eq!(at(&mut l, 1_000_000, &WAITS.replace("Update Required,", "")), None);
    }

    #[test]
    fn workshop_is_noticed_and_junk_is_ignored() {
        let mut l = Log::default();
        feed(&mut l, "\nnonsense\n[bad] AppID 1 x\n[2026-12-05 23:16:16] AppID 431960 Workshop update changed : Running Update,Downloading,Staging,");
        assert!(l.workshop && l.apps.is_empty());
        feed(&mut l, "[2026-12-05 23:16:43] AppID 431960 Workshop update changed : None");
        assert!(!l.workshop);
    }

    #[test]
    fn the_clock_crosses_a_year() {
        let a = stamp("[2026-12-31 23:59:59] x").unwrap().0;
        assert_eq!(stamp("[2027-01-01 00:00:00] x").unwrap().0 - a, 1);
        assert_eq!(stamp("[1970-01-01 00:00:01] x").unwrap().0, 1);
    }
}
