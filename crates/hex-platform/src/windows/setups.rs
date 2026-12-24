//! Authenticode of a downloaded setup, read by Windows itself, and the setup's own window.

#![allow(unsafe_code, reason = "Win32 process handle")]
use super::{elevation, sysdir, CREATE_NO_WINDOW};
use crate::error::{PlatformError, Result};
use crate::setups::{signed_by, Setup, Signer, VendorSetups};
use std::fs::File;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};

pub struct WinSetups;

struct WinSetup {
    file: PathBuf,
    /// Others may read the file, nobody may write, rename or delete it: what was checked is what gets opened.
    _lock: File,
    process: Option<OwnedHandle>,
}

impl VendorSetups for WinSetups {
    fn signature(&self, file: &Path) -> Result<String> {
        const ASK: &str = "$s = Get-AuthenticodeSignature -LiteralPath $env:HEX_SIG_FILE; \"$($s.Status)|$($s.SignerCertificate.Subject)\"";
        let out = std::process::Command::new(sysdir::powershell())
            .args(["-NoProfile", "-NonInteractive", "-Command", ASK])
            .env("HEX_SIG_FILE", file)
            // a PowerShell 7 around Hex would hand over its own modules, which this one cannot load
            .env_remove("PSModulePath")
            .creation_flags(CREATE_NO_WINDOW)
            .output()?;
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    fn check(&self, file: &Path, signer: Signer) -> Result<Box<dyn Setup>> {
        const FILE_SHARE_READ: u32 = 1;
        let lock = std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(file)?;
        let said = self.signature(file)?;
        match signer {
            Signer::Company(c) if signed_by(&said, c) => Ok(Box::new(WinSetup { file: file.to_path_buf(), _lock: lock, process: None })),
            _ => Err(PlatformError::Invalid(format!("signature: {said}"))),
        }
    }
}

impl Setup for WinSetup {
    fn open(&mut self) -> Result<()> {
        // Windows Installer by its own path: what opens an .msi can be changed by any program of the user
        let msi = self.file.extension().is_some_and(|e| e.eq_ignore_ascii_case("msi"));
        let (exe, args) = if msi { (sysdir::sys32("msiexec.exe"), format!("/i \"{}\"", self.file.display())) } else { (self.file.clone(), String::new()) };
        self.process = elevation::ask_shell(&exe, &args, None)?;
        Ok(())
    }

    fn running(&mut self) -> Option<bool> {
        use windows_sys::Win32::Foundation::WAIT_TIMEOUT;
        use windows_sys::Win32::System::Threading::WaitForSingleObject;
        let p = self.process.as_ref()?;
        // SAFETY: the handle is ours and open.
        Some(unsafe { WaitForSingleObject(p.as_raw_handle(), 0) } == WAIT_TIMEOUT)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signed_file_passes_and_cannot_be_swapped() {
        let dir = std::env::temp_dir().join(format!("hex-sig-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // any file with a signature of its own; Windows' programs are signed by a catalogue, which counts as well
        let f = dir.join("it's a [setup].exe");
        std::fs::copy(sysdir::powershell(), &f).unwrap();
        let said = WinSetups.signature(&f).unwrap();
        assert!(said.starts_with("Valid|CN=Microsoft Windows"), "{said}");
        assert!(WinSetups.check(&f, Signer::Company("Valve Corp.")).is_err());
        let ok = WinSetups.check(&f, Signer::Company("Microsoft Windows"));
        assert!(ok.is_err(), "the organisation is another");
        let lock = std::fs::OpenOptions::new().read(true).share_mode(1).open(&f).unwrap();
        assert!(std::fs::write(&f, b"x").is_err() && std::fs::remove_file(&f).is_err() && std::fs::rename(&f, dir.join("y")).is_err());
        assert!(WinSetups.signature(&f).unwrap().starts_with("Valid|"), "it can still be read");
        drop(lock);
        let mut bytes = std::fs::read(&f).unwrap();
        let mid = bytes.len() / 2;
        bytes[mid] ^= 1;
        std::fs::write(&f, bytes).unwrap();
        assert!(!WinSetups.signature(&f).unwrap().starts_with("Valid|"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
