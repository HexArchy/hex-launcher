//! The helper beside a running game, a process of its own (`hex-launcher --frames`) so that measuring cannot slow or break Hex, and so
//! that nothing of it is left when no game runs.
//!
//! In: lines with the process numbers of the game, and what [`wire`] describes. The end of the input is the end of the game, or of Hex;
//! then the helper ends too. Out: what a person chose in the overlay, and at the end one line, a [`Summary`] as JSON. Nothing is stored here.

mod beside;
mod guard;
pub mod menu;
pub mod paint;
pub mod wire;

pub use beside::Beside;

use hex_frames::{Api, Present, Summary, Timeline, Why};
use hex_platform::frames::{FrameAccess, FrameApi, FrameEvent, FrameReader, FrameSource};
use hex_platform::surface::Bell;
use std::io::{BufRead, Read, Write};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use wire::{Said, Tell};

pub const FLAG: &str = "--frames";

/// How often the helper looks which window is in front, and takes the frames that came.
const LOOK: Duration = Duration::from_millis(250);
/// In front this long without a frame (µs): then the system core is asked as well.
const WIDEN: u64 = 10_000_000;
/// More processes than a game has, longer lines than their numbers take.
const PIDS: usize = 64;
const LINE: u64 = 64 * 1024;

/// One line from Hex.
#[derive(Debug, PartialEq)]
enum Line {
    Pids(Vec<u32>),
    Tell(Tell),
}

/// Lines on their way to the thread that also waits for keys: it is woken by the bell of the keys, as soon as there are any.
#[derive(Default)]
struct Post {
    tx: Option<SyncSender<Line>>,
    bell: Arc<Mutex<Option<Bell>>>,
}

impl Post {
    fn new(size: usize) -> (Post, Mail) {
        let ((tx, rx), bell) = (sync_channel(size), Arc::default());
        (Post { tx: Some(tx), bell: Arc::clone(&bell) }, Mail { rx, bell })
    }
    fn ring(&self) {
        let b = self.bell.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if let Some(b) = b {
            b.ring();
        }
    }
    /// False: nobody reads any more.
    fn send(&self, l: Line) -> bool {
        let sent = self.tx.as_ref().is_some_and(|t| t.send(l).is_ok());
        self.ring();
        sent
    }
}

impl Drop for Post {
    fn drop(&mut self) {
        self.tx = None; // first the end, then the bell: who wakes up has to see it
        self.ring();
    }
}

struct Mail {
    rx: Receiver<Line>,
    bell: Arc<Mutex<Option<Bell>>>,
}

impl Mail {
    fn wake_by(&self, b: Option<Bell>) {
        *self.bell.lock().unwrap_or_else(PoisonError::into_inner) = b;
    }
}

/// The whole life of the helper, on its standard input and output.
pub fn run() -> i32 {
    let (post, mail) = Post::new(4);
    std::thread::spawn(move || {
        let mut input = std::io::stdin().lock();
        while let Some(line) = next_line(&mut input) {
            if !post.send(line) {
                return;
            }
        }
    });
    let here = hex_platform::Platform::shared();
    let wall = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let beside = Beside::new(here.overlay(), here.pads(), wall);
    // Hex is gone when nobody listens: the end of the input says the same
    let summary = measure(here.frames(), beside, &mail, LOOK, &mut |s| drop(write_line(&s)));
    summary.map_or(0, |s| i32::from(write_line(&s).is_err()))
}

fn write_line(v: &impl serde::Serialize) -> std::io::Result<()> {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{}", serde_json::to_string(v)?)?;
    out.flush()
}

/// None at the end of the input, and at anything that is no line of ours.
fn next_line(input: &mut impl BufRead) -> Option<Line> {
    let mut line = String::new();
    let n = input.by_ref().take(LINE).read_line(&mut line).ok()?;
    if n == 0 || !line.ends_with('\n') {
        return None;
    }
    if line.starts_with('{') {
        return serde_json::from_str(&line).ok().map(Line::Tell);
    }
    let pids: Vec<u32> = line.split_whitespace().map(|p| p.parse().ok()).collect::<Option<_>>()?;
    (pids.len() <= PIDS).then_some(Line::Pids(pids))
}

/// The frames of the game, read or not.
enum Reading {
    /// Before the first processes, or not wanted.
    Not,
    On {
        reader: Box<dyn FrameReader>,
        line: Box<Timeline>,
        wide: bool,
    },
    Over(Why),
}

impl Reading {
    fn begin(source: &dyn FrameSource) -> Reading {
        if source.access() != FrameAccess::Given {
            return Reading::Over(Why::NoRight);
        }
        source.open().map_or(Reading::Over(Why::Failed), |reader| Reading::On { reader, line: Box::default(), wide: false })
    }

    fn look(&mut self, of: &[u32]) {
        let Reading::On { reader, line, wide } = self else { return };
        step(&mut **reader, line, of);
        if !*wide && line.is_silent(WIDEN) {
            *wide = true;
            // refused: the summary will say that no frames came
            let _ = reader.widen();
        }
    }

    fn live(&self) -> Option<hex_frames::Live> {
        match self {
            Reading::On { line, .. } => line.live(),
            _ => None,
        }
    }

    /// None: not one process of the game was ever told.
    fn finish(mut self, of: &[u32]) -> Option<Summary> {
        self.look(of);
        match self {
            Reading::Not => None,
            Reading::Over(why) => Some(Summary::unknown(why, 0)),
            Reading::On { reader, mut line, .. } => {
                let end = reader.finish();
                end.events.into_iter().for_each(|e| tell(&mut line, e));
                Some(if end.broken { Summary::unknown(Why::Failed, 0) } else { line.finish(end.lost) })
            }
        }
    }
}

/// Reads frames alone until `pids` closes: the same loop, for the bench (`examples/frames_cost.rs`).
pub fn read_frames(source: &dyn FrameSource, pids: Receiver<Vec<u32>>, look: Duration) -> Summary {
    let (post, mail) = Post::new(0);
    std::thread::spawn(move || pids.into_iter().all(|p| post.send(Line::Pids(p))));
    let nothing = hex_platform::unsupported::Unsupported(hex_platform::Reason::NotOnThisOs);
    measure(source, Beside::new(&nothing, &nothing, || 0), &mail, look, &mut |_| {}).unwrap_or_else(|| Summary::unknown(Why::Failed, 0))
}

/// Reads frames and serves the overlay until `input` closes. None: nobody asked for numbers.
fn measure(source: &dyn FrameSource, mut beside: Beside, input: &Mail, look: Duration, say: &mut dyn FnMut(Said)) -> Option<Summary> {
    let (mut reading, mut stats, mut of) = (Reading::Not, true, Vec::new());
    let mut looked = Instant::now();
    let mut guard = None;
    loop {
        // the frames keep their own pace, whatever the overlay needs; without frames there is no pace at all
        let left = matches!(reading, Reading::On { .. }).then(|| look.saturating_sub(looked.elapsed()));
        let mut told = input.rx.try_recv();
        if told == Err(TryRecvError::Empty) {
            told = if beside.sleep(left) {
                input.rx.try_recv()
            } else {
                // no keys, so nothing but frames and lines
                let got = input.rx.recv_timeout(left.unwrap_or(Duration::MAX));
                got.map_err(|e| if e == RecvTimeoutError::Timeout { TryRecvError::Empty } else { TryRecvError::Disconnected })
            };
        }
        match told {
            Ok(Line::Pids(new)) => {
                if stats && matches!(reading, Reading::Not) {
                    reading = Reading::begin(source);
                }
                if let Reading::On { reader, .. } = &mut reading {
                    if reader.watch(&new).is_err() {
                        reading = Reading::Over(Why::Failed);
                    }
                }
                beside.of(&new);
                of = new;
            }
            Ok(Line::Tell(t)) => {
                if let Tell::Setup(s) = &t {
                    stats = s.stats;
                }
                beside.tell(t);
                input.wake_by(beside.bell());
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => break,
        }
        if matches!(reading, Reading::Over(_)) && !beside.is_wanted() {
            break; // nothing left to do beside this game
        }
        if looked.elapsed() >= look {
            looked = Instant::now();
            reading.look(&of);
        }
        if beside.is_wanted() {
            beside.step(Instant::now(), reading.live(), say);
            guard.get_or_insert_with(|| guard::Guard::new(|| std::process::exit(3))).beat(beside.is_open());
        }
    }
    // a game that was over before Hex found its processes was played too short, nothing broke
    reading.finish(&of).or_else(|| stats.then(|| Summary::unknown(Why::Short, 0)))
}

fn step(reader: &mut dyn FrameReader, line: &mut Timeline, of: &[u32]) {
    // the clock first: what is taken after it may be younger, never the other way round
    let (now, front) = (reader.now(), reader.front(of));
    reader.take().into_iter().for_each(|e| tell(line, e));
    line.look(now, front);
}

fn tell(line: &mut Timeline, e: FrameEvent) {
    match e {
        FrameEvent::Shown { at, pid, api, chain } => {
            let api = match api {
                FrameApi::Dxgi => Api::Dxgi,
                FrameApi::DxgiPlanes => Api::DxgiPlanes,
                FrameApi::D3d9 => Api::D3d9,
                FrameApi::Kernel => Api::Kernel,
            };
            line.present(Present { at, pid, api, chain });
        }
        FrameEvent::Generated { .. } => line.generated(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_frames::Word;
    use hex_platform::frames::{FakeFrames, FakeState};
    use hex_platform::surface::{Area, FakeSurface, Key, Seen};
    use hex_platform::unsupported::Unsupported;
    use hex_platform::Reason;
    use wire::{Corner, Setup};

    const S: u64 = 1_000_000;

    /// A quarter of a second passes at every look: frames of 20 ms, by the way the game shows them.
    fn plays(s: &mut FakeState, api: FrameApi) {
        let from = s.now;
        s.now += S / 4;
        let frames = (from / 20_000 + 1..=s.now / 20_000).map(|n| FrameEvent::Shown { at: n * 20_000, pid: 7, api, chain: 1 });
        s.events.extend(frames);
    }

    /// Plays that many looks long, in no time.
    fn play(f: &FakeFrames, looks: usize) -> Summary {
        let (tx, rx) = Post::new(0);
        let f = f.clone();
        let t = std::thread::spawn(move || {
            let (desk, pads) = (FakeSurface::default(), Unsupported(Reason::NotOnThisOs));
            measure(&f, Beside::new(&desk, &pads, || 0), &rx, Duration::ZERO, &mut |_| {}).unwrap()
        });
        for _ in 0..looks {
            if !tx.send(Line::Pids(vec![7])) {
                break;
            }
        }
        drop(tx);
        t.join().unwrap()
    }

    fn game(tick: fn(&mut FakeState)) -> FakeFrames {
        let f = FakeFrames::default();
        (f.state().front, f.state().tick) = (Some(7), Some(tick));
        f
    }

    #[test]
    fn a_game_from_its_start_to_its_end() {
        let f = game(|s| plays(s, FrameApi::Dxgi));
        let s = play(&f, 4 * 400);
        assert_eq!((s.word, s.stutters), (Some(Word::Smooth), 0), "{s:?}");
        assert!((s.fps.unwrap() - 50.0).abs() < 0.1);
        let st = f.state();
        assert_eq!((st.open, st.wide), (0, false), "nothing is left, and the system core was not asked");
    }

    #[test]
    fn a_vulkan_game_is_found_through_the_system_core() {
        let f = game(|s| {
            if s.wide {
                plays(s, FrameApi::Kernel);
            } else {
                s.now += S / 4;
            }
        });
        assert_eq!(play(&f, 4 * 400).word, Some(Word::Smooth));
        assert!(f.state().wide);
    }

    #[test]
    fn what_went_wrong_is_said() {
        let f = game(|s| plays(s, FrameApi::Dxgi));
        f.state().refuse = true;
        assert_eq!(play(&f, 3).why, Some(Why::NoRight));
        let f = game(|s| plays(s, FrameApi::Dxgi));
        f.state().end.broken = true;
        assert_eq!(play(&f, 4 * 400).why, Some(Why::Failed));
        let f = game(|s| plays(s, FrameApi::Dxgi));
        f.state().end.lost = true;
        assert_eq!(play(&f, 4 * 400).why, Some(Why::Lost));
        let f = game(|s| s.now += S / 4);
        assert_eq!(play(&f, 4 * 100).why, Some(Why::NoFrames));
    }

    #[test]
    fn only_lines_of_ours_come_in() {
        let read = |t: &str| next_line(&mut t.as_bytes());
        assert_eq!(read("7 8\n"), Some(Line::Pids(vec![7, 8])));
        assert_eq!(read("\n"), Some(Line::Pids(vec![])));
        let told = Tell::Setup(Box::new(Setup { counter: Some(Corner::BottomLeft), ..Setup::default() }));
        assert_eq!(read(&(serde_json::to_string(&told).unwrap() + "\n")), Some(Line::Tell(told)));
        assert_eq!(read("{\"is\":\"page\",\"cards\":[],\"later\":1}\n"), Some(Line::Tell(Tell::Page(wire::Page::default()))), "a newer Hex");
        for bad in ["", "7", "x\n", "-1\n", "99999999999\n", "{}\n", "{\"is\":\"x\"}\n", &"1 ".repeat(50_000), &format!("{}\n", "1 ".repeat(65))] {
            assert_eq!(read(bad), None, "{bad:.20}");
        }
    }

    #[test]
    fn a_game_whose_processes_were_never_found_was_too_short() {
        for (setup, why) in [(None, Some(Why::Short)), (Some(true), Some(Why::Short)), (Some(false), None)] {
            let (f, desk, (tx, rx)) = (FakeFrames::default(), FakeSurface::default(), Post::new(1));
            if let Some(stats) = setup {
                tx.send(Line::Tell(Tell::Setup(Box::new(Setup { stats, ..Setup::default() }))));
            }
            drop(tx);
            let end = measure(&f, Beside::new(&desk, &Unsupported(Reason::NotOnThisOs), || 0), &rx, LOOK, &mut |_| panic!("nothing was chosen"));
            assert_eq!((end.and_then(|s| s.why), desk.desk().surfaces, f.state().open), (why, 0, 0));
        }
    }

    /// The overlay is there without numbers, and stays there when the system tells none.
    #[test]
    fn the_overlay_does_not_need_the_frames() {
        for (stats, summary) in [(false, None), (true, Some(Why::NoRight))] {
            let f = game(|s| plays(s, FrameApi::Dxgi));
            f.state().refuse = true;
            let desk = FakeSurface::default();
            desk.desk().front = Some(Seen { pid: 7, screen: Area { width: 1280, height: 720, ..Area::default() }, exclusive: false });
            let (tx, rx) = Post::new(0);
            let (d, f2) = (desk.clone(), f.clone());
            let t = std::thread::spawn(move || {
                let (pads, mut said) = (Unsupported(Reason::NotOnThisOs), Vec::new());
                let end = measure(&f2, Beside::new(&d, &pads, || 0), &rx, Duration::ZERO, &mut |s| said.push(s));
                (end.and_then(|s| s.why), said)
            });
            tx.send(Line::Tell(Tell::Setup(Box::new(Setup { stats, open: true, counter: Some(Corner::TopLeft), ..Setup::default() }))));
            tx.send(Line::Tell(Tell::Page(wire::Page::default())));
            tx.send(Line::Pids(vec![7]));
            desk.desk().keys.push(Key::Call);
            tx.send(Line::Pids(vec![7]));
            tx.send(Line::Pids(vec![7]));
            drop(tx);
            assert_eq!(t.join().unwrap(), (summary, vec![Said::Opened]));
            assert_eq!((desk.desk().shown, f.state().open), (1, 0), "the overlay, and no counter without numbers");
        }
    }

    /// Closed, and no pad: not one look at anything until the keys, a line or the end wakes it.
    #[test]
    fn a_closed_overlay_sleeps_until_it_is_called() {
        let (f, desk) = (FakeFrames::default(), FakeSurface::default());
        desk.desk().front = Some(Seen { pid: 7, screen: Area { width: 1280, height: 720, ..Area::default() }, exclusive: false });
        let (tx, rx) = Post::new(4);
        let (d, looks) = (desk.clone(), Arc::new(std::sync::atomic::AtomicUsize::new(0)));
        let counted = looks.clone();
        let wakes = move || counted.load(std::sync::atomic::Ordering::SeqCst);
        let t = std::thread::spawn(move || {
            let desk = Watched(d, looks);
            measure(&f, Beside::new(&desk, &Unsupported(Reason::NotOnThisOs), || 0), &rx, LOOK, &mut |_| {})
        });
        tx.send(Line::Tell(Tell::Setup(Box::new(Setup { stats: false, open: true, ..Setup::default() }))));
        tx.send(Line::Tell(Tell::Page(wire::Page::default())));
        tx.send(Line::Pids(vec![7]));
        std::thread::sleep(Duration::from_millis(300));
        let before = wakes();
        std::thread::sleep(Duration::from_millis(1500));
        assert_eq!(wakes(), before, "six times the old look, and nobody woke up");
        drop(tx);
        assert_eq!(t.join().unwrap(), None, "the end of the input ends the wait");
        assert!(before <= 4 && desk.desk().surfaces == 0);
    }

    /// Counts how often a wait for the keys begins.
    struct Watched(FakeSurface, Arc<std::sync::atomic::AtomicUsize>);
    struct WatchedKeys(Box<dyn hex_platform::surface::Keys>, Arc<std::sync::atomic::AtomicUsize>);
    impl hex_platform::surface::OverlaySurface for Watched {
        fn support(&self) -> hex_platform::Support {
            self.0.support()
        }
        fn front(&self, of: &[u32]) -> Option<Seen> {
            self.0.front(of)
        }
        fn artist(&self) -> hex_platform::Result<Box<dyn hex_platform::surface::Artist>> {
            self.0.artist()
        }
        fn open(&self, a: Area, f: bool) -> hex_platform::Result<Box<dyn hex_platform::surface::Surface>> {
            self.0.open(a, f)
        }
        fn keys(&self, call: bool) -> hex_platform::Result<Box<dyn hex_platform::surface::Keys>> {
            Ok(Box::new(WatchedKeys(self.0.keys(call)?, self.1.clone())))
        }
    }
    impl hex_platform::surface::Keys for WatchedKeys {
        fn steer(&mut self, on: bool) {
            self.0.steer(on);
        }
        fn take(&mut self) -> Vec<Key> {
            self.0.take()
        }
        fn wait(&mut self, t: Option<Duration>) {
            self.1.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.0.wait(t);
        }
        fn bell(&self) -> Bell {
            self.0.bell()
        }
    }

    /// By hand only, it listens to the real system. Start a game (or any program that draws with DirectX), then within five seconds
    /// bring its window to the front, with `HEX_FRAMES_PID` set to its process number:
    /// `cargo test -p hex-play -- --ignored --nocapture a_real_game`. After seven minutes it prints the summary. `logman query -ets`
    /// must not list `HexLauncherFrames` afterwards. The account has to be in "Performance Log Users", or the console an elevated one.
    #[test]
    #[ignore = "opens a real event session; by hand"]
    fn a_real_game() {
        let pid: u32 = std::env::var("HEX_FRAMES_PID").expect("HEX_FRAMES_PID").parse().expect("a number");
        let (tx, rx) = Post::new(1);
        tx.send(Line::Pids(vec![pid]));
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(7 * 60));
            drop(tx);
        });
        let here = hex_platform::Platform::shared();
        println!("{:?}", measure(here.frames(), Beside::new(here.overlay(), here.pads(), || 0), &rx, LOOK, &mut |_| {}));
    }
}
