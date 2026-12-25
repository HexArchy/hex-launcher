//! What the helper beside a running game costs: `cargo run --release -p hex-play --example frames_cost [seconds]`.
//!
//! A second process says 60, 240 and 1000 times a second what a game with DirectX says through Windows: "a picture starts", "a picture is
//! handed over". It says it itself, so the bench needs neither a graphics card nor a desktop. This one is the helper: the same loop and
//! the same reading of the system as beside a game, with one difference, the other process counts as the one in front. Then the sums are
//! done without the system, for an evening out of memory.
//! No window, no sound, no game. It needs the right to see frames and ends a reading that Hex has running, so it asks for nothing while
//! `HexLauncherFrames` is there.

#[cfg(not(windows))]
fn main() {
    println!("Frames are read on Windows only.");
}

#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let number = |i: usize| args.get(i).and_then(|a| a.parse::<u64>().ok());
    match args.get(1).map(String::as_str) {
        Some("draw") => cost::draw(number(2).unwrap_or(60), number(3).unwrap_or(10)),
        _ => cost::run(number(1).unwrap_or(30)),
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod cost {
    use hex_platform::caps::Support;
    use hex_platform::frames::{FakeFrames, FrameAccess, FrameApi, FrameEnd, FrameEvent, FrameReader, FrameSource};
    use hex_platform::{Platform, Result};
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::sync_channel;
    use std::time::{Duration, Instant};
    use windows::core::GUID;
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Diagnostics::Etw::{EventRegister, EventUnregister, EventWrite, EVENT_DATA_DESCRIPTOR, EVENT_DESCRIPTOR, REGHANDLE};
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

    const LOOK: Duration = Duration::from_millis(250);

    /// Processor time of this process.
    fn worked() -> Duration {
        let mut t = [FILETIME::default(); 4];
        let [a, b, c, d] = &mut t;
        // SAFETY: our own process; writes four values.
        unsafe { GetProcessTimes(GetCurrentProcess(), a, b, c, d) }.expect("times of this process");
        let of = |f: FILETIME| (u64::from(f.dwHighDateTime) << 32 | u64::from(f.dwLowDateTime)) * 100;
        Duration::from_nanos(of(t[2]) + of(t[3]))
    }

    /// Memory of this process in MB: in use now, at most so far, and its own.
    fn memory() -> [f64; 3] {
        let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
        let size = std::mem::size_of_val(&m) as u32;
        // SAFETY: our own process; the longer form starts with the shorter one, and its size is told.
        unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), std::ptr::from_mut(&mut m).cast::<PROCESS_MEMORY_COUNTERS>(), size) }.expect("memory");
        [m.WorkingSetSize, m.PeakWorkingSetSize, m.PrivateUsage].map(|b| b as f64 / 1_048_576.0)
    }

    /// The real one, but the process that draws is in front, although it has no window.
    struct InFront(&'static dyn FrameSource);
    struct Reader(Box<dyn FrameReader>);
    static TOLD: AtomicUsize = AtomicUsize::new(0);

    impl FrameSource for InFront {
        fn support(&self) -> Support {
            self.0.support()
        }
        fn access(&self) -> FrameAccess {
            self.0.access()
        }
        fn open(&self) -> Result<Box<dyn FrameReader>> {
            Ok(Box::new(Reader(self.0.open()?)))
        }
        fn account(&self) -> Option<String> {
            None
        }
        fn allow(&self, _: &str, _: bool) -> Result<()> {
            unreachable!("a bench changes no rights")
        }
        fn clear(&self) -> Result<()> {
            self.0.clear()
        }
    }
    impl FrameReader for Reader {
        fn now(&self) -> u64 {
            self.0.now()
        }
        fn front(&self, of: &[u32]) -> Option<u32> {
            let _ = self.0.front(of); // it costs what it costs
            of.first().copied()
        }
        fn watch(&mut self, pids: &[u32]) -> Result<()> {
            self.0.watch(pids)
        }
        fn widen(&mut self) -> Result<()> {
            self.0.widen()
        }
        fn take(&mut self) -> Vec<FrameEvent> {
            let t = self.0.take();
            TOLD.fetch_add(t.len(), Ordering::Relaxed);
            t
        }
        fn finish(self: Box<Self>) -> FrameEnd {
            self.0.finish()
        }
    }

    struct Drawing(Child);
    impl Drop for Drawing {
        fn drop(&mut self) {
            // it ends by itself, a moment after the reading
            let end = Instant::now() + Duration::from_secs(10);
            while self.0.try_wait().is_ok_and(|e| e.is_none()) && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(100));
            }
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    pub fn run(secs: u64) {
        let there = Command::new("logman").args(["query", "-ets"]).output().map(|o| String::from_utf8_lossy(&o.stdout).contains("HexLauncherFrames"));
        if there.unwrap_or(false) {
            return println!("Hex is measuring a game right now; not disturbing it.");
        }
        let frames = Platform::shared().frames();
        if frames.access() == FrameAccess::Given {
            for fps in [60, 240, 1000] {
                beside(frames, fps, secs);
            }
        } else {
            println!("this account may not see frames: the part with the system is left out");
        }
        alone();
        let (before, n) = (worked(), 50);
        let programs = (0..n).map(|_| Platform::shared().launcher().processes().unwrap_or_default().len()).max().unwrap_or(0);
        let each = (worked() - before).as_secs_f64() * 1000.0 / f64::from(n);
        println!("Hex itself: a look at the list of {programs} programs is {each:.1} ms of work");
    }

    fn beside(frames: &'static dyn FrameSource, fps: u64, secs: u64) {
        let me = std::env::current_exe().expect("this program");
        let child = Command::new(me).args(["draw", &fps.to_string(), &(secs + 3).to_string()]).stdout(Stdio::null()).spawn();
        let drawing = Drawing(child.expect("the drawing process"));
        let (tx, rx) = sync_channel(1);
        tx.send(vec![drawing.0.id()]).expect("a listener");
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(secs));
            drop(tx);
        });
        let (from, before) = (Instant::now(), worked());
        let s = hex_play::read_frames(&InFront(frames), rx, LOOK);
        let (took, work) = (from.elapsed().as_secs_f64(), (worked() - before).as_secs_f64());
        let [now, peak, own] = memory();
        println!(
            "{fps:>5} a second for {took:.0} s: {:.3} % of one core, memory {now:.1} MB (at most {peak:.1}, own {own:.1}), {} pictures seen; it said {:?} {:?}, {} s counted",
            work / took * 100.0,
            TOLD.swap(0, Ordering::Relaxed),
            s.word,
            s.why,
            s.secs
        );
    }

    /// Some hours of play at 240, out of memory.
    fn alone() {
        let f = FakeFrames::default();
        let mut s = f.state();
        s.front = Some(7);
        s.tick = Some(|s| {
            let from = s.now;
            s.now += 250_000;
            let shown = |n: u64| FrameEvent::Shown { at: n * 4_167 + n % 7 * 300, pid: 7, api: FrameApi::Dxgi, chain: 1 };
            s.events.extend((from / 4_167 + 1..=s.now / 4_167).map(shown));
        });
        drop(s);
        let (tx, rx) = sync_channel(0);
        let looks = 2 * 3600 * 4;
        std::thread::spawn(move || (0..looks).all(|_| tx.send(vec![7]).is_ok()));
        let (from, before) = (Instant::now(), worked());
        let s = hex_play::read_frames(&f, rx, Duration::ZERO);
        let (work, hours) = ((worked() - before).as_secs_f64(), s.secs as f64 / 3600.0);
        println!(
            "{hours:.0} hours at 240 out of memory: {work:.2} s of work ({:.4} % of one core), {:.1} s in all; {s:?}",
            work / hours / 36.0,
            from.elapsed().as_secs_f64()
        );
        println!("memory at the end: {:.1} MB", memory()[0]);
    }

    /// The words of `Microsoft-Windows-DXGI` for a picture: event 42 (which chain, flags, interval, rectangles) and 43 (the result).
    pub fn draw(fps: u64, secs: u64) {
        const DXGI: GUID = GUID::from_u128(0xca11c036_0102_4a2d_a6ad_f03cfed5d3c9);
        let word = |id: u16, opcode: u8| EVENT_DESCRIPTOR { Id: id, Version: 0, Channel: 0, Level: 4, Opcode: opcode, Task: 9, Keyword: 0x8000_0000_0000_0002 };
        let (start, stop) = (word(42, 1), word(43, 2));
        let (first, last) = ([&0x1000u64.to_le_bytes()[..], &0u32.to_le_bytes(), &0u32.to_le_bytes(), &[0; 8]].concat(), 0u32.to_le_bytes());
        let of = |d: &[u8]| {
            let mut e = EVENT_DATA_DESCRIPTOR::default();
            (e.Ptr, e.Size) = (d.as_ptr() as u64, d.len() as u32);
            [e]
        };
        let mut me = REGHANDLE::default();
        // SAFETY: no callback; the handle is given back below, and what the events point to lives until each call is back.
        assert_eq!(unsafe { EventRegister(&DXGI, None, None, &mut me) }, 0, "a name to speak under");
        let (from, before, mut n) = (Instant::now(), worked(), 0u32);
        let (mut then, mut longest) = (from, Duration::ZERO);
        while from.elapsed() < Duration::from_secs(secs) {
            // SAFETY: as above.
            unsafe {
                EventWrite(me, &start, Some(&of(&first)));
                EventWrite(me, &stop, Some(&of(&last)));
            }
            n += 1;
            longest = longest.max(then.elapsed());
            then = Instant::now();
            let next = Duration::from_secs_f64(f64::from(n) / fps as f64);
            std::thread::sleep(next.saturating_sub(from.elapsed()));
        }
        // in one go, to see what a single picture costs the game
        let (many, idle) = (Instant::now(), worked() - before);
        for _ in 0..20_000 {
            // SAFETY: as above.
            unsafe {
                EventWrite(me, &start, Some(&of(&first)));
                EventWrite(me, &stop, Some(&of(&last)));
            }
        }
        let each = many.elapsed().as_secs_f64() * 1e6 / 20_000.0;
        eprintln!(
            "      {n} pictures told, the longest wait {} ms, {:.2} s of work; without a listener one costs {each:.2} µs",
            longest.as_millis(),
            idle.as_secs_f64()
        );
        // SAFETY: the handle from above, once.
        unsafe { EventUnregister(me) };
    }
}
