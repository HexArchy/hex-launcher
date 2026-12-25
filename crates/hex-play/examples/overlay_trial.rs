//! A trial, not a part of Hex: does a small window of ours over a running game cost the game anything? OVERLAY.md, step 5.
//!
//! Started by hand before a game without a protection against cheating. It waits for the game to fill the screen. First the person opens
//! the overlay twice: once the game keeps the keyboard, once Hex asks for it. Then a counter stands in a corner for a minute and is gone for
//! a minute, three times. All of it is drawn by the code Hex itself would use (`hex_play::Beside`), with made-up friends and trophies; what
//! is chosen in it does nothing. What was seen is written into a text file beside the program.
//!
//! From outside only: which window is in front and how large it is, the list of processes, what Windows says about full screen, and the
//! moments of the frames as `hex_platform::frames` tells them. No process is opened, nothing is hooked, no key is sent, and no window
//! takes a click; the keyboard is asked for once, in the second look at the overlay. As soon as a protection against cheating is seen, the window goes and the trial ends.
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
#[path = "sample/mod.rs"]
mod sample;

#[cfg(windows)]
fn main() {
    trial::run();
}

// ------------------------------------------------------------------ the trial

#[cfg(windows)]
#[allow(unsafe_code)]
mod trial {
    use super::{is_guard, is_no_game, main_picture, part, sample};
    use hex_frames::Live;
    use hex_platform::frames::{FrameAccess, FrameApi, FrameEvent, FrameReader};
    use hex_platform::surface::{Area, Artist, Keys, OverlaySurface, Part, Pixels, Seen, Sheet, Surface};
    use hex_platform::{Platform, Support};
    use hex_play::wire::{Answer, Card, Corner, Kind, Line, Page, Said, Setup, Tell, Words};
    use hex_play::Beside;
    use std::fs::File;
    use std::io::Write;
    use std::path::Path;
    use std::sync::{Arc, Mutex, MutexGuard};
    use std::time::{Duration, Instant};
    use windows::core::{Interface, BOOL};
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Dxgi::Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory2, IDXGIOutput2, IDXGIOutput6};
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
    use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindow};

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
    /// How long the person has to open and close the overlay once.
    const TRY: Duration = Duration::from_secs(150);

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

    /// The real surface, with somebody who counts.
    struct Counted {
        real: &'static dyn OverlaySurface,
        seen: Arc<Mutex<Tally>>,
    }
    #[derive(Default)]
    struct Tally {
        /// When a picture was first asked for, until it is handed over.
        asked: Option<Instant>,
        /// How long the last first picture took.
        first: Option<Duration>,
        shown: u32,
        windows: u32,
        /// What Windows refused; `Beside` only closes then.
        refused: Option<String>,
    }
    fn tally(t: &Mutex<Tally>) -> MutexGuard<'_, Tally> {
        t.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn noted<T>(t: &Mutex<Tally>, r: hex_platform::Result<T>) -> hex_platform::Result<T> {
        r.inspect_err(|e| tally(t).refused = Some(e.to_string()))
    }
    struct Shows(Box<dyn Surface>, Arc<Mutex<Tally>>);

    impl OverlaySurface for Counted {
        fn support(&self) -> Support {
            self.real.support()
        }
        fn front(&self, of: &[u32]) -> Option<Seen> {
            self.real.front(of)
        }
        fn artist(&self) -> hex_platform::Result<Box<dyn Artist>> {
            tally(&self.seen).asked = Some(Instant::now());
            noted(&self.seen, self.real.artist())
        }
        fn open(&self, area: Area, focus: bool) -> hex_platform::Result<Box<dyn Surface>> {
            let s = noted(&self.seen, self.real.open(area, focus))?;
            tally(&self.seen).windows += 1;
            Ok(Box::new(Shows(s, self.seen.clone())))
        }
        fn keys(&self, call: bool) -> hex_platform::Result<Box<dyn Keys>> {
            noted(&self.seen, self.real.keys(call))
        }
    }
    impl Surface for Shows {
        fn put(&mut self, s: &Sheet, p: &Pixels) -> hex_platform::Result<()> {
            noted(&self.1, self.0.put(s, p))
        }
        fn remove(&mut self, p: Part) {
            self.0.remove(p);
        }
        fn commit(&mut self) -> hex_platform::Result<()> {
            noted(&self.1, self.0.commit())?;
            let mut s = tally(&self.1);
            s.shown += 1;
            if let Some(t) = s.asked.take() {
                s.first = Some(t.elapsed());
            }
            Ok(())
        }
        fn clear(&mut self) -> hex_platform::Result<()> {
            self.0.clear()
        }
    }
    impl Drop for Shows {
        fn drop(&mut self) {
            tally(&self.1).windows -= 1;
        }
    }

    fn wall() -> i64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
    }

    /// The first card says what to look at, over the game itself: nobody reads a console behind it.
    fn page(focus: bool) -> Page {
        let mut p = sample::page();
        let line = |a: &str| Line { name: a.to_string(), ..Line::default() };
        // the made-up friends stay to look at, the second card is what to do
        p.cards[1] = p.cards[0].clone();
        p.cards[0] = Card {
            kind: Kind::Friends,
            title: format!("Проба, раз {} из 2", if focus { 2 } else { 1 }),
            head: "Двигается ли игра?".into(),
            note: "Откройте эту карточку".into(),
            ran: false,
            lines: vec![
                line("Походите по карточкам, друзьям и кнопкам"),
                line("Заметьте, двигается ли при этом игра"),
                line("Заметьте, не свернулась ли она и есть ли звук"),
                line("Закройте всё кнопкой «Назад»"),
                line(if focus {
                    "Дальше пойдёт счётчик в углу, просто играйте"
                } else {
                    "И откройте ещё раз: так будет второй раз"
                }),
            ],
        };
        p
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
        desk: &'a Counted,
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
        fn stretch(&mut self, long: Duration, mut counter: Option<&mut Beside>) -> std::result::Result<(), End> {
            self.take();
            self.frames.clear();
            let (from, mut second, mut before) = (Instant::now(), Instant::now(), 0);
            let mut live = None;
            while from.elapsed() < long {
                std::thread::sleep(LOOK);
                self.take();
                self.look(false)?;
                if second.elapsed() >= Duration::from_secs(1) {
                    let shown = main_picture(self.frames.iter().copied()).len();
                    let fps = shown.saturating_sub(before) as f64 / second.elapsed().as_secs_f64();
                    (second, before) = (Instant::now(), shown);
                    live = Some(Live { fps, lost: None, word: None });
                }
                if let Some(c) = counter.as_deref_mut() {
                    c.step(Instant::now(), live, &mut |_| {});
                }
            }
            Ok(())
        }

        /// `ours`: our own window may be in front.
        fn look(&mut self, ours: bool) -> std::result::Result<(), End> {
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
                if f.pid == std::process::id() {
                    self.log.say(if ours {
                        "Впереди теперь окно Hex."
                    } else {
                        "ОШИБКА: окно Hex забрало фокус. Так быть не должно."
                    });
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

        /// The person opens the overlay once and closes it again.
        fn open_once(&mut self, focus: bool) -> std::result::Result<(), End> {
            let pads = Platform::shared().pads();
            let mut b = Beside::new(self.desk, pads, wall);
            b.tell(Tell::Setup(Box::new(Setup { focus, ..sample::setup() })));
            b.tell(Tell::Page(page(focus)));
            b.of(&[self.game.at.pid]);
            self.log.say(&format!(
                "Откройте окно Hex: держите полсекунды две кнопки меню на геймпаде или нажмите Ctrl+Shift+H. {}",
                if focus {
                    "Раз второй: Hex просит клавиатуру себе."
                } else {
                    "Раз первый: клавиатура остаётся у игры."
                }
            ));
            tally(&self.desk.seen).shown = 0;
            let before = sample::memory();
            let (from, mut was_open, mut looked) = (Instant::now(), None::<Instant>, Instant::now());
            while from.elapsed() < TRY {
                if !b.sleep(Some(LOOK)) {
                    std::thread::sleep(LOOK);
                }
                let (log, mut asked) = (&mut *self.log, None);
                b.step(Instant::now(), None, &mut |s| {
                    if !matches!(s, Said::Opened | Said::Soon) {
                        log.say(&format!("Выбрано: {s:?} (в пробе ничего не делает)."));
                    }
                    asked = match s {
                        Said::Join { who } | Said::Invite { who } => Some(who),
                        _ => None,
                    };
                });
                if let Some(who) = asked {
                    b.tell(Tell::Answer(Answer { who, head: "Это проба".into(), note: "Никого не позвали".into(), write: false }));
                }
                if let Some(why) = tally(&self.desk.seen).refused.take() {
                    self.log.say(&format!("Windows отказала: {why}"));
                }
                match (was_open, b.is_open()) {
                    (None, true) => {
                        was_open = Some(Instant::now());
                        let first = tally(&self.desk.seen).first.unwrap_or_default();
                        self.log.say(&format!("Окно открыто за {} мс, память {} МБ (до этого {before}).", first.as_millis(), sample::memory()));
                    }
                    (Some(t), false) => {
                        let shown = tally(&self.desk.seen).shown;
                        let left = tally(&self.desk.seen).windows;
                        let secs = t.elapsed().as_secs_f32();
                        self.log.say(&format!("Окно закрыто через {secs:.0} с, рисовалось {shown} раз, осталось окон {left}, память {} МБ.", sample::memory()));
                        let shut = Instant::now();
                        while shut.elapsed() < Duration::from_secs(3) {
                            std::thread::sleep(LOOK);
                            self.look(false)?;
                        }
                        return Ok(());
                    }
                    _ => {}
                }
                if looked.elapsed() >= LOOK {
                    looked = Instant::now();
                    self.take();
                    self.frames.clear();
                    self.look(focus && b.is_open())?;
                }
            }
            self.log.say(if was_open.is_some() {
                "Окно не закрыли за две с половиной минуты, убираю сам."
            } else {
                "Окно не открылось: ни кнопки, ни клавиши не сработали, или игра занимает экран одна."
            });
            Ok(())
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
            for focus in [false, true] {
                self.open_once(focus)?;
            }
            self.log.say("Теперь счётчик: играйте, он появится и исчезнет сам, трижды.");
            for i in 1..=PAIRS {
                for with in [false, true] {
                    let mut counter = None;
                    if with {
                        tally(&self.desk.seen).shown = 0;
                        let words = if self.reader.is_some() { sample::setup().words } else { Words { fps: "Hex".into(), ..Words::default() } };
                        let mut b = Beside::new(self.desk, Platform::shared().pads(), wall);
                        b.tell(Tell::Setup(Box::new(Setup { counter: Some(Corner::TopLeft), words, ..Setup::default() })));
                        b.of(&[self.game.at.pid]);
                        counter = Some(b);
                    }
                    let name = if with { "с окном" } else { "без окна" };
                    self.stretch(CHANGE, counter.as_mut())?;
                    self.sum(&format!("{i}, {name}, первые 10 секунд"));
                    self.stretch(PART, counter.as_mut())?;
                    self.sum(&format!("{i}, {name}, минута"));
                    if with {
                        let s = tally(&self.desk.seen);
                        let line = format!(
                            "Окно {}, рисовалось {} раз, память {} МБ.",
                            if s.windows == 1 { "на месте" } else { "пропало" },
                            s.shown,
                            sample::memory()
                        );
                        drop(s);
                        self.log.say(&line);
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
        let desk = Counted { real: Platform::shared().overlay(), seen: Arc::default() };
        let mut w = Watch { log: &mut log, game, reader, last, desk: &desk, checked: Instant::now(), frames: Vec::new() };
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
