//! What the helper beside a running game costs: `cargo run --release -p hex-play --example frames_cost [seconds]`.
//!
//! A second process draws tiny pictures nobody sees (Direct3D 11 in software, a picture chain without a window) at 60, 240 and 1000 a
//! second. This one is the helper: the same loop and the same reading of the system as beside a game, with one difference, the drawing
//! process counts as the one in front. Then the sums are done without the system for the longest evening that fits into a second.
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
    use std::sync::mpsc::sync_channel;
    use std::time::{Duration, Instant};
    use windows::core::Interface;
    use windows::Win32::Foundation::{FILETIME, HMODULE};
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
    use windows::Win32::Graphics::Direct3D11::{D3D11CreateDevice, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION};
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, IDXGIDevice, IDXGIFactory2, DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        DXGI_USAGE_RENDER_TARGET_OUTPUT,
    };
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
            self.0.take()
        }
        fn finish(self: Box<Self>) -> FrameEnd {
            self.0.finish()
        }
    }

    struct Drawing(Child);
    impl Drop for Drawing {
        fn drop(&mut self) {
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
        let (from, n) = (Instant::now(), 50);
        for _ in 0..n {
            std::hint::black_box(Platform::shared().launcher().processes().unwrap_or_default());
        }
        println!("Hex itself: a look at the list of programs {:.2} ms, two of them every 5 s", from.elapsed().as_secs_f64() * 1000.0 / f64::from(n));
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
        let s = hex_play::measure(&InFront(frames), &rx, LOOK);
        let (took, work) = (from.elapsed().as_secs_f64(), (worked() - before).as_secs_f64());
        let [now, peak, own] = memory();
        println!(
            "{fps:>5} a second for {took:.0} s: {:.3} % of one core, memory {now:.1} MB (at most {peak:.1}, own {own:.1}); it said {:?} {:?}, {} s counted",
            work / took * 100.0,
            s.word,
            s.why,
            s.secs
        );
    }

    /// Two hours of play at 240, out of memory.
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
        let s = hex_play::measure(&f, &rx, Duration::ZERO);
        println!("two hours at 240 out of memory: {:.2} s of work, {:.2} s in all; {s:?}", (worked() - before).as_secs_f64(), from.elapsed().as_secs_f64());
        println!("memory at the end: {:.1} MB", memory()[0]);
    }

    /// Tiny pictures that are shown nowhere.
    pub fn draw(fps: u64, secs: u64) {
        // SAFETY: plain calls; every object lives until the end of the function.
        let r = unsafe {
            (|| -> windows::core::Result<()> {
                let mut device = None;
                let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
                D3D11CreateDevice(None, D3D_DRIVER_TYPE_WARP, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut device), None, None)?;
                let device = device.expect("a device").cast::<IDXGIDevice>()?;
                let factory: IDXGIFactory2 = CreateDXGIFactory1()?;
                let desc = DXGI_SWAP_CHAIN_DESC1 {
                    Width: 16,
                    Height: 16,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    Scaling: DXGI_SCALING_STRETCH,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                    AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                    ..Default::default()
                };
                let chain = factory.CreateSwapChainForComposition(&device, &desc, None)?;
                let from = Instant::now();
                let (mut n, mut shown) = (0u32, 0u32);
                while from.elapsed() < Duration::from_secs(secs) {
                    shown += u32::from(chain.Present(0, DXGI_PRESENT(0)).is_ok());
                    n += 1;
                    let next = Duration::from_secs_f64(f64::from(n) / fps as f64);
                    std::thread::sleep(next.saturating_sub(from.elapsed()));
                }
                eprintln!("drew {shown} of {n} in {secs} s");
                Ok(())
            })()
        };
        if let Err(e) = r {
            eprintln!("nothing to draw with: {e}");
        }
    }
}
