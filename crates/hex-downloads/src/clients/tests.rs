use super::*;
use hex_platform::PlatformError;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::mpsc;
use std::time::Instant;

/// What the next looks see: is the launcher there, is the setup open.
type Look = (bool, Option<bool>);

struct Fake {
    fetch: Result<(), &'static str>,
    signed: bool,
    unmarkable: bool,
    free: u64,
    /// The download waits here until the test lets it go.
    gate: Option<Mutex<mpsc::Receiver<()>>>,
    refuse: Mutex<VecDeque<i32>>,
    looks: Mutex<VecDeque<Look>>,
    now: Arc<Mutex<Look>>,
    opened: Arc<AtomicU32>,
    arrived: AtomicU32,
    said: Mutex<Vec<(Phase, Option<Issue>)>>,
}

impl Default for Fake {
    fn default() -> Fake {
        Fake {
            fetch: Ok(()),
            signed: true,
            unmarkable: false,
            free: 1 << 40,
            gate: None,
            refuse: Mutex::default(),
            looks: Mutex::default(),
            now: Arc::new(Mutex::new((false, Some(true)))),
            opened: Arc::default(),
            arrived: AtomicU32::new(0),
            said: Mutex::default(),
        }
    }
}

struct FakeSetup(Arc<AtomicU32>, VecDeque<i32>, Arc<Mutex<Look>>);
impl Setup for FakeSetup {
    fn open(&mut self) -> hex_platform::Result<()> {
        if let Some(code) = self.1.pop_front() {
            return Err(PlatformError::Io(std::io::Error::from_raw_os_error(code)));
        }
        self.0.fetch_add(1, SeqCst);
        Ok(())
    }
    fn running(&mut self) -> Option<bool> {
        // never opened: there is nothing to run
        if self.0.load(SeqCst) == 0 {
            return None;
        }
        self.2.lock().unwrap().1
    }
}

impl Hands for Fake {
    fn fetch(&self, d: &Download, dest: &Path, progress: &mut dyn FnMut(u64, Option<u64>) -> bool) -> Result<(), String> {
        std::fs::write(dest, b"half").unwrap();
        if !progress(d.bytes / 2, Some(d.bytes)) {
            return Err("cancelled".into());
        }
        if let Some(g) = &self.gate {
            let _ = g.lock().unwrap().recv_timeout(Duration::from_secs(20));
        }
        if !progress(d.bytes, Some(d.bytes)) {
            return Err("cancelled".into());
        }
        self.fetch.map_err(String::from)
    }
    fn check(&self, file: &Path, _: Signer) -> hex_platform::Result<Box<dyn Setup>> {
        assert!(file.is_file());
        if self.unmarkable {
            return Err(PlatformError::Other("no mark".into()));
        }
        if !self.signed {
            return Err(PlatformError::Invalid("signature".into()));
        }
        Ok(Box::new(FakeSetup(self.opened.clone(), self.refuse.lock().unwrap().clone(), self.now.clone())))
    }
    fn tidy(&self, dir: &Path) {
        let _ = std::fs::remove_dir_all(dir);
    }
    fn free_bytes(&self, _: &Path) -> Option<u64> {
        Some(self.free)
    }
    fn installed(&self, _: Source) -> bool {
        self.now.lock().unwrap().0
    }
    /// Time is the list of looks; at its end it stands still.
    fn wait(&self, _: Duration) {
        loop {
            if let Some(l) = self.looks.lock().unwrap().pop_front() {
                *self.now.lock().unwrap() = l;
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn now(&self) -> i64 {
        1000
    }
    fn changed(&self, v: Option<&View>) {
        let mut said = self.said.lock().unwrap();
        if let Some(v) = v {
            if said.last() != Some(&(v.phase, v.issue)) {
                said.push((v.phase, v.issue));
            }
        }
    }
    fn arrived(&self, _: Source) {
        self.arrived.fetch_add(1, SeqCst);
    }
}

struct Bench {
    c: Arc<Clients>,
    f: Arc<Fake>,
    root: PathBuf,
}
impl Bench {
    fn new(name: &str, f: Fake) -> Bench {
        let root = std::env::temp_dir().join(format!("hex-clients-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let f = Arc::new(f);
        Bench { c: Clients::new(root.clone(), Os::Windows, f.clone()), f, root }
    }
    fn until(&self, phase: Phase, issue: Option<Issue>) {
        let t = Instant::now();
        while self.c.view().is_none_or(|v| (v.phase, v.issue) != (phase, issue)) {
            assert!(t.elapsed() < Duration::from_secs(20), "waits for {phase:?} {issue:?}, is {:?}", self.c.view());
            std::thread::sleep(Duration::from_millis(3));
        }
    }
    fn looks(&self, n: u32, l: Look) {
        self.f.looks.lock().unwrap().extend((0..n).map(|_| l));
    }
    fn files(&self) -> usize {
        std::fs::read_dir(&self.root).map_or(0, |d| d.flatten().count())
    }
    fn empty_soon(&self) {
        let t = Instant::now();
        while self.files() > 0 {
            assert!(t.elapsed() < Duration::from_secs(20), "files stay behind");
            std::thread::sleep(Duration::from_millis(3));
        }
    }
}
impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn from_the_press_to_the_launcher() {
    let b = Bench::new("all", Fake::default());
    assert_eq!(b.c.start(Source::Epic).unwrap().app, "Epic Games Launcher");
    b.until(Phase::Ready, None);
    assert_eq!(b.f.opened.load(SeqCst), 0, "nothing opens by itself");
    assert_eq!(b.c.open().unwrap().phase, Phase::Open);
    assert_eq!(b.c.open().unwrap().phase, Phase::Open);
    // files there, setup still busy; then it ends
    b.looks(5, (true, Some(true)));
    b.looks(2, (true, Some(false)));
    b.until(Phase::Done, None);
    b.empty_soon();
    let t = Instant::now();
    while b.f.arrived.load(SeqCst) == 0 && t.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(3));
    }
    assert_eq!((b.f.opened.load(SeqCst), b.f.arrived.load(SeqCst)), (1, 1));
    let said: Vec<Phase> = b.f.said.lock().unwrap().iter().map(|x| x.0).collect();
    assert_eq!(said, [Phase::Downloading, Phase::Checking, Phase::Ready, Phase::Open, Phase::Done]);
    let v = serde_json::to_value(b.c.view().unwrap()).unwrap();
    assert_eq!((v["phase"].as_str(), v["source"].as_str(), v["finishedAt"].as_i64()), (Some("done"), Some("epic"), Some(1000)));
}

#[test]
fn a_file_that_is_not_the_companys_is_deleted_and_never_opened() {
    let b = Bench::new("sig", Fake { signed: false, ..Fake::default() });
    b.c.start(Source::Steam).unwrap();
    b.until(Phase::Failed, Some(Issue::Signature));
    assert!(b.c.open().is_err());
    assert_eq!((b.f.opened.load(SeqCst), b.files()), (0, 0));
}

#[test]
fn a_file_the_system_cannot_check_or_mark_is_not_opened_either() {
    let b = Bench::new("mark", Fake { unmarkable: true, ..Fake::default() });
    b.c.start(Source::Steam).unwrap();
    b.until(Phase::Failed, Some(Issue::Other));
    assert!(b.c.open().is_err());
    assert_eq!((b.f.opened.load(SeqCst), b.files()), (0, 0));
}

#[test]
fn what_went_wrong_has_a_name_and_leaves_nothing() {
    for (n, fetch, free, issue) in [
        ("net", Err("io: timed out"), 1 << 40, Issue::Network),
        ("404", Err("https://x: status code 404"), 1 << 40, Issue::Address),
        ("host", Err("the download left its hosts (evil)"), 1 << 40, Issue::Address),
        ("big", Err("download is larger than allowed"), 1 << 40, Issue::Address),
        ("space", Ok(()), 1 << 20, Issue::Space),
    ] {
        let b = Bench::new(n, Fake { fetch, free, ..Fake::default() });
        b.c.start(Source::Epic).unwrap();
        b.until(Phase::Failed, Some(issue));
        assert_eq!(b.files(), 0, "{n}");
    }
}

#[test]
fn a_second_press_changes_nothing_and_cancel_ends_it() {
    let (go, gate) = mpsc::channel();
    let b = Bench::new("cancel", Fake { gate: Some(Mutex::new(gate)), ..Fake::default() });
    let first = b.c.start(Source::Epic).unwrap();
    assert_eq!(b.c.start(Source::Epic).unwrap().started_at, first.started_at);
    assert_eq!(b.c.start(Source::Gog), Err("busy"));
    assert!(b.c.start(Source::VkPlay).is_err() && b.c.start(Source::Custom).is_err());
    b.c.cancel();
    assert!(b.c.view().is_none());
    // another one right after it is not disturbed by the end of the first
    b.c.start(Source::Gog).unwrap();
    go.send(()).unwrap();
    go.send(()).unwrap();
    b.until(Phase::Ready, None);
    assert_eq!(b.c.view().unwrap().source, Source::Gog);
    b.c.cancel();
    b.empty_soon();
    assert_eq!(b.f.opened.load(SeqCst), 0);
}

#[test]
fn a_no_to_the_system_or_a_closed_setup_can_be_tried_again() {
    let b = Bench::new("again", Fake { refuse: Mutex::new([1223].into()), ..Fake::default() });
    b.c.start(Source::Epic).unwrap();
    b.until(Phase::Ready, None);
    assert_eq!(b.c.open().unwrap().issue, Some(Issue::Denied));
    assert_eq!(b.c.open().unwrap().phase, Phase::Open);
    b.looks(GONE, (false, Some(false)));
    b.until(Phase::Ready, Some(Issue::NotFinished));
    assert_eq!(b.files(), 1, "the checked file is kept for the next press");
    assert_eq!(b.c.open().unwrap().phase, Phase::Open);
    // a second program finishes the work after Hex has said so
    // one look more each time: the watcher of the earlier opening may take one before it ends
    b.looks(GONE + 1, (false, Some(false)));
    b.until(Phase::Ready, Some(Issue::NotFinished));
    b.looks(3 + 1, (true, Some(false)));
    b.until(Phase::Done, None);
    assert_eq!(b.f.opened.load(SeqCst), 2);
}

#[test]
fn a_system_that_does_not_say_and_a_setup_that_stays() {
    for (n, running, looks) in [("blind", None, SETTLED_BLIND), ("stays", Some(true), SETTLED_OPEN)] {
        let b = Bench::new(n, Fake::default());
        b.c.start(Source::Epic).unwrap();
        b.until(Phase::Ready, None);
        b.c.open().unwrap();
        b.looks(looks - 1, (true, running));
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!(b.c.view().unwrap().phase, Phase::Open, "{n}");
        b.looks(1, (true, running));
        b.until(Phase::Done, None);
    }
}

#[test]
fn leftovers_go_at_the_next_start() {
    let b = Bench::new("left", Fake::default());
    std::fs::create_dir_all(b.root.join("999-1")).unwrap();
    std::fs::write(b.root.join("999-1/SteamSetup.exe"), b"x").unwrap();
    b.c.tidy_leftovers();
    assert!(!b.root.exists());
}

#[test]
fn the_look_for_leftovers_spares_a_download_that_has_begun() {
    let (go, gate) = mpsc::channel();
    let b = Bench::new("early", Fake { gate: Some(Mutex::new(gate)), ..Fake::default() });
    std::fs::create_dir_all(b.root.join("999-1")).unwrap();
    b.c.start(Source::Epic).unwrap();
    let t = Instant::now();
    while b.c.view().unwrap().bytes_done == 0 && t.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(3));
    }
    b.c.tidy_leftovers();
    assert_eq!(b.files(), 1, "its folder, and not the old one");
    go.send(()).unwrap();
    b.until(Phase::Ready, None);
}

#[test]
fn a_setup_that_is_open_keeps_its_file_after_cancel() {
    let b = Bench::new("open", Fake::default());
    b.c.start(Source::Epic).unwrap();
    b.until(Phase::Ready, None);
    b.c.open().unwrap();
    b.c.cancel();
    assert!(b.c.view().is_none());
    // another launcher meanwhile
    b.c.start(Source::Gog).unwrap();
    b.until(Phase::Ready, None);
    assert_eq!(b.files(), 2, "the window of the first still reads its file");
    *b.f.now.lock().unwrap() = (false, Some(false));
    b.c.cancel();
    b.c.tidy_leftovers();
    assert_eq!(b.files(), 0);
}

/// Asks the real addresses: downloads every setup of this system, reads its signature, deletes it. Nothing is opened. About 650 MB:
/// `cargo test -p hex-downloads real_addresses -- --ignored --nocapture`, before a release or when a line of the table changes.
#[test]
#[ignore = "network"]
fn real_addresses() {
    use hex_store::components::{Downloader, PinnedDownloader};
    let p = hex_platform::Platform::shared();
    let root = std::env::temp_dir().join(format!("hex-real-setups-{}", std::process::id()));
    let mut bad = Vec::new();
    for s in Source::ALL {
        let Some(d) = client(p.os(), s).and_then(|c| c.download) else { continue };
        let dir = root.join(s.as_str());
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(d.file);
        let got = PinnedDownloader(d.hosts).download(d.url, &file, super::super::table::MAX_BYTES, &mut |_, _| true);
        let size = std::fs::metadata(&file).map_or(0, |m| m.len());
        let r = got.and_then(|()| p.setups().check(&file, d.signer).map(drop).map_err(|e| e.to_string()));
        println!("{s:?}: {} MB, table {} MB, {r:?}", size >> 20, d.bytes >> 20);
        if r.is_err() || size.abs_diff(d.bytes) > d.bytes / 4 + (2 << 20) {
            bad.push(s);
        }
        p.setups().tidy(&dir);
    }
    let _ = std::fs::remove_dir_all(&root);
    assert!(bad.is_empty(), "{bad:?}");
}
