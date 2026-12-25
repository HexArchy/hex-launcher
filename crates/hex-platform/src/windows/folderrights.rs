//! May the sandboxed processes of a web engine read its folder? Microsoft demands it for a WebView2 runtime that an app brings along: read and
//! execute, handed down to everything inside, for all app packages and for all restricted ones. Without it the window ends in "access denied".

use super::{sysdir, CREATE_NO_WINDOW};
use std::ffi::c_void;
use std::os::windows::{ffi::OsStrExt, process::CommandExt};
use std::path::Path;
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Authorization::{GetNamedSecurityInfoW, SE_FILE_OBJECT};
use windows_sys::Win32::Security::{
    EqualSid, GetAce, ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, CONTAINER_INHERIT_ACE, DACL_SECURITY_INFORMATION, INHERIT_ONLY_ACE, OBJECT_INHERIT_ACE,
};
use windows_sys::Win32::Storage::FileSystem::{FILE_GENERIC_EXECUTE, FILE_GENERIC_READ};

const ENGINE: &str = "msedgewebview2.exe";
const ALLOWED: u8 = 0; // ACCESS_ALLOWED_ACE_TYPE
const NEEDED: u32 = FILE_GENERIC_READ | FILE_GENERIC_EXECUTE;

/// ALL APPLICATION PACKAGES and ALL RESTRICTED APPLICATION PACKAGES: the text, and the account as Windows lays it out in memory.
const SIDS: [(&str, [u32; 4]); 2] = [("S-1-15-2-1", sid(1)), ("S-1-15-2-2", sid(2))];

/// `S-1-15-2-<n>`: revision 1, two parts, authority 15, then the parts.
const fn sid(n: u32) -> [u32; 4] {
    [u32::from_ne_bytes([1, 2, 0, 0]), u32::from_ne_bytes([0, 0, 0, 15]), 2, n]
}

struct Freed(*mut c_void);
impl Drop for Freed {
    fn drop(&mut self) {
        // SAFETY: a block GetNamedSecurityInfoW has given out, freed once.
        unsafe { LocalFree(self.0) };
    }
}

/// Which of [`SIDS`] may read and run `path`, by an entry of their own. `None`: the list cannot be read.
fn allowed(path: &Path, handed_down: bool) -> Option<[bool; 2]> {
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let (mut sd, mut dacl): (*mut c_void, *mut ACL) = (std::ptr::null_mut(), std::ptr::null_mut());
    let none = std::ptr::null_mut();
    // SAFETY: a NUL-terminated name and valid out-pointers; `dacl` points into `sd`, which lives as long as `_sd`.
    if unsafe { GetNamedSecurityInfoW(name.as_ptr(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, none, none, &mut dacl, none.cast(), &mut sd) } != 0 {
        return None;
    }
    let _sd = Freed(sd);
    if dacl.is_null() {
        return None;
    }
    let down = (OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE) as u8;
    let mut out = [false; 2];
    // SAFETY: `dacl` is a valid list; GetAce gives a pointer to a whole entry inside it, and only one of the plain "allow" kind is read as such.
    unsafe {
        for i in 0..u32::from((*dacl).AceCount) {
            let mut ace: *mut c_void = std::ptr::null_mut();
            if GetAce(dacl, i, &mut ace) == 0 {
                return None;
            }
            let head = *ace.cast::<ACE_HEADER>();
            if head.AceType != ALLOWED || head.AceFlags & INHERIT_ONLY_ACE as u8 != 0 || (handed_down && head.AceFlags & down != down) {
                continue;
            }
            let ace = ace.cast::<ACCESS_ALLOWED_ACE>();
            if (*ace).Mask & NEEDED != NEEDED {
                continue;
            }
            for (has, (_, sid)) in out.iter_mut().zip(&SIDS) {
                *has |= EqualSid((&raw mut (*ace).SidStart).cast(), sid.as_ptr().cast_mut().cast()) != 0;
            }
        }
    }
    Some(out)
}

/// The accounts that lack their rights on the runtime in `dir`. What cannot be read counts as missing.
pub fn rights_missing(dir: &Path) -> Vec<&'static str> {
    let (folder, engine) = (allowed(dir, true).unwrap_or_default(), allowed(&dir.join(ENGINE), false).unwrap_or_default());
    SIDS.iter().enumerate().filter(|(i, _)| !(folder[*i] && engine[*i])).map(|(_, (name, _))| *name).collect()
}

/// Gives the rights that are missing and looks again. `Ok(true)`: something had to be given.
pub fn ensure_rights(dir: &Path) -> Result<bool, String> {
    let missing = rights_missing(dir);
    if missing.is_empty() {
        return Ok(false);
    }
    if !dir.is_dir() {
        return Err("the folder is not there".into());
    }
    let mut why = String::new();
    for sid in missing {
        let ran = std::process::Command::new(sysdir::sys32("icacls.exe"))
            .arg(dir)
            .args(["/grant", &format!("*{sid}:(OI)(CI)(RX)"), "/T", "/Q"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        match ran {
            Ok(o) if o.status.success() => {}
            Ok(o) => why = format!("icacls exit code {:?}", o.status.code()),
            Err(e) => why = format!("icacls: {e}"),
        }
    }
    let left = rights_missing(dir);
    if left.is_empty() {
        return Ok(true);
    }
    Err(format!("{}: {}", left.join(", "), if why.is_empty() { "icacls says it is done" } else { &why }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runtime(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("hex-rights-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(ENGINE), "x").unwrap();
        d
    }

    #[test]
    fn missing_rights_are_given_and_seen() {
        let d = runtime("give");
        assert_eq!(rights_missing(&d), ["S-1-15-2-1", "S-1-15-2-2"]);
        assert_eq!(ensure_rights(&d), Ok(true));
        assert!(rights_missing(&d).is_empty());
        assert_eq!(ensure_rights(&d), Ok(false), "nothing left to do");
        std::fs::write(d.join("later.dll"), "x").unwrap();
        assert_eq!(allowed(&d.join("later.dll"), false), Some([true, true]), "handed down");

        let ok = std::process::Command::new(sysdir::sys32("icacls.exe")).arg(&d).args(["/remove:g", "*S-1-15-2-1", "/Q"]).output().unwrap().status.success();
        assert!(ok);
        assert_eq!(rights_missing(&d), ["S-1-15-2-1"]);
        assert_eq!(ensure_rights(&d), Ok(true));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_folder_that_is_not_there_is_an_error() {
        let d = std::env::temp_dir().join("hex-rights-none");
        assert_eq!(rights_missing(&d).len(), 2);
        assert!(ensure_rights(&d).is_err());
    }
}
