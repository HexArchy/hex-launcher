//! A pipe security descriptor that lets only the current user's SID in (no other local user, no service account).
#![allow(unsafe_code, reason = "Win32 token / security-descriptor calls")]
use std::ffi::c_void;
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, HANDLE};
use windows_sys::Win32::Security::Authorization::{ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows_sys::Win32::Security::{GetTokenInformation, TokenUser, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

struct Sd(*mut c_void);
// SAFETY: the descriptor is created once, never mutated or freed, and only read by the pipe API.
unsafe impl Send for Sd {}
// SAFETY: as above.
unsafe impl Sync for Sd {}

fn user_sid() -> Option<String> {
    // SAFETY: buffers are sized by the preceding query; the token handle is closed; the SID string is copied before LocalFree.
    unsafe {
        let mut tok: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut tok) == 0 {
            return None;
        }
        let mut need = 0u32;
        GetTokenInformation(tok, TokenUser, std::ptr::null_mut(), 0, &mut need);
        let mut buf = vec![0u8; need.max(1) as usize + 8];
        let ok = GetTokenInformation(tok, TokenUser, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut need);
        CloseHandle(tok);
        if ok == 0 {
            return None;
        }
        let u = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut s: *mut u16 = std::ptr::null_mut();
        if ConvertSidToStringSidW(u.User.Sid, &mut s) == 0 || s.is_null() {
            return None;
        }
        let mut n = 0;
        while *s.add(n) != 0 {
            n += 1;
        }
        let out = String::from_utf16_lossy(std::slice::from_raw_parts(s, n));
        LocalFree(s as *mut c_void);
        Some(out)
    }
}

fn descriptor() -> Option<&'static Sd> {
    static SD: OnceLock<Option<Sd>> = OnceLock::new();
    SD.get_or_init(|| {
        let sddl: Vec<u16> = format!("D:P(A;;GA;;;{})", user_sid()?).encode_utf16().chain([0]).collect();
        let mut sd: *mut c_void = std::ptr::null_mut();
        // SAFETY: `sddl` is NUL-terminated and outlives the call; `sd` is a valid out-pointer.
        let ok = unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), SDDL_REVISION_1, &mut sd, std::ptr::null_mut()) };
        (ok != 0 && !sd.is_null()).then_some(Sd(sd))
    })
    .as_ref()
}

/// Creates a pipe instance reachable by the current user only. When the descriptor cannot be built the pipe is not created at all
/// (failing closed beats falling back to the default ACL).
pub fn create(opts: &mut tokio::net::windows::named_pipe::ServerOptions, name: &str) -> std::io::Result<tokio::net::windows::named_pipe::NamedPipeServer> {
    let sd = descriptor().ok_or_else(|| std::io::Error::other("cannot build the pipe access list"))?;
    let mut sa = SECURITY_ATTRIBUTES { nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd.0, bInheritHandle: 0 };
    // SAFETY: `sa` and the descriptor it points to are valid for the call.
    unsafe { opts.create_with_security_attributes_raw(name, &mut sa as *mut _ as *mut c_void) }
}
