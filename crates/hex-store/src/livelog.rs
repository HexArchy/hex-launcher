//! Checkpoint of the play sessions that are open right now (`live-sessions.json`). A session is recorded when the game ends;
//! after a power cut, a system crash or a killed launcher that moment never comes, so the next start records what was
//! checkpointed. At most the last minute of play is lost instead of the whole session.

use crate::{persist, Store, StoreError};
use hex_core::Session;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct LiveFile {
    sessions: BTreeMap<String, Session>,
}

pub struct LiveSessions {
    path: PathBuf,
    open: Mutex<LiveFile>,
}

impl LiveSessions {
    /// Starts with no open session: call [`recover`] first for what the last run left behind.
    pub fn new(root: &Path) -> LiveSessions {
        LiveSessions { path: file(root), open: Mutex::default() }
    }

    /// The session of `id` as it stands now.
    pub fn note(&self, id: &str, s: Session) {
        let mut f = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        f.sessions.insert(id.to_string(), s);
        let _ = persist::write_json_atomic(&self.path, &*f); // the next checkpoint tries again
    }

    /// The session of `id` is in the library now.
    pub fn done(&self, id: &str) {
        let mut f = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        if f.sessions.remove(id).is_none() {
            return;
        }
        if f.sessions.is_empty() {
            remove(&self.path);
        } else {
            let _ = persist::write_json_atomic(&self.path, &*f);
        }
    }
}

fn file(root: &Path) -> PathBuf {
    root.join("live-sessions.json")
}

fn remove(path: &Path) {
    let _ = std::fs::remove_file(path);
    let _ = std::fs::remove_file(persist::backup_path(path));
}

/// Records the sessions a crashed run left open; returns how many. One that did reach the library (the crash came between the
/// two writes) is not counted twice. The checkpoint stays when the library cannot be written.
pub fn recover(root: &Path, store: &mut Store) -> Result<usize, StoreError> {
    let path = file(root);
    let left = persist::read_json_lenient::<LiveFile>(&path)?.0.unwrap_or_default();
    let mut n = 0;
    for (id, s) in left.sessions {
        if s.secs > 0 && !store.has_session(&id, s.start) {
            match store.record_session(&id, s) {
                Ok(()) => n += 1,
                Err(StoreError::UnknownGame(_)) => {} // a custom game removed since
                Err(e) => return Err(e),
            }
        }
    }
    remove(&path);
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Paths;

    #[test]
    fn an_interrupted_session_is_recorded_once_at_the_next_start() {
        let d = std::env::temp_dir().join(format!("hex-test-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let live = LiveSessions::new(&d);
        live.note("steam:1", Session { start: 1000, secs: 60 });
        live.note("steam:1", Session { start: 1000, secs: 7200 });
        live.note("epic:x", Session { start: 5000, secs: 300 });
        live.done("epic:x"); // ended normally
        drop(live); // power cut

        let mut st = Store::open(Paths::new(&d)).unwrap();
        assert_eq!(recover(&d, &mut st).unwrap(), 1);
        drop(st);
        let mut st = Store::open(Paths::new(&d)).unwrap();
        assert!(st.has_session("steam:1", 1000) && !st.has_session("epic:x", 5000));
        assert_eq!(recover(&d, &mut st).unwrap(), 0, "the checkpoint is gone");

        // recorded, then the crash came before the checkpoint was removed
        LiveSessions::new(&d).note("steam:1", Session { start: 1000, secs: 7200 });
        assert_eq!(recover(&d, &mut st).unwrap(), 0);
        assert_eq!(st.all_sessions().len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }
}
