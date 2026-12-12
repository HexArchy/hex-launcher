//! Windows side: Sony pads through the HID API (SetupAPI to find them, WriteFile for output reports), Xbox pads through XInput.

#![allow(unsafe_code, reason = "Win32 HID / SetupAPI / XInput calls")]
use super::report::{self, Conn, Lights};
use super::{Bus, Pad, PadKind};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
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

struct Handle(HANDLE);
// SAFETY: a HANDLE is an opaque id owned by this struct only; it may move to another thread.
unsafe impl Send for Handle {}
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle was opened by this struct and is closed exactly once, here.
        unsafe { CloseHandle(self.0) };
    }
}

// ---- Sony over HID ---------------------------------------------------------------------------------------------------------------

struct SonyPad {
    path: String,
    h: Handle,
    kind: PadKind,
    conn: Conn,
    seq: u8,
    alive: bool,
}

impl SonyPad {
    fn write(&mut self, buf: &[u8]) {
        // one retry: a single transient failure must not drop the pad while its motors still run
        if !self.write_once(buf) && !self.write_once(buf) {
            self.alive = false;
        }
    }

    fn write_once(&mut self, buf: &[u8]) -> bool {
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

    fn send(&mut self, rumble: Option<(u8, u8)>, lights: Lights) {
        let buf = match self.kind {
            PadKind::DualSense => {
                self.seq = (self.seq + 1) & 0x0F;
                report::dualsense(self.conn, rumble, lights, self.seq)
            }
            _ => report::dualshock4(self.conn, rumble, lights),
        };
        self.write(&buf);
    }
}

impl Pad for SonyPad {
    fn id(&self) -> String {
        self.path.clone()
    }
    fn kind(&self) -> PadKind {
        self.kind
    }
    fn conn(&self) -> &'static str {
        if self.conn == Conn::Usb {
            "usb"
        } else {
            "bluetooth"
        }
    }
    fn alive(&self) -> bool {
        self.alive
    }
    fn rumble(&mut self, strong: u8, weak: u8) {
        self.send(Some((strong, weak)), Lights::Keep);
    }
    fn lights(&mut self, l: Lights) {
        self.send(None, l);
    }
    fn has_lights(&self) -> bool {
        true
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Device paths of every present HID interface that looks like a Sony one (vendor id 054c in the path): cheap, nothing is opened.
fn sony_paths() -> Vec<String> {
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
            if path.to_ascii_lowercase().contains("054c") {
                out.push(path);
            }
        }
        SetupDiDestroyDeviceInfoList(set);
    }
    out
}

/// Opens a Sony game pad (not its other interfaces) and works out what it is and how it is connected.
enum Opened {
    Pad(SonyPad),
    NotPad,
    Busy,
}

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
        if !HidD_GetAttributes(h.0, &mut at) || at.VendorID != report::SONY_VID {
            return Opened::NotPad;
        }
        let kind = if report::DUALSENSE_PIDS.contains(&at.ProductID) {
            PadKind::DualSense
        } else if report::DS4_PIDS.contains(&at.ProductID) {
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
        let conn = if len >= 70 { Conn::Bluetooth } else { Conn::Usb };
        if conn == Conn::Bluetooth {
            // a pad on Bluetooth answers with the short input report until the first feature report is read: this switches it to the full mode
            let (id, n) = if kind == PadKind::DualSense { (0x05u8, 41usize) } else { (0x02u8, 37usize) };
            let mut fb = vec![0u8; n];
            fb[0] = id;
            HidD_GetFeature(h.0, fb.as_mut_ptr() as *mut c_void, n as u32);
        }
        Opened::Pad(SonyPad { path: path.to_string(), h, kind, conn, seq: 0, alive: true })
    }
}

// ---- Xbox over XInput ------------------------------------------------------------------------------------------------------------

struct XPad {
    idx: u32,
    alive: bool,
}

impl Pad for XPad {
    fn id(&self) -> String {
        format!("xinput{}", self.idx)
    }
    fn kind(&self) -> PadKind {
        PadKind::Xbox
    }
    fn alive(&self) -> bool {
        self.alive
    }
    fn rumble(&mut self, strong: u8, weak: u8) {
        let v = XINPUT_VIBRATION { wLeftMotorSpeed: strong as u16 * 257, wRightMotorSpeed: weak as u16 * 257 };
        // 0 = ok; 1167 = unplugged. Impulse triggers are not reachable through XInputSetState.
        // SAFETY: `v` is a valid XINPUT_VIBRATION for the call.
        if unsafe { XInputSetState(self.idx, &v) } != 0 {
            self.alive = false;
        }
    }
}

const BUSY_RETRY: Duration = Duration::from_secs(30);

pub struct WinBus {
    /// interfaces that turned out not to be a game pad: not opened again
    skip: HashSet<String>,
    /// interfaces that could not be opened (locked, still connecting): tried again after a pause
    busy: HashMap<String, Instant>,
}

impl WinBus {
    pub fn new() -> Self {
        WinBus { skip: HashSet::new(), busy: HashMap::new() }
    }
}

impl Bus for WinBus {
    fn scan(&mut self, have: &mut Vec<Box<dyn Pad>>) {
        let paths = sony_paths();
        self.skip.retain(|p| paths.contains(p));
        self.busy.retain(|p, _| paths.contains(p));
        let now = Instant::now();
        have.retain(|p| p.alive() && (!p.id().starts_with('\\') || paths.contains(&p.id())));
        for path in paths {
            if self.skip.contains(&path) || self.busy.get(&path).is_some_and(|t| now < *t) || have.iter().any(|p| p.id() == path) {
                continue;
            }
            match open_sony(&path) {
                Opened::Pad(p) => {
                    self.busy.remove(&path);
                    have.push(Box::new(p));
                }
                Opened::NotPad => {
                    self.skip.insert(path);
                }
                Opened::Busy => {
                    self.busy.insert(path, now + BUSY_RETRY);
                }
            }
        }
        for i in 0..4u32 {
            // SAFETY: XINPUT_STATE is plain data; all-zero is a valid initial value.
            let mut st: XINPUT_STATE = unsafe { std::mem::zeroed() };
            // SAFETY: `st` is a valid out-pointer for the call.
            let present = unsafe { XInputGetState(i, &mut st) } == 0;
            let id = format!("xinput{i}");
            let known = have.iter().any(|p| p.id() == id);
            if present && !known {
                have.push(Box::new(XPad { idx: i, alive: true }));
            } else if !present && known {
                have.retain(|p| p.id() != id);
            }
        }
    }
}
