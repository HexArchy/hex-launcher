//! When GOG Galaxy has come up far enough to take a command: the names and times in its folder of lock files, nothing else is read there.
//! Idea from Playnite's GOG plugin (`GogGameController.cs`, MIT): the lock of the notifications renderer is one of the last to appear.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const LISTENS: &str = "GOG Galaxy Notifications Renderer.exe.lock";
/// Galaxy has a handful; a folder with more is not what is expected here.
const MOST: usize = 200;

/// `%ProgramData%\GOG.com\Galaxy\lock-files`, where it is a folder.
pub fn folder() -> Option<PathBuf> {
    Some(crate::util::program_data()?.join("GOG.com").join("Galaxy").join("lock-files")).filter(|p| p.is_dir())
}

/// The lock files at one moment. A crash leaves them behind, so only a change says anything.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Locks(BTreeMap<String, Option<SystemTime>>);

impl Locks {
    pub fn read(dir: &Path) -> Locks {
        let files = std::fs::read_dir(dir).into_iter().flatten().flatten().take(MOST);
        Locks(files.map(|f| (f.file_name().to_string_lossy().into_owned(), f.metadata().ok().and_then(|m| m.modified().ok()))).collect())
    }

    fn fresh<'a>(&'a self, before: &'a Locks) -> impl Iterator<Item = &'a str> {
        self.0.iter().filter(|(name, at)| before.0.get(*name) != Some(*at)).map(|(name, _)| name.as_str())
    }

    /// Galaxy takes commands now.
    pub fn listens(&self, before: &Locks) -> bool {
        self.fresh(before).any(|n| n.eq_ignore_ascii_case(LISTENS))
    }

    /// Galaxy has written here at all since `before`.
    pub fn stirred(&self, before: &Locks) -> bool {
        self.fresh(before).next().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn only_a_new_or_changed_lock_counts() {
        let d = std::env::temp_dir().join(format!("hex-galaxylocks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(Locks::read(&d), Locks::default(), "no folder");
        std::fs::create_dir_all(&d).unwrap();
        let write = |name: &str, secs: u64| {
            let f = std::fs::File::create(d.join(name)).unwrap();
            f.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(secs)).unwrap();
        };
        write(LISTENS, 1000);
        let before = Locks::read(&d);
        assert!(!Locks::read(&d).stirred(&before), "left behind by a crash");
        write("GalaxyClient.exe.lock", 2000);
        let now = Locks::read(&d);
        assert!(now.stirred(&before) && !now.listens(&before));
        write(LISTENS, 2001);
        assert!(Locks::read(&d).listens(&before));
        std::fs::remove_file(d.join(LISTENS)).unwrap();
        assert!(!Locks::read(&d).listens(&before));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
