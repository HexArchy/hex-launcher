//! The helper beside a running game, a process of its own (`hex-launcher --frames`) so that measuring cannot slow or break Hex, and so
//! that nothing of it is left when no game runs.
//!
//! In: lines with the process numbers of the game. The end of the input is the end of the game, or of Hex; then the helper ends too.
//! Out: one line, a [`Summary`] as JSON. Nothing is stored here, and nothing but process numbers comes in.

use hex_frames::{Api, Present, Summary, Timeline, Why};
use hex_platform::frames::{FrameAccess, FrameApi, FrameEvent, FrameReader, FrameSource};
use std::io::{BufRead, Read, Write};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError};
use std::time::Duration;

pub const FLAG: &str = "--frames";

/// How often the helper looks which window is in front, and takes the frames that came.
const LOOK: Duration = Duration::from_millis(250);
/// In front this long without a frame (µs): then the system core is asked as well.
const WIDEN: u64 = 10_000_000;
/// More processes than a game has, longer lines than their numbers take.
const PIDS: usize = 64;
const LINE: u64 = 1024;

/// The whole life of the helper, on its standard input and output.
pub fn run() -> i32 {
    let (tx, rx) = sync_channel(4);
    std::thread::spawn(move || {
        let mut input = std::io::stdin().lock();
        while let Some(pids) = next_line(&mut input) {
            if tx.send(pids).is_err() {
                return;
            }
        }
    });
    let summary = measure(hex_platform::Platform::shared().frames(), &rx, LOOK);
    let Ok(text) = serde_json::to_string(&summary) else { return 1 };
    i32::from(writeln!(std::io::stdout(), "{text}").is_err())
}

/// None at the end of the input, and at anything that is not a line of numbers.
fn next_line(input: &mut impl BufRead) -> Option<Vec<u32>> {
    let mut line = String::new();
    let n = input.by_ref().take(LINE).read_line(&mut line).ok()?;
    if n == 0 || !line.ends_with('\n') {
        return None;
    }
    let pids: Vec<u32> = line.split_whitespace().map(|p| p.parse().ok()).collect::<Option<_>>()?;
    (pids.len() <= PIDS).then_some(pids)
}

/// Reads frames until `pids` closes.
pub fn measure(source: &dyn FrameSource, pids: &Receiver<Vec<u32>>, look: Duration) -> Summary {
    if source.access() != FrameAccess::Given {
        return Summary::unknown(Why::NoRight, 0);
    }
    let Ok(mut reader) = source.open() else { return Summary::unknown(Why::Failed, 0) };
    let (mut line, mut of, mut wide) = (Timeline::default(), Vec::new(), false);
    loop {
        match pids.recv_timeout(look) {
            Ok(new) => {
                if reader.watch(&new).is_err() {
                    return Summary::unknown(Why::Failed, 0);
                }
                of = new;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        step(&mut *reader, &mut line, &of);
        if !wide && line.is_silent(WIDEN) {
            wide = true;
            // refused: the summary will say that no frames came
            let _ = reader.widen();
        }
    }
    step(&mut *reader, &mut line, &of);
    let end = reader.finish();
    end.events.into_iter().for_each(|e| tell(&mut line, e));
    if end.broken {
        return Summary::unknown(Why::Failed, 0);
    }
    line.finish(end.lost)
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
        let t = std::thread::spawn(move || measure(&f, &rx, Duration::ZERO));
        for _ in 0..looks {
            if tx.send(vec![7]).is_err() {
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
    fn only_lines_of_numbers_come_in() {
        let read = |t: &str| next_line(&mut t.as_bytes());
        assert_eq!(read("7 8\n"), Some(vec![7, 8]));
        assert_eq!(read("\n"), Some(vec![]));
        for bad in ["", "7", "x\n", "-1\n", "99999999999\n", &"1 ".repeat(5000), &format!("{}\n", "1 ".repeat(65))] {
            assert_eq!(read(bad), None, "{bad:.20}");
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
        tx.send(vec![pid]).unwrap();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(7 * 60));
            drop(tx);
        });
        println!("{:?}", measure(hex_platform::Platform::shared().frames(), &rx, LOOK));
    }
}
