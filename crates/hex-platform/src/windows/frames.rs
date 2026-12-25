//! Frames through Event Tracing for Windows: one session with a fixed name, a few event numbers, only the processes of the game.
//!
//! It needs an account in the group "Performance Log Users" (or an administrator), nothing else, and no process is ever opened. The
//! system filters before it writes: other programs do not even learn that somebody listens. A session outlives a crashed process,
//! so its name is fixed and [`WinFrames::clear`] ends it.

#![allow(unsafe_code, reason = "Win32 event tracing")]

use crate::caps::Support;
use crate::error::{PlatformError, Result};
use crate::frames::{ids, Decoder, FrameAccess, FrameEnd, FrameEvent, FrameReader, FrameSource, Provider, RawEvent};
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, ERROR_WMI_INSTANCE_NOT_FOUND};
use windows_sys::Win32::Security::{
    CheckTokenMembership, CreateWellKnownSid, EqualSid, GetTokenInformation, TokenUser, WinBuiltinAdministratorsSid, WinBuiltinPerfLoggingUsersSid,
    SECURITY_MAX_SID_SIZE, TOKEN_QUERY, TOKEN_USER, WELL_KNOWN_SID_TYPE,
};
use windows_sys::Win32::System::Diagnostics::Etw::*;
use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

pub struct WinFrames;

const NAME: &str = "HexLauncherFrames";

const DXGI: GUID = GUID::from_u128(0xca11c036_0102_4a2d_a6ad_f03cfed5d3c9);
const D3D9: GUID = GUID::from_u128(0x783aca0a_790e_4d7f_8451_aa850511c6b9);
const DXGKRNL: GUID = GUID::from_u128(0x802ec45a_1e99_4b83_9920_87c98277ba9d);
const FRAME_TYPES: GUID = GUID::from_u128(0xecaa4712_4644_442f_b94c_a32f6cf8a499);

/// What programs tell about themselves: provider, keyword, event numbers (`wevtutil gp <name> /ge` prints them).
const OWN: [(&GUID, u64, &[u16]); 3] = [
    (&DXGI, 0x2, &[ids::DXGI_START, ids::DXGI_STOP, ids::PLANES_START, ids::PLANES_STOP]),
    (&D3D9, 0x2, &[ids::D3D9_START, ids::D3D9_STOP]),
    (&FRAME_TYPES, 0x1, &[ids::PRESENT_TYPE, ids::FLIP_TYPE]),
];
const PRESENT: u64 = 0x800_0000;
const LEVEL: u8 = 4; // information

fn failed(what: &str, code: u32) -> PlatformError {
    PlatformError::Other(format!("{what}: {}", std::io::Error::from_raw_os_error(code as i32)))
}

fn wide_name() -> [u16; 32] {
    let mut n = [0u16; 32];
    n.iter_mut().zip(NAME.encode_utf16()).for_each(|(a, b)| *a = b);
    n
}

/// The properties with room for the name behind them, as the calls want it.
#[repr(C)]
struct Props {
    p: EVENT_TRACE_PROPERTIES,
    name: [u16; 128],
}

impl Props {
    fn new() -> Props {
        let mut p = EVENT_TRACE_PROPERTIES { BufferSize: 64, MinimumBuffers: 4, MaximumBuffers: 24, FlushTimer: 1, ..Default::default() };
        p.Wnode.BufferSize = std::mem::size_of::<Props>() as u32;
        p.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        p.Wnode.ClientContext = 1; // the performance counter
                                   // one row of buffers instead of one for every processor: a game sends a few hundred small events a second
        p.LogFileMode = EVENT_TRACE_REAL_TIME_MODE | EVENT_TRACE_NO_PER_PROCESSOR_BUFFERING;
        p.LoggerNameOffset = std::mem::offset_of!(Props, name) as u32;
        Props { p, name: [0; 128] }
    }

    fn control(&mut self, code: EVENT_TRACE_CONTROL) -> u32 {
        // SAFETY: the name is NUL-terminated, the properties say how large they are with the room behind them.
        unsafe { ControlTraceW(CONTROLTRACE_HANDLE { Value: 0 }, wide_name().as_ptr(), std::ptr::from_mut(self).cast(), code) }
    }
}

struct State {
    decoder: Decoder,
    events: Vec<FrameEvent>,
    pids: Vec<u32>,
    /// The thread that waits for events is over.
    over: bool,
}

struct Shared {
    freq: u64,
    state: Mutex<State>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn micros(&self, ticks: i64) -> u64 {
        (u128::from(ticks.max(0) as u64) * 1_000_000 / u128::from(self.freq)) as u64
    }
}

/// Events that nobody took: the helper stands still, and memory must not grow.
const MOST: usize = 200_000;

unsafe extern "system" fn on_event(record: *mut EVENT_RECORD) {
    // SAFETY: the system hands over a valid record; its context is the `Shared` that lives until the thread was joined.
    unsafe {
        let Some(e) = record.as_ref() else { return };
        let Some(shared) = e.UserContext.cast::<Shared>().as_ref() else { return };
        let h = &e.EventHeader;
        let is = |g: &GUID| h.ProviderId.data1 == g.data1 && h.ProviderId.data2 == g.data2 && h.ProviderId.data4 == g.data4;
        let provider = match () {
            () if is(&DXGI) => Provider::Dxgi,
            () if is(&D3D9) => Provider::D3d9,
            () if is(&DXGKRNL) => Provider::DxgKrnl,
            () if is(&FRAME_TYPES) => Provider::FrameTypes,
            () => return,
        };
        let data = if e.UserData.is_null() { &[][..] } else { std::slice::from_raw_parts(e.UserData.cast::<u8>(), usize::from(e.UserDataLength)) };
        let raw = RawEvent {
            provider,
            id: h.EventDescriptor.Id,
            narrow: u32::from(h.Flags) & EVENT_HEADER_FLAG_32_BIT_HEADER != 0,
            at: shared.micros(h.TimeStamp),
            pid: h.ProcessId,
            tid: h.ThreadId,
            data,
        };
        let mut s = shared.lock();
        if s.pids.contains(&raw.pid) && s.events.len() < MOST {
            if let Some(f) = s.decoder.read(&raw) {
                s.events.push(f);
            }
        }
    }
}

/// `EVENT_FILTER_EVENT_ID` with room for the numbers used here.
#[repr(C)]
struct IdFilter {
    only: u8,
    reserved: u8,
    count: u16,
    ids: [u16; 4],
}

struct Reader {
    session: CONTROLTRACE_HANDLE,
    trace: PROCESSTRACE_HANDLE,
    thread: Option<JoinHandle<()>>,
    shared: Arc<Shared>,
    pids: Vec<u32>,
    wide: bool,
}

impl Reader {
    fn enable(&self, provider: &GUID, keyword: u64, events: &[u16], of: &[u32]) -> Result<()> {
        let mut f = IdFilter { only: 1, reserved: 0, count: events.len() as u16, ids: [0; 4] };
        f.ids.iter_mut().zip(events).for_each(|(a, b)| *a = *b);
        let by_id = EVENT_FILTER_DESCRIPTOR { Ptr: std::ptr::from_ref(&f) as u64, Size: 4 + 2 * events.len() as u32, Type: EVENT_FILTER_TYPE_EVENT_ID };
        let by_pid = EVENT_FILTER_DESCRIPTOR { Ptr: of.as_ptr() as u64, Size: std::mem::size_of_val(of) as u32, Type: EVENT_FILTER_TYPE_PID };
        let mut both = [by_id, by_pid];
        let p = ENABLE_TRACE_PARAMETERS {
            Version: ENABLE_TRACE_PARAMETERS_VERSION_2,
            EnableFilterDesc: both.as_mut_ptr(),
            // the system takes eight processes at most; `on_event` looks at the number again
            FilterDescCount: if of.is_empty() || of.len() > 8 { 1 } else { 2 },
            ..Default::default()
        };
        // SAFETY: the session is ours and open; parameters, descriptors and what they point to live until the call is back.
        let r = unsafe { EnableTraceEx2(self.session, provider, EVENT_CONTROL_CODE_ENABLE_PROVIDER, LEVEL, keyword, 0, 0, &p) };
        if r == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(failed("frame events", r))
        }
    }

    /// Ends the session and waits for what is still on its way.
    fn close(&mut self) -> FrameEnd {
        let Some(t) = self.thread.take() else { return FrameEnd::default() };
        let broken = self.shared.lock().over;
        let mut p = Props::new();
        let stopped = p.control(EVENT_TRACE_CONTROL_STOP) == ERROR_SUCCESS;
        // SAFETY: the handle came from OpenTraceW and is closed once, here. While the session still runs that ends the thread; after a
        // stop the thread ends by itself, when everything was handed over.
        let shut = || unsafe { CloseTrace(self.trace) };
        if !stopped {
            shut();
        }
        let _ = t.join();
        if stopped {
            shut();
        }
        let lost = stopped && (p.p.EventsLost > 0 || p.p.RealTimeBuffersLost > 0);
        FrameEnd { events: std::mem::take(&mut self.shared.lock().events), lost, broken: broken || !stopped }
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        self.close();
    }
}

impl FrameReader for Reader {
    fn now(&self) -> u64 {
        let mut t = 0;
        // SAFETY: writes one integer.
        unsafe { QueryPerformanceCounter(&mut t) };
        self.shared.micros(t)
    }

    fn front(&self, of: &[u32]) -> Option<u32> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetForegroundWindow, GetWindowThreadProcessId};
        let class: Vec<u16> = "Windows.UI.Core.CoreWindow\0".encode_utf16().collect();
        let owner = |w| {
            let mut pid = 0;
            // SAFETY: a window that is gone gives 0; writes one integer.
            unsafe { GetWindowThreadProcessId(w, &mut pid) };
            Some(pid).filter(|p| of.contains(p))
        };
        // SAFETY: both calls only look; a null window is allowed as a parent, but it would search the desktop.
        unsafe {
            let w = GetForegroundWindow();
            if w.is_null() {
                return None;
            }
            // a Store app of the old kind sits in a frame that belongs to Windows
            owner(w).or_else(|| Some(FindWindowExW(w, null_mut(), class.as_ptr(), null())).filter(|c| !c.is_null()).and_then(owner))
        }
    }

    fn watch(&mut self, pids: &[u32]) -> Result<()> {
        if self.pids == pids {
            return Ok(());
        }
        self.pids = pids.to_vec();
        self.shared.lock().pids = pids.to_vec();
        if pids.is_empty() {
            return Ok(()); // the filter would let everybody in; what is on hears of nobody new
        }
        for (g, keyword, events) in OWN {
            self.enable(g, keyword, events, pids)?;
        }
        Ok(())
    }

    fn widen(&mut self) -> Result<()> {
        if self.wide {
            return Ok(());
        }
        self.wide = true;
        // the core speaks for all processes, so the system cannot sort them for us
        self.enable(&DXGKRNL, PRESENT, &[ids::KERNEL_PRESENT], &[])
    }

    fn take(&mut self) -> Vec<FrameEvent> {
        std::mem::take(&mut self.shared.lock().events)
    }

    fn finish(mut self: Box<Self>) -> FrameEnd {
        self.close()
    }
}

/// `f` with one of the groups every Windows has.
fn with_group<T>(which: WELL_KNOWN_SID_TYPE, f: impl FnOnce(*mut core::ffi::c_void) -> T) -> Option<T> {
    let mut sid = [0u32; (SECURITY_MAX_SID_SIZE as usize).div_ceil(4)];
    let mut len = std::mem::size_of_val(&sid) as u32;
    // SAFETY: the buffer is as large as said.
    (unsafe { CreateWellKnownSid(which, null_mut(), sid.as_mut_ptr().cast(), &mut len) } != 0).then(|| f(sid.as_mut_ptr().cast()))
}

/// This process may act as a member of the group.
fn acts_in(which: WELL_KNOWN_SID_TYPE) -> bool {
    with_group(which, |sid| {
        let mut yes = 0;
        // SAFETY: no token means that of this process; writes one integer.
        unsafe { CheckTokenMembership(null_mut(), sid, &mut yes) != 0 && yes != 0 }
    })
    .unwrap_or(false)
}

/// `f` with the account this process runs as.
fn with_me<T>(f: impl FnOnce(*mut core::ffi::c_void) -> T) -> Option<T> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    let mut token = null_mut();
    let mut buf = [0u64; 32];
    let mut len = 0;
    // SAFETY: the token of our own process, closed right after; the buffer is aligned and as large as said, and the account inside of it
    // is used only while it lives.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let ok = GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), std::mem::size_of_val(&buf) as u32, &mut len) != 0;
        CloseHandle(token);
        ok.then(|| f((*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid))
    }
}

/// The group's name in the language of this Windows.
fn group_name() -> Option<Vec<u16>> {
    use windows_sys::Win32::Security::LookupAccountSidW;
    with_group(WinBuiltinPerfLoggingUsersSid, |sid| {
        let (mut name, mut domain, mut kind) = ([0u16; 257], [0u16; 257], 0);
        let (mut n, mut d) = (name.len() as u32, domain.len() as u32);
        // SAFETY: buffers are as large as said.
        let ok = unsafe { LookupAccountSidW(null(), sid, name.as_mut_ptr(), &mut n, domain.as_mut_ptr(), &mut d, &mut kind) != 0 };
        ok.then(|| name[..n as usize].iter().copied().chain([0]).collect())
    })?
}

/// The account stands in the group's list, whatever this process knows of it.
fn is_listed() -> bool {
    use windows_sys::Win32::NetworkManagement::NetManagement::{NetApiBufferFree, NetLocalGroupGetMembers, LOCALGROUP_MEMBERS_INFO_0, MAX_PREFERRED_LENGTH};
    let Some(group) = group_name() else { return false };
    let (mut buf, mut read, mut all) = (null_mut(), 0, 0);
    // SAFETY: the system allocates the list and says how long it is; it is freed once, after the last look at it.
    unsafe {
        let r = NetLocalGroupGetMembers(null(), group.as_ptr(), 0, &mut buf, MAX_PREFERRED_LENGTH, &mut read, &mut all, null_mut());
        if r != 0 || buf.is_null() {
            return false;
        }
        let list = std::slice::from_raw_parts(buf.cast::<LOCALGROUP_MEMBERS_INFO_0>(), read as usize);
        let found = with_me(|me| list.iter().any(|m| EqualSid(m.lgrmi0_sid, me) != 0)).unwrap_or(false);
        NetApiBufferFree(buf.cast());
        found
    }
}

/// The account of a person behind `S-1-5-21-...`, handed to `f`. Groups, services and nonsense are refused: this comes in on a command line.
fn with_person<T>(text: &str, f: impl FnOnce(*mut core::ffi::c_void) -> T) -> Option<T> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Authorization::ConvertStringSidToSidW;
    use windows_sys::Win32::Security::{LookupAccountSidW, SidTypeUser};
    if text.len() > 184 || !text.starts_with("S-1-") || !text[4..].bytes().all(|b| b.is_ascii_digit() || b == b'-') {
        return None;
    }
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let (mut sid, mut name, mut domain, mut kind) = (null_mut(), [0u16; 257], [0u16; 257], 0);
    let (mut n, mut d) = (name.len() as u32, domain.len() as u32);
    // SAFETY: the text is NUL-terminated, buffers are as large as said; the account is freed once, after its last use.
    unsafe {
        if ConvertStringSidToSidW(wide.as_ptr(), &mut sid) == 0 {
            return None;
        }
        let known = LookupAccountSidW(null(), sid, name.as_mut_ptr(), &mut n, domain.as_mut_ptr(), &mut d, &mut kind) != 0;
        let r = (known && kind == SidTypeUser).then(|| f(sid));
        LocalFree(sid);
        r
    }
}

impl FrameSource for WinFrames {
    fn support(&self) -> Support {
        Support::Full
    }

    fn access(&self) -> FrameAccess {
        if acts_in(WinBuiltinPerfLoggingUsersSid) || acts_in(WinBuiltinAdministratorsSid) {
            FrameAccess::Given
        } else if is_listed() {
            FrameAccess::AfterSignIn
        } else {
            FrameAccess::Missing
        }
    }

    fn open(&self) -> Result<Box<dyn FrameReader>> {
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetPriorityClass, BELOW_NORMAL_PRIORITY_CLASS};
        self.clear()?;
        let (mut session, mut p, mut freq) = (CONTROLTRACE_HANDLE { Value: 0 }, Props::new(), 0i64);
        // SAFETY: name and properties as in `control`; the other calls touch our own process and one integer.
        let r = unsafe {
            SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
            QueryPerformanceFrequency(&mut freq);
            StartTraceW(&mut session, wide_name().as_ptr(), std::ptr::from_mut(&mut p).cast())
        };
        if r != ERROR_SUCCESS {
            return Err(failed("frame session", r));
        }
        let state = State { decoder: Decoder::default(), events: Vec::new(), pids: Vec::new(), over: false };
        let shared = Arc::new(Shared { freq: freq.max(1) as u64, state: Mutex::new(state) });
        let mut name = wide_name();
        let mut log = EVENT_TRACE_LOGFILEW { LoggerName: name.as_mut_ptr(), Context: Arc::as_ptr(&shared).cast_mut().cast(), ..Default::default() };
        log.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD | PROCESS_TRACE_MODE_RAW_TIMESTAMP;
        log.Anonymous2.EventRecordCallback = Some(on_event);
        // SAFETY: the log description lives until the call is back; its context is kept alive by the thread below.
        let trace = unsafe { OpenTraceW(&mut log) };
        if trace.Value == u64::MAX {
            let e = std::io::Error::last_os_error();
            let _ = self.clear();
            return Err(PlatformError::Other(format!("frame events: {e}")));
        }
        let (mine, handle) = (shared.clone(), trace.Value);
        let thread = std::thread::spawn(move || {
            // SAFETY: a handle of OpenTraceW; `mine` keeps the context alive until no more events come.
            unsafe { ProcessTrace(&PROCESSTRACE_HANDLE { Value: handle }, 1, null(), null()) };
            mine.lock().over = true;
        });
        Ok(Box::new(Reader { session, trace, thread: Some(thread), shared, pids: Vec::new(), wide: false }))
    }

    fn account(&self) -> Option<String> {
        use windows_sys::Win32::Foundation::LocalFree;
        use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
        with_me(|me| {
            let mut text = null_mut();
            // SAFETY: the system allocates a NUL-terminated text, which is read and then freed once.
            unsafe {
                if ConvertSidToStringSidW(me, &mut text) == 0 {
                    return None;
                }
                let len = (0..).take_while(|i| *text.add(*i) != 0).count();
                let s = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
                LocalFree(text.cast());
                Some(s)
            }
        })?
    }

    fn allow(&self, account: &str, on: bool) -> Result<()> {
        use windows_sys::Win32::Foundation::{ERROR_MEMBER_IN_ALIAS, ERROR_MEMBER_NOT_IN_ALIAS};
        use windows_sys::Win32::NetworkManagement::NetManagement::{NetLocalGroupAddMembers, NetLocalGroupDelMembers, LOCALGROUP_MEMBERS_INFO_0};
        let group = group_name().ok_or_else(|| PlatformError::Other("this Windows has no such group".into()))?;
        let code = with_person(account, |sid| {
            let member = LOCALGROUP_MEMBERS_INFO_0 { lgrmi0_sid: sid };
            let member = std::ptr::from_ref(&member).cast();
            // SAFETY: a NUL-terminated name and one entry whose account lives until the call is back.
            unsafe {
                if on {
                    NetLocalGroupAddMembers(null(), group.as_ptr(), 0, member, 1)
                } else {
                    NetLocalGroupDelMembers(null(), group.as_ptr(), 0, member, 1)
                }
            }
        });
        match code {
            Some(ERROR_SUCCESS | ERROR_MEMBER_IN_ALIAS | ERROR_MEMBER_NOT_IN_ALIAS) => Ok(()),
            Some(code) => Err(failed("the right to see frames", code)),
            None => Err(PlatformError::Other("not the account of a person".into())),
        }
    }

    fn clear(&self) -> Result<()> {
        match Props::new().control(EVENT_TRACE_CONTROL_STOP) {
            ERROR_SUCCESS | ERROR_WMI_INSTANCE_NOT_FOUND => Ok(()),
            code => Err(failed("old frame session", code)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_calls_expect_in_memory() {
        assert_eq!(std::mem::offset_of!(IdFilter, ids), 4);
        assert_eq!(std::mem::offset_of!(Props, name), std::mem::size_of::<EVENT_TRACE_PROPERTIES>());
        assert!(NAME.len() < 32 && OWN.iter().all(|(_, _, e)| e.len() <= 4));
    }

    /// Only looks: at the token of this process and at the list of the group.
    #[test]
    fn this_account_gets_an_answer() {
        assert!(group_name().is_some_and(|n| n.len() > 1));
        println!("{:?}, listed: {}", WinFrames.access(), is_listed());
    }

    /// Looks accounts up, changes no group.
    #[test]
    fn only_the_account_of_a_person_gets_the_right() {
        let me = WinFrames.account().unwrap();
        assert!(me.starts_with("S-1-"), "{me}");
        // SAFETY: both accounts live as long as the closures run.
        let mine = with_person(&me, |sid| with_me(|m| unsafe { EqualSid(sid, m) != 0 }));
        assert!(mine.is_none_or(|same| same == Some(true)), "a service account, or the very same one");
        // administrators, everyone, the system, nobody, and no accounts at all
        for bad in ["S-1-5-32-544", "S-1-1-0", "S-1-5-18", "S-1-5-21-1-2-3-4", "", "S-1-", "me", "S-1-5-32-544 & calc", "S-1-é"] {
            assert!(with_person(bad, |_| ()).is_none(), "{bad}");
        }
    }

    /// An event as the system hands it over, without a session.
    #[test]
    fn a_record_becomes_a_frame_of_a_watched_process_only() {
        let state = State { decoder: Decoder::default(), events: Vec::new(), pids: vec![7], over: false };
        let shared = Shared { freq: 10_000_000, state: Mutex::new(state) };
        let mut start = [&0x1000u64.to_le_bytes()[..], &0u32.to_le_bytes(), &1u32.to_le_bytes(), &[0; 8]].concat();
        let mut stop = 0u32.to_le_bytes();
        for pid in [7, 8] {
            for (id, data) in [(42, &mut start[..]), (43, &mut stop[..])] {
                let mut r = EVENT_RECORD::default();
                r.EventHeader.ProviderId = DXGI;
                r.EventHeader.EventDescriptor.Id = id;
                r.EventHeader.ProcessId = pid;
                r.EventHeader.ThreadId = 1;
                r.EventHeader.TimeStamp = 5_000_000;
                r.UserData = data.as_mut_ptr().cast();
                r.UserDataLength = data.len() as u16;
                r.UserContext = std::ptr::from_ref(&shared).cast_mut().cast();
                // SAFETY: a complete record whose data and context live here.
                unsafe { on_event(&mut r) };
            }
        }
        let shown = FrameEvent::Shown { at: 500_000, pid: 7, api: crate::frames::FrameApi::Dxgi, chain: 0x1000 };
        assert_eq!(shared.lock().events, [shown]);
    }
}
