//! The helper beside a running game, a process of its own (`hex-launcher --frames`) so that measuring cannot slow or break Hex, and so
//! that nothing of it is left when no game runs.
//!
//! In: lines with the process numbers of the game, and what [`wire`] describes. The end of the input is the end of the game, or of Hex;
//! then the helper ends too. Out: what a person chose in the overlay, and at the end one line, a [`Summary`] as JSON. Nothing is stored here.

mod beside;
pub mod menu;
pub mod paint;
pub mod wire;

pub use beside::Beside;

use hex_frames::{Api, Present, Summary, Timeline, Why};
use hex_platform::frames::{FrameAccess, FrameApi, FrameEvent, FrameReader, FrameSource};
use std::io::{BufRead, Read, Write};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError};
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

/// The whole life of the helper, on its standard input and output.
pub fn run() -> i32 {
    let (tx, rx) = sync_channel(4);
    std::thread::spawn(move || {
        let mut input = std::io::stdin().lock();
        while let Some(line) = next_line(&mut input) {
            if tx.send(line).is_err() {
                return;
            }
        }
    });
    let here = hex_platform::Platform::shared();
    let wall = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let beside = Beside::new(here.overlay(), here.pads(), wall);
    // Hex is gone when nobody listens: the end of the input says the same
    let summary = measure(here.frames(), beside, &rx, LOOK, &mut |s| drop(write_line(&s)));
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

/// Reads frames and serves the overlay until `input` closes. None: nobody asked for numbers.
fn measure(source: &dyn FrameSource, mut beside: Beside, input: &Receiver<Line>, look: Duration, say: &mut dyn FnMut(Said)) -> Option<Summary> {
    let (mut reading, mut stats, mut of) = (Reading::Not, true, Vec::new());
    let mut looked = Instant::now();
    loop {
        // the frames keep their own pace, whatever the overlay needs
        let left = look.saturating_sub(looked.elapsed());
        match input.recv_timeout(beside.wait().map_or(left, |w| w.min(left))) {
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
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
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
        }
    }
    reading.finish(&of)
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
        let (tx, rx) = sync_channel(0);
        let f = f.clone();
        let t = std::thread::spawn(move || {
            let (desk, pads) = (FakeSurface::default(), Unsupported(Reason::NotOnThisOs));
            measure(&f, Beside::new(&desk, &pads, || 0), &rx, Duration::ZERO, &mut |_| {}).unwrap()
        });
        for _ in 0..looks {
            if tx.send(Line::Pids(vec![7])).is_err() {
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

    /// The overlay is there without numbers, and stays there when the system tells none.
    #[test]
    fn the_overlay_does_not_need_the_frames() {
        for (stats, summary) in [(false, None), (true, Some(Why::NoRight))] {
            let f = game(|s| plays(s, FrameApi::Dxgi));
            f.state().refuse = true;
            let desk = FakeSurface::default();
            desk.desk().front = Some(Seen { pid: 7, screen: Area { width: 1280, height: 720, ..Area::default() }, exclusive: false });
            let (tx, rx) = sync_channel(0);
            let (d, f2) = (desk.clone(), f.clone());
            let t = std::thread::spawn(move || {
                let (pads, mut said) = (Unsupported(Reason::NotOnThisOs), Vec::new());
                let end = measure(&f2, Beside::new(&d, &pads, || 0), &rx, Duration::ZERO, &mut |s| said.push(s));
                (end.and_then(|s| s.why), said)
            });
            tx.send(Line::Tell(Tell::Setup(Box::new(Setup { stats, open: true, counter: Some(Corner::TopLeft), ..Setup::default() })))).unwrap();
            tx.send(Line::Pids(vec![7])).unwrap();
            desk.desk().keys.push(Key::Call);
            tx.send(Line::Pids(vec![7])).unwrap();
            tx.send(Line::Pids(vec![7])).unwrap();
            drop(tx);
            assert_eq!(t.join().unwrap(), (summary, vec![Said::Opened]));
            assert_eq!((desk.desk().shown, f.state().open), (1, 0), "the overlay, and no counter without numbers");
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
        let (tx, rx) = sync_channel(1);
        tx.send(Line::Pids(vec![pid])).unwrap();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(7 * 60));
            drop(tx);
        });
        let here = hex_platform::Platform::shared();
        println!("{:?}", measure(here.frames(), Beside::new(here.overlay(), here.pads(), || 0), &rx, LOOK, &mut |_| {}));
    }
}
