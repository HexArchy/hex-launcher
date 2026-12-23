//! Charge of connected controllers: Xbox pads through XInput (four levels), Sony pads from their input reports (percent).

#![allow(unsafe_code, reason = "Win32 HID / XInput calls")]
use super::gamepad::{sony_paths, wide, Handle, DS4_PIDS, DUALSENSE_PIDS};
use crate::couch::{dualsense_battery, dualshock4_battery, PadBattery, PadLevel};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{HidD_GetAttributes, HIDD_ATTRIBUTES};
use windows_sys::Win32::Foundation::{GetLastError, ERROR_IO_PENDING, GENERIC_READ, INVALID_HANDLE_VALUE, WAIT_OBJECT_0};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, ReadFile, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::UI::Input::XboxController::*;

fn xinput() -> Vec<PadBattery> {
    (0..4u32)
        .filter_map(|i| {
            let mut b = XINPUT_BATTERY_INFORMATION { BatteryType: 0, BatteryLevel: 0 };
            // SAFETY: a valid out-pointer.
            if unsafe { XInputGetBatteryInformation(i, BATTERY_DEVTYPE_GAMEPAD, &mut b) } != 0 {
                return None;
            }
            // a cable, an empty slot or "unknown" has no level to show
            if !matches!(b.BatteryType, BATTERY_TYPE_ALKALINE | BATTERY_TYPE_NIMH) {
                return None;
            }
            let level = match b.BatteryLevel {
                BATTERY_LEVEL_EMPTY => PadLevel::Empty,
                BATTERY_LEVEL_LOW => PadLevel::Low,
                BATTERY_LEVEL_MEDIUM => PadLevel::Medium,
                _ => PadLevel::Full,
            };
            Some(PadBattery { name: "Xbox".into(), percent: None, level: Some(level), charging: false })
        })
        .collect()
}

/// The charge in one input report. `None`: this report does not carry it (the short Bluetooth report).
fn parse(pid: u16, report: &[u8]) -> Option<(u8, bool)> {
    let at = |i: usize| report.get(i).copied();
    if DUALSENSE_PIDS.contains(&pid) {
        match at(0)? {
            0x01 if report.len() >= 64 && report.len() < 78 => dualsense_battery(at(53)?), // USB
            0x31 => dualsense_battery(at(54)?),                                            // Bluetooth
            _ => None,
        }
    } else {
        match at(0)? {
            0x01 if report.len() >= 64 && report.len() < 78 => dualshock4_battery(at(30)?),
            0x11 => dualshock4_battery(at(32)?),
            _ => None,
        }
    }
}

/// Reads up to `tries` input reports through a handle of our own (every reader gets its own copy, so games miss nothing).
fn read_sony(path: &str) -> Option<PadBattery> {
    const WAIT_MS: u32 = 60;
    // SAFETY: handles are checked and owned by `Handle`; the buffer, event and OVERLAPPED outlive the I/O, because a read that did
    // not finish in time is cancelled and waited for before they go away.
    unsafe {
        let w = wide(path);
        let h = CreateFileW(
            w.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED,
            std::ptr::null_mut(),
        );
        if h == INVALID_HANDLE_VALUE || h.is_null() {
            return None;
        }
        let h = Handle(h);
        let mut at: HIDD_ATTRIBUTES = std::mem::zeroed();
        at.Size = std::mem::size_of::<HIDD_ATTRIBUTES>() as u32;
        if !HidD_GetAttributes(h.0, &mut at) {
            return None;
        }
        let pid = at.ProductID;
        let name = if DUALSENSE_PIDS.contains(&pid) {
            "DualSense"
        } else if DS4_PIDS.contains(&pid) {
            "DualShock 4"
        } else {
            return None;
        };
        let ev = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
        if ev.is_null() {
            return None;
        }
        let ev = Handle(ev);
        let mut buf = [0u8; 1024];
        for _ in 0..3 {
            let mut ov: OVERLAPPED = std::mem::zeroed();
            ov.hEvent = ev.0;
            let mut n = 0u32;
            if ReadFile(h.0, buf.as_mut_ptr(), buf.len() as u32, std::ptr::null_mut(), &mut ov) == 0 {
                if GetLastError() != ERROR_IO_PENDING {
                    return None;
                }
                if WaitForSingleObject(ev.0, WAIT_MS) != WAIT_OBJECT_0 {
                    CancelIoEx(h.0, &ov);
                    GetOverlappedResult(h.0, &ov, &mut n, 1);
                    return None;
                }
            }
            if GetOverlappedResult(h.0, &ov, &mut n, 1) == 0 {
                return None;
            }
            if let Some((percent, charging)) = parse(pid, &buf[..(n as usize).min(buf.len())]) {
                return Some(PadBattery { name: name.into(), percent: Some(percent), level: None, charging });
            }
        }
        None
    }
}

pub fn read_all() -> Vec<PadBattery> {
    let mut v = xinput();
    v.extend(sony_paths().iter().filter_map(|p| read_sony(p)));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_status_byte() {
        let mut usb = [0u8; 64];
        usb[0] = 0x01;
        usb[53] = 0x18;
        usb[30] = 0x05;
        assert_eq!(parse(DUALSENSE_PIDS[0], &usb), Some((85, true)));
        assert_eq!(parse(DS4_PIDS[0], &usb), Some((55, false)));
        let mut bt = [0u8; 78];
        bt[0] = 0x31;
        bt[54] = 0x02;
        assert_eq!(parse(DUALSENSE_PIDS[0], &bt), Some((25, false)));
        bt[0] = 0x01;
        assert_eq!(parse(DUALSENSE_PIDS[0], &bt), None, "the short Bluetooth report, padded to the longest report size");
        assert_eq!(parse(DUALSENSE_PIDS[0], &[]), None);
    }
}
