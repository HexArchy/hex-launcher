//! Per-game HDR and desktop mode through DisplayConfig and GDI (moved from hex-app's `display::win`, logic unchanged).

#![allow(unsafe_code, reason = "Win32 display configuration / mode calls")]
use crate::caps::{DisplayControl, DisplayMode, Support};
use crate::error::{PlatformError, Result};
use windows_sys::Win32::Devices::Display::*;
use windows_sys::Win32::Graphics::Gdi::*;

/// The primary display of this PC.
pub struct WinDisplay;

struct Target {
    adapter: windows_sys::Win32::Foundation::LUID,
    id: u32,
}

/// The target of the primary display (the active path whose desktop position is 0,0), else the first active one.
fn primary_target() -> Option<Target> {
    // SAFETY: the counts and buffers are sized by GetDisplayConfigBufferSizes; the union fields are read only for the matching info type.
    unsafe {
        let (mut np, mut nm) = (0u32, 0u32);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) != 0 || np == 0 {
            return None;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), std::ptr::null_mut()) != 0 {
            return None;
        }
        paths.truncate(np as usize);
        let at_origin = |p: &DISPLAYCONFIG_PATH_INFO| {
            let idx = p.sourceInfo.Anonymous.modeInfoIdx as usize;
            modes.get(idx).is_some_and(|m| {
                m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE && m.Anonymous.sourceMode.position.x == 0 && m.Anonymous.sourceMode.position.y == 0
            })
        };
        let p = paths.iter().find(|p| at_origin(p)).or(paths.first())?;
        Some(Target { adapter: p.targetInfo.adapterId, id: p.targetInfo.id })
    }
}

/// (supported, enabled)
fn color_info(t: &Target) -> Option<(bool, bool)> {
    // SAFETY: `info` is zero-initialised plain data with its header type and size set, as the API requires.
    unsafe {
        let mut info = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO::default();
        info.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO;
        info.header.size = std::mem::size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>() as u32;
        info.header.adapterId = t.adapter;
        info.header.id = t.id;
        if DisplayConfigGetDeviceInfo(&mut info.header) != 0 {
            return None;
        }
        let v = info.Anonymous.value;
        // bit 0 advancedColorSupported, bit 1 advancedColorEnabled, bit 3 advancedColorForceDisabled
        Some((v & 1 != 0 && v & 8 == 0, v & 2 != 0))
    }
}

fn devmode() -> DEVMODEW {
    // SAFETY: DEVMODEW is plain data; all-zero is a valid initial value.
    let mut d: DEVMODEW = unsafe { std::mem::zeroed() };
    d.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
    d
}

fn failed(what: &str) -> PlatformError {
    PlatformError::Other(format!("display: {what} failed"))
}

impl DisplayControl for WinDisplay {
    fn support(&self) -> Support {
        Support::Full
    }
    fn hdr_supported(&self) -> Result<bool> {
        Ok(primary_target().and_then(|t| color_info(&t)).is_some_and(|(s, _)| s))
    }
    fn hdr_enabled(&self) -> Result<bool> {
        primary_target().and_then(|t| color_info(&t)).map(|(_, e)| e).ok_or_else(|| failed("reading HDR"))
    }
    fn set_hdr(&self, on: bool) -> Result<()> {
        let t = primary_target().ok_or_else(|| failed("finding the primary display"))?;
        // SAFETY: `s` is plain data with its header type and size set, as the API requires.
        let ok = unsafe {
            let mut s = DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE::default();
            s.header.r#type = DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE;
            s.header.size = std::mem::size_of::<DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE>() as u32;
            s.header.adapterId = t.adapter;
            s.header.id = t.id;
            s.Anonymous.value = on as u32;
            DisplayConfigSetDeviceInfo(&s.header) == 0
        };
        ok.then_some(()).ok_or_else(|| failed("switching HDR"))
    }
    fn current_mode(&self) -> Result<DisplayMode> {
        let mut d = devmode();
        // SAFETY: `d` is a valid DEVMODEW with dmSize set; a null device name means the primary display.
        let ok = unsafe { EnumDisplaySettingsW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut d) };
        (ok != 0)
            .then_some(DisplayMode { width: d.dmPelsWidth, height: d.dmPelsHeight, refresh_hz: d.dmDisplayFrequency })
            .ok_or_else(|| failed("reading the mode"))
    }
    fn modes(&self) -> Result<Vec<DisplayMode>> {
        let mut out = Vec::new();
        let mut i = 0;
        loop {
            let mut d = devmode();
            // SAFETY: as above.
            if unsafe { EnumDisplaySettingsW(std::ptr::null(), i, &mut d) } == 0 || i > 4000 {
                break;
            }
            if d.dmBitsPerPel >= 32 {
                out.push(DisplayMode { width: d.dmPelsWidth, height: d.dmPelsHeight, refresh_hz: d.dmDisplayFrequency });
            }
            i += 1;
        }
        out.sort();
        out.dedup();
        Ok(out)
    }
    fn set_mode(&self, m: DisplayMode) -> Result<()> {
        let mut d = devmode();
        d.dmPelsWidth = m.width;
        d.dmPelsHeight = m.height;
        d.dmDisplayFrequency = m.refresh_hz;
        d.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;
        // temporary (not stored in the registry); the test pass first, so an unsupported mode never blanks the screen
        // SAFETY: `d` is a valid DEVMODEW with dmSize and dmFields set; null device name, window and parameter are allowed.
        let ok = unsafe {
            ChangeDisplaySettingsExW(std::ptr::null(), &d, std::ptr::null_mut(), CDS_TEST, std::ptr::null()) == DISP_CHANGE_SUCCESSFUL
                && ChangeDisplaySettingsExW(std::ptr::null(), &d, std::ptr::null_mut(), CDS_FULLSCREEN, std::ptr::null()) == DISP_CHANGE_SUCCESSFUL
        };
        ok.then_some(()).ok_or_else(|| failed("changing the mode"))
    }
}
