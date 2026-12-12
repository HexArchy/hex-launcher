//! Windows adapter. Phase 1 rule: delegate to the code that already exists, move nothing.
//!
//! - processes, quitting, URI launch: hex-store (`procs`, `quit`, `LaunchService`)
//! - store clients: hex-sources (`all_sources()`, registry based)
//! - data root: `hex_store::Paths::default_root`
//! - sealing: DPAPI with the same entropy as hex-accounts/src/dpapi.rs, so `accounts.dat` opens unchanged
//!   (hex-accounts keeps its module private; the test below proves both produce compatible blobs)
//! - autostart: the same `HKCU\...\Run` value as hex-app/src/setup.rs
//! - display (hex-app/src/display.rs), HID/XInput haptics (haptics/win.rs), toasts (notify.rs), UAC (vibepollo.rs,
//!   webview_block.rs) and Vibepollo still live in the hex-app binary: `Reason::ProvidedByApp` until phase 2
//!   plugs them in with `Platform::with_*` (or moves them here).

use crate::caps::*;
use crate::error::{PlatformError, Reason, Result};
use crate::platform::{Os, Parts};
use crate::stores::{InstallVariant, StoreId, StoreInstall};
use crate::unsupported::Unsupported;
use hex_core::{LaunchCmd, LibrarySource};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn parts() -> Parts {
    let paths = WinPaths::new();
    let secrets: Arc<dyn SecretStore> = Arc::new(DpapiFiles { dir: paths.data.join("secrets") });
    Parts {
        os: Os::Windows,
        secrets,
        sealer: Arc::new(Dpapi::accounts()),
        paths: Arc::new(paths),
        launcher: Arc::new(WinLauncher::new()),
        display: Arc::new(Unsupported(Reason::ProvidedByApp)),
        gamepad: Arc::new(Unsupported(Reason::ProvidedByApp)),
        notifier: Arc::new(Unsupported(Reason::ProvidedByApp)),
        autostart: Arc::new(RunKey),
        elevation: Arc::new(Unsupported(Reason::ProvidedByApp)),
        system: Arc::new(WinSystem),
        streaming: Arc::new(Unsupported(Reason::ProvidedByApp)),
        stores: hex_sources::all_sources().into_iter().map(|s| Arc::new(SourceLocator(s)) as Arc<dyn StoreLocator>).collect(),
        tray: Support::Full,
    }
}

// ---- DPAPI ---------------------------------------------------------------------------------------------------------------------------

/// CurrentUser DPAPI with a purpose string ("entropy").
pub struct Dpapi {
    entropy: &'static [u8],
}

impl Dpapi {
    /// Same entropy as hex-accounts' vault (`accounts.dat`).
    pub fn accounts() -> Dpapi {
        Dpapi { entropy: b"HexLauncher.accounts.v1" }
    }
    pub fn secrets() -> Dpapi {
        Dpapi { entropy: b"HexLauncher.secrets.v1" }
    }
}

impl Sealer for Dpapi {
    fn seal(&self, plain: &[u8]) -> Result<Vec<u8>> {
        use windows_sys::Win32::Foundation::LocalFree;
        use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
        let input = CRYPT_INTEGER_BLOB { cbData: plain.len() as u32, pbData: plain.as_ptr() as *mut u8 };
        let entropy = CRYPT_INTEGER_BLOB { cbData: self.entropy.len() as u32, pbData: self.entropy.as_ptr() as *mut u8 };
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY: every pointer is valid for the call; the output is copied, then freed with LocalFree.
        unsafe {
            let ok = CryptProtectData(&input, std::ptr::null(), &entropy, std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out);
            if ok == 0 || out.pbData.is_null() {
                return Err(PlatformError::Secret("CryptProtectData failed".into()));
            }
            let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            LocalFree(out.pbData as *mut core::ffi::c_void);
            Ok(v)
        }
    }

    fn open(&self, sealed: &[u8]) -> Result<Vec<u8>> {
        use windows_sys::Win32::Foundation::LocalFree;
        use windows_sys::Win32::Security::Cryptography::{CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
        let input = CRYPT_INTEGER_BLOB { cbData: sealed.len() as u32, pbData: sealed.as_ptr() as *mut u8 };
        let entropy = CRYPT_INTEGER_BLOB { cbData: self.entropy.len() as u32, pbData: self.entropy.as_ptr() as *mut u8 };
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY: as above.
        unsafe {
            let ok = CryptUnprotectData(&input, std::ptr::null_mut(), &entropy, std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out);
            if ok == 0 || out.pbData.is_null() {
                return Err(PlatformError::Secret("CryptUnprotectData failed (other Windows user or damaged data)".into()));
            }
            let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            LocalFree(out.pbData as *mut core::ffi::c_void);
            Ok(v)
        }
    }
}

/// Named secrets as DPAPI-sealed files (`<data>\secrets\<name>.bin`). Only this Windows user on this PC can read them.
pub struct DpapiFiles {
    pub dir: PathBuf,
}

impl DpapiFiles {
    fn file(&self, key: &str) -> Result<PathBuf> {
        if key.is_empty() || key.len() > 100 || !key.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.')) || key.starts_with('.') {
            return Err(PlatformError::Invalid("secret names are [A-Za-z0-9._-], up to 100 characters".into()));
        }
        Ok(self.dir.join(format!("{key}.bin")))
    }
}

impl SecretStore for DpapiFiles {
    fn get(&self, key: &str) -> Result<Option<Vec<u8>>> {
        match std::fs::read(self.file(key)?) {
            Ok(b) => Dpapi::secrets().open(&b).map(Some),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
    fn set(&self, key: &str, value: &[u8]) -> Result<()> {
        let f = self.file(key)?;
        std::fs::create_dir_all(&self.dir)?;
        let tmp = f.with_extension("tmp");
        std::fs::write(&tmp, Dpapi::secrets().seal(value)?)?;
        std::fs::rename(&tmp, &f)?;
        Ok(())
    }
    fn delete(&self, key: &str) -> Result<()> {
        match std::fs::remove_file(self.file(key)?) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }
}

// ---- paths ---------------------------------------------------------------------------------------------------------------------------

pub struct WinPaths {
    data: PathBuf,
}

impl WinPaths {
    pub fn new() -> WinPaths {
        WinPaths { data: hex_store::Paths::default_root() }
    }
}

impl Default for WinPaths {
    fn default() -> Self {
        Self::new()
    }
}

impl Paths for WinPaths {
    fn home_dir(&self) -> Option<PathBuf> {
        std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()).map(PathBuf::from)
    }
    fn data_dir(&self) -> PathBuf {
        self.data.clone()
    }
    /// Caches stay inside the data root on Windows (today's layout).
    fn cache_dir(&self) -> PathBuf {
        self.data.clone()
    }
    fn log_dir(&self) -> PathBuf {
        self.data.join("logs")
    }
}

// ---- processes -----------------------------------------------------------------------------------------------------------------------

struct NoSink;
impl hex_store::LaunchSink for NoSink {
    fn state(&self, _: hex_core::GameStateEvent) {}
    fn session(&self, _: &str, _: hex_core::Session) {}
}

pub struct WinLauncher {
    launch: hex_store::LaunchService,
}

impl WinLauncher {
    pub fn new() -> WinLauncher {
        WinLauncher { launch: hex_store::LaunchService::new(Arc::new(NoSink)) }
    }

    /// Validates like the real thing but starts nothing (tests).
    pub fn dry_run() -> WinLauncher {
        let opts = hex_store::LaunchOptions { dry_run: true, ..Default::default() };
        WinLauncher { launch: hex_store::LaunchService::with_options(Arc::new(NoSink), opts, Arc::new(hex_store::procs::SystemProcesses)) }
    }
}

impl Default for WinLauncher {
    fn default() -> Self {
        Self::new()
    }
}

impl ProcessLauncher for WinLauncher {
    /// hex-store's `rundll32 url.dll,FileProtocolHandler` path (validated: `scheme://` only, never `file:`).
    fn open_uri(&self, uri: &str) -> Result<()> {
        self.launch.run_untracked(&LaunchCmd::Uri { uri: uri.to_string() }).map_err(|e| PlatformError::Other(e.to_string()))
    }
    fn open_path(&self, path: &Path) -> Result<()> {
        std::process::Command::new(hex_store::sysdir::explorer()).arg(path).spawn()?;
        Ok(())
    }
    /// Same call as hex-app/src/sysmod.rs `reveal`.
    fn reveal(&self, path: &Path) -> Result<()> {
        std::process::Command::new(hex_store::sysdir::explorer()).arg(format!("/select,{}", path.display())).spawn()?;
        Ok(())
    }
    fn spawn(&self, exe: &Path, args: &[String], cwd: Option<&Path>) -> Result<u32> {
        let mut c = std::process::Command::new(exe);
        c.args(args).creation_flags(CREATE_NO_WINDOW);
        if let Some(d) = cwd.or_else(|| exe.parent().filter(|p| !p.as_os_str().is_empty())) {
            c.current_dir(d);
        }
        Ok(c.spawn()?.id())
    }
    fn processes(&self) -> Result<Vec<ProcInfo>> {
        use hex_store::procs::ProcessSource;
        Ok(hex_store::procs::SystemProcesses.snapshot().into_iter().map(|p| ProcInfo { pid: p.pid, name: p.name, image: p.image }).collect())
    }
    fn close_gracefully(&self, pids: &[u32]) -> Result<usize> {
        Ok(hex_store::quit::close_windows(pids))
    }
    fn terminate(&self, pids: &[u32]) -> Result<usize> {
        Ok(hex_store::quit::terminate(pids))
    }
}

// ---- autostart -----------------------------------------------------------------------------------------------------------------------

/// `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, value "Hex Launcher" = `"<exe>" --autostart`, exactly what
/// hex-app/src/setup.rs reads and writes (and what the NSIS uninstaller deletes).
pub struct RunKey;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "Hex Launcher";

pub fn run_command(exe: &Path) -> String {
    format!("\"{}\" {}", exe.display(), crate::autostart::AUTOSTART_ARG)
}

impl Autostart for RunKey {
    fn is_enabled(&self) -> Result<bool> {
        use winreg::{enums::*, RegKey};
        Ok(RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(RUN_KEY, KEY_READ)
            .and_then(|k| k.get_value::<String, _>(RUN_VALUE))
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false))
    }
    fn set_enabled(&self, on: bool, exe: &Path) -> Result<()> {
        use winreg::{enums::*, RegKey};
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if on {
            let (key, _) = hkcu.create_subkey(RUN_KEY)?;
            key.set_value(RUN_VALUE, &run_command(exe))?;
        } else if let Ok(key) = hkcu.open_subkey_with_flags(RUN_KEY, KEY_SET_VALUE) {
            match key.delete_value(RUN_VALUE) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        Ok(())
    }
}

// ---- system info ---------------------------------------------------------------------------------------------------------------------

pub struct WinSystem;

impl SystemInfo for WinSystem {
    /// Same rule as hex-app/src/setup.rs `system_language`.
    fn language(&self) -> &'static str {
        // SAFETY: no arguments, no memory.
        let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
        if id & 0x3ff == 0x19 {
            "ru"
        } else {
            "en"
        }
    }

    fn os_line(&self) -> String {
        use hex_sources::reg::{string, Hive};
        const KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        match (string(Hive::Lm, KEY, "ProductName"), string(Hive::Lm, KEY, "CurrentBuild")) {
            (Some(n), Some(b)) => format!("{n} build {b}"),
            (Some(n), None) => n,
            _ => "Windows".into(),
        }
    }

    fn free_bytes(&self, path: &Path) -> Result<u64> {
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        let mut free = 0u64;
        // SAFETY: `wide` is NUL-terminated; the out-pointer is valid; the other two are optional.
        let ok = unsafe { windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
        if ok == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(free)
    }

    fn total_ram_bytes(&self) -> Result<u64> {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        // SAFETY: zeroed POD with dwLength set, as the API requires.
        let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(m.ullTotalPhys)
    }
}

// ---- stores --------------------------------------------------------------------------------------------------------------------------

/// A hex-sources adapter seen as a [`StoreLocator`]: `detect()` is the probe; the library stays with hex-sources.
pub struct SourceLocator(pub Box<dyn LibrarySource>);

impl StoreLocator for SourceLocator {
    fn store(&self) -> StoreId {
        StoreId::from_source(self.0.id()).unwrap_or(StoreId::Steam)
    }
    fn locate(&self) -> Result<Option<StoreInstall>> {
        let info = self.0.detect();
        if !info.installed {
            return Ok(None);
        }
        Ok(Some(StoreInstall {
            store: self.store(),
            root: info.exe.as_ref().and_then(|e| e.parent().map(Path::to_path_buf)),
            client: info.exe,
            variant: InstallVariant::Registry,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Capability;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hexplat-win-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn sealer_opens_an_accounts_dat_written_by_hex_accounts() {
        let d = tmp("vault");
        let file = d.join("accounts.dat");
        let mut v = hex_accounts::vault::Vault::open(&file);
        let cred = hex_accounts::Credential { access_token: Some("tok-123".into()), user_id: Some("7656".into()), ..Default::default() };
        v.put(hex_core::Source::Steam, cred).unwrap();
        let bytes = std::fs::read(&file).unwrap();
        let blob = bytes.strip_prefix(b"HEXACC1\0".as_slice()).expect("vault header");
        let plain = Dpapi::accounts().open(blob).expect("same DPAPI entropy");
        let text = String::from_utf8(plain).unwrap();
        assert!(text.contains("tok-123") && text.contains("steam"), "{text}");
        // and the other way round: a blob we seal is what the vault reads
        let mut ours = b"HEXACC1\0".to_vec();
        ours.extend(Dpapi::accounts().seal(br#"{"stores":{"epic":{"accessToken":"e-1"}}}"#).unwrap());
        std::fs::write(&file, ours).unwrap();
        let v = hex_accounts::vault::Vault::open(&file);
        assert_eq!(v.get(hex_core::Source::Epic).unwrap().access_token.as_deref(), Some("e-1"));
        // different purpose, different key material
        assert!(Dpapi::secrets().open(blob).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn dpapi_files_roundtrip_and_reject_odd_names() {
        let d = tmp("files");
        let s = DpapiFiles { dir: d.clone() };
        assert_eq!(s.get("master-key.v1").unwrap(), None);
        s.set("master-key.v1", b"\x00\x01secret").unwrap();
        assert_eq!(s.get("master-key.v1").unwrap().unwrap(), b"\x00\x01secret");
        let raw = std::fs::read(d.join("master-key.v1.bin")).unwrap();
        assert!(!raw.windows(6).any(|w| w == b"secret"));
        s.delete("master-key.v1").unwrap();
        s.delete("master-key.v1").unwrap();
        assert_eq!(s.get("master-key.v1").unwrap(), None);
        for bad in ["", "..\\x", "a/b", ".hidden"] {
            assert!(matches!(s.set(bad, b"x"), Err(PlatformError::Invalid(_))), "{bad}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn launcher_validates_uris_like_hex_store_and_lists_processes() {
        let l = WinLauncher::dry_run();
        l.open_uri("steam://rungameid/570").unwrap();
        assert!(l.open_uri("file:///C:/Windows/System32/calc.exe").is_err());
        let me = std::process::id();
        let procs = l.processes().unwrap();
        assert!(procs.iter().any(|p| p.pid == me));
    }

    #[test]
    fn run_value_matches_setup_rs() {
        assert_eq!(run_command(Path::new(r"C:\Program Files\Hex\hex-launcher.exe")), r#""C:\Program Files\Hex\hex-launcher.exe" --autostart"#);
    }

    #[test]
    fn system_info_answers() {
        let s = WinSystem;
        assert!(s.free_bytes(&std::env::temp_dir()).unwrap() > 0);
        assert!(s.total_ram_bytes().unwrap() > 512 * 1024 * 1024);
        assert!(!s.os_line().is_empty());
    }

    #[test]
    fn app_provided_pieces_are_typed_unsupported() {
        let p = crate::Platform::from_parts(parts());
        let e = p.display().hdr_supported().unwrap_err();
        assert!(matches!(e, PlatformError::Unsupported { reason: Reason::ProvidedByApp, .. }));
        assert!(!p.supports(Capability::Gamepad));
        assert!(p.supports(Capability::Autostart));
        assert!(p.supports(Capability::StoreLocator));
        assert_eq!(p.stores().len(), hex_sources::all_sources().len());
    }
}
