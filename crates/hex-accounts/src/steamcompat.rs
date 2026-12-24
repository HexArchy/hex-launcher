//! The Proton version of one game, set in Steam's own settings (`hex_platform::steam::compat` knows the text).
//!
//! Steam writes `config.vdf` when it ends, so it is changed only while Steam is closed, in the steps of [`crate::steamentry`]: try the
//! edit, close Steam, read the file again, copy it to `config.vdf.hex-bak`, new file by rename, start Steam. The file holds a sign-in as
//! well: copy and new file keep its permissions, and nothing of it reaches a log.

use crate::steamentry::EntryError;
use crate::steamswitch::{close, may_close, SteamEnv, SwitchError};
use hex_platform::steam::compat;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

const MAX_BYTES: u64 = 32 << 20;
const WRITE: EntryError = EntryError::Steam("write-failed");

fn read(path: &Path) -> Result<String, EntryError> {
    let f = std::fs::File::open(path).map_err(|_| EntryError::Unreadable)?;
    let mut b = Vec::new();
    f.take(MAX_BYTES + 1).read_to_end(&mut b).map_err(|_| EntryError::Unreadable)?;
    String::from_utf8(b).ok().filter(|t| t.len() as u64 <= MAX_BYTES).ok_or(EntryError::Unreadable)
}

fn file(root: &Path) -> PathBuf {
    let p = root.join("config").join("config.vdf");
    // a link is followed, so that it stays one
    std::fs::canonicalize(&p).unwrap_or(p)
}

/// The version chosen for a game in Steam. A running Steam may know better: it writes the file now and then.
pub fn chosen(root: &Path, appid: u32) -> Option<String> {
    compat::chosen(&read(&file(root)).ok()?, appid)
}

/// `None`: as Steam decides.
pub fn choose(env: &dyn SteamEnv, appid: u32, tool: Option<&str>, wait: Duration) -> Result<(), EntryError> {
    let path = file(&env.root());
    let edit = || {
        let old = read(&path)?;
        let new = compat::with_choice(&old, appid, tool).ok_or(EntryError::Unreadable)?;
        Ok::<_, EntryError>((new != old).then_some(new))
    };
    may_close(env)?;
    edit()?;
    let was = close(env, wait)?;
    let done = edit().and_then(|new| match new {
        // somebody has started it again meanwhile: it would write its own file over this one
        Some(_) if env.running() => Err(EntryError::Steam("shutdown-failed")),
        Some(new) => write(&path, new.as_bytes()).map_err(|_| WRITE),
        None => Ok(()),
    });
    // whatever happened, Steam comes back the way it was
    let started = was.map_or(Ok(()), |silent| env.start(silent));
    done.and(started.map_err(|_| SwitchError::StartFailed.into()))
}

fn beside(path: &Path, ending: &str) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(ending);
    p.into()
}

fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    std::fs::copy(path, beside(path, ".hex-bak"))?;
    let tmp = beside(path, ".hex-tmp");
    let write = || {
        // copied first: the new file gets the permissions of the old one
        std::fs::copy(path, &tmp)?;
        let mut f = std::fs::OpenOptions::new().write(true).truncate(true).open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)
    };
    write().inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    const FILE: &str = "\"InstallConfigStore\"\n{\n\t\"Software\"\n\t{\n\t\t\"Valve\"\n\t\t{\n\t\t\t\"Steam\"\n\t\t\t{\n\t\t\t\t\"token\"\t\t\"secret\"\n\t\t\t}\n\t\t}\n\t}\n}\n";

    /// A made-up Steam in the temp folder.
    struct Fake {
        root: PathBuf,
        up: Cell<bool>,
        stuck: bool,
        app: Cell<u32>,
        /// What Steam writes when it closes.
        writes: RefCell<Option<String>>,
        calls: RefCell<Vec<&'static str>>,
    }
    impl Fake {
        fn new(tag: &str, up: bool, text: &str) -> Fake {
            let root = std::env::temp_dir().join(format!("hex-scompat-{}-{tag}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(root.join("config")).unwrap();
            std::fs::write(root.join("config/config.vdf"), text).unwrap();
            Fake { root, up: up.into(), stuck: false, app: Cell::new(0), writes: RefCell::default(), calls: RefCell::default() }
        }
        fn text(&self, name: &str) -> String {
            std::fs::read_to_string(self.root.join("config").join(name)).unwrap()
        }
        fn choose(&self, tool: Option<&str>) -> Result<(), &'static str> {
            choose(self, 7, tool, Duration::from_secs(2)).map_err(|e| e.code())
        }
    }
    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }
    impl SteamEnv for Fake {
        fn root(&self) -> PathBuf {
            self.root.clone()
        }
        fn auto_login_user(&self) -> Option<String> {
            None
        }
        fn active_account_id(&self) -> u32 {
            0
        }
        fn set_auto_login(&self, _: &str) -> io::Result<()> {
            unreachable!("the sign-in is not touched")
        }
        fn running_app_id(&self) -> u32 {
            self.app.get()
        }
        fn running(&self) -> bool {
            self.up.get()
        }
        fn started_silent(&self) -> bool {
            false
        }
        fn shutdown(&self) -> io::Result<()> {
            self.calls.borrow_mut().push("shutdown");
            Ok(())
        }
        fn start(&self, _: bool) -> io::Result<()> {
            self.calls.borrow_mut().push("start");
            self.up.set(true);
            Ok(())
        }
        fn pause(&self, _: Duration) {
            if !self.stuck {
                self.up.set(false);
                if let Some(t) = self.writes.borrow_mut().take() {
                    std::fs::write(self.root.join("config/config.vdf"), t).unwrap();
                }
            }
        }
    }

    #[test]
    fn what_steam_writes_while_closing_is_kept_and_copied() {
        let f = Fake::new("round", true, FILE);
        let last = FILE.replace("secret", "newer");
        *f.writes.borrow_mut() = Some(last.clone());
        f.choose(Some("proton_9")).unwrap();
        assert_eq!(*f.calls.borrow(), ["shutdown", "start"]);
        assert_eq!(chosen(&f.root, 7).as_deref(), Some("proton_9"));
        assert!(f.text("config.vdf").contains("newer"));
        assert_eq!(f.text("config.vdf.hex-bak"), last);
        assert!(!f.root.join("config/config.vdf.hex-tmp").exists());
        f.up.set(false);
        f.choose(None).unwrap();
        assert_eq!(chosen(&f.root, 7), None);
        assert_eq!(f.calls.borrow().len(), 2, "a closed Steam stays closed");
    }

    #[test]
    fn nothing_is_closed_for_a_file_that_cannot_be_edited_or_a_running_game() {
        let f = Fake::new("junk", true, "junk");
        assert_eq!(f.choose(Some("proton_9")), Err("unreadable"));
        let g = Fake::new("game", true, FILE);
        g.app.set(570);
        assert_eq!(g.choose(Some("proton_9")), Err("game-running"));
        assert!(f.calls.borrow().is_empty() && g.calls.borrow().is_empty());
        assert_eq!(g.text("config.vdf"), FILE);
    }

    #[test]
    fn a_steam_that_does_not_close_or_leaves_junk_loses_nothing() {
        let mut f = Fake::new("stuck", true, FILE);
        f.stuck = true;
        assert_eq!(f.choose(Some("proton_9")), Err("shutdown-timeout"));
        assert_eq!(f.text("config.vdf"), FILE);
        let g = Fake::new("late", true, FILE);
        *g.writes.borrow_mut() = Some("junk".into());
        assert_eq!(g.choose(Some("proton_9")), Err("unreadable"));
        assert_eq!((g.text("config.vdf").as_str(), g.calls.borrow().last()), ("junk", Some(&"start")));
    }
}
