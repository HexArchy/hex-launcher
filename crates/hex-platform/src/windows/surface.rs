//! The picture over a game on Windows: a topmost window without a frame that passes every click on, filled through DirectComposition, so
//! that Windows can keep the game on its own path to the screen where the graphics card allows it. Drawn by Direct2D into plain memory and
//! handed over by a software device (WARP): the graphics card has the game to draw. Every sheet of a picture has a chain of its own, so there
//! are pixels only where something is, and a press hands over the one sheet it has changed.
#![allow(unsafe_code)]

use crate::caps::Support;
use crate::error::{PlatformError, Result};
use crate::surface::{Area, Artist, Bell, Color, Item, Key, Keys, OverlaySurface, Part, Pixels, Rect, Seen, Sheet, Side, Surface};
use std::collections::HashMap;
use std::marker::PhantomData;
use std::sync::Arc;
use std::time::Duration;
use windows::core::{w, Interface, HSTRING};
use windows::Win32::Foundation::{CloseHandle, COLORREF, E_FAIL, E_INVALIDARG, HANDLE, HMODULE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_F};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Brush, ID2D1DeviceContext5, ID2D1Factory, ID2D1RenderTarget, ID2D1SolidColorBrush, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
    D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_BIND_RENDER_TARGET, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual, DCOMPOSITION_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
    DCOMPOSITION_BORDER_MODE_HARD,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteInlineObject, IDWriteTextFormat, IDWriteTextLayout, IDWriteTypography, DWRITE_FACTORY_TYPE_ISOLATED,
    DWRITE_FONT_FEATURE, DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
    DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIFactory2, IDXGISwapChain1, DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, GetDC, GetMonitorInfoW, MonitorFromWindow, ReleaseDC, SelectObject,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, MONITORINFO, MONITOR_DEFAULTTONEAREST, SRCCOPY,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmap, IWICImagingFactory, WICBitmapCacheOnLoad, WICBitmapLockRead,
};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateEventW, GetCurrentThread, SetEvent, SetThreadPriority, INFINITE, THREAD_PRIORITY_HIGHEST};
use windows::Win32::UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_TAB, VK_UP,
};
use windows::Win32::UI::Shell::{SHCreateMemStream, SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetForegroundWindow, GetWindowThreadProcessId, IsWindow, MsgWaitForMultipleObjectsEx,
    PeekMessageW, RegisterClassW, SetForegroundWindow, SetLayeredWindowAttributes, SetWindowPos, ShowWindow, TranslateMessage, HTTRANSPARENT, HWND_TOPMOST,
    LWA_ALPHA, MA_NOACTIVATE, MSG, MWMO_INPUTAVAILABLE, PM_REMOVE, QS_ALLINPUT, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SW_SHOWNOACTIVATE,
    WINDOW_EX_STYLE, WM_HOTKEY, WM_MOUSEACTIVATE, WM_NCHITTEST, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

fn failed(what: &'static str) -> impl Fn(windows::core::Error) -> PlatformError {
    move |e| PlatformError::Other(format!("{what}: {e}"))
}

pub struct WinOverlay;

/// Game Bar: its recording in the background, the same for games, and the button in the middle of the controller. Win+G still opens it.
const BAR: [(&str, &str); 3] = [
    (r"SOFTWARE\Microsoft\Windows\CurrentVersion\GameDVR", "AppCaptureEnabled"),
    (r"System\GameConfigStore", "GameDVR_Enabled"),
    (r"SOFTWARE\Microsoft\GameBar", "UseNexusForGameBarEnabled"),
];

/// The picture Windows puts on this part of the screens, not the game's own: no process is touched. All black means that nothing could be read.
fn shoot(a: Area) -> windows::core::Result<Vec<u8>> {
    let (w, h) = (i32::try_from(a.width).unwrap_or(0), i32::try_from(a.height).unwrap_or(0));
    if !(1..=16_384).contains(&w) || !(1..=16_384).contains(&h) {
        return Err(E_INVALIDARG.into());
    }
    // SAFETY: what is made here is given back here; the pixels are read before their bitmap goes, as many as it was made with.
    unsafe {
        let before = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let screen = GetDC(None);
        let own = CreateCompatibleDC(Some(screen));
        let head = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            // the top row first
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let made = CreateDIBSection(Some(own), &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0);
        let out = made.and_then(|map| {
            let old = SelectObject(own, map.into());
            let done = BitBlt(own, 0, 0, w, h, Some(screen), a.left, a.top, SRCCOPY).map(|()| {
                let _ = GdiFlush();
                let all = std::slice::from_raw_parts(bits.cast::<u8>(), w as usize * h as usize * 4);
                all.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0]]).collect::<Vec<u8>>()
            });
            SelectObject(own, old);
            let _ = DeleteObject(map.into());
            done
        });
        let _ = DeleteDC(own);
        ReleaseDC(None, screen);
        SetThreadDpiAwarenessContext(before);
        out.and_then(|p| if p.iter().all(|b| *b == 0) { Err(E_FAIL.into()) } else { Ok(p) })
    }
}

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
        Ok(Box::new(HotKeys::new(call).map_err(failed("overlay keys"))?))
    }

    fn can_shoot(&self) -> bool {
        true
    }

    fn shoot(&self, area: Area) -> Result<Vec<u8>> {
        shoot(area).map_err(failed("picture of the screen"))
    }

    fn can_press(&self) -> bool {
        true
    }

    fn press_shift_tab(&self) {
        super::pointer::shift_tab();
    }

    fn press_paste(&self) {
        super::pointer::ctrl_v();
    }

    fn bar(&self) -> Vec<(&'static str, Option<u32>)> {
        if crate::packages::registered("Microsoft.XboxGamingOverlay_8wekyb3d8bbwe").is_empty() {
            return Vec::new();
        }
        BAR.iter().map(|(path, name)| (*name, crate::reg::dword(crate::reg::Hive::Cu, path, name))).collect()
    }

    fn set_bar(&self, name: &str, value: Option<u32>) -> Result<()> {
        let Some((path, name)) = BAR.iter().find(|b| b.1 == name) else { return Err(PlatformError::Other("no such value".into())) };
        let said = |e: std::io::Error| PlatformError::Other(format!("Game Bar: {e}"));
        let (key, _) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).create_subkey(path).map_err(said)?;
        match value {
            Some(v) => key.set_value(name, &v).map_err(said),
            None => key.delete_value(name).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }).map_err(said),
        }
    }
}

/// See [`crate::surface::rehearsal`].
pub struct Rehearsal(pub Area);

impl OverlaySurface for Rehearsal {
    fn support(&self) -> Support {
        Support::Full
    }
    fn front(&self, of: &[u32]) -> Option<Seen> {
        of.first().map(|pid| Seen { pid: *pid, screen: self.0, exclusive: false })
    }
    fn artist(&self) -> Result<Box<dyn Artist>> {
        WinOverlay.artist()
    }
    fn open(&self, _: Area, _: bool) -> Result<Box<dyn Surface>> {
        Ok(Box::new(Unseen { gpu: Gpu::new().map_err(failed("overlay rehearsal"))?, chains: Vec::new() }))
    }
    fn keys(&self, call: bool) -> Result<Box<dyn Keys>> {
        WinOverlay.keys(call)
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

type Form = (IDWriteTextFormat, IDWriteInlineObject);

struct Pen {
    d2d: ID2D1Factory,
    write: IDWriteFactory,
    wic: IWICImagingFactory,
    /// The memory of the last sheet and what draws into it, kept for the next one of the same size.
    paper: Option<Paper>,
    font: HSTRING,
    figures: IDWriteTypography,
    /// By size and weight, with the sign for "there is more".
    forms: HashMap<(u32, bool), Form>,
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
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)?;
            // the font of Hex's page. "Variable" came with Windows 11; before it, and for letters it lacks, Windows takes the next one
            let (mut fonts, mut at, mut there) = (None, 0, windows::core::BOOL::default());
            write.GetSystemFontCollection(&mut fonts, false)?;
            let new = fonts.is_some_and(|f| f.FindFamilyName(w!("Segoe UI Variable Display"), &mut at, &mut there).is_ok() && there.as_bool());
            // figures of one width: a number that changes does not make its neighbours jump
            let figures = write.CreateTypography()?;
            figures.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 })?;
            Ok(Pen {
                d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                write,
                wic: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?,
                paper: None,
                font: HSTRING::from(if new { "Segoe UI Variable Display" } else { "Segoe UI" }),
                figures,
                forms: HashMap::new(),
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

    fn form(&mut self, size: f32, bold: bool) -> windows::core::Result<Form> {
        if let Some(f) = self.forms.get(&(size.to_bits(), bold)) {
            return Ok(f.clone());
        }
        let weight = if bold { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL };
        // SAFETY: the strings live until the calls return.
        let form = unsafe {
            let f = self.write.CreateTextFormat(&self.font, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!(""))?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            let dots = self.write.CreateEllipsisTrimmingSign(&f)?;
            (f, dots)
        };
        self.forms.insert((size.to_bits(), bold), form.clone());
        Ok(form)
    }

    fn line(&mut self, text: &str, size: f32, bold: bool, (w, h): (f32, f32)) -> windows::core::Result<IDWriteTextLayout> {
        let (format, dots) = self.form(size, bold)?;
        let words: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: the string lives until the calls return.
        unsafe {
            let layout = self.write.CreateTextLayout(&words, &format, w, h)?;
            layout.SetTypography(&self.figures, DWRITE_TEXT_RANGE { startPosition: 0, length: words.len() as u32 })?;
            layout.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &dots)?;
            Ok(layout)
        }
    }

    /// # Safety
    /// Between `BeginDraw` and `EndDraw` of `t`. `from`: the corner of the sheet.
    unsafe fn item(&mut self, t: &ID2D1RenderTarget, from: (f32, f32), item: &Item) -> windows::core::Result<()> {
        // SAFETY: every pointer is to a local that outlives its call; the objects belong to the factory of `t`.
        unsafe {
            let from = windows_numerics::Matrix3x2::translation(-from.0, -from.1);
            t.SetTransform(&from);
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
                    c.SetTransform(&(windows_numerics::Matrix3x2::translation(area.x, area.y) * from));
                    c.DrawSvgDocument(&picture);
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

    fn draw(&mut self, sheet: &Sheet, take: &mut dyn FnMut(&Pixels) -> Result<()>) -> Result<()> {
        let e = failed("overlay drawing");
        let ((width, height), from) = (sheet.size(), (sheet.at.left as f32, sheet.at.top as f32));
        let (bitmap, t) = self.paper((width, height)).map_err(&e)?;
        // SAFETY: BeginDraw and EndDraw are a pair whatever happens between; the lock gives `size` bytes that stay until it goes.
        unsafe {
            t.BeginDraw();
            t.Clear(None);
            let drawn = sheet.items.iter().try_for_each(|i| self.item(&t, from, i));
            let ended = t.EndDraw(None, None);
            if ended.is_err() {
                self.paper = None;
            }
            drawn.and(ended).map_err(&e)?;
            let lock = bitmap.Lock(std::ptr::null(), WICBitmapLockRead.0 as u32).map_err(&e)?;
            let (mut size, mut at) = (0, std::ptr::null_mut());
            let row = lock.GetStride().map_err(&e)?;
            lock.GetDataPointer(&mut size, &mut at).map_err(&e)?;
            if at.is_null() || u64::from(size) < u64::from(row) * u64::from(height - 1) + u64::from(width) * 4 {
                return Err(e(windows::core::Error::empty()));
            }
            take(&Pixels { width, height, row, bytes: std::slice::from_raw_parts(at, size as usize) })
        }
    }
}

// ---- showing

/// The device that hands pixels over; it works on the processor.
struct Gpu {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
}

/// The pixels of one sheet on their way to the screen.
enum Way {
    Chain(IDXGISwapChain1),
    /// For [`Rehearsal`]: the same two pictures in turn, for nobody.
    Memory([ID3D11Texture2D; 2]),
}

struct Chain {
    way: Way,
    size: (u32, u32),
}

impl Gpu {
    fn new() -> windows::core::Result<Gpu> {
        let (mut device, mut context) = (None, None);
        // SAFETY: plain call with locals that outlive it.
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
        }
        let (Some(device), Some(context)) = (device, context) else { return Err(windows::core::Error::empty()) };
        Ok(Gpu { device, context })
    }

    fn chain(&self, size: (u32, u32)) -> windows::core::Result<Chain> {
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
        // SAFETY: plain calls; every object is owned by the returned value.
        let chain = unsafe {
            let factory: IDXGIFactory2 = self.device.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
            factory.CreateSwapChainForComposition(&self.device, &desc, None)?
        };
        Ok(Chain { way: Way::Chain(chain), size })
    }

    fn memory(&self, size: (u32, u32)) -> windows::core::Result<Chain> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: size.0,
            Height: size.1,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            ..Default::default()
        };
        let one = || {
            let mut t = None;
            // SAFETY: a description and an out value that live until the call returns.
            unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut t))? };
            t.ok_or_else(windows::core::Error::empty)
        };
        Ok(Chain { way: Way::Memory([one()?, one()?]), size })
    }

    fn give(&self, to: &mut Chain, p: Option<&Pixels>) -> windows::core::Result<()> {
        // SAFETY: the picture has the size of the buffer and `row` bytes per row, checked by whoever made it; the view goes at the end.
        unsafe {
            let buffer = match &to.way {
                Way::Chain(c) => c.GetBuffer(0)?,
                Way::Memory(two) => two[0].clone(),
            };
            match p {
                Some(p) if (p.width, p.height) == to.size => self.context.UpdateSubresource(&buffer, 0, None, p.bytes.as_ptr().cast(), p.row, 0),
                Some(_) => return Err(windows::core::Error::empty()),
                None => {
                    let mut view = None;
                    self.device.CreateRenderTargetView(&buffer, None, Some(&mut view))?;
                    let view = view.ok_or_else(windows::core::Error::empty)?;
                    self.context.ClearRenderTargetView(&view, &[0.0; 4]);
                }
            }
            match &mut to.way {
                Way::Chain(c) => c.Present(0, DXGI_PRESENT(0)).ok(),
                Way::Memory(two) => {
                    self.context.Flush();
                    two.swap(0, 1);
                    Ok(())
                }
            }
        }
    }
}

/// The parts of a picture without a window.
struct Unseen {
    gpu: Gpu,
    chains: Vec<(Part, Chain)>,
}

impl Surface for Unseen {
    fn put(&mut self, sheet: &Sheet, picture: &Pixels) -> Result<()> {
        let e = failed("overlay rehearsal");
        self.chains.retain(|(p, c)| *p != sheet.part || c.size == sheet.size());
        if !self.chains.iter().any(|(p, _)| *p == sheet.part) {
            self.chains.push((sheet.part, self.gpu.memory(sheet.size()).map_err(&e)?));
        }
        let mut there = self.chains.iter_mut().filter(|(p, _)| *p == sheet.part);
        there.try_for_each(|(_, c)| self.gpu.give(c, Some(picture))).map_err(e)
    }
    fn remove(&mut self, part: Part) {
        self.chains.retain(|(p, _)| *p != part);
    }
    fn commit(&mut self) -> Result<()> {
        Ok(())
    }
    fn clear(&mut self) -> Result<()> {
        self.chains.iter_mut().try_for_each(|(_, c)| self.gpu.give(c, None)).map_err(failed("overlay rehearsal"))
    }
}

/// A sheet that hangs in the window.
struct Hung {
    part: Part,
    at: Area,
    chain: Chain,
    visual: IDCompositionVisual,
}

struct Window {
    window: HWND,
    gpu: Gpu,
    sheets: Vec<Hung>,
    comp: IDCompositionDevice,
    root: IDCompositionVisual,
    /// Empty, and always there: the shade hangs behind it and everything else in front.
    middle: IDCompositionVisual,
    // the picture goes when this goes
    _target: IDCompositionTarget,
    /// Shown with its first picture, never empty.
    shown: bool,
    /// Its pictures were taken away; the window is still there.
    empty: bool,
    focus: bool,
    /// Who had the keyboard before.
    before: Option<HWND>,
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

/// The window itself, not shown yet. Whoever gets it destroys it.
fn frame(area: Area, focus: bool) -> windows::core::Result<HWND> {
    // SAFETY: plain calls with locals that outlive them; class name and procedure are static.
    unsafe {
        let me = GetModuleHandleW(None)?.into();
        // a second registration fails and changes nothing
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: me, lpszClassName: w!("HexOverlay"), ..Default::default() });
        let dpi = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let (w, h) = (area.width as i32, area.height as i32);
        let made = CreateWindowExW(style(focus), w!("HexOverlay"), w!("Hex"), WS_POPUP, area.left, area.top, w, h, None, None, Some(me), None);
        SetThreadDpiAwarenessContext(dpi);
        let window = made?;
        // Windows shows a layered window only once its opacity was said ("Window Features"); without it nobody would see why the keys are gone
        SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA).inspect_err(|_| {
            let _ = DestroyWindow(window);
        })?;
        Ok(window)
    }
}

/// To the front of the windows that are always on top, without the keyboard: many games are one of those themselves, and one that comes back
/// to the front lies over whatever was there meanwhile.
fn lift(window: HWND) {
    // SAFETY: our own window; neither moved nor activated.
    let _ = unsafe { SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER) };
}

impl Window {
    fn new(area: Area, focus: bool) -> windows::core::Result<Window> {
        let gpu = Gpu::new()?;
        // SAFETY: plain calls on objects this value owns; the window is destroyed in `drop`, or here when something after it fails.
        unsafe {
            let window = frame(area, focus)?;
            let hang = || {
                let comp: IDCompositionDevice = DCompositionCreateDevice(&gpu.device.cast::<IDXGIDevice>()?)?;
                let target = comp.CreateTargetForHwnd(window, true)?;
                let (root, middle) = (comp.CreateVisual()?, comp.CreateVisual()?);
                root.AddVisual(&middle, true, None::<&IDCompositionVisual>)?;
                target.SetRoot(&root)?;
                Ok((comp, target, root, middle))
            };
            let (comp, target, root, middle) = hang().inspect_err(|_: &windows::core::Error| {
                let _ = DestroyWindow(window);
            })?;
            Ok(Window { window, gpu, sheets: Vec::new(), comp, root, middle, _target: target, shown: false, empty: false, focus, before: None })
        }
    }

    fn hang(&mut self, sheet: &Sheet, picture: &Pixels) -> windows::core::Result<()> {
        let size = sheet.size();
        if let Some(h) = self.sheets.iter_mut().find(|h| h.part == sheet.part && h.at == sheet.at && h.chain.size == size) {
            return self.gpu.give(&mut h.chain, Some(picture));
        }
        let mut chain = self.gpu.chain(size)?;
        self.gpu.give(&mut chain, Some(picture))?;
        let Way::Chain(content) = &chain.way else { return Err(windows::core::Error::empty()) };
        // SAFETY: plain calls on objects this value owns.
        let visual = unsafe {
            let v = self.comp.CreateVisual()?;
            v.SetContent(content)?;
            // the edges are drawn already, and a stretched column must not fade towards them
            v.SetBorderMode(DCOMPOSITION_BORDER_MODE_HARD)?;
            v.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR)?;
            let (x, y) = (sheet.at.left as f32, sheet.at.top as f32);
            let wide = sheet.at.width as f32 / size.0 as f32;
            v.SetTransform2(&windows_numerics::Matrix3x2 { M11: wide, M12: 0.0, M21: 0.0, M22: 1.0, M31: x, M32: y })?;
            self.root.AddVisual(&v, sheet.part != Part::Shade, &self.middle)?;
            v
        };
        self.remove(sheet.part);
        self.sheets.push(Hung { part: sheet.part, at: sheet.at, chain, visual });
        Ok(())
    }
}

impl Surface for Window {
    fn put(&mut self, sheet: &Sheet, picture: &Pixels) -> Result<()> {
        self.hang(sheet, picture).map_err(failed("overlay picture"))
    }
    fn remove(&mut self, part: Part) {
        for h in self.sheets.extract_if(.., |h| h.part == part) {
            // SAFETY: a visual of ours that hangs in `root`.
            let _ = unsafe { self.root.RemoveVisual(&h.visual) };
        }
    }
    fn commit(&mut self) -> Result<()> {
        // SAFETY: our own window on the thread that made it.
        unsafe {
            self.comp.Commit().map_err(failed("overlay picture"))?;
            if !std::mem::replace(&mut self.shown, true) {
                let _ = ShowWindow(self.window, SW_SHOWNOACTIVATE);
                // Windows may refuse: then the game keeps the keyboard, and the hot keys still work
                self.before = self.focus.then(|| GetForegroundWindow()).filter(|_| SetForegroundWindow(self.window).as_bool());
            } else if std::mem::take(&mut self.empty) {
                lift(self.window);
            }
        }
        Ok(())
    }
    fn clear(&mut self) -> Result<()> {
        self.empty = true;
        self.sheets.iter_mut().try_for_each(|h| self.gpu.give(&mut h.chain, None)).map_err(failed("overlay picture"))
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

const STEER: [(i32, u16, Key); 7] = [
    (2, VK_LEFT.0, Key::Left),
    (3, VK_RIGHT.0, Key::Right),
    (4, VK_UP.0, Key::Up),
    (5, VK_DOWN.0, Key::Down),
    (6, VK_RETURN.0, Key::Yes),
    (7, VK_ESCAPE.0, Key::No),
    (8, VK_TAB.0, Key::Aside),
];
const CALL: i32 = 1;

/// An arrow that is held goes on. Enter does not: held a moment too long it would walk from the card to the friend and join him.
fn held(k: Key) -> HOT_KEY_MODIFIERS {
    match k {
        Key::Yes | Key::No => MOD_NOREPEAT,
        Key::Aside => MOD_SHIFT | MOD_NOREPEAT,
        _ => HOT_KEY_MODIFIERS(0),
    }
}

/// Set once, it lets one wait through.
struct Event(HANDLE);
// SAFETY: a handle of an event may be used from any thread; it is closed when nobody has it any more.
unsafe impl Send for Event {}
// SAFETY: as above.
unsafe impl Sync for Event {}
impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: made in `HotKeys::new` and closed only here.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Hot keys, the system's own way: no hook, and nothing is seen but these keys.
struct HotKeys {
    call: bool,
    steer: bool,
    event: Arc<Event>,
    _here: PhantomData<*const ()>,
}

impl HotKeys {
    fn new(call: bool) -> windows::core::Result<HotKeys> {
        // SAFETY: plain call; `Event` closes it.
        let event = Arc::new(Event(unsafe { CreateEventW(None, false, false, None) }?));
        // SAFETY: about this thread only. A key another program has already is refused, then it stays that program's.
        let call = unsafe {
            // while frames are read the whole process stands back behind the game; a person who called wants an answer
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            call && RegisterHotKey(None, CALL, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, u32::from(b'H')).is_ok()
        };
        Ok(HotKeys { call, steer: false, event, _here: PhantomData })
    }
}

impl Keys for HotKeys {
    fn steer(&mut self, on: bool) {
        if std::mem::replace(&mut self.steer, on) == on {
            return;
        }
        for (id, key, what) in STEER {
            // SAFETY: hot keys of this thread.
            let _ = unsafe {
                if on {
                    RegisterHotKey(None, id, held(what), u32::from(key))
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

    fn wait(&mut self, at_most: Option<Duration>) {
        // rounded up: a rest of half a millisecond would turn the wait into a run
        let ms = at_most.map_or(INFINITE, |t| u32::try_from(t.as_micros().div_ceil(1000)).unwrap_or(INFINITE - 1));
        // SAFETY: the event lives as long as `self`. Messages are only waited for here, `take` serves them.
        unsafe { MsgWaitForMultipleObjectsEx(Some(&[self.event.0]), ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
    }

    fn bell(&self) -> Bell {
        let e = self.event.clone();
        // SAFETY: the closure keeps the event open.
        Bell::new(move || drop(unsafe { SetEvent(e.0) }))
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
    use std::time::Instant;
    use windows::Win32::Graphics::Dxgi::DXGI_ERROR_NOT_CURRENTLY_AVAILABLE;
    use windows::Win32::UI::WindowsAndMessaging::{GetLayeredWindowAttributes, GetWindow, IsWindowVisible, GW_HWNDNEXT};

    fn sheet((width, height): (u32, u32), items: Vec<Item>) -> Sheet {
        Sheet { part: Part::Panel, at: Area { left: 0, top: 0, width, height }, columns: None, items }
    }
    fn plate(w: f32) -> Sheet {
        let area = Rect { x: 0.0, y: 0.0, w, h: 8.0 };
        sheet((16, 8), vec![Item::Plate { area, round: 0.0, color: [255, 128, 0, 128] }])
    }
    /// All pixels, row by row.
    fn pixels(s: &Sheet) -> Vec<[u8; 4]> {
        let mut out = Vec::new();
        let mut take = |p: &Pixels| {
            assert_eq!((p.width, p.height), s.size());
            out = p.bytes.chunks(p.row as usize).flat_map(|r| r.as_chunks::<4>().0[..p.width as usize].to_vec()).collect();
            Ok(())
        };
        WinOverlay.artist().unwrap().draw(s, &mut take).unwrap();
        out
    }

    /// By hand, on a real PC: the first screen, or the size in `HEX_SHOT` as `left,top,width,height`; says how long it took and what is on it.
    #[test]
    #[ignore = "looks at the screen"]
    fn a_picture_of_the_screen() {
        let v: Vec<i32> = std::env::var("HEX_SHOT").unwrap_or("0,0,1920,1080".into()).split(',').map(|n| n.parse().unwrap()).collect();
        let from = std::time::Instant::now();
        let p = shoot(Area { left: v[0], top: v[1], width: v[2] as u32, height: v[3] as u32 }).unwrap();
        let at = p.len() / 2 / 3 * 3;
        println!("{} bytes in {:?}, in the middle {:?}", p.len(), from.elapsed(), &p[at..at + 3]);
        assert_eq!(p.len(), v[2] as usize * v[3] as usize * 3);
    }

    /// By hand, on a real PC, with a window in front that says what it hears.
    #[test]
    #[ignore = "presses keys"]
    fn shift_and_tab_are_heard() {
        WinOverlay.press_shift_tab();
    }

    /// By hand, on a real PC: every value is written back as it is, and one that is not there is taken away once more.
    #[test]
    #[ignore = "writes to the registry of this account"]
    fn game_bar_takes_what_it_has() {
        let was = WinOverlay.bar();
        println!("{was:?}");
        for (name, v) in &was {
            WinOverlay.set_bar(name, *v).unwrap();
        }
        assert_eq!(WinOverlay.bar(), was);
        assert!(WinOverlay.set_bar("other", Some(0)).is_err());
    }

    #[test]
    fn draws_into_memory_without_a_window() {
        let seen = pixels(&plate(8.0));
        // blue, green, red, opacity, multiplied; outside nothing
        assert!(seen[0].iter().zip([0u8, 64, 128, 128]).all(|(a, b)| a.abs_diff(b) <= 1), "{:?}", seen[0]);
        assert_eq!(seen[12], [0; 4]);
        let mut a = WinOverlay.artist().unwrap();
        let (short, long) = (a.width("Hex", 30.0, false), a.width("Hex Hex", 30.0, false));
        assert!(short > 20.0 && long > 2.0 * short, "{short} {long}");
        assert!(a.width("Друзья", 30.0, true) > a.width("Друзья", 30.0, false));
    }

    fn everything() -> Vec<Item> {
        let area = Rect { x: 10.0, y: 10.0, w: 40.0, h: 40.0 };
        let white = [255; 4];
        vec![
            Item::Shade { area: Rect { x: 0.0, y: 0.0, w: 64.0, h: 64.0 }, stops: vec![(0.0, [0; 4]), (1.0, [0, 0, 0, 255])] },
            Item::Icon { area, svg: "<circle cx=\"12\" cy=\"12\" r=\"10\" fill=\"currentColor\"/>", opacity: 1.0 },
            Item::Ring { area, round: 4.0, width: 2.0, color: white },
            Item::Words { area, text: "友達 é ☺".into(), size: 12.0, bold: false, side: Side::Right, color: white },
        ]
    }

    #[test]
    fn a_sheet_is_a_piece_of_the_same_picture() {
        let whole = pixels(&sheet((64, 64), everything()));
        assert_eq!(whole[24 * 64 + 20], [255; 4], "the icon is drawn, and white");
        let part = Sheet { at: Area { left: 8, top: 5, width: 40, height: 50 }, ..sheet((0, 0), everything()) };
        for (i, p) in pixels(&part).into_iter().enumerate() {
            let (x, y) = (i % 40 + 8, i / 40 + 5);
            assert_eq!(p, whole[y * 64 + x], "{x} {y}");
        }
        let shade = Sheet { columns: Some(4), ..sheet((64, 64), everything()[..1].to_vec()) };
        let (few, all) = (pixels(&shade), pixels(&Sheet { columns: None, ..shade.clone() }));
        assert!((0..64 * 64).all(|i| all[i] == few[i / 64 * 4]), "every column is the same");
    }

    /// No window: a chain of pictures is one only when it is hung into one. Without a desktop (a service, session 0) Windows makes none, and
    /// then only a run by hand on a desktop tells.
    #[test]
    fn pictures_are_handed_over_and_a_wrong_size_is_refused() {
        let g = Gpu::new().unwrap();
        let mut a = WinOverlay.artist().unwrap();
        let mut both = |mut c: Chain, mut small: Chain| {
            a.draw(&plate(4.0), &mut |p| g.give(&mut c, Some(p)).map_err(failed("test"))).unwrap();
            g.give(&mut c, None).unwrap();
            assert!(a.draw(&plate(4.0), &mut |p| g.give(&mut small, Some(p)).map_err(failed("test"))).is_err());
        };
        both(g.memory((16, 8)).unwrap(), g.memory((8, 8)).unwrap());
        match g.chain((16, 8)) {
            Err(e) if e.code() == DXGI_ERROR_NOT_CURRENTLY_AVAILABLE => println!("skipped: no desktop here"),
            c => both(c.unwrap(), g.chain((8, 8)).unwrap()),
        }
    }

    #[test]
    fn a_wait_ends_with_the_bell_or_with_its_time() {
        let mut k = HotKeys::new(false).unwrap();
        k.take();
        let t = Instant::now();
        k.wait(Some(Duration::from_millis(30)));
        assert!(t.elapsed() >= Duration::from_millis(25), "{:?}", t.elapsed());
        let b = k.bell();
        b.ring();
        k.wait(None); // rung before anybody waited
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            b.ring();
        });
        k.wait(None);
        assert!(t.elapsed() < Duration::from_secs(20) && k.take().is_empty());
    }

    #[test]
    fn a_key_that_is_held_chooses_once() {
        let once: Vec<Key> = STEER.iter().map(|k| k.2).filter(|k| held(*k).contains(MOD_NOREPEAT)).collect();
        assert_eq!(once, [Key::Yes, Key::No, Key::Aside]);
    }

    /// Made and never shown: Windows would keep it invisible for good without an opacity.
    #[test]
    fn the_window_has_an_opacity() {
        let window = frame(Area { left: 0, top: 0, width: 8, height: 8 }, false).unwrap();
        let (mut alpha, mut how) = (0, Default::default());
        // SAFETY: a window of this thread and two locals.
        unsafe {
            let known = GetLayeredWindowAttributes(window, None, Some(&mut alpha), Some(&mut how));
            assert!(!IsWindowVisible(window).as_bool());
            DestroyWindow(window).unwrap();
            known.unwrap();
        }
        assert_eq!((alpha, how), (255, LWA_ALPHA));
    }

    /// Two windows that are made and never shown: the second is the game that has come back and lies above.
    #[test]
    fn what_comes_back_lies_over_a_game_that_is_always_on_top_as_well() {
        let at = Area { left: 0, top: 0, width: 8, height: 8 };
        let (ours, game) = (frame(at, false).unwrap(), frame(at, false).unwrap());
        // SAFETY: windows of this thread; only looks at their order, then ends them.
        unsafe {
            let is_above = |a: HWND, b: HWND| std::iter::successors(GetWindow(a, GW_HWNDNEXT).ok(), |w| GetWindow(*w, GW_HWNDNEXT).ok()).any(|w| w == b);
            let (before, _) = (is_above(game, ours), lift(ours));
            let after = is_above(ours, game);
            let seen = IsWindowVisible(ours).as_bool() || IsWindowVisible(game).as_bool();
            DestroyWindow(ours).unwrap();
            DestroyWindow(game).unwrap();
            assert_eq!((before, after, seen), (true, true, false));
        }
    }

    #[test]
    fn never_in_the_way() {
        assert!(style(false).contains(WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW));
        assert!(style(true).contains(WS_EX_TRANSPARENT) && !style(true).contains(WS_EX_NOACTIVATE));
        assert_eq!(WinOverlay.front(&[]), None);
    }
}
