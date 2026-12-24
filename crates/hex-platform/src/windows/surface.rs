//! The picture over a game on Windows: a topmost window without a frame that passes every click on, filled through DirectComposition, so
//! that Windows can keep the game on its own path to the screen where the graphics card allows it. Drawn by Direct2D into plain memory and
//! handed over by a software device (WARP): the graphics card has the game to draw.
#![allow(unsafe_code)]

use crate::caps::Support;
use crate::error::{PlatformError, Result};
use crate::surface::{Area, Artist, Color, Item, Key, Keys, OverlaySurface, Pixels, Rect, Scene, Seen, Side, Surface};
use std::marker::PhantomData;
use windows::core::{w, Interface, HSTRING};
use windows::Win32::Foundation::{HMODULE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_F};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Brush, ID2D1DeviceContext5, ID2D1Factory, ID2D1RenderTarget, ID2D1SolidColorBrush, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
    D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectComposition::{DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout, DWRITE_FACTORY_TYPE_ISOLATED, DWRITE_FONT_FEATURE,
    DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS,
    DWRITE_TEXT_RANGE, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIFactory2, IDXGISwapChain1, DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmap, IWICImagingFactory, WICBitmapCacheOnLoad, WICBitmapLockRead,
};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
use windows::Win32::UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_UP,
};
use windows::Win32::UI::Shell::{SHCreateMemStream, SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetForegroundWindow, GetWindowThreadProcessId, IsWindow, PeekMessageW, RegisterClassW,
    SetForegroundWindow, ShowWindow, TranslateMessage, HTTRANSPARENT, MA_NOACTIVATE, MSG, PM_REMOVE, SW_SHOWNOACTIVATE, WINDOW_EX_STYLE, WM_HOTKEY,
    WM_MOUSEACTIVATE, WM_NCHITTEST, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    WS_POPUP,
};

fn failed(what: &'static str) -> impl Fn(windows::core::Error) -> PlatformError {
    move |e| PlatformError::Other(format!("{what}: {e}"))
}

pub struct WinOverlay;

impl OverlaySurface for WinOverlay {
    fn support(&self) -> Support {
        Support::Full
    }

    fn front(&self, of: &[u32]) -> Option<Seen> {
        // SAFETY: only looks; a window that is gone meanwhile gives zeros or an error.
        unsafe {
            let window = GetForegroundWindow();
            let mut pid = 0;
            GetWindowThreadProcessId(window, Some(&mut pid));
            if pid == 0 || !of.contains(&pid) {
                return None;
            }
            // the numbers of a screen are its real pixels only for a thread that says it can handle them
            let before = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let known = GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut info).as_bool();
            SetThreadDpiAwarenessContext(before);
            let RECT { left, top, right, bottom } = info.rcMonitor;
            let screen = Area { left, top, width: u32::try_from(right - left).ok()?, height: u32::try_from(bottom - top).ok()? };
            let exclusive = SHQueryUserNotificationState().is_ok_and(|q| q == QUNS_RUNNING_D3D_FULL_SCREEN);
            known.then_some(Seen { pid, screen, exclusive })
        }
    }

    fn artist(&self) -> Result<Box<dyn Artist>> {
        Ok(Box::new(Pen::new().map_err(failed("overlay drawing"))?))
    }

    fn open(&self, area: Area, focus: bool) -> Result<Box<dyn Surface>> {
        Ok(Box::new(Window::new(area, focus).map_err(failed("overlay window"))?))
    }

    fn keys(&self, call: bool) -> Result<Box<dyn Keys>> {
        Ok(Box::new(HotKeys::new(call)))
    }
}

// ---- drawing

/// COM for this thread as long as something of it is used.
struct Com(bool, PhantomData<*const ()>);
impl Com {
    fn new() -> Com {
        // SAFETY: balanced in `drop` when it succeeded; a thread that has another kind of COM already works as well.
        Com(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok(), PhantomData)
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: the pair of the call in `new`, on the same thread (`Com` cannot be sent).
            unsafe { CoUninitialize() }
        }
    }
}

struct Pen {
    d2d: ID2D1Factory,
    write: IDWriteFactory,
    wic: IWICImagingFactory,
    /// The memory of the last picture and what draws into it, kept for the next one of the same size.
    paper: Option<Paper>,
    // last: goes after everything that needs it
    _com: Com,
}

struct Paper {
    size: (u32, u32),
    bitmap: IWICBitmap,
    target: ID2D1RenderTarget,
}

fn rect(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F { left: r.x, top: r.y, right: r.x + r.w, bottom: r.y + r.h }
}

fn color([r, g, b, a]: Color) -> D2D1_COLOR_F {
    let f = |v: u8| f32::from(v) / 255.0;
    D2D1_COLOR_F { r: f(r), g: f(g), b: f(b), a: f(a) }
}

impl Pen {
    fn new() -> windows::core::Result<Pen> {
        let com = Com::new();
        // SAFETY: plain factory calls; COM is there for this thread as long as the value lives.
        unsafe {
            Ok(Pen {
                d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                write: DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)?,
                wic: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?,
                paper: None,
                _com: com,
            })
        }
    }

    fn paper(&mut self, size: (u32, u32)) -> windows::core::Result<(IWICBitmap, ID2D1RenderTarget)> {
        if self.paper.as_ref().is_none_or(|p| p.size != size) {
            self.paper = None;
            // SAFETY: the target keeps the bitmap it draws into alive.
            unsafe {
                let bitmap = self.wic.CreateBitmap(size.0, size.1, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
                let how = D2D1_RENDER_TARGET_PROPERTIES {
                    r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                    pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                };
                let target = self.d2d.CreateWicBitmapRenderTarget(&bitmap, &how)?;
                target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                self.paper = Some(Paper { size, bitmap, target });
            }
        }
        let p = self.paper.as_ref().ok_or_else(windows::core::Error::empty)?;
        Ok((p.bitmap.clone(), p.target.clone()))
    }

    /// The font of Hex's page. "Variable" came with Windows 11; before it, and for letters it lacks, Windows takes the next one.
    fn line(&self, text: &str, size: f32, bold: bool, (w, h): (f32, f32)) -> windows::core::Result<IDWriteTextLayout> {
        let weight = if bold { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL };
        let words: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: the strings live until the calls return.
        unsafe {
            let form = |name: &HSTRING| -> windows::core::Result<IDWriteTextFormat> {
                self.write.CreateTextFormat(name, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!(""))
            };
            let (mut fonts, mut at, mut there) = (None, 0, windows::core::BOOL::default());
            self.write.GetSystemFontCollection(&mut fonts, false)?;
            let new = fonts.is_some_and(|f| f.FindFamilyName(w!("Segoe UI Variable Display"), &mut at, &mut there).is_ok() && there.as_bool());
            let format = form(&HSTRING::from(if new { "Segoe UI Variable Display" } else { "Segoe UI" }))?;
            let layout = self.write.CreateTextLayout(&words, &format, w, h)?;
            layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            // figures of one width: a number that changes does not make its neighbours jump
            let same = self.write.CreateTypography()?;
            same.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 })?;
            layout.SetTypography(&same, DWRITE_TEXT_RANGE { startPosition: 0, length: words.len() as u32 })?;
            let dots = self.write.CreateEllipsisTrimmingSign(&format)?;
            layout.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &dots)?;
            Ok(layout)
        }
    }

    /// # Safety
    /// Between `BeginDraw` and `EndDraw` of `t`.
    unsafe fn item(&self, t: &ID2D1RenderTarget, item: &Item) -> windows::core::Result<()> {
        // SAFETY: every pointer is to a local that outlives its call; the objects belong to the factory of `t`.
        unsafe {
            let solid = |c: Color| -> windows::core::Result<ID2D1SolidColorBrush> { t.CreateSolidColorBrush(&color(c), None) };
            match item {
                Item::Shade { area, stops } => {
                    let stops: Vec<_> = stops.iter().map(|(at, c)| D2D1_GRADIENT_STOP { position: *at, color: color(*c) }).collect();
                    let list = t.CreateGradientStopCollection(&stops, Default::default(), Default::default())?;
                    let mut line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES::default();
                    (line.startPoint.Y, line.endPoint.Y) = (area.y, area.y + area.h);
                    let brush: ID2D1Brush = t.CreateLinearGradientBrush(&line, None, &list)?.cast()?;
                    t.FillRectangle(&rect(*area), &brush);
                }
                Item::Plate { area, round, color } => {
                    t.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(*area), radiusX: *round, radiusY: *round }, &solid(*color)?);
                }
                Item::Ring { area, round, width, color } => {
                    // the line lies inside the area
                    let i = width / 2.0;
                    let r = Rect { x: area.x + i, y: area.y + i, w: area.w - width, h: area.h - width };
                    let r = D2D1_ROUNDED_RECT { rect: rect(r), radiusX: round - i, radiusY: round - i };
                    t.DrawRoundedRectangle(&r, &solid(*color)?, *width, None);
                }
                Item::Icon { area, svg, opacity } => {
                    let text = format!(
                        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\" width=\"{0}\" height=\"{1}\" opacity=\"{opacity}\">{2}</svg>",
                        area.w,
                        area.h,
                        svg.replace("currentColor", "#fff")
                    );
                    let stream = SHCreateMemStream(Some(text.as_bytes())).ok_or_else(windows::core::Error::empty)?;
                    let c: ID2D1DeviceContext5 = t.cast()?;
                    let picture = c.CreateSvgDocument(&stream, D2D_SIZE_F { width: area.w, height: area.h })?;
                    let mut put = windows_numerics::Matrix3x2::identity();
                    (put.M31, put.M32) = (area.x, area.y);
                    c.SetTransform(&put);
                    c.DrawSvgDocument(&picture);
                    c.SetTransform(&windows_numerics::Matrix3x2::identity());
                }
                Item::Words { area, text, size, bold, side, color } => {
                    let line = self.line(text, *size, *bold, (area.w, area.h))?;
                    line.SetTextAlignment(match side {
                        Side::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                        Side::Middle => DWRITE_TEXT_ALIGNMENT_CENTER,
                        Side::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
                    })?;
                    t.DrawTextLayout(windows_numerics::Vector2 { X: area.x, Y: area.y }, &line, &solid(*color)?, D2D1_DRAW_TEXT_OPTIONS_CLIP);
                }
            }
        }
        Ok(())
    }
}

impl Artist for Pen {
    fn width(&mut self, text: &str, size: f32, bold: bool) -> f32 {
        let mut m = DWRITE_TEXT_METRICS::default();
        // SAFETY: one struct to write to.
        let known = self.line(text, size, bold, (1e6, 1e4)).and_then(|l| unsafe { l.GetMetrics(&mut m) });
        known.map_or(0.0, |()| m.widthIncludingTrailingWhitespace.ceil())
    }

    fn draw(&mut self, scene: &Scene, take: &mut dyn FnMut(&Pixels) -> Result<()>) -> Result<()> {
        let e = failed("overlay drawing");
        let (bitmap, t) = self.paper((scene.width, scene.height)).map_err(&e)?;
        // SAFETY: BeginDraw and EndDraw are a pair whatever happens between; the lock gives `size` bytes that stay until it goes.
        unsafe {
            t.BeginDraw();
            t.Clear(None);
            let drawn = scene.items.iter().try_for_each(|i| self.item(&t, i));
            let ended = t.EndDraw(None, None);
            if ended.is_err() {
                self.paper = None;
            }
            drawn.and(ended).map_err(&e)?;
            let lock = bitmap.Lock(std::ptr::null(), WICBitmapLockRead.0 as u32).map_err(&e)?;
            let (mut size, mut at) = (0, std::ptr::null_mut());
            let row = lock.GetStride().map_err(&e)?;
            lock.GetDataPointer(&mut size, &mut at).map_err(&e)?;
            if at.is_null() || u64::from(size) < u64::from(row) * u64::from(scene.height - 1) + u64::from(scene.width) * 4 {
                return Err(e(windows::core::Error::empty()));
            }
            take(&Pixels { width: scene.width, height: scene.height, row, bytes: std::slice::from_raw_parts(at, size as usize) })
        }
    }
}

// ---- showing

/// Pictures on their way to the screen, without a window yet.
struct Chain {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    chain: IDXGISwapChain1,
    size: (u32, u32),
}

impl Chain {
    fn new(size: (u32, u32)) -> windows::core::Result<Chain> {
        let (mut device, mut context) = (None, None);
        // SAFETY: plain calls with locals that outlive them; every object is owned by the returned value.
        unsafe {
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
            let (Some(device), Some(context)): (Option<ID3D11Device>, _) = (device, context) else { return Err(windows::core::Error::empty()) };
            let factory: IDXGIFactory2 = device.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: size.0,
                Height: size.1,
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
            Ok(Chain { device, context, chain, size })
        }
    }

    fn give(&self, p: Option<&Pixels>) -> windows::core::Result<()> {
        // SAFETY: the picture has the size of the buffer and `row` bytes per row, checked by whoever made it; the view goes at the end.
        unsafe {
            let buffer: ID3D11Texture2D = self.chain.GetBuffer(0)?;
            match p {
                Some(p) if (p.width, p.height) == self.size => self.context.UpdateSubresource(&buffer, 0, None, p.bytes.as_ptr().cast(), p.row, 0),
                Some(_) => return Err(windows::core::Error::empty()),
                None => {
                    let mut view = None;
                    self.device.CreateRenderTargetView(&buffer, None, Some(&mut view))?;
                    let view = view.ok_or_else(windows::core::Error::empty)?;
                    self.context.ClearRenderTargetView(&view, &[0.0; 4]);
                }
            }
            self.chain.Present(0, DXGI_PRESENT(0)).ok()
        }
    }
}

struct Window {
    window: HWND,
    chain: Chain,
    /// Who had the keyboard before.
    before: Option<HWND>,
    // the picture goes when these go
    _keep: (IDCompositionDevice, IDCompositionTarget, IDCompositionVisual),
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        // SAFETY: the system's own handling with the arguments it gave.
        _ => unsafe { DefWindowProcW(h, m, w, l) },
    }
}

/// How the window lies above the game. With the focus it may be activated, by Hex only: clicks go through it either way.
fn style(focus: bool) -> WINDOW_EX_STYLE {
    let always = WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP;
    if focus {
        always
    } else {
        always | WS_EX_NOACTIVATE
    }
}

impl Window {
    fn new(area: Area, focus: bool) -> windows::core::Result<Window> {
        let chain = Chain::new((area.width, area.height))?;
        // SAFETY: plain calls with locals that outlive them; class name and procedure are static; the window is destroyed in `drop`, or here
        // when something after it fails.
        unsafe {
            let me = GetModuleHandleW(None)?.into();
            // a second registration fails and changes nothing
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: me, lpszClassName: w!("HexOverlay"), ..Default::default() });
            let dpi = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let (w, h) = (area.width as i32, area.height as i32);
            let made = CreateWindowExW(style(focus), w!("HexOverlay"), w!("Hex"), WS_POPUP, area.left, area.top, w, h, None, None, Some(me), None);
            SetThreadDpiAwarenessContext(dpi);
            let window = made?;
            let fill = || {
                let comp: IDCompositionDevice = DCompositionCreateDevice(&chain.device.cast::<IDXGIDevice>()?)?;
                let target = comp.CreateTargetForHwnd(window, true)?;
                let visual = comp.CreateVisual()?;
                visual.SetContent(&chain.chain)?;
                target.SetRoot(&visual)?;
                comp.Commit()?;
                Ok((comp, target, visual))
            };
            let keep = fill().inspect_err(|_: &windows::core::Error| {
                let _ = DestroyWindow(window);
            })?;
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            // Windows may refuse: then the game keeps the keyboard, and the hot keys still work
            let before = focus.then(|| GetForegroundWindow()).filter(|_| SetForegroundWindow(window).as_bool());
            Ok(Window { window, chain, before, _keep: keep })
        }
    }
}

impl Surface for Window {
    fn show(&mut self, picture: &Pixels) -> Result<()> {
        self.chain.give(Some(picture)).map_err(failed("overlay picture"))
    }
    fn clear(&mut self) -> Result<()> {
        self.chain.give(None).map_err(failed("overlay picture"))
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: our own window on the thread that made it. The keyboard goes back only while it is still ours to give.
        unsafe {
            if let Some(b) = self.before.filter(|b| GetForegroundWindow() == self.window && IsWindow(Some(*b)).as_bool()) {
                let _ = SetForegroundWindow(b);
            }
            let _ = DestroyWindow(self.window);
        }
    }
}

// ---- keys

const STEER: [(i32, u16, Key); 6] = [
    (2, VK_LEFT.0, Key::Left),
    (3, VK_RIGHT.0, Key::Right),
    (4, VK_UP.0, Key::Up),
    (5, VK_DOWN.0, Key::Down),
    (6, VK_RETURN.0, Key::Yes),
    (7, VK_ESCAPE.0, Key::No),
];
const CALL: i32 = 1;

/// Hot keys, the system's own way: no hook, and nothing is seen but these keys.
struct HotKeys {
    call: bool,
    steer: bool,
    _here: PhantomData<*const ()>,
}

impl HotKeys {
    fn new(call: bool) -> HotKeys {
        // SAFETY: about this thread only. A key another program has already is refused, then it stays that program's.
        let call = unsafe {
            // while frames are read the whole process stands back behind the game; a person who called wants an answer
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            call && RegisterHotKey(None, CALL, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, u32::from(b'H')).is_ok()
        };
        HotKeys { call, steer: false, _here: PhantomData }
    }
}

impl Keys for HotKeys {
    fn steer(&mut self, on: bool) {
        if std::mem::replace(&mut self.steer, on) == on {
            return;
        }
        for (id, key, _) in STEER {
            // SAFETY: hot keys of this thread.
            let _ = unsafe {
                if on {
                    RegisterHotKey(None, id, HOT_KEY_MODIFIERS(0), u32::from(key))
                } else {
                    UnregisterHotKey(None, id)
                }
            };
        }
    }

    fn take(&mut self) -> Vec<Key> {
        let (mut m, mut out) = (MSG::default(), Vec::new());
        // SAFETY: messages of this thread only.
        unsafe {
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_HOTKEY {
                    let id = m.wParam.0 as i32;
                    out.extend(if id == CALL { Some(Key::Call) } else { STEER.iter().find(|k| k.0 == id).map(|k| k.2) });
                    continue;
                }
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        out
    }
}

impl Drop for HotKeys {
    fn drop(&mut self) {
        self.steer(false);
        if self.call {
            // SAFETY: registered by this value on this thread.
            let _ = unsafe { UnregisterHotKey(None, CALL) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Dxgi::DXGI_ERROR_NOT_CURRENTLY_AVAILABLE;

    fn plate(w: f32) -> Scene {
        let area = Rect { x: 0.0, y: 0.0, w, h: 8.0 };
        Scene { width: 16, height: 8, items: vec![Item::Plate { area, round: 0.0, color: [255, 128, 0, 128] }] }
    }

    #[test]
    fn draws_into_memory_without_a_window() {
        let mut a = WinOverlay.artist().unwrap();
        let mut seen = Vec::new();
        a.draw(&plate(8.0), &mut |p| {
            seen = (0..2).map(|i| p.bytes[i * 12 * 4..][..4].to_vec()).collect();
            Ok(())
        })
        .unwrap();
        // blue, green, red, opacity, multiplied; outside nothing
        assert!(seen[0].iter().zip([0u8, 64, 128, 128]).all(|(a, b)| a.abs_diff(b) <= 1), "{seen:?}");
        assert_eq!(seen[1], [0; 4]);
        let (short, long) = (a.width("Hex", 30.0, false), a.width("Hex Hex", 30.0, false));
        assert!(short > 20.0 && long > 2.0 * short, "{short} {long}");
        assert!(a.width("Друзья", 30.0, true) > a.width("Друзья", 30.0, false));
    }

    #[test]
    fn icons_and_every_kind_of_item() {
        let area = Rect { x: 2.0, y: 2.0, w: 24.0, h: 24.0 };
        let white = [255; 4];
        let items = vec![
            Item::Shade { area, stops: vec![(0.0, [0; 4]), (1.0, [0, 0, 0, 255])] },
            Item::Icon { area, svg: "<circle cx=\"12\" cy=\"12\" r=\"10\" fill=\"currentColor\"/>", opacity: 1.0 },
            Item::Ring { area, round: 4.0, width: 2.0, color: white },
            Item::Words { area, text: "友達 é ☺".into(), size: 12.0, bold: false, side: Side::Right, color: white },
        ];
        let mut middle = Vec::new();
        WinOverlay
            .artist()
            .unwrap()
            .draw(&Scene { width: 32, height: 32, items: items[..2].to_vec() }, &mut |p| {
                middle = p.bytes[(14 * p.row + 14 * 4) as usize..][..4].to_vec();
                Ok(())
            })
            .unwrap();
        assert_eq!(middle, [255; 4], "the icon is drawn, and white");
        WinOverlay.artist().unwrap().draw(&Scene { width: 32, height: 32, items }, &mut |_| Ok(())).unwrap();
    }

    /// No window: a chain of pictures is one only when it is hung into one. Without a desktop (a service, session 0) Windows makes none, and
    /// then only a run by hand on a desktop tells.
    #[test]
    fn pictures_are_handed_over_and_a_wrong_size_is_refused() {
        let c = match Chain::new((16, 8)) {
            Err(e) if e.code() == DXGI_ERROR_NOT_CURRENTLY_AVAILABLE => return println!("skipped: no desktop here"),
            c => c.unwrap(),
        };
        let mut a = WinOverlay.artist().unwrap();
        a.draw(&plate(4.0), &mut |p| c.give(Some(p)).map_err(failed("test"))).unwrap();
        c.give(None).unwrap();
        let small = Chain::new((8, 8)).unwrap();
        assert!(a.draw(&plate(4.0), &mut |p| small.give(Some(p)).map_err(failed("test"))).is_err());
    }

    #[test]
    fn never_in_the_way() {
        assert!(style(false).contains(WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW));
        assert!(style(true).contains(WS_EX_TRANSPARENT) && !style(true).contains(WS_EX_NOACTIVATE));
        assert_eq!(WinOverlay.front(&[]), None);
    }
}
