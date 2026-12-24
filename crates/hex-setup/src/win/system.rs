//! The real computer: what is installed, unpacking the installer safely, starting it with administrator rights and watching it.

use crate::follow::{Eyes, Installer};
use crate::host::{Facts, Host, Job, Order, Report, Stage};
use crate::work::{self, stage_of, Hands, Started};
use crate::{cli, payload};
use sha2::{Digest, Sha256};
use std::ffi::c_void;
use std::io::Write;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, LocalFree, ERROR_CANCELLED, ERROR_ELEVATION_REQUIRED, HANDLE, HLOCAL, HWND, LPARAM, WAIT_TIMEOUT, WPARAM};
use windows::Win32::Security::Authorization::{ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows::Win32::Security::{
    GetTokenInformation, TokenElevation, TokenUser, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_ELEVATION, TOKEN_QUERY, TOKEN_USER,
};
use windows::Win32::Storage::FileSystem::{CreateDirectoryW, GetDiskFreeSpaceExW, FILE_SHARE_READ};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
use windows::Win32::System::LibraryLoader::{FindResourceW, LoadResource, LockResource, SizeofResource};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyW, RegGetValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_SZ, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId, GetExitCodeProcess, OpenProcessToken, WaitForSingleObject, INFINITE};
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::{
    GetDlgItem, GetLastActivePopup, GetLayeredWindowAttributes, IsWindow, PostMessageW, LAYERED_WINDOW_ATTRIBUTES_FLAGS, LWA_ALPHA, SW_HIDE, SW_SHOWNORMAL,
    WM_COMMAND,
};

const PRODUCT: &str = "Hex Launcher";
const EXE: &str = "hex-launcher.exe";
const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Hex Launcher";
/// `MANUPRODUCTKEY` of the NSIS template: publisher, then product.
const KEY: &str = r"Software\Hex Launcher\Hex Launcher";
const WEBVIEW: &str = r"Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";

fn read(root: HKEY, key: &str, name: &str) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = std::mem::size_of_val(&buf) as u32;
    // SAFETY: the buffer and its length in bytes belong together; the strings are live.
    let r = unsafe {
        RegGetValueW(
            root,
            &HSTRING::from(key),
            &HSTRING::from(name),
            RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut len),
        )
    };
    r.is_ok().then(|| String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]))
}

/// A function, so the compiler does not reason about a build that has no installer inside.
#[inline(never)]
fn installed_bytes() -> u64 {
    payload::INSTALLED_BYTES
}

pub fn log_path() -> PathBuf {
    std::env::temp_dir().join("Hex Launcher Setup.log")
}

/// One line in the log. The log never holds more than file names, versions and codes.
pub fn log(line: &str) {
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(log_path()) {
        let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let _ = writeln!(f, "{:02}:{:02}:{:02} UTC  {line}", s / 3600 % 24, s / 60 % 60, s % 60);
    }
}

pub fn elevated() -> bool {
    // SAFETY: the token handle is closed; the structure is a live local of the right size.
    unsafe {
        let mut t = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t).is_err() {
            return false;
        }
        let (mut e, mut n) = (TOKEN_ELEVATION::default(), 0);
        let ok = GetTokenInformation(t, TokenElevation, Some((&raw mut e).cast()), std::mem::size_of_val(&e) as u32, &mut n).is_ok();
        let _ = CloseHandle(t);
        ok && e.TokenIsElevated != 0
    }
}

/// Processes of Hex itself. Only the list of names is read, no process is opened.
pub fn pids() -> Vec<u32> {
    let mut found = vec![];
    // SAFETY: the snapshot handle is closed; `e.dwSize` is set as the API demands.
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return found };
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(s, &mut e).is_ok();
        while more {
            let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            if String::from_utf16_lossy(&e.szExeFile[..n]).eq_ignore_ascii_case(EXE) {
                found.push(e.th32ProcessID);
            }
            more = Process32NextW(s, &mut e).is_ok();
        }
        let _ = CloseHandle(s);
    }
    found
}

fn running() -> bool {
    !pids().is_empty()
}

/// Hex runs, but only for somebody else who is signed in to this computer: it cannot be asked to close from here.
fn elsewhere() -> bool {
    // SAFETY: live out pointers; no process is opened.
    let session = |pid| unsafe {
        let mut s = 0;
        ProcessIdToSessionId(pid, &mut s).ok().map(|()| s)
    };
    // SAFETY: no arguments.
    let own = session(unsafe { GetCurrentProcessId() });
    let all = pids();
    own.is_some() && !all.is_empty() && all.into_iter().all(|p| session(p).is_some_and(|s| Some(s) != own))
}

fn webview() -> bool {
    [(HKEY_LOCAL_MACHINE, format!(r"SOFTWARE\WOW6432Node\{WEBVIEW}")), (HKEY_CURRENT_USER, format!(r"SOFTWARE\{WEBVIEW}"))]
        .iter()
        .any(|(r, k)| read(*r, k, "pv").is_some_and(|v| !v.is_empty() && v != "0.0.0.0"))
}

fn free(dir: &Path) -> Option<u64> {
    let there = dir.ancestors().find(|p| p.is_dir())?;
    let mut n = 0;
    // SAFETY: live string, live out pointer.
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(there), Some(&mut n), None, None).ok()? };
    Some(n)
}

/// Folder of an installed Hex: for all users first, then the per-user copy of the first versions.
fn installed() -> Option<(String, PathBuf, bool)> {
    [(HKEY_LOCAL_MACHINE, true), (HKEY_CURRENT_USER, false)].into_iter().find_map(|(root, all)| {
        let version = read(root, UNINSTALL, "DisplayVersion")?;
        let dir = PathBuf::from(read(root, UNINSTALL, "InstallLocation").unwrap_or_default().trim_matches('"'));
        dir.join(EXE).is_file().then_some((version, dir, all))
    })
}

fn default_dir() -> PathBuf {
    std::env::var_os("ProgramW6432")
        .or_else(|| std::env::var_os("ProgramFiles"))
        .map_or_else(|| PathBuf::from(r"C:\Program Files"), PathBuf::from)
        .join(PRODUCT)
}

pub struct Real {
    /// The window the permission prompt belongs to.
    pub window: isize,
    closing: bool,
    dir: PathBuf,
}

impl Real {
    pub fn new() -> Self {
        Real { window: 0, closing: false, dir: default_dir() }
    }
}

impl Default for Real {
    fn default() -> Self {
        Self::new()
    }
}

impl Host for Real {
    fn facts(&mut self, dir: Option<&Path>) -> Facts {
        let there = installed();
        self.dir = match (&there, dir) {
            (Some((_, d, true)), _) => d.clone(),
            (_, Some(d)) => d.to_path_buf(),
            _ => default_dir(),
        };
        Facts { installed: there.map(|t| t.0), dir: self.dir.clone(), running: running(), elsewhere: elsewhere(), webview: webview(), free: free(&self.dir) }
    }

    fn close_hex(&mut self) {
        self.closing = true;
        if let Some((_, dir, _)) = installed() {
            log("asking Hex to close");
            let _ = std::process::Command::new(dir.join(EXE)).arg("--close").spawn();
        }
    }

    fn begin(&mut self, order: &Order) -> Box<dyn Job> {
        let shared = Arc::new(Mutex::new(Report::at(Stage::Unpack)));
        let (tell, order) = (shared.clone(), order.clone());
        let mut hands = RealHands {
            window: self.window,
            closing: std::mem::take(&mut self.closing),
            token: token(),
            dir: self.dir.clone(),
            before: None,
            file: None,
            folder: None,
            process: None,
            since: Instant::now(),
        };
        std::thread::spawn(move || {
            log(&format!("setup {} begins, folder {}", env!("CARGO_PKG_VERSION"), hands.dir.display()));
            let end = work::run(&mut hands, &order, &mut |r| *tell.lock().unwrap() = r);
            log(&format!("end: {end:?}"));
            tell.lock().unwrap().outcome = Some(end);
        });
        Box::new(Shared(shared))
    }

    fn log(&self) -> PathBuf {
        log_path()
    }

    fn needed(&self) -> u64 {
        installed_bytes().max(24 << 20) + (32 << 20)
    }
}

/// Where the setup file comes from.
const DOWNLOADS: &str = "https://github.com/HexArchy/hex-launcher/releases/latest";

fn explorer() -> PathBuf {
    std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from).join("explorer.exe")
}

/// The page with the setup file in the browser of the user, through Explorer: never with the rights of an administrator.
pub fn open_downloads() {
    if let Err(e) = std::process::Command::new(explorer()).arg(DOWNLOADS).spawn() {
        log(&format!("the browser did not open: {e}"));
    }
}

/// Starts the installed Hex as the user, also when the setup itself was started as administrator.
/// `silent`: the sound was switched off here, so the opening of the very first start stays silent too.
pub fn start_hex(dir: &Path, silent: bool) {
    let exe = dir.join(EXE);
    log("starting Hex");
    let r = if elevated() {
        std::process::Command::new(explorer()).arg(&exe).spawn()
    } else {
        std::process::Command::new(&exe).args(silent.then_some("--no-sound")).current_dir(dir).spawn()
    };
    match r {
        // SAFETY: no pointers. Lets Hex come to the front.
        Ok(c) => unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(c.id());
        },
        Err(e) => log(&format!("Hex did not start: {e}")),
    }
}

pub fn hex_dir() -> PathBuf {
    installed().map_or_else(default_dir, |i| i.1)
}

fn token() -> String {
    format!("{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis()))
}

struct Shared(Arc<Mutex<Report>>);
impl Job for Shared {
    fn poll(&mut self) -> Report {
        self.0.lock().unwrap().clone()
    }
}

/// The installer inside this program, empty in a preview build.
pub fn embedded() -> &'static [u8] {
    // SAFETY: a resource stays mapped as long as the program runs; its size comes from the same resource.
    unsafe {
        let Ok(m) = windows::Win32::System::LibraryLoader::GetModuleHandleW(None) else { return &[] };
        let r = FindResourceW(Some(m), PCWSTR(100 as *const u16), PCWSTR(10 as *const u16));
        if r.is_invalid() {
            return &[];
        }
        let Ok(d) = LoadResource(Some(m), r) else { return &[] };
        let p = LockResource(d);
        if p.is_null() {
            return &[];
        }
        std::slice::from_raw_parts(p.cast::<u8>(), SizeofResource(Some(m), r) as usize)
    }
}

/// A handle that is closed when it goes.
struct Handle(HANDLE);
// SAFETY: a kernel handle may be used from any thread.
unsafe impl Send for Handle {}
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and closed once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// The unpacked installer. Its handle forbids every change to the file from the moment it is checked until it has ended.
pub struct Unpacked {
    folder: PathBuf,
    pub path: PathBuf,
    guard: Option<std::fs::File>,
}

impl Drop for Unpacked {
    fn drop(&mut self) {
        self.guard = None;
        for _ in 0..20 {
            // a virus scanner may still look at it
            if std::fs::remove_file(&self.path).is_ok() || !self.path.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = std::fs::remove_dir(&self.folder);
    }
}

fn user_sid() -> windows::core::Result<String> {
    // SAFETY: the buffer is large enough for the token user (checked by the call) and outlives the pointers into it; the string is freed.
    unsafe {
        let mut t = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t)?;
        let t = Handle(t);
        let mut buf = [0u64; 32];
        let mut n = 0;
        GetTokenInformation(t.0, TokenUser, Some(buf.as_mut_ptr().cast()), std::mem::size_of_val(&buf) as u32, &mut n)?;
        let user = &*buf.as_ptr().cast::<TOKEN_USER>();
        let mut s = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut s)?;
        let text = s.to_string().unwrap_or_default();
        let _ = LocalFree(Some(HLOCAL(s.0.cast())));
        Ok(text)
    }
}

/// Writes `bytes` into a new folder that only this user, the system and administrators can open, then reads the file back and compares.
/// `Err(None)`: the bytes are not the ones this program was built with.
pub fn unpack(bytes: &[u8], sha: &[u8; 32], under: &Path) -> Result<Unpacked, Option<String>> {
    let text = |e: windows::core::Error| Some(e.message().trim().to_string());
    if bytes.is_empty() {
        return Err(None);
    }
    let sid = user_sid().map_err(text)?;
    // the name cannot be guessed, and CreateDirectory fails when it is already there
    let mut seed = Sha256::new();
    seed.update(token());
    seed.update(format!("{:p}{:?}", &sid, Instant::now()));
    let name: String = seed.finalize().iter().take(10).map(|b| format!("{b:02x}")).collect();
    let folder = under.join(format!("Hex Launcher Setup {name}"));
    let path = folder.join("Hex Launcher Setup.exe");
    // SAFETY: strings, buffers and structures are live for each call; the security descriptor is freed after its only use.
    unsafe {
        let mut sd = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &HSTRING::from(format!("D:P(A;OICI;FA;;;{sid})(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)")),
            SDDL_REVISION_1,
            &mut sd,
            None,
        )
        .map_err(text)?;
        let sa = SECURITY_ATTRIBUTES { nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd.0, bInheritHandle: false.into() };
        let made = CreateDirectoryW(&HSTRING::from(folder.as_path()), Some(&sa));
        let _ = LocalFree(Some(HLOCAL(sd.0)));
        made.map_err(text)?;
        let mut out = Unpacked { folder, path, guard: None };
        let io = |e: std::io::Error| Some(e.to_string());
        {
            let mut f = std::fs::OpenOptions::new().write(true).create_new(true).share_mode(0).open(&out.path).map_err(io)?;
            f.write_all(bytes).and_then(|()| f.sync_all()).map_err(io)?;
        }
        // from here on nobody can write to it; what is hashed is what will run
        let mut f = std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ.0).open(&out.path).map_err(io)?;
        let mut hash = Sha256::new();
        std::io::copy(&mut f, &mut hash).map_err(io)?;
        if hash.finalize().as_slice() != sha {
            return Err(None);
        }
        out.guard = Some(f);
        Ok(out)
    }
}

/// Starts the installer with administrator rights. `Ok(None)`: the user said no.
fn elevate(file: &Path, args: &str, window: isize, visible: bool) -> Result<Option<Handle>, windows::core::Error> {
    let (file, args) = (HSTRING::from(file), HSTRING::from(args));
    let windir = HSTRING::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()).as_os_str());
    let mut i = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        hwnd: HWND(window as *mut c_void),
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        lpDirectory: PCWSTR(windir.as_ptr()),
        nShow: if visible { SW_SHOWNORMAL.0 } else { SW_HIDE.0 },
        ..Default::default()
    };
    // SAFETY: all strings outlive the call; the returned process handle is owned by the wrapper.
    unsafe {
        match ShellExecuteExW(&mut i) {
            Ok(()) => Ok(Some(Handle(i.hProcess))),
            Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => Ok(None),
            Err(e) => Err(e),
        }
    }
}

struct RealHands {
    window: isize,
    closing: bool,
    token: String,
    dir: PathBuf,
    /// The main program as it was before: size and time.
    before: Option<(u64, std::time::SystemTime)>,
    file: Option<Unpacked>,
    folder: Option<PathBuf>,
    process: Option<Handle>,
    since: Instant,
}

fn stamp(p: &Path) -> Option<(u64, std::time::SystemTime)> {
    let m = std::fs::metadata(p).ok()?;
    Some((m.len(), m.modified().ok()?))
}

fn stage(token: &str) -> Option<(Stage, bool)> {
    stage_of(&read(HKEY_LOCAL_MACHINE, KEY, "SetupStage")?, token)
}

impl Hands for RealHands {
    fn wait_for_hex(&mut self) {
        while self.closing && running() && self.since.elapsed() < Duration::from_secs(6) {
            std::thread::sleep(Duration::from_millis(80));
        }
    }

    fn unpack(&mut self) -> Result<(), Option<String>> {
        // SAFETY: no pointers; COM for ShellExecute on this thread.
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_APARTMENTTHREADED | windows::Win32::System::Com::COINIT_DISABLE_OLE1DDE,
            );
        }
        let f = unpack(embedded(), &payload::SHA256, &std::env::temp_dir()).inspect_err(|e| log(&format!("unpacking: {e:?}")))?;
        log("installer unpacked, hash is right");
        self.folder = Some(f.folder.clone());
        self.file = Some(f);
        Ok(())
    }

    fn start(&mut self, order: &Order) -> Started {
        self.before = stamp(&self.dir.join(EXE));
        let args = cli::order(order, &self.token);
        match elevate(&self.file.as_ref().unwrap().path, &args, self.window, false) {
            Ok(Some(h)) => {
                log(&format!("installer started: {args}"));
                self.process = Some(h);
                Started::Yes
            }
            Ok(None) => Started::Denied,
            Err(e) => Started::No(format!("{} ({:#010x})", e.message().trim(), e.code().0)),
        }
    }

    fn ended(&mut self) -> Option<u32> {
        let h = self.process.as_ref()?.0;
        // SAFETY: a live process handle, a live out pointer.
        unsafe {
            if WaitForSingleObject(h, 60) == WAIT_TIMEOUT {
                return None;
            }
            let mut c = 1;
            let _ = GetExitCodeProcess(h, &mut c);
            log(&format!("installer ended with code {c}"));
            Some(c)
        }
    }

    fn stage(&mut self) -> Option<(Stage, bool)> {
        stage(&self.token)
    }

    fn written(&mut self) -> (u64, u64) {
        let now = stamp(&self.dir.join(EXE));
        (if now == self.before { 0 } else { now.map_or(0, |n| n.0.min(installed_bytes())) }, installed_bytes())
    }

    fn webview(&mut self) -> bool {
        webview()
    }

    fn online(&mut self) -> bool {
        let mut f = windows::Win32::Networking::WinInet::INTERNET_CONNECTION::default();
        // SAFETY: a live out pointer. Asks Windows, sends nothing.
        unsafe { windows::Win32::Networking::WinInet::InternetGetConnectedState(&mut f, None).is_ok() }
    }

    fn hex_running(&mut self) -> bool {
        running()
    }

    fn replaced(&mut self) -> bool {
        installed_bytes() == 0 || stamp(&self.dir.join(EXE)).is_some_and(|s| s.0 == installed_bytes())
    }

    fn full(&mut self) -> bool {
        // what NSIS had written is still there or already gone: the room for a second copy tells it
        free(&self.dir).is_some_and(|f| f < (4 << 20))
    }

    fn after(&mut self, order: &Order) {
        if !order.autostart {
            return;
        }
        // the same value Hex writes itself (docs/ARCHITECTURE.md, `autostart`); this program runs as the user, the installer may not
        let value: Vec<u16> = format!("\"{}\" --autostart", self.dir.join(EXE).display()).encode_utf16().chain([0]).collect();
        // SAFETY: the data pointer and its length in bytes belong to the live vector; the key is closed.
        unsafe {
            let mut k = HKEY::default();
            if RegCreateKeyW(HKEY_CURRENT_USER, w!(r"Software\Microsoft\Windows\CurrentVersion\Run"), &mut k).is_ok() {
                let r = RegSetValueExW(k, w!("Hex Launcher"), None, REG_SZ, Some(std::slice::from_raw_parts(value.as_ptr().cast(), value.len() * 2)));
                log(&format!("start with Windows: {}", r.is_ok()));
                let _ = RegCloseKey(k);
            }
        }
    }

    fn clean(&mut self) {
        self.process = None;
        self.file = None;
        if let Some(f) = self.folder.take().filter(|f| f.exists()) {
            log(&format!("left behind: {}", f.display()));
        }
    }
}

/// `/S` and friends: the NSIS installer with exactly these arguments, its exit code is ours. With no arguments it shows its own window.
pub fn pass(args: &str) -> i32 {
    let f = match unpack(embedded(), &payload::SHA256, &std::env::temp_dir()) {
        Ok(f) => f,
        Err(e) => {
            log(&format!("unpacking: {e:?}"));
            return 2;
        }
    };
    log(&format!("passing on: {args}"));
    match elevate(&f.path, args, 0, true) {
        Ok(Some(h)) => {
            let mut c = 2;
            // SAFETY: a live process handle, a live out pointer.
            unsafe {
                WaitForSingleObject(h.0, INFINITE);
                let _ = GetExitCodeProcess(h.0, &mut c);
            }
            c as i32
        }
        // what a script saw before: the user pressed no
        Ok(None) => ERROR_CANCELLED.0 as i32,
        Err(e) => {
            log(&format!("not started: {e}"));
            ERROR_ELEVATION_REQUIRED.0 as i32
        }
    }
}

/// What the picture of an update can see (crate::follow).
pub struct RealEyes {
    exe: PathBuf,
    before: Option<(u64, std::time::SystemTime)>,
    began: Instant,
    /// The installer's window.
    parent: isize,
}

impl RealEyes {
    pub fn new(about: &cli::Update) -> Self {
        let exe = about.dir.join(EXE);
        RealEyes { before: stamp(&exe), exe, began: Instant::now(), parent: about.parent }
    }
}

const CANCEL: i32 = 2;

impl Eyes for RealEyes {
    fn now(&self) -> f32 {
        self.began.elapsed().as_secs_f32()
    }

    fn word(&self) -> String {
        read(HKEY_LOCAL_MACHINE, KEY, "SetupStage").unwrap_or_default()
    }

    fn written(&self) -> u64 {
        let now = stamp(&self.exe);
        if now == self.before {
            0
        } else {
            now.map_or(0, |n| n.0)
        }
    }

    /// NSIS switches its cancel button off while it works and on again when it had to stop.
    fn installer(&self) -> Installer {
        if self.parent == 0 {
            return Installer::Unknown;
        }
        let h = HWND(self.parent as *mut c_void);
        // SAFETY: calls that take any handle value and only read.
        unsafe {
            if !IsWindow(Some(h)).as_bool() {
                return Installer::Gone;
            }
            super::window::stay_behind(GetLastActivePopup(h), h);
            match GetDlgItem(Some(h), CANCEL) {
                Ok(b) if IsWindowEnabled(b).as_bool() => Installer::Stopped,
                _ => Installer::Works,
            }
        }
    }

    fn go_on(&mut self) {
        log("the update could not finish: the installer puts the old Hex back");
        // SAFETY: a message with plain values to the window that started this program; NSIS ignores it while the button is off.
        unsafe {
            let _ = PostMessageW(Some(HWND(self.parent as *mut c_void)), WM_COMMAND, WPARAM(CANCEL as usize), LPARAM(0));
        }
    }

    fn hex_is_back(&self) -> bool {
        super::window::hex_is_back()
    }
}

/// Stands by until the installer has ended (crate::follow::Keep). Quick to leave: this file lies in the folder the installer removes last.
pub fn keep(about: &cli::Update) -> i32 {
    let mut k = crate::follow::Keep::new(&about.token, RealEyes::new(about));
    while k.look(!super::window::update_picture() && unseen(about.parent)) {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    0
}

/// The installer made its window invisible for the picture (HexGuiInit) and has not shown it again (HexShowSelf).
fn unseen(window: isize) -> bool {
    let mut alpha = 255u8;
    let mut how = LAYERED_WINDOW_ATTRIBUTES_FLAGS::default();
    // SAFETY: takes any handle value and writes two live variables.
    let known = unsafe { GetLayeredWindowAttributes(HWND(window as *mut c_void), None, Some(&mut alpha), Some(&mut how)) }.is_ok();
    known && how.contains(LWA_ALPHA) && alpha == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-setup-test-{name}-{}", token()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_unpacked_file_is_checked_locked_and_removed() {
        let d = tmp("1");
        let bytes = b"MZ not really a program".repeat(1000);
        let sha: [u8; 32] = Sha256::digest(&bytes).into();
        let f = unpack(&bytes, &sha, &d).unwrap();
        let (path, folder) = (f.path.clone(), f.folder.clone());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        // nobody can change, replace or remove it while it is in use
        assert!(std::fs::OpenOptions::new().write(true).open(&path).is_err());
        assert!(std::fs::remove_file(&path).is_err());
        assert!(std::fs::rename(&path, d.join("x")).is_err());
        drop(f);
        assert!(!folder.exists());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_wrong_hash_is_refused_and_leaves_nothing() {
        let d = tmp("2");
        assert!(matches!(unpack(b"MZ something else", &[7; 32], &d), Err(None)));
        assert!(matches!(unpack(b"", &[0; 32], &d), Err(None)));
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn the_folder_is_closed_to_other_users() {
        let d = tmp("3");
        let bytes = b"MZ".to_vec();
        let f = unpack(&bytes, &Sha256::digest(&bytes).into(), &d).unwrap();
        let out = std::process::Command::new("icacls").arg(&f.folder).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        assert_eq!(text.matches("(F)").count(), 3, "{text}");
        assert!(!text.contains("(I)"), "{text}");
        drop(f);
        std::fs::remove_dir_all(d).unwrap();
    }
}
