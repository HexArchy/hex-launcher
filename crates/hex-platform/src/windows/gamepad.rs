//! Windows game pads: Sony pads through the HID API (SetupAPI to find them, WriteFile for output reports), Xbox pads through XInput.
//!
//! `PadWriter::write` takes the output report for a Sony pad (the app builds it) and `[strong, weak]` motor speeds for an Xbox pad.

#![allow(unsafe_code, reason = "Win32 HID / SetupAPI / XInput calls")]
use crate::caps::{GamepadIo, PadDevice, PadWriter, Support};
use crate::error::{PlatformError, Result};
use crate::gamepad::{PadConn, PadKind, SONY_VID};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_sys::core::GUID;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT,
    SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W,
};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetFeature, HidD_GetHidGuid, HidD_GetPreparsedData, HidD_SetOutputReport, HidP_GetCaps, HIDD_ATTRIBUTES,
    HIDP_CAPS,
};
use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, WriteFile, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows_sys::Win32::UI::Input::XboxController::{XInputGetState, XInputSetState, XINPUT_STATE, XINPUT_VIBRATION};

pub(super) const DS4_PIDS: [u16; 3] = [0x05C4, 0x09CC, 0x0BA0];
pub(super) const DUALSENSE_PIDS: [u16; 2] = [0x0CE6, 0x0DF2];
const BUSY_RETRY: Duration = Duration::from_secs(30);

pub(super) struct Handle(pub(super) HANDLE);
// SAFETY: a HANDLE is an opaque id owned by this struct only; it may move to, and be used from, another thread.
unsafe impl Send for Handle {}
// SAFETY: WriteFile / HidD_SetOutputReport on one handle are safe to call from any thread; the caller serialises the writes anyway.
unsafe impl Sync for Handle {}
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle was opened by this struct and is closed exactly once, here.
        unsafe { CloseHandle(self.0) };
    }
}

// ---- Sony over HID ---------------------------------------------------------------------------------------------------------------

struct Sony {
    path: String,
    h: Handle,
    kind: PadKind,
    conn: PadConn,
    alive: AtomicBool,
}

impl Sony {
    fn write_once(&self, buf: &[u8]) -> bool {
        let mut done = 0u32;
        // SAFETY: the handle is open; the pointer and length come from `buf`, `done` is a valid out-pointer, no OVERLAPPED is used.
        let ok = unsafe { WriteFile(self.h.0, buf.as_ptr(), buf.len() as u32, &mut done, std::ptr::null_mut()) } != 0;
        if ok {
            return true;
        }
        // Bluetooth stacks sometimes only take output reports through the HID class call
        // SAFETY: the handle is open; the buffer is only read by the call (the cast drops const for the API's signature).
        unsafe { HidD_SetOutputReport(self.h.0, buf.as_ptr() as *mut c_void, buf.len() as u32) }
    }

    fn write(&self, buf: &[u8]) -> bool {
        // one retry: a single transient failure must not drop the pad while its motors still run
        if !self.write_once(buf) && !self.write_once(buf) {
            self.alive.store(false, Ordering::Relaxed);
            return false;
        }
        true
    }
}

struct SonyWriter(Arc<Sony>);

impl PadWriter for SonyWriter {
    fn write(&mut self, report: &[u8]) -> Result<()> {
        self.0.write(report).then_some(()).ok_or_else(|| PlatformError::Other("HID write failed".into()))
    }
}

pub(super) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Device paths of every present HID interface that looks like a Sony one (vendor id 054c in the path).
pub(super) fn sony_paths() -> Vec<String> {
    hid_paths(&["054c"])
}

/// Device paths of every present HID interface with one of these (lower case) in its path: cheap, nothing is opened.
pub(super) fn hid_paths(any: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    // SAFETY: plain SetupAPI enumeration; every out-struct is zeroed with its size set, buffers are sized by the preceding query, and the device set is destroyed.
    unsafe {
        let mut guid: GUID = std::mem::zeroed();
        HidD_GetHidGuid(&mut guid);
        let set = SetupDiGetClassDevsW(&guid, std::ptr::null(), std::ptr::null_mut(), DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
        if set as isize == -1 || set as usize == 0 {
            return out;
        }
        let mut i = 0u32;
        loop {
            let mut ifd: SP_DEVICE_INTERFACE_DATA = std::mem::zeroed();
            ifd.cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
            if SetupDiEnumDeviceInterfaces(set, std::ptr::null(), &guid, i, &mut ifd) == 0 {
                break;
            }
            i += 1;
            let mut need = 0u32;
            SetupDiGetDeviceInterfaceDetailW(set, &ifd, std::ptr::null_mut(), 0, &mut need, std::ptr::null_mut());
            if !(8..=4096).contains(&need) {
                continue;
            }
            let mut buf = vec![0u8; need as usize + 8];
            let det = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*det).cbSize = if cfg!(target_pointer_width = "64") { 8 } else { 6 };
            if SetupDiGetDeviceInterfaceDetailW(set, &ifd, det, need, std::ptr::null_mut(), std::ptr::null_mut()) == 0 {
                continue;
            }
            let p = (*det).DevicePath.as_ptr();
            let mut n = 0;
            while *p.add(n) != 0 && n < 2048 {
                n += 1;
            }
            let path = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            let low = path.to_ascii_lowercase();
            if any.iter().any(|a| low.contains(a)) {
                out.push(path);
            }
        }
        SetupDiDestroyDeviceInfoList(set);
    }
    out
}

/// The hexadecimal number behind "vid" or "pid" in a device path. USB writes `vid_054c`, Bluetooth `vid&0002054c` with the kind of the
/// number in front.
fn id_after(path: &str, mark: &str) -> Option<u16> {
    let rest = &path[path.find(mark)? + mark.len()..];
    let digits = rest.strip_prefix(['_', '&'])?.bytes().take_while(u8::is_ascii_hexdigit).count();
    let digits = &rest[1..=digits];
    u16::from_str_radix(digits.get(digits.len().checked_sub(4)?..)?, 16).ok()
}

/// A Sony pad or a Switch Pro Controller by its (lower case) HID path. Not Sony's USB adapter: it is there without a pad too.
fn product_ok(path: &str) -> bool {
    path.contains("hid#")
        && matches!((id_after(path, "vid"), id_after(path, "pid")), (Some(SONY_VID), Some(0x0CE6 | 0x0DF2 | 0x05C4 | 0x09CC)) | (Some(0x057E), Some(0x2009)))
}

/// One name for all collections of one device: without the class at the end, the collection and its number.
fn device_of(path: &str) -> String {
    let mut parts: Vec<&str> = path.split('#').collect();
    if parts.last().is_some_and(|p| p.starts_with('{')) {
        parts.pop();
    }
    let instance = parts.pop().unwrap_or_default();
    let hardware: Vec<&str> = parts.iter().map(|p| p.split("&col").next().unwrap_or(p)).collect();
    format!("{}#{}", hardware.join("#"), instance.rsplit_once('&').map_or(instance, |(head, _)| head))
}

enum Opened {
    Pad(Sony),
    NotPad,
    Busy,
}

/// Opens a Sony game pad (not its other interfaces) and works out what it is and how it is connected.
fn open_sony(path: &str) -> Opened {
    // SAFETY: `w` is NUL-terminated and outlives the calls; the handle is checked and closed on every path.
    unsafe {
        let w = wide(path);
        let h =
            CreateFileW(w.as_ptr(), GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut());
        if h == INVALID_HANDLE_VALUE || h.is_null() {
            return Opened::Busy; // locked (Steam Input, DS4Windows) or still connecting: tried again later
        }
        let h = Handle(h);
        let mut at: HIDD_ATTRIBUTES = std::mem::zeroed();
        at.Size = std::mem::size_of::<HIDD_ATTRIBUTES>() as u32;
        if !HidD_GetAttributes(h.0, &mut at) || at.VendorID != SONY_VID {
            return Opened::NotPad;
        }
        let kind = if DUALSENSE_PIDS.contains(&at.ProductID) {
            PadKind::DualSense
        } else if DS4_PIDS.contains(&at.ProductID) {
            PadKind::DualShock4
        } else {
            return Opened::NotPad;
        };
        let mut ppd = 0isize;
        if !HidD_GetPreparsedData(h.0, &mut ppd) {
            return Opened::Busy;
        }
        let mut caps: HIDP_CAPS = std::mem::zeroed();
        let st = HidP_GetCaps(ppd, &mut caps);
        HidD_FreePreparsedData(ppd);
        if st != 0x0011_0000 || caps.UsagePage != 1 || caps.Usage != 5 {
            return Opened::NotPad; // another interface of the same device
        }
        let len = caps.OutputReportByteLength as usize;
        let conn = if len >= 70 { PadConn::Bluetooth } else { PadConn::Usb };
        if conn == PadConn::Bluetooth {
            // a pad on Bluetooth answers with the short input report until the first feature report is read: this switches it to the full mode
            let (id, n) = if kind == PadKind::DualSense { (0x05u8, 41usize) } else { (0x02u8, 37usize) };
            let mut fb = vec![0u8; n];
            fb[0] = id;
            HidD_GetFeature(h.0, fb.as_mut_ptr() as *mut c_void, n as u32);
        }
        Opened::Pad(Sony { path: path.to_string(), h, kind, conn, alive: AtomicBool::new(true) })
    }
}

// ---- Xbox over XInput ------------------------------------------------------------------------------------------------------------

struct XWriter(u32);

impl PadWriter for XWriter {
    /// `[strong, weak]`: low- and high-frequency motor, 0..=255.
    fn write(&mut self, report: &[u8]) -> Result<()> {
        let (strong, weak) = (report.first().copied().unwrap_or(0), report.get(1).copied().unwrap_or(0));
        let v = XINPUT_VIBRATION { wLeftMotorSpeed: strong as u16 * 257, wRightMotorSpeed: weak as u16 * 257 };
        // 0 = ok; 1167 = unplugged. Impulse triggers are not reachable through XInputSetState.
        // SAFETY: `v` is a valid XINPUT_VIBRATION for the call.
        if unsafe { XInputSetState(self.0, &v) } != 0 {
            return Err(PlatformError::Other("XInput pad gone".into()));
        }
        Ok(())
    }
}

// ---- the bus ---------------------------------------------------------------------------------------------------------------------

#[derive(Default)]
struct State {
    /// interfaces that turned out not to be a game pad: not opened again
    skip: HashSet<String>,
    /// interfaces that could not be opened (locked, still connecting): tried again after a pause
    busy: HashMap<String, Instant>,
    /// the Sony pads that are open
    sony: Vec<Arc<Sony>>,
}

#[derive(Default)]
pub struct WinGamepad {
    st: Mutex<State>,
}

impl WinGamepad {
    pub fn new() -> Self {
        Self::default()
    }
}

impl GamepadIo for WinGamepad {
    /// XInput only: a Sony pad appears there through Steam or a driver.
    fn plugged(&self) -> Option<u32> {
        // SAFETY: XINPUT_STATE is plain data (all-zero is valid) and `st` is a valid out-pointer for the call.
        let there = |i: u32| unsafe {
            let mut st: XINPUT_STATE = std::mem::zeroed();
            XInputGetState(i, &mut st) == 0
        };
        Some((0..4).filter(|i| there(*i)).fold(0, |mask, i| mask | 1 << i))
    }

    /// XInput knows no Sony or Switch pad until Steam or a driver passes it on; the list of HID devices does.
    fn present(&self) -> Option<Vec<String>> {
        let slots = self.plugged()?;
        let mut ids: Vec<String> = (0..4).filter(|i| slots >> i & 1 == 1).map(|i| format!("xinput{i}")).collect();
        let hid = hid_paths(&["054c", "057e"]).iter().map(|p| p.to_ascii_lowercase()).filter(|p| product_ok(p)).map(|p| device_of(&p)).collect::<HashSet<_>>();
        ids.extend(hid);
        Some(ids)
    }

    fn support(&self) -> Support {
        Support::Full
    }

    /// The pads plugged in now: the Sony pads (opened once and kept) first, then XInput slots 0..4.
    fn enumerate(&self) -> Result<Vec<PadDevice>> {
        let mut st = self.st.lock().map_err(|_| PlatformError::Other("pad list poisoned".into()))?;
        let paths = sony_paths();
        st.skip.retain(|p| paths.contains(p));
        st.busy.retain(|p, _| paths.contains(p));
        let now = Instant::now();
        st.sony.retain(|p| p.alive.load(Ordering::Relaxed) && paths.contains(&p.path));
        for path in paths {
            if st.skip.contains(&path) || st.busy.get(&path).is_some_and(|t| now < *t) || st.sony.iter().any(|p| p.path == path) {
                continue;
            }
            match open_sony(&path) {
                Opened::Pad(p) => {
                    st.busy.remove(&path);
                    st.sony.push(Arc::new(p));
                }
                Opened::NotPad => {
                    st.skip.insert(path);
                }
                Opened::Busy => {
                    st.busy.insert(path, now + BUSY_RETRY);
                }
            }
        }
        let mut out: Vec<PadDevice> = st
            .sony
            .iter()
            .map(|p| PadDevice {
                id: p.path.clone(),
                kind: p.kind,
                conn: p.conn,
                name: if p.kind == PadKind::DualSense { "DualSense" } else { "DualShock 4" }.to_string(),
            })
            .collect();
        for i in 0..4u32 {
            // SAFETY: XINPUT_STATE is plain data; all-zero is a valid initial value.
            let mut s: XINPUT_STATE = unsafe { std::mem::zeroed() };
            // SAFETY: `s` is a valid out-pointer for the call.
            if unsafe { XInputGetState(i, &mut s) } == 0 {
                out.push(PadDevice { id: format!("xinput{i}"), kind: PadKind::Xbox, conn: PadConn::Unknown, name: "Xbox".to_string() });
            }
        }
        Ok(out)
    }

    fn open(&self, pad: &PadDevice) -> Result<Box<dyn PadWriter>> {
        if let Some(i) = pad.id.strip_prefix("xinput").and_then(|n| n.parse::<u32>().ok()) {
            return Ok(Box::new(XWriter(i)));
        }
        let st = self.st.lock().map_err(|_| PlatformError::Other("pad list poisoned".into()))?;
        st.sony
            .iter()
            .find(|p| p.path == pad.id)
            .map(|p| Box::new(SonyWriter(p.clone())) as Box<dyn PadWriter>)
            .ok_or_else(|| PlatformError::NotFound(pad.id.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GUID: &str = "{4d1e55b2-f16f-11cf-88cb-001111000030}";

    #[test]
    fn only_real_pads_count_by_their_path() {
        let ok = |p: &str| product_ok(&format!("{p}#{GUID}"));
        assert!(ok(r"\\?\hid#vid_054c&pid_0ce6&mi_03#8&1a2b3c4d&0&0000"), "DualSense, USB");
        assert!(ok(r"\\?\hid#{00001124-0000-1000-8000-00805f9b34fb}_vid&0002054c_pid&0ce6#9&11223344&0&0000"), "DualSense, Bluetooth");
        assert!(ok(r"\\?\hid#vid_054c&pid_09cc&mi_03#8&1&0&0000"), "DualShock 4");
        assert!(ok(r"\\?\hid#{00001124-0000-1000-8000-00805f9b34fb}_vid&0002057e_pid&2009#9&5&0&0000"), "Switch Pro");
        assert!(!ok(r"\\?\hid#vid_054c&pid_0ba0&mi_03#8&1&0&0000"), "the adapter is there without a pad");
        assert!(!ok(r"\\?\usb#vid_054c&pid_0ce6&mi_00#8&1&0&0000"), "the sound of the pad");
        assert!(!ok(r"\\?\hid#vid_054c&pid_0268#8&1&0&0000"), "another device of Sony");
        assert!(!ok(r"\\?\hid#vid_057e&pid_2006#8&1&0&0000"), "half a Joy-Con pair");
        assert!(!ok(r"\\?\hid#vid_046d&pid_0ce6#8&054c&0&0000"), "somebody else with the same number");
        for broken in ["", "hid#", "hid#vid_&pid_", "hid#vid_05&pid_0ce6", "hid#vid", "hid#vid_054c"] {
            assert!(!product_ok(broken), "{broken}");
        }
    }

    #[test]
    fn a_device_has_one_name_whatever_it_shows() {
        let a = device_of(&format!(r"\\?\hid#vid_054c&pid_0ce6&mi_03&col01#8&aa&0&0000#{GUID}"));
        assert_eq!(a, device_of(&format!(r"\\?\hid#vid_054c&pid_0ce6&mi_03&col02#8&aa&0&0001#{GUID}")));
        assert_ne!(a, device_of(&format!(r"\\?\hid#vid_054c&pid_0ce6&mi_03&col01#8&bb&0&0000#{GUID}")), "a second pad of the kind");
    }

    /// Only the time and the number: what is plugged in here is nobody's business.
    #[test]
    fn the_look_is_cheap() {
        let w = WinGamepad::new();
        for _ in 0..5 {
            let t = Instant::now();
            let plugged = w.plugged().map(u32::count_ones);
            let slots = t.elapsed();
            let n = w.present().map(|l| l.len());
            println!("plugged {plugged:?} {slots:?}, present {n:?} {:?}", t.elapsed() - slots);
        }
    }
}
