//! `.lnk` files, written by the shell itself.

#![allow(unsafe_code, reason = "shell link COM calls")]
use super::audio::{com_err, Com};
use crate::caps::Support;
use crate::error::Result;
use crate::shortcut::{lnk_parts, Shortcut, Shortcuts};
use std::path::{Path, PathBuf};
use windows::core::{Interface, HSTRING};
use windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Shell::{IShellLinkW, SHChangeNotify, ShellLink, SHCNE_UPDATEITEM, SHCNF_PATHW};

pub struct LnkFiles;

impl Shortcuts for LnkFiles {
    fn support(&self) -> Support {
        Support::Full
    }

    fn place(&self, desktop: &Path, s: &Shortcut) -> Result<PathBuf> {
        let (place, icon) = lnk_parts(desktop, s)?;
        let _com = Com::new();
        let file = HSTRING::from(place.as_os_str());
        // SAFETY: plain activation; every string is NUL-terminated and outlives its call.
        unsafe {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(com_err)?;
            l.SetPath(&HSTRING::from(s.exe.as_os_str())).map_err(com_err)?;
            l.SetArguments(&HSTRING::from(s.arg)).map_err(com_err)?;
            if let Some(d) = s.exe.parent() {
                l.SetWorkingDirectory(&HSTRING::from(d.as_os_str())).map_err(com_err)?;
            }
            l.SetIconLocation(&HSTRING::from(icon.as_os_str()), 0).map_err(com_err)?;
            l.cast::<IPersistFile>().and_then(|f| f.Save(&file, true)).map_err(com_err)?;
            // the desktop draws a picture that was exchanged only when it is told
            SHChangeNotify(SHCNE_UPDATEITEM, SHCNF_PATHW, Some(file.as_ptr().cast()), None);
        }
        Ok(place)
    }
}
