//! Linux adapter (desktop distributions and Steam Deck / SteamOS).
//!
//! Secrets: Secret Service through the `keyring` crate. Paths: XDG. Launching: `xdg-open`. Processes: `/proc`, with
//! Wine/Proton games resolved to their `.exe` so the install-folder matcher in hex-store keeps working. Signals for
//! quitting. Stores: Steam (native, Flatpak, Snap), Heroic, Lutris. Gamepads: `/dev/hidraw`. Notifications:
//! `notify-send`. Autostart: `~/.config/autostart`. Streaming: Sunshine. Display modes and HDR: not implemented
//! (X11 `xrandr` / KDE `kscreen-doctor` / gamescope would each need their own path; Wayland has no common API).

use crate::autostart::{file_for, FileAutostart, Flavor};
use crate::caps::*;
use crate::error::{PlatformError, Reason, Result};
use crate::gamepad::hidraw::Hidraw;
use crate::keyring_store::KeyringStore;
use crate::paths::{resolve, FixedPaths, PathEnv};
use crate::platform::{Os, Parts};
use crate::secret::KeySealer;
use crate::stores::{stores_for, FsLocator};
use crate::streaming::Sunshine;
use crate::unix;
use crate::unsupported::Unsupported;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

pub fn parts() -> Parts {
    let env = PathEnv::from_process();
    let paths = resolve(Os::Linux, &env, Path::is_dir);
    let home = paths.home.clone().unwrap_or_default();
    let xdg_config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    let keyring = Arc::new(KeyringStore::new(Support::Partial("needs a Secret Service (GNOME Keyring, KWallet 6, KeePassXC)")));
    Parts {
        os: Os::Linux,
        secrets: keyring.clone(),
        sealer: Arc::new(KeySealer::new(keyring)),
        paths: Arc::new(FixedPaths(paths)),
        launcher: Arc::new(XdgLauncher),
        display: Arc::new(Unsupported(Reason::NotImplemented)),
        gamepad: Arc::new(Hidraw),
        notifier: Arc::new(NotifySend),
        autostart: Arc::new(FileAutostart { flavor: Flavor::XdgDesktop, file: file_for(Flavor::XdgDesktop, &home, xdg_config.as_deref()) }),
        elevation: Arc::new(Pkexec),
        system: Arc::new(LinuxSystem),
        audio: Arc::new(crate::couch_linux::Pactl),
        power: Arc::new(crate::couch_linux::Logind),
        status: Arc::new(crate::couch_linux::SysfsStatus),
        windows: Arc::new(Unsupported(Reason::NotImplemented)),
        streaming: Arc::new(Sunshine { os: Os::Linux, home: home.clone(), xdg_config: xdg_config.clone() }),
        stores: stores_for(Os::Linux)
            .iter()
            .map(|&s| Arc::new(FsLocator::new(s, Os::Linux, home.clone(), xdg_config.clone())) as Arc<dyn StoreLocator>)
            .collect(),
        tray: Support::Partial("needs libayatana-appindicator3; GNOME needs the AppIndicator extension"),
    }
}

/// Is `program` on `PATH`?
pub(crate) fn which(program: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join(program)).find(|c| c.is_file()))
}

// ---- launching -----------------------------------------------------------------------------------------------------------------------

pub struct XdgLauncher;

/// `file://` URI of an absolute path, for the FileManager1 D-Bus call.
pub fn file_uri(p: &Path) -> String {
    let mut s = String::from("file://");
    for c in p.to_string_lossy().split('/').filter(|c| !c.is_empty()) {
        s.push('/');
        s.push_str(&crate::stores::uri_component(c));
    }
    s
}

impl ProcessLauncher for XdgLauncher {
    fn open_uri(&self, uri: &str) -> Result<()> {
        check_uri(uri)?;
        unix::run_detached("xdg-open", &[OsStr::new(uri)])
    }
    fn open_path(&self, path: &Path) -> Result<()> {
        unix::run_detached("xdg-open", &[path.as_os_str()])
    }
    /// FileManager1.ShowItems (Nautilus, Dolphin, Nemo, Thunar...) and the folder itself when no file manager answers.
    fn reveal(&self, path: &Path) -> Result<()> {
        let item = format!("array:string:{}", file_uri(path));
        let shown = unix::run_capture(
            "dbus-send",
            &[
                "--session",
                "--print-reply",
                "--dest=org.freedesktop.FileManager1",
                "--type=method_call",
                "/org/freedesktop/FileManager1",
                "org.freedesktop.FileManager1.ShowItems",
                &item,
                "string:",
            ],
            Duration::from_secs(3),
        );
        if shown.is_some() {
            return Ok(());
        }
        self.open_path(path.parent().unwrap_or(path))
    }
    fn spawn(&self, exe: &Path, args: &[String], cwd: Option<&Path>) -> Result<u32> {
        unix::spawn_detached(exe, args, cwd.or_else(|| exe.parent().filter(|p| !p.as_os_str().is_empty())))
    }
    fn processes(&self) -> Result<Vec<ProcInfo>> {
        Ok(proc_snapshot(Path::new("/proc")))
    }
    fn close_gracefully(&self, pids: &[u32]) -> Result<usize> {
        Ok(unix::signal(pids, libc::SIGTERM))
    }
    fn terminate(&self, pids: &[u32]) -> Result<usize> {
        Ok(unix::signal(pids, libc::SIGKILL))
    }
}

/// Wine / Proton keep the Windows program in argv[0] (`Z:\home\u\Games\x\game.exe`, `C:\Program Files\x\game.exe`) while
/// `/proc/<pid>/exe` is the wine preloader. `Z:` is the whole Unix file system in every Wine prefix.
pub fn wine_image(argv0: &str) -> Option<PathBuf> {
    let a = argv0.trim();
    if !a.to_ascii_lowercase().ends_with(".exe") {
        return None;
    }
    let unixy = match a.strip_prefix("Z:").or_else(|| a.strip_prefix("z:")) {
        Some(rest) => rest.replace('\\', "/"),
        // `/...` is already a Unix path; another drive (`C:\...`) keeps its Windows form, matching by file name still works
        None => a.to_string(),
    };
    Some(PathBuf::from(unixy))
}

fn is_wine_loader(name: &str) -> bool {
    matches!(name, "wine-preloader" | "wine64-preloader" | "wine" | "wine64") || name.ends_with("-preloader")
}

/// One pass over `/proc` (any root for tests). Never opens a process: only reads `comm`, `cmdline` and the `exe` link.
pub fn proc_snapshot(root: &Path) -> Vec<ProcInfo> {
    let Ok(rd) = std::fs::read_dir(root) else { return Vec::new() };
    let mut out: Vec<ProcInfo> = rd
        .flatten()
        .filter_map(|e| {
            let pid: u32 = e.file_name().to_str()?.parse().ok()?;
            let dir = e.path();
            let exe = std::fs::read_link(dir.join("exe")).ok();
            let comm = std::fs::read_to_string(dir.join("comm")).unwrap_or_default().trim().to_string();
            let argv0 = std::fs::read(dir.join("cmdline")).ok().and_then(|b| b.split(|&c| c == 0).next().map(|a| String::from_utf8_lossy(a).into_owned()));
            let exe_name = exe.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
            let wine = exe_name.as_deref().is_some_and(is_wine_loader) || comm.to_ascii_lowercase().ends_with(".exe");
            let image = if wine { argv0.as_deref().and_then(wine_image).or(exe) } else { exe };
            let name =
                image.as_ref().and_then(|p| p.to_string_lossy().rsplit(['/', '\\']).next().map(str::to_string)).filter(|n| !n.is_empty()).unwrap_or(comm);
            (!name.is_empty()).then_some(ProcInfo { pid, name, image })
        })
        .collect();
    out.sort_by_key(|p| p.pid);
    out
}

// ---- notifications, elevation --------------------------------------------------------------------------------------------------------

pub struct NotifySend;

impl Notifier for NotifySend {
    fn support(&self) -> Support {
        if which("notify-send").is_some() {
            Support::Full
        } else {
            Support::Unsupported(Reason::MissingDependency)
        }
    }
    fn notify(&self, title: &str, body: &str) -> Result<()> {
        // `--` so a title starting with '-' is never read as an option
        unix::run_detached(
            "notify-send",
            &[OsStr::new("--app-name=Hex Launcher"), OsStr::new("--icon=hex-launcher"), OsStr::new("--"), OsStr::new(title), OsStr::new(body)],
        )
    }
}

/// polkit's `pkexec`. Hex itself needs no root on Linux (Sunshine's apps.json is in the user's home); kept for parity.
pub struct Pkexec;

impl Elevation for Pkexec {
    fn support(&self) -> Support {
        if which("pkexec").is_some() {
            Support::Partial("polkit prompt; nothing in Hex needs root on Linux")
        } else {
            Support::Unsupported(Reason::MissingDependency)
        }
    }
    fn run_elevated(&self, exe: &Path, args: &[String]) -> Result<i32> {
        if !exe.is_absolute() {
            return Err(PlatformError::Invalid("pkexec needs an absolute program path".into()));
        }
        let st = std::process::Command::new("pkexec").arg(exe).args(args).status()?;
        Ok(st.code().unwrap_or(-1))
    }
}

// ---- system info ---------------------------------------------------------------------------------------------------------------------

pub struct LinuxSystem;

/// `PRETTY_NAME="Ubuntu 24.04.1 LTS"` -> `Ubuntu 24.04.1 LTS`.
pub fn parse_os_release(text: &str) -> Option<String> {
    let get = |k: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(k)?.strip_prefix('='))
            .map(|v| v.trim().trim_matches('"').trim_matches('\'').to_string())
            .filter(|v| !v.is_empty())
    };
    get("PRETTY_NAME").or_else(|| get("NAME"))
}

/// `MemTotal:       16314856 kB` -> bytes.
pub fn parse_meminfo(text: &str) -> Option<u64> {
    let line = text.lines().find(|l| l.starts_with("MemTotal:"))?;
    let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb * 1024)
}

impl SystemInfo for LinuxSystem {
    fn language(&self) -> &'static str {
        unix::language_from_env(|k| std::env::var(k).ok())
    }
    fn os_line(&self) -> String {
        let name = std::fs::read_to_string("/etc/os-release").ok().and_then(|t| parse_os_release(&t)).unwrap_or_else(|| "Linux".into());
        match std::fs::read_to_string("/proc/sys/kernel/osrelease") {
            Ok(k) => format!("{name} (kernel {})", k.trim()),
            Err(_) => name,
        }
    }
    fn free_bytes(&self, path: &Path) -> Result<u64> {
        unix::free_bytes(path)
    }
    fn drives(&self) -> Result<Vec<crate::drives::DriveInfo>> {
        crate::drives::linux::list()
    }
    #[allow(unsafe_code, reason = "libc syscalls")]
    fn idle_this_thread(&self) {
        const WHO_PROCESS: libc::c_int = 1;
        const IDLE_CLASS: libc::c_int = 3 << 13;
        // SAFETY: plain syscalls; id 0 is the calling thread, no memory is passed.
        unsafe {
            libc::setpriority(libc::PRIO_PROCESS as _, 0, 19);
            libc::syscall(libc::SYS_ioprio_set, WHO_PROCESS, 0, IDLE_CLASS);
        }
    }
    fn total_ram_bytes(&self) -> Result<u64> {
        let t = std::fs::read_to_string("/proc/meminfo")?;
        parse_meminfo(&t).ok_or_else(|| PlatformError::Other("no MemTotal in /proc/meminfo".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wine_and_proton_images() {
        assert_eq!(wine_image(r"Z:\home\u\Games\Hades\Hades.exe").unwrap(), Path::new("/home/u/Games/Hades/Hades.exe"));
        assert_eq!(
            wine_image("/home/u/.steam/steam/steamapps/common/Game/game.exe").unwrap(),
            Path::new("/home/u/.steam/steam/steamapps/common/Game/game.exe")
        );
        assert!(wine_image(r"C:\windows\system32\services.exe").is_some());
        assert!(wine_image("/usr/bin/bash").is_none());
    }

    #[test]
    fn proc_snapshot_reads_a_fake_proc() {
        let root = std::env::temp_dir().join(format!("hexplat-proc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mk = |pid: &str, comm: &str, cmd: &[u8], exe: Option<&str>| {
            let d = root.join(pid);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("comm"), format!("{comm}\n")).unwrap();
            std::fs::write(d.join("cmdline"), cmd).unwrap();
            if let Some(t) = exe {
                std::os::unix::fs::symlink(t, d.join("exe")).unwrap();
            }
        };
        mk("100", "bash", b"/usr/bin/bash\0-l\0", Some("/usr/bin/bash"));
        mk("200", "Hades.exe", b"Z:\\home\\u\\Games\\Hades\\Hades.exe\0", Some("/opt/proton/bin/wine64-preloader"));
        mk("300", "kworker", b"", None);
        std::fs::create_dir_all(root.join("self")).unwrap();
        let p = proc_snapshot(&root);
        assert_eq!(p.len(), 3);
        assert_eq!(p[0].name, "bash");
        assert_eq!(p[1].name, "Hades.exe");
        assert_eq!(p[1].image.as_deref(), Some(Path::new("/home/u/Games/Hades/Hades.exe")));
        assert_eq!(p[2].name, "kworker");
        assert!(p[2].image.is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn real_proc_sees_this_process() {
        let me = std::process::id();
        assert!(XdgLauncher.processes().unwrap().iter().any(|p| p.pid == me && p.image.is_some()));
    }

    #[test]
    fn parsers() {
        assert_eq!(parse_os_release("NAME=\"SteamOS\"\nPRETTY_NAME=\"SteamOS Holo\"\nID=steamos\n").as_deref(), Some("SteamOS Holo"));
        assert_eq!(parse_os_release("NAME=Arch Linux\n").as_deref(), Some("Arch Linux"));
        assert_eq!(parse_meminfo("MemTotal:       16314856 kB\nMemFree: 1 kB\n"), Some(16314856 * 1024));
        assert_eq!(file_uri(Path::new("/home/u/My Games/x")), "file:///home/u/My%20Games/x");
    }

    #[test]
    fn uris_are_checked_before_xdg_open() {
        assert!(matches!(XdgLauncher.open_uri("file:///etc/passwd"), Err(PlatformError::Invalid(_))));
    }

    #[test]
    fn native_parts_are_consistent() {
        let p = crate::Platform::native();
        assert_eq!(p.os(), Os::Linux);
        assert!(!p.supports(crate::Capability::DisplayControl));
        assert_eq!(p.stores().len(), 3);
        assert!(p.system().total_ram_bytes().unwrap() > 0);
    }
}
