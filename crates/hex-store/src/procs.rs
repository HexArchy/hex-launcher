//! Read-only process listing for game tracking.
//!
//! ANTI-CHEAT SAFETY: nothing here opens a process handle (no OpenProcess, no module snapshots, no
//! memory or token access). The list comes from one `CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS)` (names
//! and pids only) and the image path of each pid from `NtQuerySystemInformation(SystemProcessIdInformation)`,
//! which asks the kernel by pid and needs no handle (it is what Task Manager uses). Vanguard / EAAC / BattlEye
//! therefore never see Hex Launcher touch a game process.

use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcInfo {
    pub pid: u32,
    /// Executable file name from the snapshot.
    pub name: String,
    /// Full image path (DOS form) when the kernel could resolve it.
    pub image: Option<PathBuf>,
}

/// Source of process snapshots; faked in tests.
pub trait ProcessSource: Send + Sync + 'static {
    fn snapshot(&self) -> Vec<ProcInfo>;
}

/// The real thing (Windows); returns an empty list elsewhere.
pub struct SystemProcesses;

impl ProcessSource for SystemProcesses {
    fn snapshot(&self) -> Vec<ProcInfo> {
        #[cfg(windows)]
        {
            win::snapshot()
        }
        #[cfg(not(windows))]
        {
            Vec::new()
        }
    }
}

#[cfg(windows)]
mod win {
    use super::ProcInfo;
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStringExt;
    use std::path::PathBuf;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::QueryDosDeviceW;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };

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

    #[link(name = "ntdll")]
    extern "system" {
        fn NtQuerySystemInformation(class: u32, info: *mut c_void, len: u32, ret_len: *mut u32) -> i32;
    }

    const SYSTEM_PROCESS_ID_INFORMATION: u32 = 88;
    const STATUS_INFO_LENGTH_MISMATCH: i32 = 0xC0000004u32 as i32;

    /// `\Device\HarddiskVolume3` -> `C:` for every drive letter.
    fn device_map() -> Vec<(String, String)> {
        let mut out = Vec::new();
        for letter in b'A'..=b'Z' {
            let name: [u16; 3] = [letter as u16, b':' as u16, 0];
            let mut buf = [0u16; 512];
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
                image_name: UnicodeString {
                    length: 0,
                    maximum_length: (cap_u16 * 2).min(u16::MAX as usize - 1) as u16,
                    buffer: buf.as_mut_ptr(),
                },
            };
            let mut ret = 0u32;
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
        let mut out = Vec::new();
        let map = device_map();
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
                out.push(ProcInfo { pid, name, image });
                ok = Process32NextW(h, &mut e);
            }
            CloseHandle(h); // the snapshot handle only, never a process handle
        }
        out
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn snapshot_sees_this_process_with_its_full_path() {
        let me = std::process::id();
        let exe = std::env::current_exe().unwrap();
        let snap = SystemProcesses.snapshot();
        assert!(snap.len() > 10, "got {} processes", snap.len());
        let mine = snap.iter().find(|p| p.pid == me).expect("own pid in snapshot");
        let img = mine.image.as_ref().expect("image path resolved without a handle");
        let norm = |p: &std::path::Path| p.to_string_lossy().to_lowercase().replace("\\\\?\\", "");
        assert_eq!(norm(img), norm(&exe));
        let resolved = snap.iter().filter(|p| p.image.is_some()).count();
        assert!(resolved * 2 > snap.len(), "only {resolved}/{} resolved", snap.len());
    }
}
