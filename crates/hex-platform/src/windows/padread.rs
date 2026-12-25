//! Pads read from the background: XInput for Xbox pads (and everything Steam or a driver shows as one), HID input reports for Sony pads
//! and the Switch Pro controller. A pad that is there both ways reports the same buttons twice, which the caller puts together.

use super::gamepad::{hid_paths, wide, Handle, DS4_PIDS, DUALSENSE_PIDS};
use crate::caps::Support;
use crate::error::Result;
use crate::gamepad::SONY_VID;
use crate::padread::{sony_frame, switch_frame, xinput_frame, PadFrame, PadReader, PadSession};
use crate::surface::Bell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Register_Notification, CM_Unregister_Notification, CM_NOTIFY_ACTION, CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL, CM_NOTIFY_EVENT_DATA, CM_NOTIFY_FILTER,
    CM_NOTIFY_FILTER_FLAG_ALL_INTERFACE_CLASSES, CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE, CR_SUCCESS, HCMNOTIFICATION,
};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{HidD_GetAttributes, HIDD_ATTRIBUTES};
use windows_sys::Win32::Foundation::{GetLastError, ERROR_IO_INCOMPLETE, ERROR_IO_PENDING, GENERIC_READ, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, ReadFile, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows_sys::Win32::System::Threading::CreateEventW;
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};

const NINTENDO_VID: u16 = 0x057E;
const SWITCH_PRO: u16 = 0x2009;
/// Looking for new pads: asking an empty XInput slot takes long, and so does the list of HID devices. With [`PadSession::wake_by`]
/// only for a while after the system has told of a new device: XInput knows a pad a moment later.
const RESCAN: Duration = Duration::from_secs(2);
const LATE: Duration = Duration::from_secs(5);

#[derive(Clone, Copy)]
enum Kind {
    DualSense,
    DualShock4,
    SwitchPro,
}

/// What the system writes to while a read is under way: on the heap, so moving a [`Hid`] does not move it.
struct Pending {
    ov: OVERLAPPED,
    buf: [u8; 1024],
}

/// One HID pad with one read always under way.
struct Hid {
    path: String,
    kind: Kind,
    h: Handle,
    _event: Handle,
    io: Box<Pending>,
    reading: bool,
    alive: bool,
    last: PadFrame,
}
// SAFETY: the raw pointers inside `OVERLAPPED` point into this struct's own box and handles; everything is used by one thread at a time.
unsafe impl Send for Hid {}

impl Hid {
    fn open(path: &str, id: u64) -> Option<Hid> {
        // SAFETY: `w` is NUL-terminated and outlives the call; handles are checked and owned by `Handle`; out-structs are locals.
        unsafe {
            let w = wide(path);
            let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
            let h = CreateFileW(w.as_ptr(), GENERIC_READ, share, std::ptr::null(), OPEN_EXISTING, FILE_FLAG_OVERLAPPED, std::ptr::null_mut());
            if h == INVALID_HANDLE_VALUE || h.is_null() {
                return None;
            }
            let h = Handle(h);
            let mut at: HIDD_ATTRIBUTES = std::mem::zeroed();
            at.Size = std::mem::size_of::<HIDD_ATTRIBUTES>() as u32;
            if !HidD_GetAttributes(h.0, &mut at) {
                return None;
            }
            let kind = match (at.VendorID, at.ProductID) {
                (SONY_VID, p) if DUALSENSE_PIDS.contains(&p) => Kind::DualSense,
                (SONY_VID, p) if DS4_PIDS.contains(&p) => Kind::DualShock4,
                (NINTENDO_VID, SWITCH_PRO) => Kind::SwitchPro,
                _ => return None,
            };
            let ev = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
            if ev.is_null() {
                return None;
            }
            let mut io = Box::new(Pending { ov: std::mem::zeroed(), buf: [0; 1024] });
            io.ov.hEvent = ev;
            let last = PadFrame { id, ..Default::default() };
            Some(Hid { path: path.to_string(), kind, h, _event: Handle(ev), io, reading: false, alive: true, last })
        }
    }

    fn take(&mut self, n: usize) {
        let r = &self.io.buf[..n.min(self.io.buf.len())];
        let f = match self.kind {
            Kind::DualSense => sony_frame(true, r),
            Kind::DualShock4 => sony_frame(false, r),
            Kind::SwitchPro => switch_frame(r),
        };
        if let Some(f) = f {
            self.last = PadFrame { id: self.last.id, ..f };
        }
    }

    /// Takes every report that has come in; the newest one stays. A pad at 1000 Hz has about ten waiting.
    fn poll(&mut self) {
        for _ in 0..40 {
            let mut n = 0u32;
            // SAFETY: buffer, OVERLAPPED and event live in `self` until the read is over: a pending one is cancelled and waited for in
            // Drop, and no second read starts before the first has finished.
            unsafe {
                let p = &mut *self.io;
                if !self.reading {
                    if ReadFile(self.h.0, p.buf.as_mut_ptr(), p.buf.len() as u32, std::ptr::null_mut(), &mut p.ov) == 0 && GetLastError() != ERROR_IO_PENDING {
                        self.alive = false;
                        return;
                    }
                    self.reading = true;
                }
                if GetOverlappedResult(self.h.0, &p.ov, &mut n, 0) == 0 {
                    if GetLastError() != ERROR_IO_INCOMPLETE {
                        (self.reading, self.alive) = (false, false);
                    }
                    return;
                }
            }
            self.reading = false;
            self.take(n as usize);
        }
    }
}

impl Drop for Hid {
    fn drop(&mut self) {
        if self.reading {
            let mut n = 0u32;
            // SAFETY: the read is ours; after the waiting call the system no longer writes into the buffer.
            unsafe {
                CancelIoEx(self.h.0, &self.io.ov);
                GetOverlappedResult(self.h.0, &self.io.ov, &mut n, 1);
            }
        }
    }
}

#[derive(Default)]
struct Plugged {
    new: AtomicBool,
    bell: Mutex<Option<Bell>>,
}

/// The system tells of every device that is plugged in, whatever way the pad comes.
struct Hotplug {
    handle: HCMNOTIFICATION,
    told: Arc<Plugged>,
}
// SAFETY: the handle may be given back from any thread; `Plugged` is shared safely.
unsafe impl Send for Hotplug {}

unsafe extern "system" fn plugged(_: HCMNOTIFICATION, to: *const c_void, what: CM_NOTIFY_ACTION, _: *const CM_NOTIFY_EVENT_DATA, _: u32) -> u32 {
    if what == CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL {
        // SAFETY: the pointer given in `Hotplug::new`; `Drop` waits for calls under way before it lets go of it.
        let to = unsafe { &*to.cast::<Plugged>() };
        to.new.store(true, Ordering::SeqCst);
        if let Some(b) = &*to.bell.lock().unwrap_or_else(PoisonError::into_inner) {
            b.ring();
        }
    }
    0
}

impl Hotplug {
    fn new() -> Option<Hotplug> {
        let told = Arc::new(Plugged::default());
        let (mut handle, mut f) = (std::ptr::null_mut(), CM_NOTIFY_FILTER::default());
        f.cbSize = std::mem::size_of::<CM_NOTIFY_FILTER>() as u32;
        (f.Flags, f.FilterType) = (CM_NOTIFY_FILTER_FLAG_ALL_INTERFACE_CLASSES, CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE);
        // SAFETY: a filter that lives until the call returns, and a pointer that stays good until `Drop` has ended the calls.
        let r = unsafe { CM_Register_Notification(&f, Arc::as_ptr(&told).cast(), Some(plugged), &mut handle) };
        (r == CR_SUCCESS && !handle.is_null()).then_some(Hotplug { handle, told })
    }
}

impl Drop for Hotplug {
    fn drop(&mut self) {
        // SAFETY: registered in `new`, given back once; afterwards nothing calls any more.
        unsafe { CM_Unregister_Notification(self.handle) };
    }
}

struct Session {
    hid: Vec<Hid>,
    slots: [bool; 4],
    scanned: Option<Instant>,
    next: u64,
    hotplug: Option<Hotplug>,
    /// New pads are looked for until then.
    until: Instant,
}

fn slot(i: u32) -> Option<PadFrame> {
    // SAFETY: XINPUT_STATE is plain data (all-zero is valid) and `st` is a valid out-pointer.
    let g = unsafe {
        let mut st: XINPUT_STATE = std::mem::zeroed();
        if XInputGetState(i, &mut st) != 0 {
            return None;
        }
        st.Gamepad
    };
    let f = xinput_frame(g.wButtons, (g.bLeftTrigger, g.bRightTrigger), (g.sThumbLX, g.sThumbLY), (g.sThumbRX, g.sThumbRY));
    Some(PadFrame { id: u64::from(i), ..f })
}

impl PadSession for Session {
    fn read(&mut self) -> Vec<PadFrame> {
        let new = self.hotplug.as_ref().is_some_and(|h| h.told.new.swap(false, Ordering::SeqCst));
        if new {
            self.until = Instant::now() + LATE;
        }
        let due = self.hotplug.is_none() || Instant::now() < self.until;
        let look = new || self.scanned.is_none_or(|t| due && t.elapsed() >= RESCAN);
        if look {
            self.scanned = Some(Instant::now());
            for path in hid_paths(&["054c", "vid_057e&pid_2009", "0002057e_pid&2009"]) {
                if !self.hid.iter().any(|h| h.path == path) {
                    self.next += 1;
                    self.hid.extend(Hid::open(&path, 100 + self.next));
                }
            }
        }
        let mut out = Vec::with_capacity(4);
        for (i, there) in (0u32..).zip(self.slots.iter_mut()) {
            if *there || look {
                let f = slot(i);
                *there = f.is_some();
                out.extend(f);
            }
        }
        self.hid.iter_mut().for_each(Hid::poll);
        self.hid.retain(|h| h.alive);
        out.extend(self.hid.iter().map(|h| h.last));
        out
    }

    fn sleeps(&self) -> bool {
        let told = self.hotplug.as_ref().is_some_and(|h| !h.told.new.load(Ordering::SeqCst));
        told && self.scanned.is_some() && self.hid.is_empty() && self.slots == [false; 4] && Instant::now() >= self.until
    }

    /// Only who wants to sleep lets the system tell; everybody else looks every two seconds.
    fn wake_by(&mut self, bell: Bell) {
        if self.hotplug.is_none() {
            // told first, looked after: what comes in between is not missed. A pad that is just waking up is there a moment later
            self.hotplug = Hotplug::new();
            self.until = Instant::now() + LATE;
        }
        if let Some(h) = &self.hotplug {
            *h.told.bell.lock().unwrap_or_else(PoisonError::into_inner) = Some(bell);
        }
    }
}

pub struct WinPads;

impl PadReader for WinPads {
    fn support(&self) -> Support {
        Support::Partial("Xbox, Sony and Switch Pro pads, and every pad that is there as an Xbox one")
    }
    fn open(&self) -> Result<Box<dyn PadSession>> {
        Ok(Box::new(Session { hid: Vec::new(), slots: [false; 4], scanned: None, next: 0, hotplug: None, until: Instant::now() }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Against whatever is plugged in here: nothing waits, nothing crashes, a session can be closed with a read under way.
    #[test]
    fn a_session_never_waits() {
        let mut s = WinPads.open().unwrap();
        s.read();
        let t = Instant::now();
        for _ in 0..50 {
            for f in s.read() {
                assert!([f.left.0, f.left.1, f.right.0, f.right.1].iter().all(|v| v.abs() <= 1.0));
            }
        }
        // a read that waits would wait for somebody to touch the pad; how busy this PC is does not matter
        assert!(t.elapsed() < Duration::from_secs(20), "{:?}", t.elapsed());
    }

    #[test]
    fn a_new_device_rings_and_is_looked_for() {
        let told = Hotplug::new().expect("Windows tells of new devices").told.clone();
        assert!(!told.new.load(Ordering::SeqCst));
        let rung = Arc::new(AtomicBool::new(false));
        let r = rung.clone();
        *told.bell.lock().unwrap() = Some(Bell::new(move || r.store(true, Ordering::SeqCst)));
        let call = |what| {
            // SAFETY: as Windows calls it; the pointer outlives the call.
            unsafe { plugged(std::ptr::null_mut(), Arc::as_ptr(&told).cast(), what, std::ptr::null(), 0) }
        };
        call(CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL + 1);
        assert!(!rung.load(Ordering::SeqCst), "one that goes is seen when it is read");
        call(CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL);
        assert!(rung.load(Ordering::SeqCst) && told.new.load(Ordering::SeqCst));
    }

    #[test]
    fn without_a_pad_nobody_has_to_look() {
        let far = Instant::now() - Duration::from_secs(1);
        let mut s = Session { hid: Vec::new(), slots: [false; 4], scanned: Some(far), next: 0, hotplug: Hotplug::new(), until: far };
        assert!(s.sleeps());
        s.slots[2] = true;
        assert!(!s.sleeps(), "a pad has to be asked");
        s.slots[2] = false;
        s.hotplug.as_ref().unwrap().told.new.store(true, Ordering::SeqCst);
        assert!(!s.sleeps(), "something has come");
        s.read();
        assert!(!s.sleeps(), "it may take a moment to be there");
        s.hotplug = None;
        assert!(!s.sleeps(), "nobody would tell");
        // as the pointer of the pad and the look after a game have it: nothing is registered, and new pads are looked for all the time
        s.scanned = Some(Instant::now() - RESCAN);
        s.read();
        assert!(s.hotplug.is_none() && s.scanned.unwrap().elapsed() < RESCAN);
        s.wake_by(Bell::new(|| {}));
        assert!(s.hotplug.is_some() && !s.sleeps());
    }
}
