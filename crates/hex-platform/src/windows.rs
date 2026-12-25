//! Windows adapter.
//!
//! - processes, quitting, URI launch: [`procs`], [`quit`], [`sysdir`] (no process handle is ever opened)
//! - data root: `HEX_DATA`, then `<exe>\data`, then `%USERPROFILE%\.hex-launcher`
//! - sealing: DPAPI with the entropy of hex-accounts' vault, so an existing `accounts.dat` opens unchanged (the test in
//!   hex-accounts proves both directions)
//! - autostart: the `HKCU\...\Run` value "Hex Launcher"
//! - display, HID / XInput pads, toasts, UAC and the Vibepollo / Apollo / Sunshine lookup: the submodules below

#![allow(unsafe_code, reason = "Win32 adapter: every unsafe block has a SAFETY note")]
mod acl;
pub mod audio;
mod awake;
pub mod clientwin;
pub mod desk;
pub mod display;
pub mod elevation;
pub mod folders;
mod frames;
pub mod gamepad;
pub mod handheld;
mod hardware;
pub mod lan;
pub mod moonlight;
mod padbattery;
pub mod padread;
mod pictures;
pub mod pointer;
pub mod power;
pub mod procs;
pub mod quiet;
pub mod quit;
mod setups;
mod shortcut;
mod steam;
pub mod streaming;
pub(crate) mod surface;
pub mod sysdir;
pub mod toast;

use crate::caps::*;
use crate::error::{PlatformError, Result};
use crate::platform::{Os, Parts};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use windows_sys::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn parts() -> Parts {
    let paths = WinPaths::new();
    let secrets: Arc<dyn SecretStore> = Arc::new(DpapiFiles { dir: paths.data.join("secrets") });
    Parts {
        os: Os::Windows,
        secrets,
        sealer: Arc::new(Dpapi::accounts()),
        paths: Arc::new(paths),
        launcher: Arc::new(WinLauncher),
        display: Arc::new(display::WinDisplay),
        gamepad: Arc::new(gamepad::WinGamepad::new()),
        notifier: Arc::new(toast::WinToast),
        autostart: Arc::new(RunKey),
        elevation: Arc::new(elevation::WinElevation),
        system: Arc::new(WinSystem),
        streaming: Arc::new(streaming::WinStreaming),
        moonlight: Arc::new(moonlight::WinMoonlight),
        cloud_play: Arc::new(WinCloudPlay),
        bluetooth: Arc::new(WinBluetooth),
        setups: Arc::new(setups::WinSetups),
        audio: Arc::new(audio::WinAudio),
        power: Arc::new(power::WinPower),
        status: Arc::new(power::WinStatus),
        folders: Arc::new(folders::WinFolders),
        clouds: Arc::new(folders::WinClouds),
        dialogs: Arc::new(desk::WinDialogs),
        clipboard: Arc::new(desk::WinClipboard),
        trash: Arc::new(pictures::RecycleBin),
        hdr_pictures: Arc::new(pictures::Wic),
        steam: Arc::new(steam::WinSteam),
        windows: Arc::new(clientwin::WinClientWindows),
        pads: Arc::new(padread::WinPads),
        pointer: Arc::new(pointer::WinPointer),
        lan: Arc::new(lan::WinLan),
        awake: Arc::new(awake::WinAwake),
        frames: Arc::new(frames::WinFrames),
        overlay: Arc::new(surface::WinOverlay),
        shortcuts: Arc::new(shortcut::LnkFiles),
        stores: Vec::new(),
        tray: Support::Full,
    }
}

struct WinCloudPlay;

impl crate::CloudPlay for WinCloudPlay {
    fn find(&self) -> Option<crate::geforcenow::CloudApp> {
        use crate::geforcenow::{shortcut_folders, shortcuts_in, windows_apps, CloudApp};
        let f = crate::UserFolders::known(&folders::WinFolders);
        let exe = windows_apps(&f).into_iter().find(|p| p.is_absolute() && p.is_file())?;
        Some(CloudApp { exe, shortcuts: shortcuts_in(&shortcut_folders(&f)) })
    }
    fn open(&self, app: &crate::geforcenow::CloudApp, shortcut: Option<&crate::geforcenow::Shortcut>) -> Result<()> {
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        match shortcut {
            Some(s) => shell_show(&s.file, SW_SHOWNORMAL),
            None => WinLauncher.spawn(&app.exe, &[], None).map(|_| ()),
        }
    }
    fn makes_shortcuts(&self) -> bool {
        true
    }
}

struct WinBluetooth;

impl crate::BluetoothPage for WinBluetooth {
    fn open(&self) -> Result<()> {
        WinLauncher.open_uri(crate::bluetooth::WINDOWS)
    }
}

/// Starts a program of the system the way Explorer does; needed for the ones that carry their own rights in the manifest.
fn shell_open(exe: &Path) -> Result<()> {
    shell_show(exe, windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNOACTIVATE)
}

/// Opens a file as a double click does.
fn shell_show(file: &Path, show: i32) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let path = file;
    let file: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let none = std::ptr::null();
    // SAFETY: `file` is NUL-terminated and outlives the call; the other texts may be null.
    let r = unsafe { ShellExecuteW(std::ptr::null_mut(), none, file.as_ptr(), none, none, show) };
    (r as isize > 32).then_some(()).ok_or_else(|| PlatformError::Other(format!("{} did not start", path.display())))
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

/// A borrowed view of `data` for the DPAPI calls, which only read through it.
fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 }
}

/// Copies a DPAPI output blob and frees it with `LocalFree`.
///
/// # Safety
/// `out` must hold a non-null buffer that a successful `CryptProtectData` / `CryptUnprotectData` call returned.
unsafe fn take_blob(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
    windows_sys::Win32::Foundation::LocalFree(out.pbData as *mut core::ffi::c_void);
    v
}

impl Sealer for Dpapi {
    fn seal(&self, plain: &[u8]) -> Result<Vec<u8>> {
        use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN};
        let (input, entropy) = (blob(plain), blob(self.entropy));
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY: every pointer is valid for the call; the output is copied, then freed.
        unsafe {
            let ok = CryptProtectData(&input, std::ptr::null(), &entropy, std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out);
            if ok == 0 || out.pbData.is_null() {
                return Err(PlatformError::Secret("CryptProtectData failed".into()));
            }
            Ok(take_blob(out))
        }
    }

    fn open(&self, sealed: &[u8]) -> Result<Vec<u8>> {
        use windows_sys::Win32::Security::Cryptography::{CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN};
        let (input, entropy) = (blob(sealed), blob(self.entropy));
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY: as above.
        unsafe {
            let ok = CryptUnprotectData(&input, std::ptr::null_mut(), &entropy, std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out);
            if ok == 0 || out.pbData.is_null() {
                return Err(PlatformError::Secret("CryptUnprotectData failed (other Windows user or damaged data)".into()));
            }
            Ok(take_blob(out))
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
        let p = crate::paths::resolve(Os::Windows, &crate::paths::PathEnv::from_process(), Path::is_dir);
        WinPaths { data: p.data }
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
    fn close_to_others(&self, dir: &Path) -> Result<()> {
        // a user profile is closed already; a portable folder on another drive is open to everybody
        if self.home_dir().is_some_and(|h| dir.starts_with(h)) {
            return Ok(());
        }
        acl::close_to_others(dir)
    }
}

// ---- processes -----------------------------------------------------------------------------------------------------------------------

pub struct WinLauncher;

/// The program's manifest asks for administrator rights.
const ERROR_ELEVATION_REQUIRED: i32 = 740;

/// `rundll32 url.dll,FileProtocolHandler <uri>`: hands the URI to the registered handler without cmd.exe parsing `&`, `^`, `%`.
fn rundll32(uri: &str) -> Result<()> {
    let mut c = std::process::Command::new(sysdir::sys32("rundll32.exe"));
    c.arg("url.dll,FileProtocolHandler").arg(uri).creation_flags(CREATE_NO_WINDOW);
    c.spawn().map(drop).map_err(Into::into)
}

/// The registered handler's open command of a URI scheme (`HKCR\<scheme>\shell\open\command`), read-only.
fn uri_handler_template(scheme: &str) -> Option<String> {
    use winreg::{enums::*, RegKey};
    RegKey::predef(HKEY_CLASSES_ROOT).open_subkey_with_flags(format!(r"{scheme}\shell\open\command"), KEY_READ).ok()?.get_value::<String, _>("").ok()
}

/// A URI to its handler without the "app starting" cursor; the shell (`rundll32`) when the handler is unusual.
fn open_uri_quietly(uri: &str) -> Result<()> {
    let scheme = uri.split_once(':').map(|(s, _)| s).unwrap_or_default();
    if let Some(cmd) = uri_handler_template(scheme).and_then(|t| quiet::handler_command(&t, uri)) {
        if quiet::spawn(&cmd, None).is_ok() {
            return Ok(());
        }
    }
    rundll32(uri)
}

impl ProcessLauncher for WinLauncher {
    /// Validated: `scheme://` or `scheme:path`, never `file:` (that would run arbitrary files through the shell).
    fn open_uri(&self, uri: &str) -> Result<()> {
        check_uri(uri)?;
        open_uri_quietly(uri)
    }
    fn open_path(&self, path: &Path) -> Result<()> {
        std::process::Command::new(sysdir::explorer()).arg(path).spawn()?;
        Ok(())
    }
    fn reveal(&self, path: &Path) -> Result<()> {
        std::process::Command::new(sysdir::explorer()).raw_arg(select_arg(path)?).spawn()?;
        Ok(())
    }
    fn spawn_tool(&self, exe: &Path, args: &[String], cwd: Option<&Path>) -> Result<std::process::Child> {
        // a console program opens a console window otherwise
        Ok(crate::caps::tool_command(exe, args, cwd).creation_flags(CREATE_NO_WINDOW).spawn()?)
    }
    fn spawn(&self, exe: &Path, args: &[String], cwd: Option<&Path>) -> Result<u32> {
        // an absolute program starts without the "app starting" cursor (see quiet.rs); a bare name is looked up by std
        if exe.is_absolute() {
            let line =
                std::iter::once(exe.to_string_lossy().into_owned()).chain(args.iter().cloned()).map(|a| quiet::quote_arg(&a)).collect::<Vec<_>>().join(" ");
            let dir = cwd.or_else(|| exe.parent().filter(|p| !p.as_os_str().is_empty()));
            return match quiet::spawn(&line, dir) {
                Err(e) if e.raw_os_error() == Some(ERROR_ELEVATION_REQUIRED) => {
                    let args = args.iter().map(|a| quiet::quote_arg(a)).collect::<Vec<_>>().join(" ");
                    elevation::start_asking(exe, &args, dir).map_err(Into::into)
                }
                r => r.map_err(Into::into),
            };
        }
        let mut c = std::process::Command::new(exe);
        c.args(args).creation_flags(CREATE_NO_WINDOW);
        if let Some(d) = cwd.or_else(|| exe.parent().filter(|p| !p.as_os_str().is_empty())) {
            c.current_dir(d);
        }
        // the Child (and its process handle) is dropped at once; tracking never uses it
        Ok(c.spawn()?.id())
    }
    fn processes(&self) -> Result<Vec<ProcInfo>> {
        Ok(procs::snapshot())
    }
    fn close_gracefully(&self, pids: &[u32]) -> Result<usize> {
        Ok(quit::close_windows(pids))
    }
    fn terminate(&self, pids: &[u32]) -> Result<usize> {
        Ok(quit::terminate(pids))
    }
}

// ---- autostart -----------------------------------------------------------------------------------------------------------------------

/// `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, value "Hex Launcher" = `"<exe>" --autostart`, exactly what
/// hex-app/src/setup.rs reads and writes (and what the NSIS uninstaller deletes).
pub struct RunKey;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "Hex Launcher";
/// Where Task Manager and Settings > Apps > Startup note that the user switched an entry off (first byte odd). The Run value stays.
const APPROVED_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

/// Absent or an even first byte: the entry runs.
fn startup_approved(value: Option<&[u8]>) -> bool {
    value.and_then(|v| v.first()).is_none_or(|b| b & 1 == 0)
}

fn delete_value(hkcu: &winreg::RegKey, key: &str) -> Result<()> {
    let Ok(key) = hkcu.open_subkey_with_flags(key, winreg::enums::KEY_SET_VALUE) else { return Ok(()) };
    match key.delete_value(RUN_VALUE) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

pub fn run_command(exe: &Path) -> String {
    format!("\"{}\" {}", exe.display(), crate::autostart::AUTOSTART_ARG)
}

impl Autostart for RunKey {
    fn is_enabled(&self) -> Result<bool> {
        use winreg::{enums::*, RegKey};
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let present = hkcu.open_subkey_with_flags(RUN_KEY, KEY_READ).and_then(|k| k.get_value::<String, _>(RUN_VALUE)).is_ok_and(|v| !v.trim().is_empty());
        let mark = hkcu.open_subkey_with_flags(APPROVED_KEY, KEY_READ).and_then(|k| k.get_raw_value(RUN_VALUE)).ok();
        Ok(present && startup_approved(mark.as_ref().map(|v| &v.bytes[..])))
    }
    fn stored_exe(&self) -> Result<Option<PathBuf>> {
        use winreg::{enums::*, RegKey};
        let v = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN_KEY, KEY_READ).and_then(|k| k.get_value::<String, _>(RUN_VALUE));
        Ok(v.ok().filter(|v| !v.trim().is_empty()).and_then(|v| crate::autostart::exe_in_command(&v)))
    }
    fn set_enabled(&self, on: bool, exe: &Path) -> Result<()> {
        use winreg::{enums::*, RegKey};
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if on {
            let (key, _) = hkcu.create_subkey(RUN_KEY)?;
            key.set_value(RUN_VALUE, &run_command(exe))?;
        } else {
            delete_value(&hkcu, RUN_KEY)?;
        }
        // an old "switched off" mark would keep the new entry from running; without an entry it is litter
        delete_value(&hkcu, APPROVED_KEY)
    }
}

// ---- system info ---------------------------------------------------------------------------------------------------------------------

pub struct WinSystem;

/// A time pattern of Windows (`HH:mm`, `h:mm tt`, `HH' h 'mm`): letters between quotes are plain text.
fn clock_of(pattern: &str) -> &'static str {
    match pattern.split('\'').step_by(2).flat_map(str::chars).find(|c| matches!(c, 'h' | 'H')) {
        Some('H') => "h23",
        Some(_) => "h12",
        None => "",
    }
}

impl SystemInfo for WinSystem {
    /// Same rule as hex-app/src/setup.rs `system_language`.
    fn language(&self) -> &'static str {
        // SAFETY: no arguments, no memory.
        let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
        hex_core::Lang::from_langid(id).unwrap_or_default().code()
    }

    /// The short time of Settings > Time & language > Language & region, with the user's own changes.
    fn clock(&self) -> String {
        use windows_sys::Win32::Globalization::{GetLocaleInfoEx, LOCALE_SSHORTTIME};
        let mut buf = [0u16; 80];
        // SAFETY: no name = the user's locale; the longest pattern Windows allows is 80 long, and the call is told so.
        let n = unsafe { GetLocaleInfoEx(std::ptr::null(), LOCALE_SSHORTTIME, buf.as_mut_ptr(), buf.len() as i32) };
        clock_of(&String::from_utf16_lossy(&buf[..usize::try_from(n - 1).unwrap_or(0)])).into()
    }

    /// Settings > Accessibility > Text size. The value is absent until the user moves the slider.
    fn text_scale(&self) -> u32 {
        use winreg::{enums::*, RegKey};
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(r"Software\Microsoft\Accessibility", KEY_READ)
            .and_then(|k| k.get_value::<u32, _>("TextScaleFactor"))
            .map_or(100, |v| v.clamp(100, 225))
    }
    fn tray_ready(&self) -> bool {
        !handheld::full_screen_experience()
    }
    fn tray_hidden(&self) -> bool {
        handheld::full_screen_experience()
    }
    fn panel_mm(&self) -> Option<u32> {
        handheld::panel_mm()
    }
    fn drives_key(&self) -> u64 {
        crate::drives::win::key()
    }

    /// The flag every reader sets, except Narrator, which leaves a note in its own key.
    fn screen_reader(&self) -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETSCREENREADER};
        use winreg::{enums::*, RegKey};
        let mut on: i32 = 0;
        // SAFETY: SPI_GETSCREENREADER writes one BOOL to the pointer, which lives through the call.
        let known = unsafe { SystemParametersInfoW(SPI_GETSCREENREADER, 0, std::ptr::from_mut(&mut on).cast(), 0) } != 0;
        known && on != 0
            || RegKey::predef(HKEY_CURRENT_USER)
                .open_subkey_with_flags(r"Software\Microsoft\Narrator\NoRoam", KEY_READ)
                .and_then(|k| k.get_value::<u32, _>("RunningState"))
                .is_ok_and(|v| v != 0)
    }

    fn os_line(&self) -> String {
        use winreg::{enums::*, RegKey};
        const KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        let read = |name: &str| {
            RegKey::predef(HKEY_LOCAL_MACHINE)
                .open_subkey_with_flags(KEY, KEY_READ)
                .and_then(|k| k.get_value::<String, _>(name))
                .ok()
                .map(|v| v.trim_end_matches('\0').to_string())
                .filter(|v| !v.is_empty())
        };
        match (read("ProductName"), read("CurrentBuild")) {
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

    fn utc_offset_min(&self) -> Result<i32> {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
        use windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
        let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut utc, mut local) = (zero, zero);
        // SAFETY: both pointers are to live FILETIME values on this stack.
        let ok = unsafe {
            GetSystemTimeAsFileTime(&mut utc);
            FileTimeToLocalFileTime(&utc, &mut local)
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let ticks = |f: &FILETIME| (i64::from(f.dwHighDateTime) << 32) | i64::from(f.dwLowDateTime);
        Ok(((ticks(&local) - ticks(&utc)) / 600_000_000) as i32)
    }

    fn total_ram_bytes(&self) -> Result<u64> {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        // SAFETY: zeroed POD with dwLength set, as the API requires.
        let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        // SAFETY: `m` was initialised above with dwLength set.
        if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(m.ullTotalPhys)
    }

    fn hardware(&self) -> Result<crate::hardware::Hardware> {
        Ok(hardware::read(self.total_ram_bytes().ok()))
    }

    fn drives(&self) -> Result<Vec<crate::drives::DriveInfo>> {
        crate::drives::win::list()
    }

    fn idle_this_thread(&self) {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN};
        // SAFETY: the pseudo-handle of the calling thread is always valid.
        unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) };
    }
}

/// Explorer reads its own command line: the quotes belong around the path, not around the whole switch,
/// or a path with spaces or commas opens the wrong folder.
fn select_arg(path: &Path) -> Result<String> {
    let p = path.display().to_string();
    if p.contains('"') {
        return Err(std::io::Error::from(std::io::ErrorKind::InvalidInput).into());
    }
    Ok(format!("/select,\"{p}\""))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Capability;

    #[test]
    fn time_patterns() {
        let of = ["HH:mm", "H:mm", "h:mm tt", "tt hh:mm", "HH' h 'mm", "'h' H.mm", "mm", ""].map(clock_of);
        assert_eq!(of, ["h23", "h23", "h12", "h12", "h23", "h23", "", ""]);
        assert!(matches!(WinSystem.clock().as_str(), "h23" | "h12"));
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hexplat-win-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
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
    fn launcher_validates_uris_and_lists_processes() {
        let l = WinLauncher;
        assert!(l.open_uri("file:///C:/Windows/System32/calc.exe").is_err());
        assert!(l.open_uri("C:\\Windows\\System32\\calc.exe").is_err());
        let me = std::process::id();
        let procs = l.processes().unwrap();
        assert!(procs.iter().any(|p| p.pid == me));
        let mine = procs.iter().find(|p| p.pid == me).unwrap();
        assert!(mine.image.is_some(), "image path without a handle");
    }

    #[test]
    fn run_value_matches_setup_rs() {
        assert_eq!(run_command(Path::new(r"C:\Program Files\Hex\hex-launcher.exe")), r#""C:\Program Files\Hex\hex-launcher.exe" --autostart"#);
    }

    #[test]
    fn an_entry_switched_off_in_task_manager_is_off() {
        assert!(startup_approved(None));
        assert!(startup_approved(Some(&[2, 0, 0, 0])) && startup_approved(Some(&[6, 0])) && startup_approved(Some(&[])));
        assert!(!startup_approved(Some(&[3, 0, 0, 0, 1])) && !startup_approved(Some(&[7])));
    }

    #[test]
    fn system_info_answers() {
        let s = WinSystem;
        assert!(s.free_bytes(&std::env::temp_dir()).unwrap() > 0);
        assert!(s.total_ram_bytes().unwrap() > 512 * 1024 * 1024);
        assert!((-14 * 60..=14 * 60).contains(&s.utc_offset_min().unwrap()));
        assert!(!s.os_line().is_empty());
    }

    #[test]
    fn windows_plugs_in_its_own_display_toast_elevation_and_streaming() {
        let p = crate::Platform::from_parts(parts());
        for c in [Capability::DisplayControl, Capability::Notifier, Capability::Elevation, Capability::StreamingHost, Capability::Autostart] {
            assert!(p.supports(c), "{c:?}");
        }
    }
}

#[cfg(test)]
mod reveal_tests {
    use super::*;
    #[test]
    fn explorer_gets_quotes_around_the_path_only() {
        assert_eq!(select_arg(Path::new(r"D:\My Games\a, b.exe")).unwrap(), r#"/select,"D:\My Games\a, b.exe""#);
        assert!(select_arg(Path::new(r#"D:\a" /root,b"#)).is_err());
    }
}
