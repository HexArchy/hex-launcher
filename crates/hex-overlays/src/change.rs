//! Writes the switch into Steam's file, and back.
//!
//! Steam keeps the file in its memory and writes it when it ends, so Hex writes only while Steam is closed, and never closes it for this.
//! The old value goes into Hex's own book before the file is touched. The way back puts that value back and nothing else: the copy
//! `localconfig.vdf.hex-bak` is for a person, since Steam has written to the file after it.

use crate::steam::{self, OFF};
use hex_store::persist;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

const MAX_BYTES: u64 = 32 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    SteamOpen,
    /// The file is not what Hex knows, or not there. Nothing was changed.
    Unreadable,
    /// Somebody wrote to it at the same moment. Nothing was changed.
    Busy,
    WriteFailed,
}

impl Refused {
    pub fn code(self) -> &'static str {
        match self {
            Refused::SteamOpen => "steam-open",
            Refused::Unreadable => "unreadable",
            Refused::Busy => "busy",
            Refused::WriteFailed => "write-failed",
        }
    }
}

/// Which file, whose, and whether Steam runs right now.
pub struct Place<'a> {
    /// Number of the account, as in the name of its folder.
    pub account: u32,
    pub file: PathBuf,
    pub steam_runs: &'a dyn Fn() -> bool,
}

/// `<Steam>/userdata/<account>/config/localconfig.vdf`
pub fn file_of(steam: &Path, account: u32) -> PathBuf {
    steam.join("userdata").join(account.to_string()).join("config").join("localconfig.vdf")
}

/// What was there before Hex switched it off, `None`: nothing at all.
type Before<T> = BTreeMap<String, Option<T>>;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Page {
    /// The person wants them off. Kept apart: where everything was off before, there is nothing to put back.
    off: bool,
    /// By the number of the account.
    steam: Before<String>,
    /// Game Bar of Windows, by the name of the value.
    bar: Before<u32>,
}

/// `overlays.json`, for this computer and not for a profile: so are the settings it is about.
pub struct Book {
    path: PathBuf,
}

impl Book {
    pub fn new(root: &Path) -> Book {
        Book { path: root.join("overlays.json") }
    }
    fn page(&self) -> Page {
        persist::read_json_lenient::<Page>(&self.path).ok().and_then(|(p, _)| p).unwrap_or_default()
    }
    fn save(&self, p: &Page) -> Result<(), Refused> {
        persist::write_json_atomic(&self.path, p).map_err(|_| Refused::WriteFailed)
    }
    pub fn is_off(&self) -> bool {
        self.page().off
    }
    pub fn set_off(&self, off: bool) -> Result<(), Refused> {
        self.save(&Page { off, ..self.page() })
    }

    /// Off for this account. Off already is no fault, and then there is nothing to put back.
    pub fn steam_off(&self, place: &Place) -> Result<(), Refused> {
        let old = read(&place.file)?;
        let now = steam::read(&old).ok_or(Refused::Unreadable)?;
        if now.as_deref() == Some(OFF) {
            return Ok(());
        }
        let new = steam::with_overlay(&old, Some(OFF)).ok_or(Refused::Unreadable)?;
        write(place, &old, &new, || {
            let mut p = self.page();
            p.steam.insert(place.account.to_string(), now);
            self.save(&p)
        })
    }

    /// The accounts whose overlay Hex has switched off.
    pub fn accounts(&self) -> Vec<u32> {
        self.page().steam.keys().filter_map(|k| k.parse().ok()).collect()
    }

    /// Back to the value from before. When somebody has set it otherwise since, that stays, and Hex forgets its own.
    pub fn steam_back(&self, place: &Place) -> Result<(), Refused> {
        let mut p = self.page();
        let Some(before) = p.steam.remove(&place.account.to_string()) else { return Ok(()) };
        // the account was removed from this computer, and the setting with it
        if place.file.exists() {
            let old = read(&place.file)?;
            if steam::read(&old).ok_or(Refused::Unreadable)?.as_deref() == Some(OFF) {
                let new = steam::with_overlay(&old, before.as_deref()).ok_or(Refused::Unreadable)?;
                write(place, &old, &new, || Ok(()))?;
            }
        }
        self.save(&p)
    }

    /// Switches Game Bar off: every value that is not 0. `set` writes one of them.
    pub fn bar_off(&self, now: &[(&str, Option<u32>)], set: impl Fn(&str, Option<u32>) -> bool) -> Result<(), Refused> {
        let on = || now.iter().filter(|(_, v)| *v != Some(0));
        let mut p = self.page();
        p.bar.extend(on().map(|(n, v)| (n.to_string(), *v)));
        if on().next().is_some() {
            self.save(&p)?;
        }
        on().all(|(n, _)| set(n, Some(0))).then_some(()).ok_or(Refused::WriteFailed)
    }

    /// Puts back what is still as Hex left it.
    pub fn bar_back(&self, now: &[(&str, Option<u32>)], set: impl Fn(&str, Option<u32>) -> bool) -> Result<(), Refused> {
        let mut p = self.page();
        if p.bar.is_empty() {
            return Ok(());
        }
        let ours = |n: &str| now.iter().any(|(m, v)| *m == n && *v == Some(0));
        p.bar.retain(|n, before| ours(n) && !set(n, *before));
        self.save(&p)?;
        p.bar.is_empty().then_some(()).ok_or(Refused::WriteFailed)
    }
}

/// Whether the overlay is on for this account; not to be known: nothing was ever written there, or Hex does not know the file.
pub fn is_on(place: &Place) -> Option<bool> {
    Some(steam::read(&read(&place.file).ok()?)?.as_deref() != Some(OFF))
}

/// Whether Shift+Tab opens it for this account right now.
pub fn opens(place: &Place) -> bool {
    is_on(place) == Some(true) && read(&place.file).is_ok_and(|t| steam::opens_with_shift_tab(&t))
}

/// The accounts that have settings on this computer.
pub fn accounts(steam: &Path) -> Vec<u32> {
    let all = std::fs::read_dir(steam.join("userdata")).into_iter().flatten().flatten();
    let mut all: Vec<u32> = all.filter_map(|e| e.file_name().to_str()?.parse().ok()).filter(|n| *n != 0 && file_of(steam, *n).is_file()).collect();
    all.sort_unstable();
    all
}

fn read(path: &Path) -> Result<String, Refused> {
    let f = std::fs::File::open(path).map_err(|_| Refused::Unreadable)?;
    let mut b = Vec::new();
    f.take(MAX_BYTES + 1).read_to_end(&mut b).map_err(|_| Refused::Unreadable)?;
    String::from_utf8(b).ok().filter(|t| t.len() as u64 <= MAX_BYTES).ok_or(Refused::Unreadable)
}

fn beside(path: &Path, ending: &str) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(ending);
    p.into()
}

/// `note` is called when everything is ready and only the last step is missing.
fn write(place: &Place, old: &str, new: &str, note: impl FnOnce() -> Result<(), Refused>) -> Result<(), Refused> {
    if (place.steam_runs)() {
        return Err(Refused::SteamOpen);
    }
    // a link is followed, so that it stays one
    let path = std::fs::canonicalize(&place.file).map_err(|_| Refused::Unreadable)?;
    let tmp = beside(&path, ".hex-tmp");
    let prepare = || -> io::Result<()> {
        std::fs::copy(&path, beside(&path, ".hex-bak"))?;
        // copied first: the new file gets the permissions of the old one
        std::fs::copy(&path, &tmp)?;
        let mut f = std::fs::OpenOptions::new().write(true).truncate(true).open(&tmp)?;
        f.write_all(new.as_bytes())?;
        f.sync_all()
    };
    let done = prepare().map_err(|_| Refused::WriteFailed).and_then(|()| note()).and_then(|()| {
        // the last look, right before: Steam may have been started, or have written its file while it ended
        if (place.steam_runs)() {
            return Err(Refused::SteamOpen);
        }
        if read(&path)? != old {
            return Err(Refused::Busy);
        }
        std::fs::rename(&tmp, &path).map_err(|_| Refused::WriteFailed)
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::steam::FILE;
    use std::cell::{Cell, RefCell};

    /// A made-up Steam folder and a made-up profile of Hex in the temp folder. The real ones are never looked for.
    struct Desk {
        root: PathBuf,
        file: PathBuf,
        book: Book,
    }
    impl Desk {
        fn new(tag: &str, text: &str) -> Desk {
            let root = std::env::temp_dir().join(format!("hex-overlays-{}-{tag}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let file = file_of(&root.join("Steam"), 5);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::create_dir_all(root.join("hex")).unwrap();
            std::fs::write(&file, text).unwrap();
            Desk { book: Book::new(&root.join("hex")), root, file }
        }
        fn place<'a>(&self, runs: &'a dyn Fn() -> bool) -> Place<'a> {
            Place { account: 5, file: self.file.clone(), steam_runs: runs }
        }
        fn text(&self) -> String {
            std::fs::read_to_string(&self.file).unwrap()
        }
        fn is_clean(&self) -> bool {
            !beside(&self.file, ".hex-tmp").exists()
        }
    }
    impl Drop for Desk {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }
    const CLOSED: &dyn Fn() -> bool = &|| false;

    impl Book {
        fn is_empty(&self) -> bool {
            let p = self.page();
            p.steam.is_empty() && p.bar.is_empty()
        }
    }
    fn other() -> String {
        FILE.replace("\"EnableGameOverlay\"\t\t\"1\"", "\"PushToTalkKey\"\t\t\"0\"")
    }

    #[test]
    fn off_and_back_with_and_without_the_line() {
        for (tag, text) in [("line", FILE.to_string()), ("none", other())] {
            let d = Desk::new(tag, &text);
            let p = d.place(CLOSED);
            assert!(d.book.is_empty() && is_on(&p) == Some(true));
            assert_eq!(accounts(&d.root.join("Steam")), [5]);
            d.book.steam_off(&p).unwrap();
            assert!(is_on(&p) == Some(false) && d.is_clean() && d.book.accounts() == [5]);
            assert_eq!(std::fs::read_to_string(beside(&d.file, ".hex-bak")).unwrap(), text);
            d.book.steam_off(&p).unwrap();
            d.book.steam_back(&p).unwrap();
            assert_eq!(d.text(), text, "the value from before is not lost to a second press");
            assert!(d.book.is_empty());
        }
    }

    #[test]
    fn what_was_off_before_stays_off() {
        let d = Desk::new("before", &FILE.replace("\"EnableGameOverlay\"\t\t\"1\"", "\"EnableGameOverlay\"\t\t\"0\""));
        d.book.steam_off(&d.place(CLOSED)).unwrap();
        assert!(d.book.is_empty());
        d.book.steam_back(&d.place(CLOSED)).unwrap();
        assert_eq!(is_on(&d.place(CLOSED)), Some(false));
    }

    #[test]
    fn the_way_back_keeps_what_steam_and_the_person_wrote_since() {
        let d = Desk::new("since", FILE);
        let p = d.place(CLOSED);
        d.book.steam_off(&p).unwrap();
        let since = |t: &str| t.replace("\"Playtime\"\t\t\"90\"", "\"Playtime\"\t\t\"95\"");
        std::fs::write(&d.file, since(&d.text())).unwrap();
        d.book.steam_back(&p).unwrap();
        assert_eq!(d.text(), since(FILE));
        let d = Desk::new("person", &other());
        let p = d.place(CLOSED);
        d.book.steam_off(&p).unwrap();
        let on = steam::with_overlay(&d.text(), Some("1")).unwrap();
        std::fs::write(&d.file, &on).unwrap();
        d.book.steam_back(&p).unwrap();
        assert!(d.text() == on && d.book.is_empty());
        d.book.steam_off(&p).unwrap();
        std::fs::remove_file(&d.file).unwrap();
        d.book.steam_back(&p).unwrap();
        assert!(d.book.is_empty(), "the account is gone, and nothing waits for it");
    }

    #[test]
    fn nothing_while_steam_is_open() {
        let d = Desk::new("open", FILE);
        assert_eq!(d.book.steam_off(&d.place(&|| true)), Err(Refused::SteamOpen));
        assert!(d.book.is_empty() && d.is_clean() && d.text() == FILE);
        d.book.steam_off(&d.place(CLOSED)).unwrap();
        let off = d.text();
        assert_eq!(d.book.steam_back(&d.place(&|| true)), Err(Refused::SteamOpen));
        assert!(d.text() == off && d.book.accounts() == [5], "the way back is still there");
        // started between the first look and the last
        let looks = Cell::new(0);
        let starts = || looks.replace(looks.get() + 1) > 0;
        assert_eq!(d.book.steam_back(&d.place(&starts)), Err(Refused::SteamOpen));
        assert!(d.text() == off && d.is_clean());
    }

    #[test]
    fn steam_writes_in_between() {
        let d = Desk::new("between", FILE);
        let newer = FILE.replace("\"90\"", "\"91\"");
        let (looks, write) = (Cell::new(0), RefCell::new(Some(newer.clone())));
        // closed at both looks, but its last file comes only after the first
        let runs = || {
            if looks.replace(looks.get() + 1) == 1 {
                std::fs::write(&d.file, write.borrow_mut().take().unwrap()).unwrap();
            }
            false
        };
        assert_eq!(d.book.steam_off(&d.place(&runs)), Err(Refused::Busy));
        assert_eq!(d.text(), newer, "Steam's file stays");
        let p = d.place(CLOSED);
        d.book.steam_off(&p).unwrap();
        d.book.steam_back(&p).unwrap();
        assert!(d.is_clean() && d.text() == newer);
    }

    #[test]
    fn a_damaged_file_stays_as_it_is() {
        for (tag, text) in [("junk", "junk"), ("empty", ""), ("cut", &FILE[..FILE.len() / 2])] {
            let d = Desk::new(tag, text);
            assert_eq!((is_on(&d.place(CLOSED)), d.book.steam_off(&d.place(CLOSED))), (None, Err(Refused::Unreadable)));
            assert!(d.text() == text && d.book.is_empty() && !beside(&d.file, ".hex-bak").exists());
        }
        let d = Desk::new("later", FILE);
        d.book.steam_off(&d.place(CLOSED)).unwrap();
        std::fs::write(&d.file, "junk").unwrap();
        assert_eq!(d.book.steam_back(&d.place(CLOSED)), Err(Refused::Unreadable));
        assert!(!d.book.is_empty(), "the value from before is kept for a better day");
    }

    #[test]
    fn game_bar_there_and_back() {
        let d = Desk::new("bar", FILE);
        let pc = RefCell::new(vec![("a", None), ("b", Some(0)), ("c", Some(1))]);
        let set = |n: &str, v: Option<u32>| {
            pc.borrow_mut().iter_mut().find(|x| x.0 == n).unwrap().1 = v;
            true
        };
        let now = || pc.borrow().clone();
        d.book.bar_off(&now(), set).unwrap();
        assert!(now().iter().all(|x| x.1 == Some(0)));
        d.book.set_off(true).unwrap();
        d.book.bar_off(&now(), set).unwrap();
        assert!(d.book.is_off(), "the wish stays beside the values");
        // one was switched on again in Windows since
        set("c", Some(2));
        assert_eq!(d.book.bar_back(&now(), |_, _| false), Err(Refused::WriteFailed));
        assert!(!d.book.is_empty(), "what could not be put back waits");
        d.book.bar_back(&now(), set).unwrap();
        assert_eq!(now(), [("a", None), ("b", Some(0)), ("c", Some(2))]);
        assert!(d.book.is_empty());
    }
}
