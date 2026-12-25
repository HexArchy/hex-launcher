//! Closing a folder to the other users of this PC.

use crate::error::{PlatformError, Result};
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, HANDLE};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT,
};
use windows_sys::Win32::Security::{
    GetSecurityDescriptorDacl, GetTokenInformation, TokenUser, DACL_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, TOKEN_QUERY, TOKEN_USER,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

fn last() -> PlatformError {
    std::io::Error::last_os_error().into()
}

fn user_sid() -> Result<String> {
    // SAFETY: the buffer has the size the first query asked for and the alignment of its header; the SID text is copied before it is freed.
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(last());
        }
        let mut need = 0u32;
        GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut need);
        let mut buf = vec![0u64; need as usize / 8 + 2];
        let ok = GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast::<c_void>(), (buf.len() * 8) as u32, &mut need);
        let e = last();
        CloseHandle(token);
        if ok == 0 {
            return Err(e);
        }
        let mut s: *mut u16 = std::ptr::null_mut();
        if ConvertSidToStringSidW((*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut s) == 0 {
            return Err(last());
        }
        let n = (0..).take_while(|i| *s.add(*i) != 0).count();
        let out = String::from_utf16_lossy(std::slice::from_raw_parts(s, n));
        LocalFree(s.cast::<c_void>());
        Ok(out)
    }
}

/// This user, the system and administrators may use `dir` and what is in it, nobody else.
pub(super) fn close_to_others(dir: &Path) -> Result<()> {
    let sddl = format!("D:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FA;;;{})", user_sid()?);
    let sddl: Vec<u16> = sddl.encode_utf16().chain([0]).collect();
    let path: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    let mut sd: *mut c_void = std::ptr::null_mut();
    // SAFETY: both texts end with a zero and outlive the calls; the list points into `sd`, which is freed after its last use.
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), SDDL_REVISION_1, &mut sd, std::ptr::null_mut()) == 0 {
            return Err(last());
        }
        let (mut there, mut defaulted, mut dacl) = (0, 0, std::ptr::null_mut());
        let ok = GetSecurityDescriptorDacl(sd, &mut there, &mut dacl, &mut defaulted) != 0 && there != 0 && !dacl.is_null();
        let what = DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION;
        // an empty list would let everybody in: never set one
        let code = if ok {
            SetNamedSecurityInfoW(path.as_ptr(), SE_FILE_OBJECT, what, std::ptr::null_mut(), std::ptr::null_mut(), dacl, std::ptr::null())
        } else {
            87
        };
        LocalFree(sd);
        if code == 0 {
            Ok(())
        } else {
            Err(std::io::Error::from_raw_os_error(code as i32).into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Security::Authorization::{ConvertSecurityDescriptorToStringSecurityDescriptorW, GetNamedSecurityInfoW};

    fn sddl(p: &Path) -> String {
        let path: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
        let (mut sd, mut s, mut n): (*mut c_void, *mut u16, u32) = (std::ptr::null_mut(), std::ptr::null_mut(), 0);
        let none = std::ptr::null_mut();
        // SAFETY: valid out-pointers; the text is copied before both blocks are freed.
        unsafe {
            let r = GetNamedSecurityInfoW(
                path.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                none,
                none,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut sd,
            );
            assert_eq!(r, 0);
            assert_ne!(ConvertSecurityDescriptorToStringSecurityDescriptorW(sd, SDDL_REVISION_1, DACL_SECURITY_INFORMATION, &mut s, &mut n), 0);
            let out = String::from_utf16_lossy(std::slice::from_raw_parts(s, n as usize));
            LocalFree(s.cast::<c_void>());
            LocalFree(sd);
            out
        }
    }

    #[test]
    fn only_this_user_and_the_system_are_left() {
        let d = std::env::temp_dir().join(format!("hex-acl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("old"), "x").unwrap();
        close_to_others(&d).unwrap();
        std::fs::write(d.join("new"), "x").unwrap();
        for p in [d.clone(), d.join("old"), d.join("new")] {
            let s = sddl(&p);
            assert_eq!(s.matches("(A;").count(), 3, "{s}");
            assert!(s.contains(";;;SY)") && s.contains(";;;BA)") && !s.contains(";;;AU)") && !s.contains(";;;BU)"), "{s}");
        }
        assert_eq!(std::fs::read_to_string(d.join("old")).unwrap(), "x");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
