//! A trial, not a part of Hex: does a small window of ours over a running game cost the game anything? OVERLAY.md, step 5.
//!
//! Started by hand before a game without a protection against cheating. It waits for the game to fill the screen, then shows a counter in
//! a corner for a minute and takes it away for a minute, three times, and writes what it saw into a text file beside itself.
//!
//! From outside only: which window is in front and how large it is, the list of processes, what Windows says about full screen, and the
//! moments of the frames as `hex_platform::frames` tells them. No process is opened, nothing is hooked, no key is sent, and the window
//! never takes the focus or a click. As soon as a protection against cheating is seen, the window goes and the trial ends.
//!
//! `cargo build --release -p hex-play --example overlay_trial`
// elsewhere only the tests use the pure part
#![cfg_attr(not(windows), allow(dead_code))]

// ------------------------------------------------------------------ pure: what the numbers mean

/// What one stretch of play looked like. Times in microseconds.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Part {
    frames: usize,
    fps: f64,
    low: f64,
    /// Share of frames that took more than a quarter longer than the middle one: the measure CapFrameX's tests of such a window use.
    uneven: f64,
    longest_ms: f64,
}

/// `at`: moments of the frames of one picture, in order.
fn part(at: &[u64]) -> Option<Part> {
    let mut gaps: Vec<u64> = at.windows(2).map(|w| w[1].saturating_sub(w[0])).collect();
    if gaps.len() < 100 {
        return None;
    }
    gaps.sort_unstable();
    let (n, sum) = (gaps.len(), gaps.iter().sum::<u64>().max(1));
    let (middle, slow) = (gaps[n / 2], gaps[(n * 99 / 100).min(n - 1)].max(1));
    let uneven = gaps.iter().filter(|g| **g * 4 > middle * 5).count();
    Some(Part { frames: n, fps: n as f64 * 1e6 / sum as f64, low: 1e6 / slow as f64, uneven: uneven as f64 / n as f64, longest_ms: gaps[n - 1] as f64 / 1e3 })
}

/// A game may show several pictures, or one through two parts of the system: the one with the most frames is the game's.
fn main_picture<K: std::hash::Hash + Eq>(frames: impl Iterator<Item = (K, u64)>) -> Vec<u64> {
    let mut by = std::collections::HashMap::<K, Vec<u64>>::new();
    frames.for_each(|(k, at)| by.entry(k).or_default().push(at));
    let mut best = by.into_values().max_by_key(Vec::len).unwrap_or_default();
    best.sort_unstable();
    best
}

/// Broader than what Hex itself goes by: here a doubt ends the trial. Riot's sign beside the clock is there without a game.
fn is_guard(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    let words = [
        "anticheat",
        "anti-cheat",
        "battleye",
        "beservice",
        "_be.exe",
        "_eac",
        "vanguard",
        "faceit",
        "ricochet",
        "randgrid",
        "punkbuster",
        "pnkbstr",
        "gameguard",
        "gamemon",
        "xigncode",
        "nprotect",
    ];
    n != "vgtray.exe" && (n == "vgc.exe" || n == "start_protected_game.exe" || words.iter().any(|w| n.contains(w)))
}

/// What fills the screen and is no game.
fn is_no_game(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    let known = [
        "explorer.exe",
        "overlay_trial.exe",
        "hex-launcher.exe",
        "steam.exe",
        "steamwebhelper.exe",
        "epicgameslauncher.exe",
        "eadesktop.exe",
        "galaxyclient.exe",
        "upc.exe",
        "battle.net.exe",
        "lockapp.exe",
        "logonui.exe",
        "shellexperiencehost.exe",
        "searchhost.exe",
        "startmenuexperiencehost.exe",
        "applicationframehost.exe",
        "chrome.exe",
        "msedge.exe",
        "firefox.exe",
        "discord.exe",
        "conhost.exe",
        "windowsterminal.exe",
        "cmd.exe",
        "powershell.exe",
    ];
    known.contains(&n.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_in_numbers() {
        // 100 FPS, and one frame of 50 ms
        let mut at: Vec<u64> = (0..1000).map(|i| i * 10_000).collect();
        at.extend((0..1000).map(|i| 10_040_000 + i * 10_000));
        let p = part(&at).unwrap();
        assert_eq!((p.frames, p.longest_ms, p.low), (1999, 50.0, 100.0));
        assert!((p.fps - 99.8).abs() < 0.1 && (p.uneven - 1.0 / 1999.0).abs() < 1e-9, "{p:?}");
        assert_eq!(part(&at[..50]), None);
    }

    #[test]
    fn the_picture_with_the_most_frames() {
        let f = [(1, 30), (2, 5), (1, 10), (1, 20)];
        assert_eq!(main_picture(f.into_iter()), [10, 20, 30]);
        assert!(main_picture(std::iter::empty::<(u8, u64)>()).is_empty());
    }

    #[test]
    fn guards_and_strangers() {
        for g in ["EasyAntiCheat_EOS.exe", "BEService.exe", "Game_BE.exe", "vgc.exe", "FACEITService.exe", "EAAntiCheat.GameService.exe"] {
            assert!(is_guard(g), "{g}");
        }
        assert!(!is_guard("vgtray.exe") && !is_guard("game.exe") && is_no_game("Explorer.EXE") && !is_no_game("game.exe"));
    }
}

#[cfg(not(windows))]
fn main() {
    println!("This trial is about Windows.");
}

#[cfg(windows)]
fn main() {
    trial::run();
}

// ------------------------------------------------------------------ the trial

#[cfg(windows)]
#[allow(unsafe_code)]
mod trial {
    use super::{is_guard, is_no_game, main_picture, part};
    use hex_platform::frames::{FrameAccess, FrameApi, FrameEvent, FrameReader};
    use hex_platform::Platform;
    use std::fs::File;
    use std::io::Write;
    use std::path::Path;
    use std::time::{Duration, Instant};
    use windows::core::{w, Interface, Result, BOOL};
    use windows::Win32::Foundation::{COLORREF, HMODULE, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
    };
    use windows::Win32::Graphics::DirectComposition::{DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual};
    use windows::Win32::Graphics::Dxgi::Common::{
        DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
    };
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, IDXGIDevice, IDXGIFactory2, IDXGIOutput2, IDXGIOutput6, IDXGISwapChain1, DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
        DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT,
    };
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW, GdiFlush, GetMonitorInfoW, MonitorFromWindow, SelectObject,
        SetBkMode, SetTextColor, ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CENTER,
        DT_SINGLELINE, DT_VCENTER, FW_SEMIBOLD, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST, OUT_DEFAULT_PRECIS, TRANSPARENT,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
    use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindow,
        IsWindowVisible, PeekMessageW, RegisterClassW, ShowWindow, TranslateMessage, HTTRANSPARENT, MA_NOACTIVATE, MSG, PM_REMOVE, SW_SHOWNOACTIVATE,
        WM_MOUSEACTIVATE, WM_NCHITTEST, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        WS_EX_TRANSPARENT, WS_POPUP,
    };

    const LOOK: Duration = Duration::from_millis(200);
    /// How long a window has to fill the screen before it counts as the game.
    const STAYS: Duration = Duration::from_secs(10);
    /// Nobody starts a game: the trial ends by itself.
    const PATIENCE: Duration = Duration::from_secs(20 * 60);
    /// The game gets past its first pictures.
    const SETTLE: Duration = Duration::from_secs(60);
    const PART: Duration = Duration::from_secs(60);
    /// The change itself is written down apart from the quiet time after it.
    const CHANGE: Duration = Duration::from_secs(10);
    const PAIRS: usize = 3;

    /// Lines for the owner, in Russian like the instruction.
    struct Log {
        file: Option<File>,
        from: Instant,
    }
    impl Log {
        fn new() -> Log {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            let name = format!("hex-overlay-trial-{now}.txt");
            let path = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join(&name))).unwrap_or_else(|| name.into());
            let file = File::create(&path).inspect_err(|e| println!("Файл не создан: {e}")).ok();
            println!("Запись: {}", path.display());
            Log { file, from: Instant::now() }
        }
        fn say(&mut self, text: &str) {
            let line = format!("[{:>6.1}] {text}", self.from.elapsed().as_secs_f32());
            println!("{line}");
            if let Some(f) = &mut self.file {
                // written at once: what was seen stays, whatever happens next
                let _ = writeln!(f, "{line}").and_then(|()| f.flush());
            }
        }
    }

    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match m {
            WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            // SAFETY: the system's own handling with the arguments it gave.
            _ => unsafe { DefWindowProcW(h, m, w, l) },
        }
    }

    /// The counter: drawn by the processor, given to the system only when its text has changed.
    struct Counter {
        window: HWND,
        context: ID3D11DeviceContext,
        chain: IDXGISwapChain1,
        size: (i32, i32),
        text: String,
        presents: u32,
        // the picture goes when these go
        _keep: (IDCompositionDevice, IDCompositionTarget, IDCompositionVisual),
    }
    impl Counter {
        fn show(screen: RECT) -> Result<Counter> {
            let u = f64::from(screen.bottom - screen.top) / 1440.0;
            let px = |n: f64| ((n * u).round() as i32).max(1);
            let size = (px(260.0), px(60.0));
            // SAFETY: plain calls with locals that outlive them; the class name and the procedure are static; every COM object is owned by
            // the returned value.
            unsafe {
                let me = GetModuleHandleW(None)?.into();
                RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: me, lpszClassName: w!("HexOverlayTrial"), ..Default::default() });
                let ex = WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP;
                let at = (screen.left + px(40.0), screen.top + px(36.0));
                let window = CreateWindowExW(ex, w!("HexOverlayTrial"), w!("Hex"), WS_POPUP, at.0, at.1, size.0, size.1, None, None, Some(me), None)?;
                let made = Self::fill(window, size);
                if made.is_err() {
                    let _ = DestroyWindow(window);
                }
                made
            }
        }
        /// # Safety
        /// `window` is a window of this thread.
        unsafe fn fill(window: HWND, size: (i32, i32)) -> Result<Counter> {
            // SAFETY: see `show`.
            unsafe {
                let (mut device, mut context): (Option<ID3D11Device>, Option<ID3D11DeviceContext>) = (None, None);
                // WARP draws on the processor: no second program on a graphics card that is busy with the game
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_WARP,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                )?;
                let (device, context) = (device.ok_or_else(windows::core::Error::empty)?, context.ok_or_else(windows::core::Error::empty)?);
                let dxgi: IDXGIDevice = device.cast()?;
                let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
                let desc = DXGI_SWAP_CHAIN_DESC1 {
                    Width: size.0 as u32,
                    Height: size.1 as u32,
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
                let comp: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
                let target = comp.CreateTargetForHwnd(window, true)?;
                let visual = comp.CreateVisual()?;
                visual.SetContent(&chain)?;
                target.SetRoot(&visual)?;
                let mut c = Counter { window, context, chain, size, text: String::new(), presents: 0, _keep: (comp, target, visual) };
                c.draw("Hex")?;
                c._keep.0.Commit()?;
                let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
                Ok(c)
            }
        }
        fn draw(&mut self, text: &str) -> Result<()> {
            if self.text == text {
                return Ok(());
            }
            let pixels = picture(text, self.size)?;
            // SAFETY: `pixels` holds width * height * 4 bytes, which is what the row length says; the buffer has the same size and format.
            unsafe {
                let buffer: ID3D11Texture2D = self.chain.GetBuffer(0)?;
                self.context.UpdateSubresource(&buffer, 0, None, pixels.as_ptr().cast(), self.size.0 as u32 * 4, 0);
                self.chain.Present(0, DXGI_PRESENT(0)).ok()?;
            }
            self.text = text.to_string();
            self.presents += 1;
            Ok(())
        }
    }
    impl Drop for Counter {
        fn drop(&mut self) {
            // SAFETY: our own window, on the thread that made it.
            unsafe {
                let _ = DestroyWindow(self.window);
            }
        }
    }

    /// White words on a dark plate, as BGRA.
    fn picture(text: &str, (w, h): (i32, i32)) -> Result<Vec<u8>> {
        const PLATE: [u8; 4] = [26, 22, 20, 255];
        // SAFETY: every object made here is released here; the bitmap's memory is `w * h * 4` bytes and is copied before it goes.
        unsafe {
            let dc = CreateCompatibleDC(None);
            let head =
                BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            let made = CreateDIBSection(Some(dc), &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0);
            let Ok(bitmap) = made.inspect_err(|_| {
                let _ = DeleteDC(dc);
            }) else {
                return Err(windows::core::Error::from_thread());
            };
            let all = std::slice::from_raw_parts_mut(bits.cast::<u8>(), (w * h * 4) as usize);
            all.as_chunks_mut::<4>().0.fill(PLATE);
            let font = CreateFontW(
                -(h / 2),
                0,
                0,
                0,
                FW_SEMIBOLD.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                0,
                w!("Segoe UI"),
            );
            let (old_bitmap, old_font) = (SelectObject(dc, bitmap.into()), SelectObject(dc, font.into()));
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(0x00FF_FFFF));
            let mut words: Vec<u16> = text.encode_utf16().collect();
            DrawTextW(dc, &mut words, &mut RECT { left: 0, top: 0, right: w, bottom: h }, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            let _ = GdiFlush();
            // GDI leaves the opacity at zero where it has written
            all.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
            let out = all.to_vec();
            SelectObject(dc, old_bitmap);
            SelectObject(dc, old_font);
            let _ = DeleteObject(font.into());
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(dc);
            Ok(out)
        }
    }

    fn pump() {
        let mut m = MSG::default();
        // SAFETY: messages of this thread only.
        unsafe {
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
    }

    #[derive(Clone, Copy, PartialEq)]
    struct Front {
        window: HWND,
        pid: u32,
        screen: (isize, RECT),
        fills: bool,
        d3d: bool,
    }

    fn front() -> Option<Front> {
        // SAFETY: only looks; a window that is gone meanwhile gives zeros or an error.
        unsafe {
            let window = GetForegroundWindow();
            if window.is_invalid() {
                return None;
            }
            let (mut pid, mut r, mut info) = (0, RECT::default(), MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() });
            GetWindowThreadProcessId(window, Some(&mut pid));
            GetWindowRect(window, &mut r).ok()?;
            let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
            GetMonitorInfoW(monitor, &mut info).as_bool().then_some(())?;
            let s = info.rcMonitor;
            let fills = r.left <= s.left && r.top <= s.top && r.right >= s.right && r.bottom >= s.bottom;
            let d3d = SHQueryUserNotificationState().is_ok_and(|q| q == QUNS_RUNNING_D3D_FULL_SCREEN);
            Some(Front { window, pid, screen: (monitor.0 as isize, s), fills, d3d })
        }
    }

    /// What Windows tells about the screen the game is on. Asked once, on a factory that goes away again.
    fn screen_facts(monitor: isize) -> Option<String> {
        // SAFETY: only questions; the objects are released at the end.
        unsafe {
            let factory: IDXGIFactory2 = CreateDXGIFactory1().ok()?;
            for a in 0.. {
                let adapter = factory.EnumAdapters1(a).ok()?;
                for o in 0.. {
                    let Ok(output) = adapter.EnumOutputs(o) else { break };
                    if !output.GetDesc().is_ok_and(|d| d.Monitor == HMONITOR(monitor as *mut _)) {
                        continue;
                    }
                    let planes = output.cast::<IDXGIOutput2>().is_ok_and(|o| BOOL::as_bool(o.SupportsOverlays()));
                    let hdr = output.cast::<IDXGIOutput6>().and_then(|o| o.GetDesc1()).map(|d| d.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020);
                    let word = |b| if b { "да" } else { "нет" };
                    return Some(format!("отдельный слой для окна поверх игры: {}, HDR: {}", word(planes), hdr.map_or("неизвестно", word)));
                }
            }
            None
        }
    }

    /// The name of a protection against cheating that runs, or lies in the game's folder: Hex's own look through it, and the
    /// names beside the program and up to three folders above.
    fn guard(game: Option<&Path>) -> Option<String> {
        let running = Platform::shared().client_windows().procs().into_iter().map(|p| p.info.name).find(|n| is_guard(n));
        running.or_else(|| {
            let below_common = |d: &&Path| d.parent().is_some() && !d.file_name().is_some_and(|n| n.eq_ignore_ascii_case("common"));
            let folders: Vec<&Path> = game?.ancestors().skip(1).take(4).take_while(below_common).collect();
            // below Steam's "common" the last one is the whole game; elsewhere nobody knows where the game begins
            let steam = folders.last().and_then(|d| d.parent()?.file_name()).is_some_and(|n| n.eq_ignore_ascii_case("common"));
            let whole = if steam { folders.last() } else { folders.first() };
            if let Some(found) = whole.and_then(|d| hex_store::mods::anticheat_in(d, &|| false)) {
                return Some(found.to_string());
            }
            let names = folders.into_iter().flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten().take(2000));
            let mut names = names.map(|e| e.file_name().to_string_lossy().into_owned());
            names.find(|n| is_guard(n))
        })
    }

    struct Game {
        at: Front,
        name: String,
        image: Option<std::path::PathBuf>,
    }

    fn wait_for_game(log: &mut Log) -> Option<Game> {
        let (end, mut since): (Instant, Option<(HWND, Instant)>) = (Instant::now() + PATIENCE, None);
        while Instant::now() < end {
            std::thread::sleep(LOOK * 5);
            let Some(f) = front().filter(|f| f.fills) else {
                since = None;
                continue;
            };
            let from = since.filter(|(w, _)| *w == f.window).map_or_else(Instant::now, |(_, t)| t);
            since = Some((f.window, from));
            if from.elapsed() < STAYS {
                continue;
            }
            let info = Platform::shared().client_windows().procs().into_iter().map(|p| p.info).find(|p| p.pid == f.pid);
            match info {
                Some(i) if !is_no_game(&i.name) => return Some(Game { at: f, name: i.name, image: i.image }),
                _ => since = None,
            }
        }
        log.say("Игра на весь экран так и не появилась. Проба окончена.");
        None
    }

    struct Watch<'a> {
        log: &'a mut Log,
        game: Game,
        reader: Option<Box<dyn FrameReader>>,
        last: Front,
        checked: Instant,
        /// Moments of frames since the last [`Watch::stretch`] began, by picture.
        frames: Vec<((FrameApi, u64), u64)>,
    }

    enum End {
        Guard(String),
        Gone,
    }

    impl Watch<'_> {
        fn take(&mut self) {
            let Some(r) = &mut self.reader else { return };
            let pid = self.game.at.pid;
            self.frames.extend(r.take().into_iter().filter_map(|e| match e {
                FrameEvent::Shown { at, pid: p, api, chain } if p == pid => Some(((api, chain), at)),
                _ => None,
            }));
        }

        /// Looks for that long; the counter, when there is one, tells the frames of the last second.
        fn stretch(&mut self, long: Duration, mut counter: Option<&mut Counter>) -> std::result::Result<(), End> {
            self.take();
            self.frames.clear();
            let (from, mut second, mut before) = (Instant::now(), Instant::now(), 0);
            while from.elapsed() < long {
                pump();
                std::thread::sleep(LOOK);
                self.take();
                self.look(counter.as_deref())?;
                if second.elapsed() >= Duration::from_secs(1) {
                    let shown = main_picture(self.frames.iter().copied()).len();
                    let text = if self.reader.is_some() {
                        format!("{:.0} к/с", shown.saturating_sub(before) as f32 / second.elapsed().as_secs_f32())
                    } else {
                        "Hex".into()
                    };
                    (second, before) = (Instant::now(), shown);
                    if let Some(c) = counter.as_deref_mut() {
                        if let Err(e) = c.draw(&text) {
                            self.log.say(&format!("Счётчик не нарисовался: {e}"));
                        }
                    }
                }
            }
            Ok(())
        }

        fn look(&mut self, counter: Option<&Counter>) -> std::result::Result<(), End> {
            // SAFETY: only looks at two windows.
            let (there, small) = unsafe { (IsWindow(Some(self.game.at.window)).as_bool(), IsIconic(self.game.at.window).as_bool()) };
            if !there {
                return Err(End::Gone);
            }
            if self.checked.elapsed() >= Duration::from_secs(2) {
                self.checked = Instant::now();
                if let Some(g) = guard(None) {
                    return Err(End::Guard(g));
                }
            }
            if let Some(f) = front().filter(|f| *f != self.last) {
                if counter.is_some_and(|c| c.window == f.window) {
                    self.log.say("ОШИБКА: окно счётчика забрало фокус. Так быть не должно.");
                } else if f.window != self.last.window {
                    let what = if f.window == self.game.at.window { "игра" } else { "другое окно" };
                    self.log.say(&format!("Впереди теперь {what}{}.", if small { ", игра свёрнута" } else { "" }));
                }
                if f.window == self.game.at.window && (f.fills, f.d3d) != (self.last.fills, self.last.d3d) {
                    self.log.say(&mode(&f));
                }
                self.last = f;
            }
            Ok(())
        }

        fn sum(&mut self, what: &str) {
            self.take();
            if self.reader.is_none() {
                return;
            }
            let line = match part(&main_picture(self.frames.iter().copied())) {
                Some(p) => format!(
                    "{what}: {:.1} к/с, самые медленные {:.1} к/с, неровных кадров {:.2} %, самый долгий {:.1} мс, всего кадров {}",
                    p.fps,
                    p.low,
                    p.uneven * 100.0,
                    p.longest_ms,
                    p.frames
                ),
                None => format!("{what}: кадров почти нет, считать нечего"),
            };
            self.log.say(&line);
        }

        fn play(&mut self) -> std::result::Result<(), End> {
            self.log.say("Минута без окна, чтобы игра разошлась. Играйте как обычно, лучше на одном и том же месте.");
            self.stretch(SETTLE / 2, None)?;
            if let (Some(r), true) = (&mut self.reader, self.frames.is_empty()) {
                // Vulkan and OpenGL are seen by the system core only
                let asked = r.widen();
                self.log.say(&format!("Кадров не видно, спрашиваю ядро системы: {}.", if asked.is_ok() { "можно" } else { "нельзя" }));
            }
            self.stretch(SETTLE / 2, None)?;
            for i in 1..=PAIRS {
                for with in [false, true] {
                    let mut counter = None;
                    if with {
                        // the game may have changed screens since
                        match Counter::show(self.last.screen.1) {
                            Ok(c) => counter = Some(c),
                            Err(e) => self.log.say(&format!("Окно счётчика не создалось: {e}")),
                        }
                    }
                    let name = if with { "с окном" } else { "без окна" };
                    self.stretch(CHANGE, counter.as_mut())?;
                    self.sum(&format!("{i}, {name}, первые 10 секунд"));
                    self.stretch(PART, counter.as_mut())?;
                    self.sum(&format!("{i}, {name}, минута"));
                    if let Some(c) = &counter {
                        // SAFETY: only looks at our own window.
                        let up = unsafe { IsWindowVisible(c.window).as_bool() };
                        self.log.say(&format!("Окно {}, рисовалось {} раз.", if up { "на месте" } else { "пропало" }, c.presents));
                    }
                }
            }
            Ok(())
        }
    }

    fn mode(f: &Front) -> String {
        let what = match (f.d3d, f.fills) {
            (true, _) => "монопольный полный экран: окно поверх не покажется",
            (false, true) => "окно на весь экран",
            (false, false) => "обычное окно",
        };
        format!("Режим игры: {what}.")
    }

    pub fn run() {
        // SAFETY: before any window is made.
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        let mut log = Log::new();
        log.say("Проба окна Hex поверх игры. Только для игр без защиты от читов.");
        log.say("Запустите игру и разверните её на весь экран.");
        let Some(game) = wait_for_game(&mut log) else { return };
        log.say(&format!("Игра: {}. {}", game.name, mode(&game.at)));
        if let Some(g) = guard(game.image.as_deref()) {
            log.say(&format!("Найдена защита от читов ({g}). Окно не показано, кадры не читались. Проба окончена."));
            return;
        }
        if game.image.is_none() {
            // without its folder nobody can say that there is no protection
            log.say("Windows не сказала, где лежит игра, поэтому защиту от читов не проверить. Проба окончена.");
            return;
        }
        log.say(&screen_facts(game.at.screen.0).map_or("Об экране ничего не известно.".into(), |s| format!("Экран: {s}.")));
        let frames = Platform::shared().frames();
        let reader = match frames.access() {
            FrameAccess::Given => {
                frames.open().and_then(|mut r| r.watch(&[game.at.pid]).map(|()| r)).inspect_err(|e| log.say(&format!("Кадры не читаются: {e}"))).ok()
            }
            _ => {
                log.say("Windows не разрешает этой учётной записи видеть кадры. Будет только окно, без чисел.");
                None
            }
        };
        let last = game.at;
        let mut w = Watch { log: &mut log, game, reader, last, checked: Instant::now(), frames: Vec::new() };
        let end = w.play();
        if let Some(r) = w.reader.take() {
            let e = r.finish();
            if e.lost || e.broken {
                w.log.say("Часть кадров потерялась, числам верить нельзя.");
            }
        }
        log.say(&match end {
            Ok(()) => "Готово. Можно закрывать.".to_string(),
            Err(End::Gone) => "Игра закрыта. Проба окончена.".to_string(),
            Err(End::Guard(g)) => format!("Появилась защита от читов ({g}). Окно убрано, проба окончена."),
        });
    }
}
