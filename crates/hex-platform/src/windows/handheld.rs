//! Windows on a handheld: the size of the built-in screen, and the full screen experience in which there is no desktop.

#![allow(unsafe_code, reason = "Win32 display configuration and one optional system function")]
use windows_sys::Win32::Devices::Display::*;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

/// Device path of the built-in screen when it is the only active one.
fn built_in() -> Option<String> {
    const INSIDE: [i32; 4] = [
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS,
    ];
    // SAFETY: the buffers have the sizes the first call asked for; `name` is plain data with its header type and size set.
    unsafe {
        let (mut np, mut nm) = (0u32, 0u32);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) != 0 {
            return None;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), std::ptr::null_mut()) != 0 {
            return None;
        }
        paths.truncate(np as usize);
        let [p] = paths.as_slice() else { return None };
        if !INSIDE.contains(&p.targetInfo.outputTechnology) {
            return None;
        }
        let mut name = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
        name.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
        name.header.size = std::mem::size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
        name.header.adapterId = p.targetInfo.adapterId;
        name.header.id = p.targetInfo.id;
        if DisplayConfigGetDeviceInfo(&mut name.header) != 0 {
            return None;
        }
        let path = &name.monitorDevicePath;
        Some(String::from_utf16_lossy(&path[..path.iter().position(|c| *c == 0).unwrap_or(path.len())]))
    }
}

/// `\\?\DISPLAY#BOE0A8E#4&2c5b...&UID265988#{e6f07b5f-...}` -> the key of that screen below `Enum`.
fn enum_key(path: &str) -> Option<String> {
    let mut p = path.strip_prefix(r"\\?\")?.split('#');
    let (class, model, place) = (p.next()?, p.next()?, p.next()?);
    let plain = |s: &str| !s.is_empty() && !s.contains(['\\', '/']);
    (class.eq_ignore_ascii_case("DISPLAY") && plain(model) && plain(place))
        .then(|| format!(r"SYSTEM\CurrentControlSet\Enum\DISPLAY\{model}\{place}\Device Parameters"))
}

pub fn panel_mm() -> Option<u32> {
    use winreg::{enums::*, RegKey};
    let key = enum_key(&built_in()?)?;
    let edid = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(key, KEY_READ).ok()?.get_raw_value("EDID").ok()?;
    crate::panel::edid_diagonal_mm(&edid.bytes)
}

/// The full screen experience is on (handhelds, Windows 11 25H2): Explorer's desktop and its tray are not there.
/// Documented as `IsGamingFullScreenExperienceActive`; an older Windows does not have the function.
pub fn full_screen_experience() -> bool {
    type Ask = unsafe extern "system" fn() -> i32;
    static ASK: std::sync::OnceLock<Option<Ask>> = std::sync::OnceLock::new();
    let ask = ASK.get_or_init(|| {
        let dll: Vec<u16> = "api-ms-win-gaming-experience-l1-1-0.dll\0".encode_utf16().collect();
        // SAFETY: a NUL-terminated name, looked for in the system folder only; the function takes nothing and returns a BOOL.
        unsafe {
            let m = LoadLibraryExW(dll.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if m.is_null() {
                return None;
            }
            GetProcAddress(m, c"IsGamingFullScreenExperienceActive".as_ptr().cast())
                .map(|f| std::mem::transmute::<unsafe extern "system" fn() -> isize, Ask>(f))
        }
    });
    // SAFETY: as above; the library stays loaded.
    ask.is_some_and(|f| unsafe { f() } != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_key_of_a_screen() {
        let k = enum_key(r"\\?\DISPLAY#BOE0A8E#4&2c5b&0&UID8388688#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}");
        assert_eq!(k.as_deref(), Some(r"SYSTEM\CurrentControlSet\Enum\DISPLAY\BOE0A8E\4&2c5b&0&UID8388688\Device Parameters"));
        for bad in ["", r"\\?\DISPLAY", r"\\?\USB#A#B#{c}", r"\\?\DISPLAY#..\..#B#{c}", r"\\?\DISPLAY##B"] {
            assert_eq!(enum_key(bad), None, "{bad}");
        }
    }

    /// Reads only; prints what this PC says (`--nocapture`).
    #[test]
    fn this_pc_answers() {
        println!("built-in panel {:?} mm, full screen experience {}", panel_mm(), full_screen_experience());
    }
}
