//! Displays through DisplayConfig (names, HDR, which one is the main one) and GDI (modes).
//!
//! Modes and the main display are set without saving: Windows goes back to the stored arrangement by itself after a restart, a sign-out
//! or a new display. HDR is stored by Windows per display.

#![allow(unsafe_code, reason = "Win32 display configuration / mode calls")]
use crate::caps::{DisplayControl, DisplayMode, Screen, ScreenPlace, Support};
use crate::error::{PlatformError, Result};
use windows_sys::Win32::Devices::Display::*;
use windows_sys::Win32::Foundation::LUID;
use windows_sys::Win32::Graphics::Gdi::*;

pub struct WinDisplay;

struct Config {
    paths: Vec<DISPLAYCONFIG_PATH_INFO>,
    modes: Vec<DISPLAYCONFIG_MODE_INFO>,
}

/// One active display: its picture source (what GDI and the desktop know) and its target (the monitor).
struct Active {
    id: String,
    name: String,
    /// `\\.\DISPLAY1`, NUL-terminated.
    gdi: [u16; 32],
    /// Index of its source in `Config::modes`.
    source: usize,
    at: (i32, i32),
    adapter: LUID,
    target: u32,
}

fn failed(what: &str) -> PlatformError {
    PlatformError::Other(format!("display: {what} failed"))
}

fn text(w: &[u16]) -> String {
    String::from_utf16_lossy(&w[..w.iter().position(|c| *c == 0).unwrap_or(w.len())])
}

fn header<T>(kind: DISPLAYCONFIG_DEVICE_INFO_TYPE, adapter: LUID, id: u32) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: kind, size: std::mem::size_of::<T>() as u32, adapterId: adapter, id }
}

fn config() -> Result<Config> {
    // a display that comes or goes between the two calls makes the second one fail: once more then
    for _ in 0..3 {
        let (mut np, mut nm) = (0u32, 0u32);
        // SAFETY: valid out-pointers; the buffers have the sizes the first call named, and the second one says how much it used.
        unsafe {
            if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) != 0 {
                continue;
            }
            let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
            if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), std::ptr::null_mut()) == 0 {
                paths.truncate(np as usize);
                modes.truncate(nm as usize);
                return Ok(Config { paths, modes });
            }
        }
    }
    Err(failed("reading the displays"))
}

fn active(c: &Config) -> Vec<Active> {
    let mut out: Vec<Active> = Vec::new();
    for p in &c.paths {
        // SAFETY: the union holds an index in the mode this was queried in, and `sourceMode` is read only for a source entry.
        let Some((source, at)) = (unsafe {
            let i = p.sourceInfo.Anonymous.modeInfoIdx as usize;
            c.modes.get(i).filter(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE).map(|m| (i, m.Anonymous.sourceMode.position))
        }) else {
            continue;
        };
        // two monitors showing the same picture count as one
        if out.iter().any(|o| o.source == source) {
            continue;
        }
        let mut s = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
            header: header::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>(DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, p.sourceInfo.adapterId, p.sourceInfo.id),
            ..Default::default()
        };
        let mut t = DISPLAYCONFIG_TARGET_DEVICE_NAME {
            header: header::<DISPLAYCONFIG_TARGET_DEVICE_NAME>(DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, p.targetInfo.adapterId, p.targetInfo.id),
            ..Default::default()
        };
        // SAFETY: both structs are plain data whose headers name their type and size, as the call requires.
        if unsafe { DisplayConfigGetDeviceInfo(&mut s.header) != 0 || DisplayConfigGetDeviceInfo(&mut t.header) != 0 } {
            continue;
        }
        let id = text(&t.monitorDevicePath);
        if !id.is_empty() {
            out.push(Active {
                id,
                name: text(&t.monitorFriendlyDeviceName).trim().to_string(),
                gdi: s.viewGdiDeviceName,
                source,
                at: (at.x, at.y),
                adapter: p.targetInfo.adapterId,
                target: p.targetInfo.id,
            });
        }
    }
    out
}

fn find(id: &str) -> Result<Active> {
    active(&config()?).into_iter().find(|a| a.id == id).ok_or_else(|| PlatformError::NotFound("display".into()))
}

// ---- HDR ------------------------------------------------------------------------------------------------------------------------------

// wingdi.h of the Windows 11 24H2 SDK; not in windows-sys yet. The older pair calls a wide-gamut SDR display "advanced colour" too.
const GET_ADVANCED_COLOR_INFO_2: DISPLAYCONFIG_DEVICE_INFO_TYPE = 15;
const SET_HDR_STATE: DISPLAYCONFIG_DEVICE_INFO_TYPE = 16;

#[repr(C)]
struct AdvancedColorInfo2 {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    /// Bit 3: limited by policy, bit 4: HDR supported, bit 5: HDR switched on by the user.
    value: u32,
    color_encoding: i32,
    bits_per_channel: u32,
    active_mode: i32,
}

#[repr(C)]
struct SetHdrState {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    enable: u32,
}

fn hdr_from_2(value: u32) -> Option<bool> {
    (value & 0x10 != 0 && value & 0x08 == 0).then_some(value & 0x20 != 0)
}

/// Bit 0 supported, bit 1 enabled, bit 3 forced off.
fn hdr_from_1(value: u32) -> Option<bool> {
    (value & 1 != 0 && value & 8 == 0).then_some(value & 2 != 0)
}

fn color_2(a: &Active) -> Option<u32> {
    let mut i = AdvancedColorInfo2 {
        header: header::<AdvancedColorInfo2>(GET_ADVANCED_COLOR_INFO_2, a.adapter, a.target),
        value: 0,
        color_encoding: 0,
        bits_per_channel: 0,
        active_mode: 0,
    };
    // SAFETY: `i` has the layout of DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO_2 and starts with its header; an older Windows refuses the type.
    (unsafe { DisplayConfigGetDeviceInfo(&mut i.header) } == 0).then_some(i.value)
}

fn hdr(a: &Active) -> Option<bool> {
    if let Some(v) = color_2(a) {
        return hdr_from_2(v);
    }
    let mut i = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO {
        header: header::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>(DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO, a.adapter, a.target),
        ..Default::default()
    };
    // SAFETY: plain data with its header set; every bit pattern of the union is a number.
    unsafe { (DisplayConfigGetDeviceInfo(&mut i.header) == 0).then_some(i.Anonymous.value) }.and_then(hdr_from_1)
}

// ---- modes ----------------------------------------------------------------------------------------------------------------------------

fn devmode() -> DEVMODEW {
    // SAFETY: DEVMODEW is plain data; all-zero is a valid initial value.
    let mut d: DEVMODEW = unsafe { std::mem::zeroed() };
    d.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
    d
}

fn mode_of(d: &DEVMODEW) -> DisplayMode {
    DisplayMode { width: d.dmPelsWidth, height: d.dmPelsHeight, refresh_hz: d.dmDisplayFrequency }
}

fn current(gdi: &[u16; 32]) -> Option<DisplayMode> {
    let mut d = devmode();
    // SAFETY: a NUL-terminated name and a DEVMODEW with dmSize set.
    (unsafe { EnumDisplaySettingsW(gdi.as_ptr(), ENUM_CURRENT_SETTINGS, &mut d) } != 0).then(|| mode_of(&d))
}

impl DisplayControl for WinDisplay {
    fn support(&self) -> Support {
        Support::Full
    }

    fn screens(&self) -> Result<Vec<Screen>> {
        let all = active(&config()?);
        Ok(all
            .iter()
            .filter_map(|a| Some(Screen { id: a.id.clone(), name: a.name.clone(), main: a.at == (0, 0), mode: current(&a.gdi)?, hdr: hdr(a) }))
            .collect())
    }

    fn places(&self) -> Result<Vec<ScreenPlace>> {
        Ok(active(&config()?).into_iter().map(|a| ScreenPlace { id: a.id, name: a.name, x: a.at.0, y: a.at.1 }).collect())
    }

    fn modes(&self, id: &str) -> Result<Vec<DisplayMode>> {
        let a = find(id)?;
        let mut out = Vec::new();
        for i in 0..4000 {
            let mut d = devmode();
            // SAFETY: as in `current`.
            if unsafe { EnumDisplaySettingsW(a.gdi.as_ptr(), i, &mut d) } == 0 {
                break;
            }
            if d.dmBitsPerPel >= 32 {
                out.push(mode_of(&d));
            }
        }
        out.sort();
        out.dedup();
        Ok(out)
    }

    fn set_mode(&self, id: &str, m: DisplayMode) -> Result<()> {
        let a = find(id)?;
        let mut d = devmode();
        d.dmPelsWidth = m.width;
        d.dmPelsHeight = m.height;
        d.dmDisplayFrequency = m.refresh_hz;
        d.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;
        // CDS_FULLSCREEN = temporary, not stored; the test pass first, so a mode the driver refuses never blanks the screen
        // SAFETY: a NUL-terminated name and a DEVMODEW with dmSize and dmFields set; window and parameter may be null.
        let ok = unsafe {
            ChangeDisplaySettingsExW(a.gdi.as_ptr(), &d, std::ptr::null_mut(), CDS_TEST, std::ptr::null()) == DISP_CHANGE_SUCCESSFUL
                && ChangeDisplaySettingsExW(a.gdi.as_ptr(), &d, std::ptr::null_mut(), CDS_FULLSCREEN, std::ptr::null()) == DISP_CHANGE_SUCCESSFUL
        };
        ok.then_some(()).ok_or_else(|| failed("changing the mode"))
    }

    fn set_hdr(&self, id: &str, on: bool) -> Result<()> {
        let a = find(id)?;
        // SAFETY: both structs are plain data whose headers name their type and size.
        let ok = unsafe {
            if color_2(&a).is_some() {
                let s = SetHdrState { header: header::<SetHdrState>(SET_HDR_STATE, a.adapter, a.target), enable: on as u32 };
                DisplayConfigSetDeviceInfo(&s.header) == 0
            } else {
                let mut s = DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE {
                    header: header::<DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE>(DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE, a.adapter, a.target),
                    ..Default::default()
                };
                s.Anonymous.value = on as u32;
                DisplayConfigSetDeviceInfo(&s.header) == 0
            }
        };
        ok.then_some(()).ok_or_else(|| failed("switching HDR"))
    }

    fn set_main(&self, id: &str) -> Result<()> {
        let mut c = config()?;
        let to = active(&c).into_iter().find(|a| a.id == id).ok_or_else(|| PlatformError::NotFound("display".into()))?;
        // the main display is the one at 0,0: everything moves by the same distance, so the arrangement stays
        for m in c.modes.iter_mut().filter(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE) {
            // SAFETY: a source entry holds `sourceMode`.
            unsafe {
                m.Anonymous.sourceMode.position.x -= to.at.0;
                m.Anonymous.sourceMode.position.y -= to.at.1;
            }
        }
        // no SDC_SAVE_TO_DATABASE: temporary. No SDC_ALLOW_CHANGES: exactly this or nothing.
        // SAFETY: both arrays come from QueryDisplayConfig and live through the call.
        let r = unsafe {
            SetDisplayConfig(c.paths.len() as u32, c.paths.as_ptr(), c.modes.len() as u32, c.modes.as_ptr(), SDC_APPLY | SDC_USE_SUPPLIED_DISPLAY_CONFIG)
        };
        (r == 0).then_some(()).ok_or_else(|| failed("changing the main display"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hdr_bits() {
        assert_eq!(hdr_from_2(0x10), Some(false));
        assert_eq!(hdr_from_2(0x33), Some(true));
        assert_eq!(hdr_from_2(0xc3), None, "wide colour without HDR");
        assert_eq!(hdr_from_2(0x18), None, "a policy forbids it");
        assert_eq!(hdr_from_1(0b01), Some(false));
        assert_eq!(hdr_from_1(0b11), Some(true));
        assert_eq!(hdr_from_1(0b1001), None);
        assert_eq!(std::mem::size_of::<AdvancedColorInfo2>(), 20 + 16);
        assert_eq!(std::mem::size_of::<SetHdrState>(), 24);
    }

    /// Reads only. A session without a desktop (CI, services) lists nothing or fails.
    #[test]
    fn displays_are_listed() {
        let all = WinDisplay.screens().unwrap_or_default();
        println!("{} displays", all.len());
        for s in &all {
            let modes = WinDisplay.modes(&s.id).unwrap();
            println!("main {}, {:?}, hdr {:?}, {} modes, named {}", s.main, s.mode, s.hdr, modes.len(), !s.name.is_empty());
            assert!(!s.id.is_empty() && s.mode.width > 0);
        }
        assert!(all.iter().filter(|s| s.main).count() <= 1);
        assert!(WinDisplay.modes("nothing").is_err());
    }
}
