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
    /// ok | denied | limited | invalid | error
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
    /// Lines in the file now: appends until it holds twice `KEEP`, then one atomic rewrite back to `KEEP` (not one per call).
    file_lines: std::sync::atomic::AtomicUsize,
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

impl AuditLog {
    /// In memory only (tests).
    pub fn memory() -> AuditLog {
        AuditLog { path: None, inner: Mutex::new(VecDeque::new()), file_lines: Default::default() }
    }

    pub fn open(root: &std::path::Path) -> AuditLog {
        let path = root.join(FILE);
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let lines = text.lines().count();
        let mut v: VecDeque<AuditEntry> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
        while v.len() > KEEP {
            v.pop_front();
        }
        AuditLog { path: Some(path), inner: Mutex::new(v), file_lines: lines.into() }
    }

    pub fn record(&self, client: &str, tool: &str, outcome: &str, note: &str) {
        let e = AuditEntry { at: now(), client: tidy(client, 40), tool: tidy(tool, 40), outcome: outcome.into(), note: tidy(note, 120) };
        let mut g = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        g.push_back(e.clone());
        while g.len() > KEEP {
            g.pop_front();
        }
        if let Some(p) = &self.path {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            use std::sync::atomic::Ordering::Relaxed;
            if self.file_lines.load(Relaxed) >= 2 * KEEP || std::fs::metadata(p).map(|m| m.len() > MAX_FILE).unwrap_or(false) {
                // rewrite to the last KEEP entries through a temp file: a crash mid-write never leaves a truncated log
                let text: String = g.iter().filter_map(|x| serde_json::to_string(x).ok()).map(|l| l + "\n").collect();
                let tmp = p.with_extension("jsonl.tmp");
                if std::fs::write(&tmp, text).is_ok() && std::fs::rename(&tmp, p).is_ok() {
                    self.file_lines.store(g.len(), Relaxed);
                } else {
                    let _ = std::fs::remove_file(&tmp);
                }
            } else if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
                if let Ok(l) = serde_json::to_string(&e) {
                    if writeln!(f, "{l}").is_ok() {
                        self.file_lines.fetch_add(1, Relaxed);
                    }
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
            self.file_lines.store(0, std::sync::atomic::Ordering::Relaxed);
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
        // the file is rewritten only now and then, never grows past twice KEEP lines
        for i in 0..3 * KEEP {
            again.record("c", "list_games", "ok", &format!("m{i}"));
        }
        let lines = std::fs::read_to_string(dir.join("mcp-audit.jsonl")).map(|t| t.lines().count()).unwrap_or(0);
        assert!((KEEP..=2 * KEEP).contains(&lines), "{lines}");
        assert_eq!(AuditLog::open(&dir).recent(KEEP).len(), KEEP);
        again.clear();
        assert!(again.recent(5).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
