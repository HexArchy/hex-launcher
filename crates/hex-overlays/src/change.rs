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
    /// It is off already, for this game or for all.
    Already,
}

impl Refused {
    pub fn code(self) -> &'static str {
        match self {
            Refused::SteamOpen => "steam-open",
            Refused::Unreadable => "unreadable",
            Refused::Busy => "busy",
            Refused::WriteFailed => "write-failed",
            Refused::Already => "already",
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

/// What Hex has switched off: the value that was there before, `None`: no line at all.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Page {
    steam: BTreeMap<String, Option<String>>,
}

pub struct Book {
    path: PathBuf,
}

impl Book {
    pub fn new(profile: &Path) -> Book {
        Book { path: profile.join("overlays.json") }
    }
    fn page(&self) -> Page {
        persist::read_json_lenient::<Page>(&self.path).ok().and_then(|(p, _)| p).unwrap_or_default()
    }
    fn save(&self, p: &Page) -> Result<(), Refused> {
        persist::write_json_atomic(&self.path, p).map_err(|_| Refused::WriteFailed)
    }
    pub fn is_empty(&self) -> bool {
        self.page().steam.is_empty()
    }
    /// Hex switched it off, and it still is.
    pub fn is_ours(&self, place: &Place, appid: u32) -> bool {
        self.page().steam.contains_key(&key(place, appid)) && settings(place, appid).is_some_and(|s| s.overlay.as_deref() == Some(OFF))
    }

    pub fn switch_off(&self, place: &Place, appid: u32) -> Result<(), Refused> {
        let old = read(&place.file)?;
        let now = steam::read(&old, appid).ok_or(Refused::Unreadable)?;
        if now.all_off || now.overlay.as_deref() == Some(OFF) {
            return Err(Refused::Already);
        }
        let new = steam::with_overlay(&old, appid, Some(OFF)).ok_or(Refused::Unreadable)?;
        write(place, &old, &new, || {
            let mut p = self.page();
            p.steam.insert(key(place, appid), now.overlay.clone());
            self.save(&p)
        })
    }

    /// Back to the value from before. When somebody has set it otherwise since, that stays, and Hex forgets its own.
    pub fn undo(&self, place: &Place, appid: u32) -> Result<(), Refused> {
        let mut p = self.page();
        let Some(before) = p.steam.remove(&key(place, appid)) else { return Ok(()) };
        let old = read(&place.file)?;
        let now = steam::read(&old, appid).ok_or(Refused::Unreadable)?;
        if now.overlay.as_deref() == Some(OFF) {
            let new = steam::with_overlay(&old, appid, before.as_deref()).ok_or(Refused::Unreadable)?;
            write(place, &old, &new, || Ok(()))?;
        }
        self.save(&p)
    }
}

fn key(place: &Place, appid: u32) -> String {
    format!("{}:{appid}", place.account)
}

/// None: Hex does not know the file, or nothing in it is about this game.
pub fn settings(place: &Place, appid: u32) -> Option<steam::Settings> {
    steam::read(&read(&place.file).ok()?, appid)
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

    #[test]
    fn off_and_back_for_a_game_with_and_without_the_line() {
        for appid in [7, 8] {
            let d = Desk::new(&format!("round{appid}"), FILE);
            let p = d.place(CLOSED);
            assert!(d.book.is_empty() && !d.book.is_ours(&p, appid));
            d.book.switch_off(&p, appid).unwrap();
            assert_eq!(settings(&p, appid).unwrap().overlay.as_deref(), Some(OFF));
            assert!(d.book.is_ours(&p, appid) && d.is_clean());
            assert_eq!(std::fs::read_to_string(beside(&d.file, ".hex-bak")).unwrap(), FILE);
            assert_eq!(d.book.switch_off(&p, appid), Err(Refused::Already), "the value from before is not lost to a second press");
            d.book.undo(&p, appid).unwrap();
            assert_eq!(d.text(), FILE);
            assert!(d.book.is_empty());
        }
    }

    #[test]
    fn the_way_back_keeps_what_steam_wrote_since() {
        let d = Desk::new("since", FILE);
        let p = d.place(CLOSED);
        d.book.switch_off(&p, 7).unwrap();
        // Steam ran: more play time, and the other game's switch moved
        let since =
            |t: &str| t.replace("\"Playtime\"\t\t\"90\"", "\"Playtime\"\t\t\"95\"").replace("\"OverlayAppEnable\"\t\t\"1\"", "\"OverlayAppEnable\"\t\t\"0\"");
        std::fs::write(&d.file, since(&d.text())).unwrap();
        d.book.undo(&p, 7).unwrap();
        assert_eq!(d.text(), since(FILE));
    }

    #[test]
    fn what_the_person_chose_in_steam_since_stays() {
        let d = Desk::new("person", FILE);
        let p = d.place(CLOSED);
        d.book.switch_off(&p, 7).unwrap();
        let on = steam::with_overlay(&d.text(), 7, Some("1")).unwrap();
        std::fs::write(&d.file, &on).unwrap();
        assert!(!d.book.is_ours(&p, 7));
        d.book.undo(&p, 7).unwrap();
        assert_eq!(d.text(), on);
        assert!(d.book.is_empty());
    }

    #[test]
    fn nothing_while_steam_is_open() {
        let d = Desk::new("open", FILE);
        assert_eq!(d.book.switch_off(&d.place(&|| true), 7), Err(Refused::SteamOpen));
        assert!(d.book.is_empty() && d.is_clean() && d.text() == FILE);
        d.book.switch_off(&d.place(CLOSED), 7).unwrap();
        let off = d.text();
        assert_eq!(d.book.undo(&d.place(&|| true), 7), Err(Refused::SteamOpen));
        assert_eq!(d.text(), off);
        assert!(d.book.is_ours(&d.place(CLOSED), 7), "the way back is still there");
        // started between the first look and the last
        let looks = Cell::new(0);
        let starts = || looks.replace(looks.get() + 1) > 0;
        assert_eq!(d.book.undo(&d.place(&starts), 7), Err(Refused::SteamOpen));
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
        assert_eq!(d.book.switch_off(&d.place(&runs), 7), Err(Refused::Busy));
        assert_eq!(d.text(), newer, "Steam's file stays");
        let p = d.place(CLOSED);
        assert!(d.is_clean() && !d.book.is_ours(&p, 7));
        d.book.switch_off(&p, 7).unwrap();
        d.book.undo(&p, 7).unwrap();
        assert_eq!(d.text(), newer);
    }

    #[test]
    fn damaged_missing_or_off_for_all() {
        for (tag, text) in [("junk", "junk"), ("empty", ""), ("cut", &FILE[..FILE.len() / 2])] {
            let d = Desk::new(tag, text);
            assert_eq!(d.book.switch_off(&d.place(CLOSED), 7), Err(Refused::Unreadable));
            assert!(d.text() == text && d.book.is_empty() && !beside(&d.file, ".hex-bak").exists());
        }
        let d = Desk::new("later", FILE);
        d.book.switch_off(&d.place(CLOSED), 7).unwrap();
        std::fs::write(&d.file, "junk").unwrap();
        assert_eq!(d.book.undo(&d.place(CLOSED), 7), Err(Refused::Unreadable));
        assert!(!d.book.is_empty(), "the value from before is kept for a better day");
        std::fs::remove_file(&d.file).unwrap();
        assert_eq!(d.book.switch_off(&d.place(CLOSED), 7), Err(Refused::Unreadable));
        let d = Desk::new("all", &FILE.replace("\"EnableGameOverlay\"\t\t\"1\"", "\"EnableGameOverlay\"\t\t\"0\""));
        assert_eq!(d.book.switch_off(&d.place(CLOSED), 7), Err(Refused::Already));
    }
}
