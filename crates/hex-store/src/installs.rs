//! When a game was installed on this PC, for the front of Home. A game bought long ago is not new to the library (`first_seen`), but its owner
//! looks for it right after the download. Only about this PC, so neither synced nor in a backup.

use super::{now_unix, Store};
use hex_core::{ScannedGame, Source};
use hex_platform::drives::is_away;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// `at`: unix time, 0 = it was there before Hex looked.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct Install {
    at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    dir: Option<PathBuf>,
}

/// Games added by hand have their own date, and an emulated game comes and goes with its file.
fn counts(g: &ScannedGame) -> bool {
    !matches!(g.source, Source::Custom | Source::Emulators)
}

impl Store {
    pub(super) fn installed_at(&self, id: &str) -> Option<i64> {
        self.lib.installs.get(id).map(|i| i.at).filter(|t| *t > 0)
    }

    /// Before a scan is applied: what is installed and has no entry was there already (the first scan with a build that notes this).
    pub(super) fn settle_installs(&mut self) {
        for (id, g) in &self.lib.scanned {
            if g.installed && counts(g) && !self.lib.installs.contains_key(id) {
                self.lib.installs.insert(id.clone(), Install { at: 0, dir: g.install_dir.clone() });
            }
        }
    }

    /// After a scan: what is installed now and was not gets its time. `fresh`: id prefixes of launchers that are new to Hex, whose games were there
    /// before. Says whether anything changed.
    pub(super) fn note_installs(&mut self, fresh: &[String]) -> bool {
        let before = self.lib.installs.clone();
        let scanned = &self.lib.scanned;
        // Steam lists a game as not installed while it updates: only a folder that is gone tells that the game was removed
        self.lib.installs.retain(|id, i| scanned.get(id).is_some_and(|g| g.installed) || i.dir.as_deref().is_some_and(|d| is_away(d) || d.is_dir()));
        let now = now_unix();
        for (id, g) in scanned.iter().filter(|(_, g)| g.installed && counts(g)) {
            let old = g.away.is_some() || fresh.iter().any(|p| id.starts_with(p.as_str()));
            let i = self.lib.installs.entry(id.clone()).or_insert_with(|| Install { at: if old { 0 } else { now }, dir: None });
            if g.install_dir.is_some() && i.dir != g.install_dir {
                i.dir = g.install_dir.clone();
            }
        }
        self.lib.installs != before
    }
}

#[cfg(test)]
#[path = "installs_tests.rs"]
mod tests;
