//! What an addon's developer sees: lines from `hex.log` / `console`, and the host's own notes (a refused call, a crash, a reload). Kept in
//! memory only, bounded per addon, and recorded only while developer mode is on.

use serde::Serialize;
use std::collections::{HashMap, VecDeque};

const MAX_LINES: usize = 300;
const MAX_TEXT: usize = 600;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Line {
    /// Grows by one per line of the addon: ask for "everything after the last one I have".
    pub seq: u64,
    /// Unix time, ms.
    pub at: u64,
    /// `debug` | `info` | `warn` | `error`
    pub level: &'static str,
    /// `addon` (its own words) or `hex` (the launcher's note about it)
    pub source: &'static str,
    pub text: String,
}

#[derive(Debug, Default)]
pub struct Logs {
    lines: HashMap<String, VecDeque<Line>>,
    seq: u64,
}

pub fn level_of(s: &str) -> &'static str {
    match s {
        "debug" => "debug",
        "warn" => "warn",
        "error" => "error",
        _ => "info",
    }
}

impl Logs {
    pub fn push(&mut self, id: &str, level: &'static str, source: &'static str, text: &str) {
        let text: String = text.chars().filter(|c| !c.is_control() || *c == '\n').take(MAX_TEXT).collect();
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
        self.seq += 1;
        let q = self.lines.entry(id.to_string()).or_default();
        if q.len() >= MAX_LINES {
            q.pop_front();
        }
        q.push_back(Line { seq: self.seq, at, level, source, text });
    }

    pub fn since(&self, id: &str, after: u64) -> Vec<Line> {
        self.lines.get(id).map(|q| q.iter().filter(|l| l.seq > after).cloned().collect()).unwrap_or_default()
    }

    pub fn clear(&mut self, id: &str) {
        self.lines.remove(id);
    }

    pub fn clear_all(&mut self) {
        self.lines.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_and_incremental() {
        let mut l = Logs::default();
        for i in 0..1000 {
            l.push("a.b", "info", "addon", &format!("{i}\u{1b}{}", "x".repeat(2000)));
        }
        let all = l.since("a.b", 0);
        assert_eq!(all.len(), MAX_LINES);
        assert!(all.iter().all(|x| x.text.chars().count() <= MAX_TEXT && !x.text.contains('\u{1b}')));
        assert_eq!(l.since("a.b", all[MAX_LINES - 1].seq - 2).len(), 2);
        assert!(l.since("c.d", 0).is_empty());
    }
}
