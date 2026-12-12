//! Audit log of every MCP call: one JSON line per call in `mcp-audit.jsonl` (kept short: the last `KEEP` entries), shown in Settings.
//! Arguments are summarised in a few words (a game title, a search term); tokens and paths never get here.
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

pub const KEEP: usize = 300;
const FILE: &str = "mcp-audit.jsonl";
const MAX_FILE: u64 = 192 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditEntry {
    /// unix seconds
    pub at: i64,
    pub client: String,
    pub tool: String,
    /// ok | denied | limited | invalid | error | rejected
    pub outcome: String,
    pub note: String,
}

/// Anything that ends up in the log is one short line of plain text.
pub fn tidy(s: &str, max: usize) -> String {
    let t: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() > max {
        let mut c: String = t.chars().take(max - 1).collect();
        c.push('…');
        c
    } else {
        t
    }
}

pub struct AuditLog {
    path: Option<PathBuf>,
    inner: Mutex<VecDeque<AuditEntry>>,
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

impl AuditLog {
    /// In memory only (tests).
    pub fn memory() -> AuditLog {
        AuditLog { path: None, inner: Mutex::new(VecDeque::new()) }
    }

    pub fn open(root: &std::path::Path) -> AuditLog {
        let path = root.join(FILE);
        let mut v: VecDeque<AuditEntry> = std::fs::read_to_string(&path)
            .map(|s| s.lines().filter_map(|l| serde_json::from_str(l).ok()).collect())
            .unwrap_or_default();
        while v.len() > KEEP {
            v.pop_front();
        }
        AuditLog { path: Some(path), inner: Mutex::new(v) }
    }

    pub fn record(&self, client: &str, tool: &str, outcome: &str, note: &str) {
        let e = AuditEntry { at: now(), client: tidy(client, 40), tool: tidy(tool, 40), outcome: outcome.into(), note: tidy(note, 120) };
        let mut g = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        g.push_back(e.clone());
        let trimmed = g.len() > KEEP;
        while g.len() > KEEP {
            g.pop_front();
        }
        if let Some(p) = &self.path {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if trimmed || std::fs::metadata(p).map(|m| m.len() > MAX_FILE).unwrap_or(false) {
                let text: String = g.iter().filter_map(|x| serde_json::to_string(x).ok()).map(|l| l + "\n").collect();
                let _ = std::fs::write(p, text);
            } else if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
                if let Ok(l) = serde_json::to_string(&e) {
                    let _ = writeln!(f, "{l}");
                }
            }
        }
    }

    /// Newest first.
    pub fn recent(&self, n: usize) -> Vec<AuditEntry> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner()).iter().rev().take(n).cloned().collect()
    }

    pub fn clear(&self) {
        self.inner.lock().unwrap_or_else(|p| p.into_inner()).clear();
        if let Some(p) = &self.path {
            let _ = std::fs::remove_file(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tidy_is_one_short_line() {
        assert_eq!(tidy("a\nb\t c", 20), "a b c");
        assert_eq!(tidy("abcdefghij", 5), "abcd…");
    }

    #[test]
    fn keeps_the_last_entries_newest_first_and_survives_reopen() {
        let dir = std::env::temp_dir().join(format!("hex-audit-test-{}", crate::auth::random_hex(4)));
        let log = AuditLog::open(&dir);
        for i in 0..KEEP + 20 {
            log.record("c", "list_games", "ok", &format!("n{i}"));
        }
        let r = log.recent(3);
        assert_eq!(r[0].note, format!("n{}", KEEP + 19));
        assert_eq!(log.recent(10_000).len(), KEEP);
        let again = AuditLog::open(&dir);
        assert_eq!(again.recent(1)[0].note, format!("n{}", KEEP + 19));
        again.clear();
        assert!(again.recent(5).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
