//! What Steam waits for while it starts a game, from its own log (`logs/console_log.txt`):
//! `GameAction [AppID 570, ActionID 3] : LaunchApp waiting for user response to ShowEula ""`, later
//! `... continues with user response "ShowEula"`. Read only; the answer is given in Steam's window.

use super::watch::Kind;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Task {
    pub kind: Kind,
    /// Many of these go on by themselves after a moment: only one that stays is a question.
    pub hold: Duration,
}

/// `None`: never a question.
fn task(name: &str) -> Option<Task> {
    let (kind, ms) = match name {
        "ShowEula" => (Kind::Agreement, 400),
        "ShowLaunchOption" | "ShowVROculusOnly" => (Kind::LaunchChoice, 400),
        "ShowGameArgs" => (Kind::Arguments, 400),
        "SynchronizingCloud" | "SynchronizingControllerConfig" => (Kind::Cloud, 1500),
        "KickingOtherSession" | "ShowCDKey" | "ShowDurationControl" | "RunningInstallScript" | "Failed" => (Kind::Window, 700),
        "ShowInterstitials" | "ProcessingShaderCache" => (Kind::Window, 6000),
        _ => return None, // CreatingProcess is answered by Steam itself at once
    };
    Some(Task { kind, hold: Duration::from_millis(ms) })
}

/// Follows the log from the moment it was opened.
pub struct Console {
    path: PathBuf,
    offset: u64,
    rest: String,
    app: u32,
    now: Option<Task>,
}

impl Console {
    pub fn new(root: &Path, app: u32) -> Console {
        let path = root.join("logs").join("console_log.txt");
        let offset = std::fs::metadata(&path).map_or(0, |m| m.len());
        Console { path, offset, rest: String::new(), app, now: None }
    }

    /// The question open now.
    pub fn waiting(&mut self) -> Option<Task> {
        let len = std::fs::metadata(&self.path).map_or(0, |m| m.len());
        if len < self.offset {
            self.offset = 0; // Steam began a new file
            self.rest.clear();
        }
        if len > self.offset {
            let mut bytes = Vec::new();
            let read = std::fs::File::open(&self.path).and_then(|mut f| {
                f.seek(SeekFrom::Start(self.offset))?;
                f.take(1 << 20).read_to_end(&mut bytes)
            });
            if read.is_ok() {
                self.offset += bytes.len() as u64;
                self.feed(&String::from_utf8_lossy(&bytes));
            }
        }
        self.now
    }

    fn feed(&mut self, text: &str) {
        let mut all = std::mem::take(&mut self.rest) + text;
        self.rest = all.split_off(all.rfind('\n').map_or(0, |i| i + 1));
        for l in all.lines() {
            let Some((head, what)) = l.split_once("] : LaunchApp ") else { continue };
            let id = head.split_once("[AppID ").and_then(|x| x.1.split(',').next()).and_then(|n| n.trim().parse::<u32>().ok());
            if id != Some(self.app) {
                continue;
            }
            if let Some(r) = what.strip_prefix("waiting for user response to ") {
                self.now = task(r.split_whitespace().next().unwrap_or(""));
            } else if what.starts_with("changed task to Failed") {
                self.now = task("Failed");
            } else if what.starts_with("continues with") || what.starts_with("changed task to") {
                self.now = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_one_game_through_its_questions() {
        let mut c = Console::new(Path::new("/nowhere"), 570);
        let mut kind = |s: &str| {
            c.feed(s);
            c.now.map(|t| t.kind)
        };
        let l = |app: u32, what: &str| format!("[2026-12-16 22:42:37] GameAction [AppID {app}, ActionID 4] : LaunchApp {what}\r\n");
        assert_eq!(kind(&l(570, "changed task to ShowEula with \"\"")), None);
        assert_eq!(kind(&l(570, "waiting for user response to ShowEula \"\"")), Some(Kind::Agreement));
        assert_eq!(kind(&l(730, "continues with user response \"ShowEula\"")), Some(Kind::Agreement), "another game's line");
        assert_eq!(kind(&l(570, "continues with user response \"ShowEula\"")), None);
        // two in a row
        assert_eq!(kind(&l(570, "waiting for user response to ShowLaunchOption \"\"")), Some(Kind::LaunchChoice));
        let half = l(570, "continues with user response \"ShowLaunchOption\"");
        assert_eq!(kind(&half[..60]), Some(Kind::LaunchChoice));
        assert_eq!(kind(&half[60..]), None);
        assert_eq!(kind(&l(570, "waiting for user response to CreatingProcess \"\"")), None);
        assert_eq!(kind(&l(570, "changed task to Failed with \"\"")), Some(Kind::Window));
    }

    #[test]
    fn reads_only_what_is_new() {
        let dir = std::env::temp_dir().join(format!("hex-console-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("logs")).unwrap();
        let f = dir.join("logs").join("console_log.txt");
        let line = "[x] GameAction [AppID 5, ActionID 1] : LaunchApp waiting for user response to ShowEula \"\"\n";
        std::fs::write(&f, line).unwrap();
        let mut c = Console::new(&dir, 5);
        assert_eq!(c.waiting(), None, "an old question");
        std::fs::write(&f, format!("{line}{line}")).unwrap();
        assert_eq!(c.waiting().map(|t| t.kind), Some(Kind::Agreement));
        let _ = std::fs::remove_dir_all(dir);
    }
}
