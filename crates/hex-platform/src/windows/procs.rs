//! Read-only process listing for game tracking (Windows).
//!
//! ANTI-CHEAT SAFETY: nothing here opens a process handle (no OpenProcess, no module snapshots, no
//! memory or token access). The list (names, pids, parents) comes from `NtQuerySystemInformation(SystemBasicProcessInformation)`,
//! or before Windows 11 24H2 from one `CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS)`, and the image path of each pid from
//! `NtQuerySystemInformation(SystemProcessIdInformation)`, which asks the kernel by pid and needs no handle (it is what Task
//! Manager uses). Vanguard / EAAC / BattlEye therefore never see Hex Launcher touch a game process.
//!
//! The list is read again and again beside a running game. Toolhelp has the kernel walk every thread of the computer for it, which is
//! nearly all of the cost; the basic list does not. A path is asked for once per process and remembered while the process is in the list.

use crate::caps::ProcInfo;
use crate::clientwin::ClientProc;
use std::collections::HashMap;
use std::ffi::c_void;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{GetLogicalDrives, QueryDosDeviceW};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};

#[repr(C)]
struct UnicodeString {
    length: u16,
    maximum_length: u16,
    buffer: *mut u16,
}

#[repr(C)]
struct SystemProcessIdInformation {
    process_id: usize,
    image_name: UnicodeString,
}

/// An entry of `SystemBasicProcessInformation`.
#[repr(C)]
struct SystemBasicProcessInformation {
    next: u32,
    pid: usize,
    parent: usize,
    /// Never given out twice, unlike a pid.
    sequence: u64,
    name: UnicodeString,
}

#[link(name = "ntdll")]
extern "system" {
    fn NtQuerySystemInformation(class: u32, info: *mut c_void, len: u32, ret_len: *mut u32) -> i32;
}

const SYSTEM_BASIC_PROCESS_INFORMATION: u32 = 252;
const SYSTEM_PROCESS_ID_INFORMATION: u32 = 88;
const STATUS_INFO_LENGTH_MISMATCH: i32 = 0xC0000004u32 as i32;

/// `\Device\HarddiskVolume3` -> `C:` for every drive letter.
fn device_map() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for letter in b'A'..=b'Z' {
        let name: [u16; 3] = [letter as u16, b':' as u16, 0];
        let mut buf = [0u16; 512];
        // SAFETY: `name` is NUL-terminated and `buf` has the length passed.
        let n = unsafe { QueryDosDeviceW(name.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
        if n == 0 {
            continue;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(0);
        let dev = String::from_utf16_lossy(&buf[..end]);
        out.push((dev.to_lowercase(), format!("{}:", letter as char)));
    }
    out
}

fn nt_image_path(pid: u32) -> Option<String> {
    let mut cap_u16 = 520usize;
    for _ in 0..2 {
        let mut buf = vec![0u16; cap_u16];
        let mut info = SystemProcessIdInformation {
            process_id: pid as usize,
            image_name: UnicodeString { length: 0, maximum_length: (cap_u16 * 2).min(u16::MAX as usize - 1) as u16, buffer: buf.as_mut_ptr() },
        };
        let mut ret = 0u32;
        // SAFETY: `info` and `buf` are valid for the call; the size passed is that of `info`.
        let st = unsafe {
            NtQuerySystemInformation(
                SYSTEM_PROCESS_ID_INFORMATION,
                &mut info as *mut _ as *mut c_void,
                std::mem::size_of::<SystemProcessIdInformation>() as u32,
                &mut ret,
            )
        };
        if st == STATUS_INFO_LENGTH_MISMATCH {
            // the kernel put the needed byte count into maximum_length
            let need = (info.image_name.maximum_length as usize / 2).max(cap_u16 * 2);
            cap_u16 = need.min(32000);
            continue;
        }
        if st < 0 || info.image_name.length == 0 {
            return None;
        }
        let n = info.image_name.length as usize / 2;
        return Some(std::ffi::OsString::from_wide(&buf[..n.min(buf.len())]).to_string_lossy().into_owned());
    }
    None
}

fn to_dos(nt: &str, map: &[(String, String)]) -> PathBuf {
    let low = nt.to_lowercase();
    for (dev, letter) in map {
        if low.starts_with(dev.as_str()) && low.as_bytes().get(dev.len()) == Some(&b'\\') {
            return PathBuf::from(format!("{}{}", letter, &nt[dev.len()..]));
        }
    }
    PathBuf::from(nt)
}

pub fn snapshot() -> Vec<ProcInfo> {
    snapshot_with_parents().into_iter().map(|p| p.info).collect()
}

/// The same list with the pid of each parent.
pub fn snapshot_with_parents() -> Vec<ClientProc> {
    quick().unwrap_or_else(documented)
}

/// `None`: this Windows does not know the basic list.
fn quick() -> Option<Vec<ClientProc>> {
    let buf = basic_list()?;
    let list = KNOWN.lock().unwrap_or_else(PoisonError::into_inner).name(&buf);
    // whatever a later Windows makes of these numbers: a list without ourselves is none
    let me = std::process::id();
    list.iter().any(|p| p.info.pid == me && p.info.image.is_some()).then_some(list)
}

fn documented() -> Vec<ClientProc> {
    let mut out = Vec::new();
    let map = device_map();
    // SAFETY: a snapshot handle is checked and closed; PROCESSENTRY32W is zeroed with dwSize set before use.
    unsafe {
        let h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if h == INVALID_HANDLE_VALUE || h.is_null() {
            return out;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(h, &mut e);
        while ok != 0 {
            let end = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            let name = String::from_utf16_lossy(&e.szExeFile[..end]);
            let pid = e.th32ProcessID;
            let image = if pid > 4 { nt_image_path(pid).map(|p| to_dos(&p, &map)) } else { None };
            out.push(ClientProc { info: ProcInfo { pid, name, image }, parent: e.th32ParentProcessID });
            ok = Process32NextW(h, &mut e);
        }
        CloseHandle(h); // the snapshot handle only, never a process handle
    }
    out
}

/// The paths of the processes that were in the last basic list.
static KNOWN: Mutex<Known> = Mutex::new(Known { paths: None, devices: Vec::new(), drives: 0, since: None });

struct Known {
    /// By sequence number.
    paths: Option<HashMap<u64, PathBuf>>,
    devices: Vec<(String, String)>,
    /// The letters that were there when `devices` was read.
    drives: u32,
    since: Option<Instant>,
}

/// So long a letter that was given to another volume could show up in an old path.
const FORGET: Duration = Duration::from_secs(300);

impl Known {
    fn name(&mut self, buf: &[u64]) -> Vec<ClientProc> {
        // SAFETY: no arguments, no memory.
        let drives = unsafe { GetLogicalDrives() };
        if drives != self.drives || self.since.is_none_or(|t| t.elapsed() >= FORGET) {
            (self.paths, self.devices, self.drives, self.since) = (None, device_map(), drives, Some(Instant::now()));
        }
        let mut old = self.paths.take().unwrap_or_default();
        let mut paths = HashMap::with_capacity(old.len() + 16);
        let mut out = Vec::with_capacity(old.len() + 16);
        for e in Entries::new(buf) {
            let image = if e.pid > 4 { old.remove(&e.sequence).or_else(|| nt_image_path(e.pid).map(|p| to_dos(&p, &self.devices))) } else { None };
            if let Some(i) = &image {
                paths.insert(e.sequence, i.clone());
            }
            out.push(ClientProc { info: ProcInfo { pid: e.pid, name: e.name, image }, parent: e.parent });
        }
        self.paths = Some(paths);
        out
    }
}

/// Every process as the kernel lists them; aligned like the 64-bit numbers in it.
fn basic_list() -> Option<Vec<u64>> {
    let mut len = 64 * 1024;
    for _ in 0..6 {
        let mut buf = vec![0u64; len / 8];
        let mut need = 0u32;
        // SAFETY: `buf` is valid for the size passed.
        let st = unsafe { NtQuerySystemInformation(SYSTEM_BASIC_PROCESS_INFORMATION, buf.as_mut_ptr().cast(), (buf.len() * 8) as u32, &mut need) };
        if st == STATUS_INFO_LENGTH_MISMATCH {
            len = (need as usize).clamp(len, 16 << 20) + 16 * 1024; // some may start in between
            continue;
        }
        return (st >= 0).then_some(buf);
    }
    None
}

struct Entry {
    pid: u32,
    parent: u32,
    sequence: u64,
    name: String,
}

/// Walks the list the kernel wrote; nothing outside of the buffer is read, whatever its offsets say.
struct Entries<'a> {
    buf: &'a [u64],
    at: Option<usize>,
}

impl<'a> Entries<'a> {
    fn new(buf: &'a [u64]) -> Self {
        Entries { buf, at: Some(0) }
    }

    fn name(&self, n: &UnicodeString) -> String {
        let (start, bytes) = (self.buf.as_ptr() as usize, std::mem::size_of_val(self.buf));
        let (off, len) = ((n.buffer as usize).wrapping_sub(start), n.length as usize);
        if len == 0 || off >= bytes || len > bytes - off || off % 2 != 0 {
            return String::new();
        }
        // SAFETY: `off..off + len` lies in `buf` and is aligned for u16, as checked above.
        String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(self.buf.as_ptr().cast::<u16>().add(off / 2), len / 2) })
    }
}

impl Iterator for Entries<'_> {
    type Item = Entry;

    fn next(&mut self) -> Option<Entry> {
        let at = self.at.take()?;
        if at % 8 != 0 || at.checked_add(std::mem::size_of::<SystemBasicProcessInformation>())? > std::mem::size_of_val(self.buf) {
            return None;
        }
        // SAFETY: the whole entry lies in `buf`, at an aligned place, as checked above; every bit pattern is a valid one.
        let e = unsafe { &*self.buf.as_ptr().cast::<u8>().add(at).cast::<SystemBasicProcessInformation>() };
        self.at = (e.next != 0).then(|| at + e.next as usize);
        let name = if e.pid == 0 { "[System Process]".into() } else { self.name(&e.name) };
        Some(Entry { pid: e.pid as u32, parent: e.parent as u32, sequence: e.sequence, name })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_quick_list_says_what_the_documented_one_says() {
        // programs start and end between two looks: those in the documented list before and after must be in ours, word for word
        let key = |p: ClientProc| (p.info.pid, p.info.name, p.info.image, p.parent);
        for _ in 0..3 {
            let before: Vec<_> = documented().into_iter().map(key).collect();
            let Some(quick) = quick() else { return }; // an older Windows
            let ours: Vec<_> = quick.into_iter().map(key).collect();
            let after: Vec<_> = documented().into_iter().map(key).collect();
            let missing: Vec<_> = before.iter().filter(|p| after.contains(p) && !ours.contains(p)).collect();
            assert!(missing.is_empty(), "{missing:?}");
            let more: Vec<_> = ours.iter().filter(|p| !before.contains(p) && !after.contains(p)).collect();
            assert!(more.len() <= 20, "{more:?}");
        }
    }

    #[test]
    fn a_program_that_starts_and_ends_is_seen_with_its_path_and_gone_after() {
        let ping = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32").join("PING.EXE");
        // what one looker remembers. The one of the program is shared: a test beside this one may still be at a list from before the end
        let mut known = Known { paths: None, devices: Vec::new(), drives: 0, since: None };
        let mut c = std::process::Command::new(&ping).args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        for _ in 0..2 {
            let p = snapshot().into_iter().find(|p| p.pid == c.id()).expect("just started");
            assert!(p.name.eq_ignore_ascii_case("ping.exe"));
            assert!(p.image.unwrap().as_os_str().eq_ignore_ascii_case(ping.as_os_str()));
        }
        let list = basic_list(); // `None`: an older Windows
        let seq = list.as_ref().and_then(|b| Entries::new(b).find(|e| e.pid == c.id()).map(|e| e.sequence));
        let remembered = |k: &Known| k.paths.iter().flatten().any(|(s, _)| Some(*s) == seq);
        for l in list.iter().chain(&list) {
            known.name(l);
            assert!(remembered(&known));
        }
        c.kill().unwrap();
        c.wait().unwrap();
        let pid = c.id();
        drop(c);
        let end = Instant::now() + Duration::from_secs(10);
        while snapshot().iter().any(|p| p.pid == pid && p.name.eq_ignore_ascii_case("ping.exe")) {
            assert!(Instant::now() < end, "still there");
            std::thread::sleep(Duration::from_millis(50));
        }
        if let Some(l) = basic_list() {
            known.name(&l);
            assert!(!remembered(&known), "its path is forgotten with it");
        }
    }

    #[test]
    fn an_ended_program_is_gone_while_somebody_still_holds_it() {
        let ping = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32").join("PING.EXE");
        let mut c = std::process::Command::new(&ping).args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        let pid = c.id();
        let there = |l: Vec<ClientProc>| l.iter().any(|p| p.info.pid == pid);
        assert!(there(documented()) && there(snapshot_with_parents()));
        c.kill().unwrap();
        c.wait().unwrap(); // `c` keeps its handle: so do store clients and protections for a game that ended
        let end = Instant::now() + Duration::from_secs(5);
        while there(snapshot_with_parents()) {
            assert!(Instant::now() < end, "still there; in the documented list: {}", there(documented()));
            std::thread::sleep(Duration::from_millis(50));
        }
        drop(c);
    }

    #[test]
    fn a_damaged_list_ends_and_reads_nothing_outside() {
        assert_eq!(Entries::new(&[]).count(), 0);
        assert_eq!(Entries::new(&[0; 4]).count(), 0, "shorter than one entry");
        let mut b = vec![0u64; 64];
        b[0] = 4096; // the next one lies behind the end
        b[1] = 77;
        b[4] = 0x0010_0010; // a name of 16 bytes at an address that is not ours
        b[5] = 8;
        let all: Vec<_> = Entries::new(&b).collect();
        assert_eq!((all.len(), all[0].pid, all[0].name.as_str()), (1, 77, ""));
    }

    /// `cargo test --release -p hex-platform --lib cost_of_a_list -- --ignored --nocapture`
    #[test]
    #[ignore = "a measurement"]
    fn cost_of_a_list() {
        let (mut old, mut new, mut n) = (Vec::new(), Vec::new(), 0);
        let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
        for _ in 0..100 {
            let t = Instant::now();
            documented();
            old.push(ms(t));
            let t = Instant::now();
            n = snapshot_with_parents().len();
            new.push(ms(t));
            std::thread::sleep(Duration::from_millis(20));
        }
        for (what, v) in [("documented", &mut old), ("quick", &mut new)] {
            v.sort_by(f64::total_cmp);
            println!("{what}: {n} processes, median {:.2} ms, min {:.2}, max {:.2}", v[v.len() / 2], v[0], v[v.len() - 1]);
        }
    }

    #[test]
    fn snapshot_sees_this_process_with_its_full_path() {
        let me = std::process::id();
        let exe = std::env::current_exe().unwrap();
        let snap = snapshot();
        assert!(snap.len() > 10, "got {} processes", snap.len());
        let mine = snap.iter().find(|p| p.pid == me).expect("own pid in snapshot");
        let img = mine.image.as_ref().expect("image path resolved without a handle");
        let norm = |p: &std::path::Path| p.to_string_lossy().to_lowercase().replace("\\\\?\\", "");
        assert_eq!(norm(img), norm(&exe));
        let resolved = snap.iter().filter(|p| p.image.is_some()).count();
        assert!(resolved * 2 > snap.len(), "only {resolved}/{} resolved", snap.len());
    }
}
