//! The window: frame clock, input, monitors and scaling. Messages are only collected in the window procedure and handled between two
//! frames, so nothing here can be entered twice.

use super::audio::Player;
use super::gfx::{client, Gfx};
use super::names::{self, Seen, Shared};
use super::pad::Pad;
use super::system;
use crate::cli::Update;
use crate::host::{Outcome, Why};
use crate::preview::{Clock, Pretend, Script};
use crate::scene::{H, W};
use crate::show::{Effect, Key, Look, Screen, Show};
use crate::text::{t, Lang, T};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use windows::core::{w, Result, BOOL, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromRect, ValidateRect, HBRUSH, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use windows::Win32::UI::Accessibility::HIGHCONTRASTW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::*;

pub const CLASS: PCWSTR = w!("HexLauncherSetup");
/// The NSIS installer looks for this class to know that the picture of the update stands (installer/hooks.nsh).
pub const UPDATE_CLASS: PCWSTR = w!("HexLauncherUpdateView");

enum Ev {
    Key(u16, bool),
    Move(i32, i32),
    Out,
    Down(i32, i32),
    Up,
    Close,
    Size,
    Dpi,
    Paint,
    Settings,
    Front(bool),
    Press(usize),
}

thread_local! {
    static EVENTS: RefCell<Vec<Ev>> = const { RefCell::new(Vec::new()) };
    static SEEN: Shared = Arc::default();
}

fn push(e: Ev) {
    EVENTS.with(|q| q.borrow_mut().push(e));
}

extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let at = || (i32::from(l.0 as i16), i32::from((l.0 >> 16) as i16));
    match m {
        WM_KEYDOWN | WM_SYSKEYDOWN if m == WM_KEYDOWN || w.0 as u16 == VK_F10.0 => push(Ev::Key(w.0 as u16, l.0 & (1 << 30) != 0)),
        WM_MOUSEMOVE => push(Ev::Move(at().0, at().1)),
        WM_MOUSELEAVE => push(Ev::Out),
        WM_LBUTTONDOWN => push(Ev::Down(at().0, at().1)),
        WM_LBUTTONUP => push(Ev::Up),
        WM_CLOSE => push(Ev::Close),
        // Windows is shutting down: the installer it runs is not ours to stop, the picture is
        WM_QUERYENDSESSION => return LRESULT(1),
        WM_SIZE => push(Ev::Size),
        WM_DPICHANGED | WM_DISPLAYCHANGE => push(Ev::Dpi),
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => push(Ev::Settings),
        WM_ACTIVATE => push(Ev::Front(w.0 as u32 & 0xffff != WA_INACTIVE)),
        WM_ERASEBKGND => return LRESULT(1),
        names::PRESS => push(Ev::Press(w.0)),
        WM_PAINT => {
            // SAFETY: the window of this message.
            unsafe {
                let _ = ValidateRect(Some(h), None);
            }
            push(Ev::Paint);
        }
        WM_GETOBJECT if l.0 as i32 == -25 => return SEEN.with(|s| names::answer(h, w, l, s)),
        // SAFETY: the arguments of this message, unchanged.
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}

pub fn language() -> Lang {
    // SAFETY: no pointers.
    Lang::from_langid(unsafe { GetUserDefaultUILanguage() }).unwrap_or_default()
}

/// "Show animations" is off; high contrast is on.
fn settings() -> (bool, bool) {
    let mut moving = BOOL(1);
    let mut c = HIGHCONTRASTW { cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    // SAFETY: both structures are live locals of the size the calls expect.
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut moving).cast()), Default::default());
        let _ = SystemParametersInfoW(SPI_GETHIGHCONTRAST, c.cbSize, Some((&raw mut c).cast()), Default::default());
    }
    (!moving.as_bool(), c.dwFlags.0 & 1 != 0)
}

fn work_area(m: HMONITOR) -> (RECT, f32) {
    let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let (mut x, mut y) = (96, 96);
    // SAFETY: live locals.
    unsafe {
        let _ = GetMonitorInfoW(m, &mut i);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    (i.rcWork, x as f32 / 96.0)
}

/// 16:9 in the middle of the work area, 1280 x 720 at 100 %, never more than nine tenths of the screen.
fn fit(work: RECT, scale: f32, width: f32) -> (i32, i32, i32, i32) {
    let (ww, wh) = ((work.right - work.left) as f32, (work.bottom - work.top) as f32);
    let k = (width * scale).min(ww * 0.9).min(wh * 0.9 * W / H) / W;
    let (w, h) = ((W * k).round() as i32, (H * k).round() as i32);
    (work.left + (ww as i32 - w) / 2, work.top + (wh as i32 - h) / 2, w, h)
}

pub enum Start {
    Real,
    Preview(Option<PathBuf>),
    Update(Update),
}

struct App {
    hwnd: HWND,
    show: Show,
    gfx: Option<Gfx>,
    faults: u32,
    sound: Option<Player>,
    set: usize,
    pad: Pad,
    front: bool,
    drag: Option<POINT>,
    /// The user closed the window, the work goes on.
    hidden: bool,
    dirty: bool,
    preview: bool,
    lang: Lang,
    version: String,
    seen: Shared,
    slow: f32,
    quit: Option<i32>,
}

/// Milliseconds of the last frame since the first look at the clock, plus one; 0 before the first frame.
static BEAT: AtomicU64 = AtomicU64::new(0);

fn clock() -> u64 {
    static BEGAN: OnceLock<Instant> = OnceLock::new();
    BEGAN.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

/// The installer waits for this window to go and shows its own when it is gone, so a window that hangs must not stay.
fn watch() {
    clock();
    std::thread::spawn(|| loop {
        std::thread::sleep(Duration::from_millis(500));
        let (now, beat) = (clock(), BEAT.load(Ordering::Relaxed));
        if crate::follow::hangs((beat > 0).then(|| now.saturating_sub(beat) as f32 / 1000.0), now as f32 / 1000.0) {
            system::log("the picture of the update hangs: ending it");
            // SAFETY: our own process. Not `exit`: that waits for locks the hanging thread may hold.
            unsafe {
                let _ = TerminateProcess(GetCurrentProcess(), 4);
            }
        }
    });
}

/// Opens the window and stays until it is closed. An error means that no picture is possible here at all.
pub fn run(start: Start, lang: Lang) -> Result<i32> {
    let version = env!("CARGO_PKG_VERSION").to_string();
    let (calm, contrast) = settings();
    let update = matches!(start, Start::Update(_));
    if update {
        watch();
    }
    let preview = matches!(start, Start::Preview(_));
    let look = Look { lang, calm, contrast, preview };
    // SAFETY: window calls with live arguments on the thread that owns the window.
    let hwnd = unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let module = GetModuleHandleW(None)?;
        let class = if update { UPDATE_CLASS } else { CLASS };
        let icon = LoadImageW(Some(module.into()), PCWSTR(std::ptr::without_provenance(1)), IMAGE_ICON, 0, 0, LR_DEFAULTSIZE | LR_SHARED)
            .map(|i| HICON(i.0))
            .unwrap_or_default();
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proc),
            hInstance: module.into(),
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: icon,
            hIconSm: icon,
            hbrBackground: HBRUSH::default(),
            ..Default::default()
        });
        let (x, y, w, h) = match &start {
            // over the window Hex had, if that place still exists
            Start::Update(u) if u.place().is_some() => {
                let [x, y, w, h] = u.place().unwrap_or_default();
                let r = RECT { left: x, top: y, right: x + w, bottom: y + h };
                let (work, scale) = work_area(MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST));
                let inside = r.left < work.right && r.right > work.left && r.top < work.bottom && r.bottom > work.top;
                if inside {
                    (x, y, w, h)
                } else {
                    fit(work, scale, 960.0)
                }
            }
            _ => {
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                let (work, scale) = work_area(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST));
                fit(work, scale, if update { 960.0 } else { W })
            }
        };
        let h = CreateWindowExW(
            WS_EX_APPWINDOW,
            class,
            w!("Hex Launcher"),
            WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(module.into()),
            None,
        )?;
        // corners and a dark frame where Windows knows them
        let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, std::ptr::from_ref(&DWMWCP_ROUND).cast(), 4);
        let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, std::ptr::from_ref(&BOOL(1)).cast(), 4);
        h
    };
    let (mut show, sound) = match start {
        Start::Real => {
            let mut host = system::Real::new();
            host.window = hwnd.0 as isize;
            (Show::new(Box::new(host), &version, look), Some(Player::new(None)))
        }
        Start::Preview(folder) => (Show::new(Box::new(Pretend::default()), &version, look), Some(Player::new(folder))),
        Start::Update(u) => {
            let v = if u.version.is_empty() { version.clone() } else { u.version.clone() };
            (
                Show::update(
                    Box::new(crate::preview::Nothing),
                    {
                        let eyes = system::RealEyes::new(&u);
                        Box::new(crate::follow::Follow::new(u, eyes))
                    },
                    &v,
                    look,
                ),
                None,
            )
        }
    };
    let mut gfx = Gfx::for_window(hwnd, false)?;
    gfx.resize(client(hwnd))?;
    show.step(0.001);
    gfx.draw(&show.scene(), calm)?;
    gfx.present()?;
    let seen = SEEN.with(Clone::clone);
    let mut app = App {
        hwnd,
        show,
        gfx: Some(gfx),
        faults: 0,
        sound,
        set: 0,
        pad: Pad::default(),
        front: true,
        drag: None,
        hidden: false,
        dirty: true,
        preview,
        lang,
        version,
        seen,
        slow: 0.0,
        quit: None,
    };
    // SAFETY: our own window.
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
    app.pad.forget();
    let code = app.live();
    // SAFETY: our own window.
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
    Ok(code)
}

impl App {
    fn live(&mut self) -> i32 {
        let mut last = Instant::now();
        loop {
            BEAT.store(clock(), Ordering::Relaxed);
            // SAFETY: a live message structure.
            unsafe {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            for e in EVENTS.with(|q| std::mem::take(&mut *q.borrow_mut())) {
                self.event(e);
            }
            if self.front && !self.hidden {
                if let Some(k) = self.pad.poll() {
                    self.show.key(k);
                    self.dirty = true;
                }
            }
            let now = Instant::now();
            self.show.step((now - last).as_secs_f32());
            last = now;
            for e in self.show.effects() {
                self.effect(e);
            }
            if let Some(c) = self.quit {
                return c;
            }
            self.tell();
            if self.hidden {
                match self.show.screen() {
                    // done, and nobody is looking: nothing more to say
                    Screen::Finish => return 0,
                    Screen::Working | Screen::Leave => {}
                    // it needs the user after all
                    _ => {
                        self.hidden = false;
                        // SAFETY: our own window.
                        unsafe {
                            let _ = ShowWindow(self.hwnd, SW_SHOW);
                        }
                    }
                }
            }
            // SAFETY: our own window.
            let away = self.hidden || unsafe { IsIconic(self.hwnd) }.as_bool();
            if away || (self.show.resting() && !self.dirty) {
                // SAFETY: no handles, only messages are waited for.
                unsafe {
                    MsgWaitForMultipleObjects(None, false, 40, QS_ALLINPUT);
                }
            } else {
                self.dirty = false;
                self.draw();
            }
        }
    }

    fn draw(&mut self) {
        let began = Instant::now();
        let calm = self.show.look().calm;
        let scene = self.show.scene();
        let r = match &mut self.gfx {
            Some(g) => g.resize(client(self.hwnd)).and_then(|()| g.draw(&scene, calm)).and_then(|()| g.present()),
            None => Err(windows::core::Error::empty()),
        };
        match r {
            Ok(true) => {
                let took = began.elapsed().as_secs_f32();
                self.slow = self.slow * 0.95 + took * 0.05;
                // a computer that cannot move this smoothly gets the calm version instead of a stuttering one
                if self.slow > 0.070 && !calm {
                    system::log("the picture is slow here, switching to the calm one");
                    let c = self.show.look().contrast;
                    self.show.restyle(true, c);
                    self.slow = 0.0;
                }
            }
            Ok(false) => std::thread::sleep(Duration::from_millis(30)),
            Err(e) => {
                // the driver was updated or fell over: start again, with the processor if it happens twice
                self.faults += 1;
                system::log(&format!("picture lost ({e}), try {}", self.faults));
                self.gfx = None;
                std::thread::sleep(Duration::from_millis(60 * u64::from(self.faults.min(20))));
                self.gfx = Gfx::for_window(self.hwnd, self.faults > 1).ok();
                self.dirty = true;
            }
        }
    }

    fn scale(&self) -> (f32, (f32, f32)) {
        let (w, h) = client(self.hwnd);
        let k = (w as f32 / W).min(h as f32 / H);
        (k, ((w as f32 - W * k) / 2.0, (h as f32 - H * k) / 2.0))
    }

    fn point(&mut self, x: i32, y: i32) {
        let (k, o) = self.scale();
        if k > 0.0 {
            self.show.pointer((x as f32 - o.0) / k, (y as f32 - o.1) / k);
        }
    }

    fn event(&mut self, e: Ev) {
        self.dirty = true;
        match e {
            Ev::Key(k, again) => self.typed(k, again),
            Ev::Move(x, y) => {
                if let Some(from) = self.drag {
                    let mut p = POINT::default();
                    // SAFETY: our own window; `p` is a live local.
                    unsafe {
                        let _ = GetCursorPos(&mut p);
                        let _ = SetWindowPos(self.hwnd, None, p.x - from.x, p.y - from.y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                    }
                    return;
                }
                let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
                // SAFETY: a live structure.
                unsafe {
                    let _ = TrackMouseEvent(&mut t);
                }
                self.point(x, y);
            }
            Ev::Out => self.show.pointer(-1.0, -1.0),
            Ev::Down(x, y) => {
                self.point(x, y);
                self.show.down();
                let (k, o) = self.scale();
                let (sx, sy) = ((x as f32 - o.0) / k, (y as f32 - o.1) / k);
                if !self.show.widgets().iter().any(|w| w.at.contains(sx, sy)) {
                    self.drag = Some(POINT { x, y });
                }
                // SAFETY: our own window.
                unsafe {
                    SetCapture(self.hwnd);
                }
            }
            Ev::Up => {
                self.drag = None;
                // SAFETY: no pointers.
                unsafe {
                    let _ = ReleaseCapture();
                }
                self.show.up();
            }
            Ev::Close => self.show.close(),
            Ev::Size | Ev::Paint => {}
            Ev::Dpi => {
                let mut r = RECT::default();
                // SAFETY: our own window, a live local.
                unsafe {
                    let _ = GetWindowRect(self.hwnd, &mut r);
                    let (work, scale) = work_area(MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST));
                    let (x, y, w, h) = fit(work, scale, W);
                    if self.show.screen() != Screen::Updating && (w != r.right - r.left || h != r.bottom - r.top) {
                        let _ = SetWindowPos(self.hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
                    }
                }
            }
            Ev::Settings => {
                let (calm, contrast) = settings();
                let was = self.show.look();
                if (calm, contrast) != (was.calm, was.contrast) {
                    self.show.restyle(calm, contrast);
                }
            }
            Ev::Front(f) => {
                self.front = f;
                if f {
                    self.pad.forget();
                }
            }
            Ev::Press(n) => {
                if let Some(id) = names::pressed(&self.seen, n) {
                    self.show.invoke(id);
                }
            }
        }
    }

    fn typed(&mut self, k: u16, again: bool) {
        // SAFETY: no pointers.
        let shift = unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0;
        let key = match VIRTUAL_KEY(k) {
            VK_LEFT => Key::Left,
            VK_RIGHT => Key::Right,
            VK_UP => Key::Up,
            VK_DOWN => Key::Down,
            VK_TAB => Key::Tab(shift),
            VK_RETURN | VK_SPACE if !again => Key::Accept,
            VK_ESCAPE if !again => Key::Back,
            _ if self.preview && !again => return self.jump(k),
            _ => return,
        };
        self.show.key(key);
    }

    /// Keys of the preview.
    fn jump(&mut self, k: u16) {
        let fail = |s: &mut Show, to| s.jump(to, None);
        if self.show.screen() == Screen::Updating {
            self.renew(None);
        }
        match k as u8 {
            b'1' => self.show.jump(Screen::Opening, None),
            b'2' => self.show.jump(Screen::Ready, None),
            b'3' => self.show.jump(Screen::Options, None),
            b'4' => self.show.jump(Screen::Working, None),
            b'5' => self.show.jump(Screen::Finish, None),
            b'6' => fail(&mut self.show, Screen::Denied),
            b'7' => fail(&mut self.show, Screen::NoSpace),
            b'8' => fail(&mut self.show, Screen::NoNetwork),
            b'9' => self.show.jump(Screen::Failed, Some(Why::Locked)),
            b'0' => fail(&mut self.show, Screen::Damaged),
            b'E' => self.renew(Some("0.4.8")),
            b'U' => {
                let look = self.show.look();
                let job = Script { clock: Clock::Real(Instant::now()), ends: Outcome::Done { webview: true } };
                self.show = Show::update(Box::new(Pretend::default()), Box::new(job), &self.version, look);
            }
            b'L' => {
                let at = Lang::ALL.iter().position(|l| *l == self.lang).unwrap_or(0);
                self.lang = Lang::ALL[(at + 1) % Lang::ALL.len()];
                self.renew(None);
            }
            b'C' => {
                let l = self.show.look();
                self.show.restyle(!l.calm, l.contrast);
            }
            b'V' => {
                if let Some(s) = &self.sound {
                    self.set = (self.set + 1) % (s.sets + 1);
                    s.set(self.set);
                    s.play(crate::show::Sound::Press);
                }
            }
            _ => {}
        }
    }

    /// The preview from its first screen, as if this version of Hex was installed.
    fn renew(&mut self, installed: Option<&str>) {
        let look = Look { lang: self.lang, ..self.show.look() };
        self.show = Show::new(Box::new(Pretend { installed: installed.map(Into::into), ..Default::default() }), &self.version, look);
        let _ = self.show.effects();
        self.show.jump(Screen::Ready, None);
    }

    fn effect(&mut self, e: Effect) {
        match e {
            Effect::Sound(s) => {
                if let Some(p) = &self.sound {
                    p.play(s);
                }
            }
            Effect::Mute(m) => {
                if let Some(p) = &self.sound {
                    p.mute(m);
                }
            }
            Effect::Fade => {
                if let Some(p) = &self.sound {
                    p.fade();
                }
            }
            Effect::PickFolder => {
                let picked = pick(self.hwnd, &self.show.dir(), self.lang);
                if let Some(d) = picked {
                    self.show.folder(d);
                }
                EVENTS.with(|q| q.borrow_mut().clear());
                self.pad.forget();
            }
            Effect::StartHex if self.preview => {}
            Effect::StartHex => system::start_hex(&system::hex_dir(), self.show.muted()),
            Effect::ShowLog if self.preview => {}
            Effect::ShowLog => {
                let notepad = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from).join("notepad.exe");
                let _ = std::process::Command::new(notepad).arg(system::log_path()).spawn();
            }
            Effect::Download if self.preview => {}
            Effect::Download => system::open_downloads(),
            Effect::Hide if self.preview => self.quit = Some(0),
            Effect::Hide => {
                self.hidden = true;
                if let Some(p) = &self.sound {
                    p.mute(true);
                }
                // SAFETY: our own window.
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
            }
            Effect::Say(s) => {
                self.seen.lock().unwrap().text = s;
                self.tell();
                names::said(self.hwnd, &self.seen);
            }
            Effect::Quit(_) if self.preview && self.show.screen() == Screen::Updating => self.renew(None),
            Effect::Quit(c) => self.quit = Some(c),
        }
    }

    /// Keeps what a screen reader sees up to date.
    fn tell(&mut self) {
        let widgets = self.show.widgets();
        let focus = self.show.focused().and_then(|f| widgets.iter().position(|w| w.id == f.id)).unwrap_or(0);
        let (scale, origin) = self.scale();
        let mut s = self.seen.lock().unwrap();
        let moved = s.widgets.get(s.focus).map(|w| w.id) != widgets.get(focus).map(|w| w.id);
        let text = std::mem::take(&mut s.text);
        *s = Seen { text, widgets, focus, scale, origin };
        drop(s);
        if moved {
            names::focused(self.hwnd, &self.seen);
        }
    }
}

/// Windows' own window for picking a folder. Hex always gets a folder of its own inside.
fn pick(owner: HWND, now: &std::path::Path, lang: Lang) -> Option<PathBuf> {
    // SAFETY: COM calls on live objects; the name is copied and freed.
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetOptions(d.GetOptions().ok()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        let _ = d.SetTitle(&HSTRING::from(t(lang, T::pick_folder)));
        if let Some(p) = now.ancestors().skip(1).find(|p| p.is_dir()) {
            if let Ok(i) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(p), None) {
                let _ = d.SetFolder(&i);
            }
        }
        d.Show(Some(owner)).ok()?;
        let name = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = PathBuf::from(name.to_string().ok()?);
        CoTaskMemFree(Some(name.0.cast()));
        Some(own_folder(path))
    }
}

fn own_folder(p: PathBuf) -> PathBuf {
    if p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("Hex Launcher")) {
        p
    } else {
        p.join("Hex Launcher")
    }
}

/// Another setup is open: show that one instead.
pub fn other() -> bool {
    // SAFETY: window calls with static names.
    unsafe {
        let Ok(h) = FindWindowW(CLASS, None) else { return false };
        if IsWindowVisible(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
            let _ = SetForegroundWindow(h);
        }
        true
    }
}

/// The picture of an update stands.
pub fn update_picture() -> bool {
    // SAFETY: a static name.
    unsafe { FindWindowW(UPDATE_CLASS, None) }.is_ok()
}

/// The installer has something to say (a file it cannot write): its message must not be hidden by the picture.
pub fn stay_behind(message: HWND, installer: HWND) {
    // SAFETY: calls that take any handle value; only our own window is moved, and only in the order of windows.
    unsafe {
        if message == installer || !IsWindowVisible(message).as_bool() {
            return;
        }
        if let Ok(own) = FindWindowW(UPDATE_CLASS, None) {
            let _ = SetWindowPos(own, Some(message), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

/// Is a window of Hex itself on the screen again? Only names are read, no process is opened.
pub fn hex_is_back() -> bool {
    struct Find {
        pids: Vec<u32>,
        found: bool,
    }
    extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        // SAFETY: `l` is the live `Find` of the call below, which returns before it goes.
        unsafe {
            let f = &mut *(l.0 as *mut Find);
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            let mut r = RECT::default();
            if f.pids.contains(&pid) && IsWindowVisible(h).as_bool() && GetWindowRect(h, &mut r).is_ok() && r.right - r.left > 200 {
                f.found = true;
            }
            BOOL(i32::from(!f.found))
        }
    }
    let mut f = Find { pids: system::pids(), found: false };
    if f.pids.is_empty() {
        return false;
    }
    // SAFETY: `f` outlives the call.
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&raw mut f as isize));
    }
    f.found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_fits_every_screen() {
        let r = |w, h| RECT { left: 100, top: 0, right: 100 + w, bottom: h };
        assert_eq!(fit(r(1920, 1040), 1.0, W), (420, 160, 1280, 720));
        assert_eq!(fit(r(3840, 2080), 2.0, W), (740, 320, 2560, 1440));
        // a small laptop at 150 %: nine tenths of the height
        let (_, _, w, h) = fit(r(1366, 728), 1.5, W);
        assert!(h <= 656 && (w as f32 / h as f32 - 16.0 / 9.0).abs() < 0.01);
    }

    #[test]
    fn hex_gets_a_folder_of_its_own() {
        assert_eq!(own_folder(r"D:\Games".into()), PathBuf::from(r"D:\Games\Hex Launcher"));
        assert_eq!(own_folder(r"D:\hex launcher".into()), PathBuf::from(r"D:\hex launcher"));
        assert_eq!(own_folder(r"D:\".into()), PathBuf::from(r"D:\Hex Launcher"));
    }
}
