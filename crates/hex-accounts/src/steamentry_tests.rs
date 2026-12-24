//! A made-up Steam folder in the temp folder; no real Steam is read, closed or started.
use super::*;
use crate::steamshortcuts::tests::foreign;
use std::cell::{Cell, RefCell};

const EXE: &str = "/home/deck/Hex Launcher.AppImage";
const COVER: &[u8] = b"\xff\xd8Hex Launcher artwork cover";
const ART: [Picture; 2] = [Picture { place: "p", ending: "jpg", bytes: COVER }, Picture { place: "_icon", ending: "png", bytes: b"Hex Launcher artwork icon" }];

fn hex(exe: &str) -> Program<'_> {
    Program { name: "Hex Launcher", exe: Path::new(exe), options: "--big-screen", art: &ART }
}

struct Fake {
    root: PathBuf,
    running: Cell<bool>,
    stuck: bool,
    app: Cell<u32>,
    /// What Steam writes when it closes.
    writes: RefCell<Option<Vec<u8>>>,
    calls: RefCell<Vec<String>>,
}

impl Fake {
    fn new(tag: &str, running: bool, file: Option<Vec<u8>>) -> Fake {
        let root = std::env::temp_dir().join(format!("hex-sentry-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("config")).unwrap();
        let users = "\"users\"\n{\n\t\"76561198000000001\"\n\t{\n\t\t\"AccountName\"\t\t\"a\"\n\t\t\"MostRecent\"\t\t\"1\"\n\t}\n}\n";
        std::fs::write(root.join("config/loginusers.vdf"), users).unwrap();
        let f = Fake { root, running: Cell::new(running), stuck: false, app: Cell::new(0), writes: RefCell::new(None), calls: RefCell::default() };
        std::fs::create_dir_all(f.root.join("userdata").join(account_id("76561198000000001").unwrap().to_string())).unwrap();
        if let Some(b) = file {
            std::fs::create_dir_all(f.dir()).unwrap();
            std::fs::write(f.dir().join("shortcuts.vdf"), b).unwrap();
        }
        f
    }
    fn dir(&self) -> PathBuf {
        config_dir(self).unwrap()
    }
    fn file(&self) -> Vec<u8> {
        std::fs::read(self.dir().join("shortcuts.vdf")).unwrap()
    }
    fn grid(&self) -> Vec<String> {
        let mut v: Vec<String> =
            std::fs::read_dir(self.dir().join("grid")).map(|d| d.map(|e| e.unwrap().file_name().into_string().unwrap()).collect()).unwrap_or_default();
        v.sort();
        v
    }
    fn add(&self) -> Result<(), EntryError> {
        add(self, &hex(EXE), Duration::from_secs(2))
    }
    fn remove(&self) -> Result<(), EntryError> {
        remove(self, &hex(EXE), Duration::from_secs(2))
    }
    fn view(&self) -> (bool, bool) {
        let v = view(self, &hex(EXE));
        (v.available, v.installed)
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
        account_id("76561198000000001").unwrap()
    }
    fn set_auto_login(&self, _: &str) -> io::Result<()> {
        unreachable!("the sign-in is not touched")
    }
    fn running_app_id(&self) -> u32 {
        self.app.get()
    }
    fn running(&self) -> bool {
        self.running.get()
    }
    fn started_silent(&self) -> bool {
        true
    }
    fn shutdown(&self) -> io::Result<()> {
        self.calls.borrow_mut().push("shutdown".into());
        Ok(())
    }
    fn start(&self, silent: bool) -> io::Result<()> {
        self.calls.borrow_mut().push(format!("start:{silent}"));
        self.running.set(true);
        Ok(())
    }
    fn pause(&self, _: Duration) {
        if !self.stuck {
            self.running.set(false);
            if let Some(b) = self.writes.borrow_mut().take() {
                std::fs::write(self.dir().join("shortcuts.vdf"), b).unwrap();
            }
        }
    }
}

#[test]
fn added_with_pictures_and_taken_off_without_a_trace() {
    let f = Fake::new("round", true, Some(foreign()));
    assert_eq!(f.view(), (true, false));
    f.add().unwrap();
    assert_eq!(*f.calls.borrow(), ["shutdown", "start:true"]);
    assert_eq!(f.view(), (true, true));
    let s = Shortcuts::parse(f.file()).unwrap();
    let id = s.app_id(2).unwrap();
    assert_eq!(f.grid(), [format!("{id}_icon.png"), format!("{id}p.jpg")]);
    assert_eq!(s.text(2, "icon").map(PathBuf::from), Some(picture(&f.dir(), id, "_icon", "png")));
    assert_eq!(std::fs::read(f.dir().join("shortcuts.vdf.hex-bak")).unwrap(), foreign(), "a copy of the old file");
    // again: nothing new
    let before = f.file();
    f.add().unwrap();
    assert_eq!(f.file(), before);
    f.remove().unwrap();
    assert_eq!((f.file(), f.grid().len(), f.view()), (foreign(), 0, (true, false)));
    let left: Vec<_> = std::fs::read_dir(f.dir()).unwrap().map(|e| e.unwrap().file_name()).filter(|n| n.to_string_lossy().contains("tmp")).collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn what_steam_writes_while_it_closes_is_kept() {
    let f = Fake::new("late", true, None);
    std::fs::create_dir_all(f.dir()).unwrap();
    *f.writes.borrow_mut() = Some(foreign());
    f.add().unwrap();
    assert!(f.file().starts_with(&foreign()[..foreign().len() - 2]));
}

#[test]
fn a_closed_steam_stays_closed_and_a_first_file_is_made() {
    let f = Fake::new("first", false, None);
    f.add().unwrap();
    assert!(f.calls.borrow().is_empty());
    assert_eq!((Shortcuts::parse(f.file()).unwrap().len(), f.view()), (1, (true, true)));
    // what Steam leaves for somebody without entries
    let g = Fake::new("empty", false, Some(vec![]));
    g.add().unwrap();
    assert_eq!(g.view(), (true, true));
}

#[test]
fn steam_is_not_closed_for_nothing() {
    let f = Fake::new("bad", true, Some(b"\0shortcuts\0\0half".to_vec()));
    assert_eq!((f.add(), f.view()), (Err(EntryError::Unreadable), (false, false)));
    let g = Fake::new("game", true, Some(foreign()));
    g.app.set(570);
    assert_eq!(g.add().unwrap_err().code(), "game-running");
    assert!(f.calls.borrow().is_empty() && g.calls.borrow().is_empty());
    assert_eq!((g.file(), g.grid().len()), (foreign(), 0));
}

#[test]
fn a_steam_that_does_not_close_keeps_its_file() {
    let mut f = Fake::new("stuck", true, Some(foreign()));
    f.stuck = true;
    assert_eq!(f.add().unwrap_err().code(), "shutdown-timeout");
    assert_eq!((f.file(), f.grid().len()), (foreign(), 0));
}

#[test]
fn a_file_that_went_bad_while_closing_is_left_and_steam_starts() {
    let f = Fake::new("turned", true, Some(foreign()));
    *f.writes.borrow_mut() = Some(b"\0short".to_vec());
    assert_eq!(f.add(), Err(EntryError::Unreadable));
    assert_eq!((f.file(), f.calls.borrow().last().cloned()), (b"\0short".to_vec(), Some("start:true".into())));
}

#[test]
fn an_entry_made_by_hand_is_dressed_and_left() {
    let by_hand = NewEntry { name: "My Hex", exe: EXE, dir: "/home/deck", icon: "", options: "" };
    let file = Shortcuts::parse(foreign()).unwrap().with(0x9000_0000, &by_hand).unwrap().bytes().to_vec();
    let f = Fake::new("hand", false, Some(file.clone()));
    let own = picture(&f.dir(), 0x9000_0000, "p", "png");
    std::fs::create_dir_all(own.parent().unwrap()).unwrap();
    std::fs::write(&own, b"their cover").unwrap();
    assert_eq!(f.view(), (true, false));
    f.add().unwrap();
    // no second entry, and the cover they chose stays the only one
    assert_eq!((f.file(), f.grid()), (file.clone(), vec!["2415919104_icon.png".to_string(), "2415919104p.png".into()]));
    assert_eq!(f.view(), (true, true));
    f.remove().unwrap();
    assert_eq!((f.file(), std::fs::read(own).unwrap(), f.grid().len()), (file, b"their cover".to_vec(), 1));
}

#[test]
fn a_moved_hex_keeps_its_entry() {
    let f = Fake::new("moved", false, Some(foreign()));
    add(&f, &hex("/old/hex-launcher"), Duration::ZERO).unwrap();
    let id = Shortcuts::parse(f.file()).unwrap().app_id(2);
    assert_eq!(f.view(), (true, false), "it starts something that may be gone");
    f.add().unwrap();
    let s = Shortcuts::parse(f.file()).unwrap();
    assert_eq!((s.len(), s.path(2, "Exe"), s.app_id(2)), (3, Some(EXE), id));
}

#[test]
fn nobody_signed_in_yet() {
    let f = Fake::new("nobody", false, None);
    std::fs::remove_dir_all(f.root.join("userdata")).unwrap();
    assert_eq!((f.view(), f.add()), ((false, false), Err(EntryError::NoAccount)));
}
