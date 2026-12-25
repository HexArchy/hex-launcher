//! Linux adapter (desktop distributions and Steam Deck / SteamOS).
//!
//! Secrets: Secret Service through the `keyring` crate. Paths: XDG. Launching: `xdg-open`. Processes: `/proc`, with
//! Wine/Proton games resolved to their `.exe` so the install-folder matcher in hex-store keeps working. Signals for
//! quitting. Stores: Steam (native, Flatpak, Snap), Heroic, Lutris. Gamepads: `/dev/hidraw`. Notifications:
//! `notify-send`. Autostart: `~/.config/autostart`. Streaming: Sunshine. Displays: `display_linux.rs`.

use crate::autostart::{file_for, FileAutostart, Flavor};
use crate::caps::*;
use crate::clouds::{self, CloudFolder, CloudFolders, Sources};
use crate::desk::{png_of, Clipboard, Dialogs, Files, Picture, Tone, Window};
use crate::error::{Capability, PlatformError, Reason, Result};
use crate::folders::{self, KnownFolders, UserFolders};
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
        display: Arc::new(crate::display_linux::Displays),
        gamepad: Arc::new(Hidraw),
        notifier: Arc::new(NotifySend),
        autostart: Arc::new(FileAutostart { flavor: Flavor::XdgDesktop, file: file_for(Flavor::XdgDesktop, &home, xdg_config.as_deref()) }),
        elevation: Arc::new(Pkexec),
        system: Arc::new(LinuxSystem),
        audio: Arc::new(crate::couch_linux::Pactl),
        power: Arc::new(crate::couch_linux::Logind),
        status: Arc::new(crate::couch_linux::SysfsStatus),
        folders: Arc::new(LinuxFolders),
        clouds: Arc::new(LinuxClouds),
        dialogs: Arc::new(LinuxDialogs),
        clipboard: Arc::new(LinuxClipboard),
        trash: Arc::new(GioTrash),
        hdr_pictures: Arc::new(Unsupported(Reason::NotOnThisOs)),
        windows: Arc::new(crate::clientwin_linux::X11Windows),
        pads: Arc::new(crate::padread_linux::JoystickPads),
        pointer: Arc::new(crate::pointer_linux::XtestPointer),
        lan: Arc::new(crate::lan::UnixLan),
        awake: Arc::new(crate::awake_linux::LinuxAwake),
        // MangoHud could write a list, but it is loaded into the game, and Hex puts nothing there
        frames: Arc::new(Unsupported(Reason::NotImplemented)),
        shortcuts: Arc::new(crate::shortcut::DesktopFiles),
        streaming: Arc::new(Sunshine { os: Os::Linux, home: home.clone(), xdg_config: xdg_config.clone() }),
        moonlight: Arc::new(LinuxMoonlight { home: home.clone(), xdg_config: xdg_config.clone() }),
        cloud_play: Arc::new(LinuxCloudPlay(home.clone())),
        bluetooth: Arc::new(LinuxBluetooth),
        // programs come from the distribution or Flathub: Hex opens the page
        setups: Arc::new(Unsupported(Reason::NotOnThisOs)),
        steam: Arc::new(crate::steam_linux::LinuxSteam),
        stores: stores_for(Os::Linux)
            .iter()
            .map(|&s| Arc::new(FsLocator::new(s, Os::Linux, home.clone(), xdg_config.clone())) as Arc<dyn StoreLocator>)
            .collect(),
        tray: if crate::host::game_mode() {
            Support::Unsupported(Reason::NotOnThisOs)
        } else {
            Support::Partial("needs libayatana-appindicator3; GNOME needs the AppIndicator extension")
        },
    }
}

/// Is `program` on `PATH`?
pub(crate) fn which(program: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join(program)).find(|c| c.is_file()))
}

struct LinuxCloudPlay(PathBuf);

impl crate::CloudPlay for LinuxCloudPlay {
    fn find(&self) -> Option<crate::geforcenow::CloudApp> {
        let exe = crate::geforcenow::linux_apps(&self.0).into_iter().find(|p| p.exists())?;
        Some(crate::geforcenow::CloudApp { exe, shortcuts: Vec::new() })
    }
    fn open(&self, app: &crate::geforcenow::CloudApp, _: Option<&crate::geforcenow::Shortcut>) -> Result<()> {
        unix::spawn_detached(&app.exe, &[], None).map(|_| ())
    }
}

struct LinuxBluetooth;

impl LinuxBluetooth {
    fn page() -> Option<Vec<&'static str>> {
        crate::bluetooth::linux_page(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(), |p| which(p).is_some())
    }
}

impl crate::BluetoothPage for LinuxBluetooth {
    fn support(&self) -> Support {
        if crate::host::game_mode() {
            Support::Unsupported(Reason::NotOnThisOs) // Steam's own menu has the page there
        } else if Self::page().is_some() {
            Support::Full
        } else {
            Support::Unsupported(Reason::MissingDependency)
        }
    }
    fn open(&self) -> Result<()> {
        let cmd = Self::page().ok_or(PlatformError::unsupported(Capability::BluetoothPage, Reason::MissingDependency))?;
        let args: Vec<&OsStr> = cmd[1..].iter().map(OsStr::new).collect();
        unix::run_detached(cmd[0], &args)
    }
}

struct LinuxMoonlight {
    home: PathBuf,
    xdg_config: Option<PathBuf>,
}

impl crate::StreamClient for LinuxMoonlight {
    fn find(&self) -> Result<Option<crate::moonlight::Client>> {
        Ok(crate::moonlight::linux_clients(&self.home, which("moonlight")).into_iter().find(|c| c.exe.exists()))
    }
    fn hosts(&self) -> Result<Vec<crate::moonlight::RemoteHost>> {
        use crate::moonlight::{hosts_from, linux_settings, parse_ini, read_small};
        let at = |p: &PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
        let newest = linux_settings(&self.home, self.xdg_config.as_deref()).into_iter().filter(|p| at(p).is_some()).max_by_key(at);
        Ok(newest.and_then(|p| read_small(&p)).map(|b| hosts_from(&parse_ini(&String::from_utf8_lossy(&b)))).unwrap_or_default())
    }
}

// ---- folders and dialogs -------------------------------------------------------------------------------------------------------------

pub struct LinuxFolders;

impl UserFolders for LinuxFolders {
    fn known(&self) -> KnownFolders {
        let env = folders::process_env;
        let home = env("HOME");
        let config = env("XDG_CONFIG_HOME").or_else(|| Some(home.as_ref()?.join(".config")));
        let text = config.and_then(|c| std::fs::read_to_string(c.join("user-dirs.dirs")).ok()).unwrap_or_default();
        folders::linux(home, &env, &text)
    }
    /// GNOME and KDE both use `Screenshots` in the pictures folder.
    fn captures(&self) -> folders::CaptureFolders {
        folders::CaptureFolders { screenshots: self.known().pictures.map(|p| p.join("Screenshots")), ..Default::default() }
    }
}

pub struct LinuxClouds;

impl CloudFolders for LinuxClouds {
    fn find(&self) -> Vec<CloudFolder> {
        let mounts = std::fs::read_to_string("/proc/self/mountinfo").map(|t| clouds::mounts(&t)).unwrap_or_default();
        clouds::find(Os::Linux, &Sources { folders: LinuxFolders.known(), mounts, ..Default::default() })
    }
}

pub struct LinuxDialogs;

impl Dialogs for LinuxDialogs {
    fn support(&self) -> Support {
        if crate::desktop::can_pick() {
            Support::Full
        } else {
            Support::Unsupported(Reason::MissingDependency)
        }
    }
    fn message(&self, tone: Tone, ask: bool, text: &str) -> Option<bool> {
        crate::desktop::message(tone, ask, text)
    }
    fn pick_folder(&self, _: &Window, title: &str) -> Result<Option<PathBuf>> {
        Ok(crate::desktop::pick_folder(title))
    }
    /// The portal, else GNOME's or KDE's dialog helper.
    fn pick_file(&self, _: &Window, title: &str, filter: &str, files: Files) -> Result<Option<PathBuf>> {
        // the portal shows every file: what a game starts from has no common ending here, and the app checks the choice
        if let Some(answer) = crate::desktop::portal_file(title) {
            return Ok(answer);
        }
        let clean = |s: &str| s.replace(['\0', '|'], " ");
        let kinds = match files {
            Files::Games => "*",
            Files::Pictures => "*.png *.jpg *.jpeg *.ico *.icns *.PNG *.JPG *.JPEG",
            Files::Addons => "*.hexaddon",
        };
        let mut c = if which("zenity").is_some() {
            let mut c = crate::host::host_command("zenity");
            c.arg("--file-selection").arg(format!("--title={}", clean(title))).arg(format!("--file-filter={} | {kinds}", clean(filter)));
            c
        } else if which("kdialog").is_some() {
            let mut c = crate::host::host_command("kdialog");
            c.args(["--title", &clean(title), "--getopenfilename"]).arg(folders::process_env("HOME").unwrap_or_else(|| "/".into())).arg(kinds);
            c
        } else {
            return Err(PlatformError::unsupported(Capability::Dialogs, Reason::MissingDependency));
        };
        let out = c.output()?;
        let path = String::from_utf8_lossy(&out.stdout).trim_end_matches(['\n', '\r']).to_string();
        Ok((out.status.success() && path.starts_with('/')).then(|| PathBuf::from(path)))
    }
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

/// The tag of the interface's language as speech-dispatcher takes it (`de`, `pt-BR`); English for anything that is none.
fn spoken(lang: &str) -> &str {
    let tag = (2..=8).contains(&lang.len()) && lang.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') && !lang.starts_with('-');
    if tag {
        lang
    } else {
        "en"
    }
}

impl ProcessLauncher for XdgLauncher {
    fn open_uri(&self, uri: &str) -> Result<()> {
        check_uri(uri)?;
        // to the Steam whose library Hex shows: the desktop's handler for steam: links may be another installation
        if uri.to_ascii_lowercase().starts_with("steam:") {
            if let Some(root) = steam_root() {
                let mut cmd = crate::stores::steam_command(&root);
                cmd.push(uri.into());
                let args: Vec<String> = cmd[1..].iter().map(|a| a.to_string_lossy().into_owned()).collect();
                if unix::spawn_detached(Path::new(&cmd[0]), &args, None).is_ok() {
                    return Ok(());
                }
            }
        }
        // 3: a tool is missing, 4: the action failed
        unix::open_link("xdg-open", uri, &[3, 4])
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

/// The data folder of the Steam in use, links resolved.
pub fn steam_root() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME").filter(|h| !h.is_empty())?);
    let (root, _) = crate::stores::data_root(crate::stores::StoreId::Steam, Os::Linux, &home, None, Path::exists)?;
    Some(std::fs::canonicalize(&root).unwrap_or(root))
}

fn args_of(dir: &Path) -> Vec<String> {
    let raw = std::fs::read(dir.join("cmdline")).unwrap_or_default();
    raw.split(|c| *c == 0).filter(|a| !a.is_empty()).map(|a| String::from_utf8_lossy(a).into_owned()).collect()
}

fn pids(proc: &Path) -> Vec<(u32, PathBuf)> {
    let mut v: Vec<(u32, PathBuf)> =
        std::fs::read_dir(proc).into_iter().flatten().flatten().filter_map(|e| Some((e.file_name().to_str()?.parse().ok()?, e.path()))).collect();
    v.sort_by_key(|(p, _)| *p);
    v
}

/// The client process of the Steam in `root` and its arguments. Not by the pid in `registry.vdf`: a sandbox counts its own pids.
pub fn steam_client(root: &Path) -> Option<(u32, Vec<String>)> {
    let p = proc_snapshot(Path::new("/proc")).into_iter().find(|p| p.name == "steam" && p.image.as_ref().is_some_and(|i| i.starts_with(root)))?;
    Some((p.pid, args_of(&Path::new("/proc").join(p.pid.to_string()))))
}

/// The game Steam runs now: it wraps every game in `reaper SteamLaunch AppId=N -- ...`. A `reaper` that runs Hex itself (added to
/// Steam as a non-Steam game) does not count. `RunningAppID` in `registry.vdf` is written late, so it is not asked.
pub fn steam_running_app() -> Option<u32> {
    running_app_in(Path::new("/proc"), std::process::id())
}

/// See [`steam_running_app`]; `proc` and `me` for tests. The game started last wins.
pub fn running_app_in(proc: &Path, me: u32) -> Option<u32> {
    // `pid (name with ) in it) S ppid ...`
    let parent = |pid: u32| -> Option<u32> {
        let t = std::fs::read_to_string(proc.join(pid.to_string()).join("stat")).ok()?;
        t.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
    };
    let above: Vec<u32> = std::iter::successors(Some(me), |p| parent(*p).filter(|p| *p > 1)).take(64).collect();
    pids(proc)
        .into_iter()
        .rev()
        .filter(|(pid, dir)| !above.contains(pid) && std::fs::read_to_string(dir.join("comm")).is_ok_and(|c| c.trim() == "reaper"))
        .find_map(|(_, dir)| args_of(&dir).iter().skip_while(|a| *a != "SteamLaunch").find_map(|a| a.strip_prefix("AppId=")?.parse().ok()))
}

/// The kernel shows a program in Flatpak under the paths of its sandbox, where the private folder `~/.var/app/<id>` is the home
/// folder. Its cgroup names the app: `.../app-flatpak-com.valvesoftware.Steam-1234.scope`.
pub fn out_of_flatpak(image: &Path, home: &Path, cgroup: &str) -> Option<PathBuf> {
    let rel = image.strip_prefix(home).ok().filter(|r| !r.starts_with(".var/app"))?;
    let scope = cgroup.lines().find_map(|l| l.split_once("app-flatpak-")).map(|(_, s)| s.split(['/', '\n']).next().unwrap_or(s))?;
    let id = scope.rsplit_once('-')?.0;
    Some(home.join(".var/app").join(id).join(rel))
}

/// The image as the install folders of Hex name it: links resolved (`/home` is one on Fedora Atomic), out of the sandbox.
fn host_image(image: PathBuf, dir: &Path, wine: bool, home: Option<&Path>) -> PathBuf {
    if let Some(p) = home.filter(|h| image.starts_with(h)).and_then(|h| out_of_flatpak(&image, h, &std::fs::read_to_string(dir.join("cgroup")).ok()?)) {
        if p.exists() {
            return p;
        }
    }
    if wine {
        std::fs::canonicalize(&image).unwrap_or(image)
    } else {
        image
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
    let home = std::env::var_os("HOME").filter(|h| !h.is_empty()).map(PathBuf::from);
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
            let image = image.map(|i| host_image(i, &dir, wine, home.as_deref()));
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
        // nothing shows them over the one window of Game Mode
        if which("notify-send").is_some() && !crate::host::game_mode() {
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

/// The clipboard of the session, through `wl-copy` (wl-clipboard) or `xclip`: they stay behind to hand the data over, which a program
/// without a toolkit of its own cannot do. One kind of data at a time: a picture as PNG, any other file as its address.
pub struct LinuxClipboard;

impl LinuxClipboard {
    fn tool() -> Option<(&'static str, &'static [&'static str])> {
        let set = |k: &str| std::env::var_os(k).is_some_and(|v| !v.is_empty());
        if set("WAYLAND_DISPLAY") && which("wl-copy").is_some() {
            return Some(("wl-copy", &["--type"]));
        }
        (set("DISPLAY") && which("xclip").is_some()).then_some(("xclip", &["-selection", "clipboard", "-in", "-t"]))
    }
}

impl Clipboard for LinuxClipboard {
    fn support(&self) -> Support {
        // Game Mode has no program to paste into
        if Self::tool().is_some() && !crate::host::game_mode() {
            Support::Partial("one kind of data at a time: a picture, or the address of a file")
        } else {
            Support::Unsupported(Reason::MissingDependency)
        }
    }
    fn copy_file(&self, _: &Window, path: &Path, picture: &dyn Fn() -> Option<Picture>) -> Result<()> {
        let (program, args) = Self::tool().ok_or_else(|| PlatformError::NotFound("wl-copy, xclip".into()))?;
        let (kind, data) = match picture().as_ref().and_then(png_of) {
            Some(png) => ("image/png", png),
            None => ("text/uri-list", format!("{}\r\n", file_uri(path)).into_bytes()),
        };
        unix::feed(program, &[args, &[kind]].concat(), &data, Duration::from_secs(10))
    }
}

/// The bin of the desktop through `gio` (GLib, on every desktop and on SteamOS). It refuses where a drive has no bin.
pub struct GioTrash;

impl crate::pictures::Trash for GioTrash {
    fn support(&self) -> Support {
        if which("gio").is_some() {
            Support::Full
        } else {
            Support::Unsupported(Reason::MissingDependency)
        }
    }
    fn put(&self, file: &Path) -> Result<()> {
        if !file.is_absolute() || !file.is_file() {
            return Err(PlatformError::NotFound(file.display().to_string()));
        }
        let st = crate::host::host_command("gio").args([OsStr::new("trash"), OsStr::new("--"), file.as_os_str()]).status()?;
        (st.success() && !file.exists()).then_some(()).ok_or_else(|| PlatformError::Other("the bin did not take the file".into()))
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
        let st = crate::host::host_command("pkexec").arg(exe).args(args).status()?;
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
    /// The switch of GNOME, else the locale for times (KDE writes its choice there).
    fn clock(&self) -> String {
        crate::desktop::gnome_clock().map(str::to_string).unwrap_or_else(|| {
            let v = ["LC_ALL", "LC_TIME", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()));
            unix::locale_tag(&v.unwrap_or_default())
        })
    }
    /// Two computers set up the same way are both called "steamdeck".
    fn machine_key(&self) -> String {
        let id = std::fs::read_to_string("/etc/machine-id").unwrap_or_default();
        match id.trim() {
            "" => self.computer_name(),
            id => format!("linux-{id}"),
        }
    }
    fn os_line(&self) -> String {
        let name = std::fs::read_to_string("/etc/os-release").ok().and_then(|t| parse_os_release(&t)).unwrap_or_else(|| "Linux".into());
        match std::fs::read_to_string("/proc/sys/kernel/osrelease") {
            Ok(k) => format!("{name} (kernel {})", k.trim()),
            Err(_) => name,
        }
    }
    fn text_scale(&self) -> u32 {
        crate::desktop::text_scale()
    }
    fn high_contrast(&self) -> bool {
        crate::desktop::high_contrast()
    }
    fn screen_reader(&self) -> bool {
        crate::desktop::screen_reader()
    }
    /// WebKitGTK is mostly built without voices. `spd-say` belongs to speech-dispatcher, which Orca uses too.
    fn speak(&self, text: &str, lang: &str) -> Result<()> {
        let quick = Duration::from_secs(3);
        if crate::linux::which("spd-say").is_none() {
            return Err(PlatformError::unsupported(Capability::SystemInfo, Reason::MissingDependency));
        }
        unix::run_capture("spd-say", &["--cancel"], quick);
        if !text.is_empty() {
            unix::run_capture("spd-say", &["--language", spoken(lang), "--", text], quick);
        }
        Ok(())
    }
    fn window_positions(&self) -> bool {
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
        !wayland || std::env::var("GDK_BACKEND").as_deref() == Ok("x11")
    }
    fn tray_ready(&self) -> bool {
        crate::desktop::has_tray()
    }
    fn panel_mm(&self) -> Option<u32> {
        crate::panel::drm_diagonal_mm(Path::new("/sys/class/drm"))
    }
    fn drives_key(&self) -> u64 {
        std::fs::read_to_string("/proc/self/mountinfo").map_or(0, |t| crate::drives::mounts_key(&t))
    }
    fn instance_running(&self, identifier: &str) -> bool {
        // the name tauri-plugin-single-instance takes
        crate::desktop::name_taken(&format!("{identifier}.SingleInstance"))
    }
    fn free_bytes(&self, path: &Path) -> Result<u64> {
        unix::free_bytes(path)
    }
    fn hardware(&self) -> Result<crate::hardware::Hardware> {
        Ok(crate::hardware::Hardware { ram_bytes: self.total_ram_bytes().ok(), ..crate::hardware::read_linux(Path::new("/")) })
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
    fn utc_offset_min(&self) -> Result<i32> {
        unix::utc_offset_min()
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
    fn the_voice_speaks_the_language_of_the_interface() {
        assert_eq!(["ru", "de", "pt-BR", "zh-CN"].map(spoken), ["ru", "de", "pt-BR", "zh-CN"]);
        assert_eq!(["", "x", "--cancel", "a b", "en_US.UTF-8"].map(spoken), ["en"; 5]);
    }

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
    fn a_sandboxed_game_is_found_in_its_real_folder() {
        let cg = "0::/user.slice/user-1000.slice/user@1000.service/app.slice/app-flatpak-com.valvesoftware.Steam-4242.scope\n";
        let see = |p: &str, cg: &str| out_of_flatpak(Path::new(p), Path::new("/home/u"), cg);
        assert_eq!(
            see("/home/u/.local/share/Steam/steamapps/common/X/x", cg).unwrap(),
            Path::new("/home/u/.var/app/com.valvesoftware.Steam/.local/share/Steam/steamapps/common/X/x")
        );
        assert_eq!(see("/run/media/u/SD/x", cg), None);
        assert_eq!(see("/home/u/.var/app/com.valvesoftware.Steam/x", cg), None);
        assert_eq!(see("/home/u/x", "0::/user.slice/session-2.scope\n"), None);
    }

    #[test]
    fn the_running_steam_game_is_not_hex_itself() {
        let root = std::env::temp_dir().join(format!("hexplat-reaper-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mk = |pid: u32, ppid: u32, comm: &str, cmd: &str| {
            let d = root.join(pid.to_string());
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("comm"), comm).unwrap();
            std::fs::write(d.join("cmdline"), cmd.replace(' ', "\0")).unwrap();
            std::fs::write(d.join("stat"), format!("{pid} (a ) b) S {ppid} 1 1 0")).unwrap();
        };
        mk(10, 1, "steam\n", "steam -silent");
        mk(20, 10, "reaper\n", "/s/ubuntu12_32/reaper SteamLaunch AppId=3000000000 -- hex");
        mk(21, 20, "hex-launcher\n", "hex");
        assert_eq!(running_app_in(&root, 21), None);
        mk(30, 10, "reaper\n", "/s/ubuntu12_32/reaper SteamLaunch AppId=1145360 -- game AppId=7");
        assert_eq!(running_app_in(&root, 21), Some(1145360));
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
        assert_eq!(p.stores().len(), 3);
        assert!(p.system().total_ram_bytes().unwrap() > 0);
        assert!((-14 * 60..=14 * 60).contains(&p.system().utc_offset_min().unwrap()));
    }
}
