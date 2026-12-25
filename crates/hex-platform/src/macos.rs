//! macOS adapter (Apple Silicon and Intel).
//!
//! Secrets: login Keychain through the `keyring` crate. Paths: `~/Library/...`. Launching: `open` (Launch Services).
//! Processes: `ps`. Stores: Steam, Epic, GOG Galaxy, Battle.net, Heroic. Gamepads: hidapi over IOKit (feature `hid`).
//! Notifications: `osascript` (shown under "Script Editor" until the app uses tauri-plugin-notification, phase 2).
//! Autostart: a LaunchAgent. Streaming: Sunshine. Display modes and HDR: none (no public HDR switch on macOS).

use crate::autostart::{file_for, FileAutostart, Flavor};
use crate::caps::*;
use crate::clouds::{self, CloudFolder, CloudFolders, Sources};
use crate::desk::{Clipboard, Dialogs, Files, Picture, Tone, Window};
use crate::error::{PlatformError, Reason, Result};
use crate::folders::{self, KnownFolders, UserFolders};
use crate::keyring_store::KeyringStore;
use crate::macos_desk::{open_panel, Pick};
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

/// (15, 1, 0); all zero when it cannot be read.
pub fn version() -> (u32, u32, u32) {
    static KNOWN: std::sync::OnceLock<(u32, u32, u32)> = std::sync::OnceLock::new();
    *KNOWN.get_or_init(|| crate::hardware::version(&unix::run_capture("/usr/bin/sw_vers", &["-productVersion"], Duration::from_secs(3)).unwrap_or_default()))
}

pub fn parts() -> Parts {
    let env = PathEnv::from_process();
    let paths = resolve(Os::Macos, &env, Path::is_dir);
    let home = paths.home.clone().unwrap_or_default();
    let keyring = Arc::new(KeyringStore::new(Support::Full));
    Parts {
        os: Os::Macos,
        secrets: keyring.clone(),
        sealer: Arc::new(KeySealer::new(keyring)),
        paths: Arc::new(FixedPaths(paths)),
        launcher: Arc::new(OpenLauncher),
        display: Arc::new(Unsupported(Reason::NotOnThisOs)),
        gamepad: Arc::new(hid::HidPads::default()),
        notifier: Arc::new(OsaNotifier),
        autostart: Arc::new(crate::macos_login::LoginItem(FileAutostart { flavor: Flavor::LaunchAgent, file: file_for(Flavor::LaunchAgent, &home, None) })),
        elevation: Arc::new(Unsupported(Reason::NotImplemented)),
        system: Arc::new(MacSystem),
        audio: Arc::new(crate::couch_macos::OsaAudio),
        power: Arc::new(crate::couch_macos::MacPower),
        status: Arc::new(crate::couch_macos::MacStatus),
        folders: Arc::new(MacFolders),
        clouds: Arc::new(MacClouds),
        dialogs: Arc::new(MacDialogs),
        clipboard: Arc::new(MacClipboard),
        trash: Arc::new(MacTrash),
        hdr_pictures: Arc::new(crate::imageio_macos::ImageIo),
        windows: Arc::new(crate::clientwin_macos::MacWindows),
        pads: Arc::new(crate::padread_macos::GcPads),
        pointer: Arc::new(crate::pointer_macos::MacPointer),
        lan: Arc::new(crate::lan::UnixLan),
        awake: Arc::new(crate::awake_macos::MacAwake),
        // Metal shows such numbers in the game's own picture only and tells them to nobody
        frames: Arc::new(Unsupported(Reason::NotOnThisOs)),
        overlay: Arc::new(Unsupported(Reason::NotImplemented)),
        shortcuts: Arc::new(crate::shortcut::AppBundles),
        streaming: Arc::new(Sunshine { os: Os::Macos, home: home.clone(), xdg_config: None }),
        moonlight: Arc::new(MacMoonlight { home: home.clone() }),
        cloud_play: Arc::new(MacCloudPlay(home.clone())),
        bluetooth: Arc::new(MacBluetooth),
        setups: Arc::new(crate::macos_setups::MacSetups),
        steam: Arc::new(crate::steam_macos::MacSteam),
        stores: stores_for(Os::Macos).iter().map(|&s| Arc::new(FsLocator::new(s, Os::Macos, home.clone(), None)) as Arc<dyn StoreLocator>).collect(),
        tray: Support::Full,
    }
}

struct MacCloudPlay(PathBuf);

impl crate::CloudPlay for MacCloudPlay {
    /// Without shortcuts: they lie on the desktop, and macOS asks the user before a program looks there.
    fn find(&self) -> Option<crate::geforcenow::CloudApp> {
        let exe = crate::geforcenow::mac_apps(&self.0).into_iter().find(|p| p.is_dir())?;
        Some(crate::geforcenow::CloudApp { exe, shortcuts: Vec::new() })
    }
    fn open(&self, app: &crate::geforcenow::CloudApp, _: Option<&crate::geforcenow::Shortcut>) -> Result<()> {
        unix::run_detached("/usr/bin/open", &[OsStr::new("-a"), app.exe.as_os_str()])
    }
}

struct MacBluetooth;

impl crate::BluetoothPage for MacBluetooth {
    fn open(&self) -> Result<()> {
        unix::run_detached("/usr/bin/open", &[OsStr::new(crate::bluetooth::MACOS)])
    }
}

struct MacMoonlight {
    home: PathBuf,
}

impl crate::StreamClient for MacMoonlight {
    fn find(&self) -> Result<Option<crate::moonlight::Client>> {
        let apps = [PathBuf::from("/Applications"), self.home.join("Applications")];
        let dirs = apps.iter().map(|a| a.join("Moonlight.app/Contents/MacOS"));
        Ok(dirs.map(|d| crate::moonlight::Client { exe: d.join("Moonlight"), image_dir: d, image_name: "Moonlight".into() }).find(|c| c.exe.is_file()))
    }
    fn hosts(&self) -> Result<Vec<crate::moonlight::RemoteHost>> {
        use crate::moonlight::{hosts_from, mac_settings, parse_plist, read_small};
        Ok(read_small(&mac_settings(&self.home)).map(|b| hosts_from(&parse_plist(&b))).unwrap_or_default())
    }
}

// ---- folders, dialogs, clipboard -----------------------------------------------------------------------------------------------------

pub struct MacFolders;

impl UserFolders for MacFolders {
    fn known(&self) -> KnownFolders {
        folders::macos(folders::process_env("HOME"))
    }
    fn captures(&self) -> folders::CaptureFolders {
        let out = std::process::Command::new("/usr/bin/defaults").args(["read", "com.apple.screencapture", "location"]).output();
        let screenshots = out.ok().filter(|o| o.status.success()).and_then(|o| folders::macos_screenshots(&String::from_utf8_lossy(&o.stdout), &self.known()));
        folders::CaptureFolders { screenshots, ..Default::default() }
    }
}

pub struct MacClouds;

impl CloudFolders for MacClouds {
    fn system_cloud(&self) -> Option<&'static str> {
        Some("iCloud Drive")
    }
    fn may_look(&self) -> bool {
        false
    }
    fn find(&self) -> Vec<CloudFolder> {
        clouds::find(Os::Macos, &Sources { folders: MacFolders.known(), ..Default::default() })
    }
}

pub struct MacDialogs;

/// AppKit shows panels on the main thread only.
fn panel(window: &Window, title: &str, what: Pick) -> Result<Option<PathBuf>> {
    let (tx, rx) = std::sync::mpsc::channel();
    let title = title.to_string();
    let gone = || PlatformError::Other("the window is gone".into());
    let sent = (window.on_main)(Box::new(move || {
        let _ = tx.send(open_panel(&title, what));
    }));
    if !sent {
        return Err(gone());
    }
    rx.recv().map_err(|_| gone())
}

impl Dialogs for MacDialogs {
    fn support(&self) -> Support {
        Support::Full
    }
    fn message(&self, tone: Tone, ask: bool, text: &str) -> Option<bool> {
        let buttons = match (ask, MacSystem.language()) {
            (false, _) => ("OK", None),
            (true, "ru") => ("Да", Some("Нет")),
            (true, "de") => ("Ja", Some("Nein")),
            (true, "fr") => ("Oui", Some("Non")),
            (true, "es") => ("Sí", Some("No")),
            (true, "pt-BR") => ("Sim", Some("Não")),
            (true, "pl") => ("Tak", Some("Nie")),
            (true, "tr") => ("Evet", Some("Hayır")),
            (true, "uk") => ("Так", Some("Ні")),
            (true, "zh-CN") => ("是", Some("否")),
            (true, "ja") => ("はい", Some("いいえ")),
            (true, "ko") => ("예", Some("아니요")),
            (true, _) => ("Yes", Some("No")),
        };
        crate::macos_desk::message(tone, text, buttons)
    }
    fn pick_folder(&self, window: &Window, title: &str) -> Result<Option<PathBuf>> {
        panel(window, title, Pick::Folder)
    }
    fn pick_file(&self, window: &Window, title: &str, _: &str, files: Files) -> Result<Option<PathBuf>> {
        let what = match files {
            Files::Games => Pick::Game,
            Files::Pictures | Files::Addons => Pick::File,
        };
        panel(window, title, what)
    }
}

pub struct MacClipboard;

impl Clipboard for MacClipboard {
    fn support(&self) -> Support {
        Support::Full
    }
    fn copy_file(&self, _: &Window, path: &Path, _: &dyn Fn() -> Option<Picture>) -> Result<()> {
        crate::macos_desk::copy_file(path).map_err(PlatformError::Other)
    }
}

pub struct MacTrash;

impl crate::pictures::Trash for MacTrash {
    fn support(&self) -> Support {
        Support::Full
    }
    fn put(&self, file: &Path) -> Result<()> {
        if !file.is_absolute() || !file.is_file() {
            return Err(PlatformError::NotFound(file.display().to_string()));
        }
        crate::macos_desk::trash(file).map_err(PlatformError::Other)
    }
}

// ---- launching -----------------------------------------------------------------------------------------------------------------------

pub struct OpenLauncher;

/// False when the pid is no app that takes a quit request. Needs no Automation permission, unlike an AppleScript `quit`.
fn quit_app(pid: u32) -> bool {
    use objc2_app_kit::NSRunningApplication;
    i32::try_from(pid).ok().and_then(NSRunningApplication::runningApplicationWithProcessIdentifier).is_some_and(|a| a.terminate())
}

/// Links that ask a client for work: a start, an install, a check. `open` alone brings the client forward, and with it the Space its
/// window is on, so Hex in full screen is swept away before the client has anything to say. `-g` leaves the front as it is; a question
/// of the client is then brought forward by whoever waits for it, and a game comes forward by itself. Links that show something
/// (a page of the client, a web page, a chat) are opened as ever.
fn stays_behind(uri: &str) -> bool {
    let low = uri.to_ascii_lowercase();
    let (path, query) = low.split_once('?').unwrap_or((&low, ""));
    let asks = |what: &[&str]| query.split('&').filter_map(|p| p.strip_prefix("action=")).any(|a| what.contains(&a));
    match path.split_once("://") {
        Some(("steam", rest)) => {
            ["rungameid/", "run/", "runsafe/", "launch/", "joinlobby/", "install/", "validate/", "uninstall/"].iter().any(|v| rest.starts_with(v))
        }
        Some(("com.epicgames.launcher", rest)) => rest.starts_with("apps/") && asks(&["launch", "install", "verify"]),
        Some(("heroic", rest)) => rest.starts_with("launch"),
        Some(("itch", rest)) => rest.starts_with("caves/") && rest.ends_with("/launch"),
        _ => false,
    }
}

/// `open` shows a plain folder, but starts an app, runs a script and hands a package to its program. Those are only shown in
/// their folder: "Open folder" of a game must never start it.
fn is_plain_folder(path: &Path) -> bool {
    const PACKAGES: [&str; 10] = ["app", "appex", "bundle", "pkg", "mpkg", "prefpane", "workflow", "action", "saver", "plugin"];
    // a link is judged by what it leads to
    let Ok(real) = path.canonicalize() else { return false };
    let named = |p: &Path| p.extension().and_then(|e| e.to_str()).is_some_and(|e| PACKAGES.contains(&e.to_ascii_lowercase().as_str()));
    real.is_dir() && !named(path) && !named(&real) && !real.join("Contents/Info.plist").exists()
}

/// `ps -axww -o pid=,comm=` lines: `  412 /Applications/Steam.app/Contents/MacOS/steam_osx`.
pub fn parse_ps(text: &str) -> Vec<ProcInfo> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim_start();
            let (pid, rest) = l.split_once(char::is_whitespace)?;
            let pid: u32 = pid.parse().ok()?;
            let cmd = rest.trim();
            if cmd.is_empty() {
                return None;
            }
            let (name, image) = crate::winepath::ps_command(cmd);
            Some(ProcInfo { pid, name, image })
        })
        .collect()
}

/// The file behind `C:\Games\x\x.exe` when one bottle alone has it. The bottles are looked up again after a minute, and only while a
/// Windows program runs.
fn in_a_bottle(win: &str) -> Option<PathBuf> {
    use std::time::Instant;
    static BOTTLES: std::sync::Mutex<Option<(Instant, Vec<PathBuf>)>> = std::sync::Mutex::new(None);
    let mut known = BOTTLES.lock().unwrap_or_else(|p| p.into_inner());
    if known.as_ref().is_none_or(|(at, _)| at.elapsed() > Duration::from_secs(60)) {
        let home = std::env::var_os("HOME").map(PathBuf::from)?;
        *known = Some((Instant::now(), crate::stores::bottles::find_bottles(&home, &mut Vec::new()).into_iter().map(|b| b.path).collect()));
    }
    let mut found = known.as_ref()?.1.iter().filter_map(|b| crate::winepath::in_bottle(b, win)).filter(|p| crate::drives::there(p));
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

impl ProcessLauncher for OpenLauncher {
    fn open_uri(&self, uri: &str) -> Result<()> {
        check_uri(uri)?;
        let opener: &[&str] = if stays_behind(uri) { &["/usr/bin/open", "-g"] } else { &["/usr/bin/open"] };
        unix::open_link(opener, uri, &[1])
    }
    fn open_path(&self, path: &Path) -> Result<()> {
        if !is_plain_folder(path) {
            return self.reveal(path);
        }
        unix::run_detached("/usr/bin/open", &[path.as_os_str()])
    }
    fn reveal(&self, path: &Path) -> Result<()> {
        unix::run_detached("/usr/bin/open", &[OsStr::new("-R"), path.as_os_str()])
    }
    /// A `.app` bundle goes through Launch Services (`open -n -a`) and gets pid 0 (unknown): tracking works by
    /// process list, as for every launcher-started game.
    fn spawn(&self, exe: &Path, args: &[String], cwd: Option<&Path>) -> Result<u32> {
        if exe.extension().is_some_and(|e| e == "app") {
            let mut a: Vec<&OsStr> = vec![OsStr::new("-n"), OsStr::new("-a"), exe.as_os_str()];
            if !args.is_empty() {
                a.push(OsStr::new("--args"));
                a.extend(args.iter().map(OsStr::new));
            }
            unix::run_detached("/usr/bin/open", &a)?;
            return Ok(0);
        }
        unix::spawn_detached(exe, args, cwd.or_else(|| exe.parent().filter(|p| !p.as_os_str().is_empty())))
    }
    fn processes(&self) -> Result<Vec<ProcInfo>> {
        let text =
            unix::run_capture("/bin/ps", &["-axww", "-o", "pid=,comm="], Duration::from_secs(5)).ok_or_else(|| PlatformError::Other("ps failed".into()))?;
        let mut list = parse_ps(&text);
        for p in &mut list {
            if let Some(real) = p.image.as_deref().and_then(Path::to_str).filter(|i| !i.starts_with('/')).and_then(in_a_bottle) {
                p.image = Some(real);
            }
        }
        Ok(list)
    }
    /// Apps get the same request as Cmd+Q sends (they may save and ask); programs without one get SIGTERM.
    fn close_gracefully(&self, pids: &[u32]) -> Result<usize> {
        let me = std::process::id();
        let (apps, plain): (Vec<u32>, Vec<u32>) = pids.iter().filter(|p| **p > 1 && **p != me).partition(|p| quit_app(**p));
        Ok(apps.len() + unix::signal(&plain, libc::SIGTERM))
    }
    fn terminate(&self, pids: &[u32]) -> Result<usize> {
        Ok(unix::signal(pids, libc::SIGKILL))
    }
}

// ---- notifications -------------------------------------------------------------------------------------------------------------------

pub struct OsaNotifier;

impl Notifier for OsaNotifier {
    fn support(&self) -> Support {
        Support::Partial("shown as Script Editor until tauri-plugin-notification is used")
    }
    /// Texts go in as `argv`, never spliced into the AppleScript source (no injection through a game title).
    fn notify(&self, title: &str, body: &str) -> Result<()> {
        unix::run_detached(
            "/usr/bin/osascript",
            &[
                OsStr::new("-e"),
                OsStr::new("on run argv"),
                OsStr::new("-e"),
                OsStr::new("display notification (item 2 of argv) with title (item 1 of argv)"),
                OsStr::new("-e"),
                OsStr::new("end run"),
                OsStr::new(title),
                OsStr::new(body),
            ],
        )
    }
}

// ---- system info ---------------------------------------------------------------------------------------------------------------------

pub struct MacSystem;

/// `defaults read -g AppleLanguages` prints `(\n    "ru-RU",\n    en\n)`; the first entry is the UI language.
pub fn parse_apple_languages(text: &str) -> Option<String> {
    text.lines().map(|l| l.trim().trim_matches(|c: char| matches!(c, '(' | ')' | ',' | '"') || c.is_whitespace())).find(|l| !l.is_empty()).map(str::to_string)
}

/// `FontSizeCategory` (System Settings > Accessibility > Display > Text size): `{ global = XXL; "com.apple.mail" = DEFAULT; }`.
/// Absent until the user changes it; an unknown word counts as the usual size.
pub fn parse_text_size(text: &str) -> u32 {
    let value = text.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim().trim_matches('"') == "global").map(|(_, v)| v);
    let word = value.unwrap_or_default().trim().trim_matches([';', '"']).trim_start_matches("UICTContentSizeCategory").to_ascii_uppercase();
    match word.as_str() {
        "XL" => 110,
        "XXL" => 120,
        w if w == "XXXL" || w.starts_with("AX") || w.starts_with("ACCESSIBILITY") => 135,
        _ => 100,
    }
}

impl SystemInfo for MacSystem {
    fn language(&self) -> &'static str {
        let first = unix::run_capture("/usr/bin/defaults", &["read", "-g", "AppleLanguages"], Duration::from_secs(3)).and_then(|t| parse_apple_languages(&t));
        match first {
            Some(l) => hex_core::Lang::from_tag(&l).unwrap_or_default().code(),
            None => unix::language_from_env(|k| std::env::var(k).ok()),
        }
    }
    /// Language & Region: the switch "24-hour time" where it was moved, else the region.
    fn clock(&self) -> String {
        let read = |key: &str| unix::run_capture("/usr/bin/defaults", &["read", "-g", key], Duration::from_secs(3)).map(|v| v.trim().to_string());
        let on = |key: &str| read(key).is_some_and(|v| v == "1");
        if on("AppleICUForce24HourTime") {
            "h23".into()
        } else if on("AppleICUForce12HourTime") {
            "h12".into()
        } else {
            unix::locale_tag(&read("AppleLocale").unwrap_or_default())
        }
    }
    fn text_scale(&self) -> u32 {
        let v = unix::run_capture("/usr/bin/defaults", &["read", "com.apple.universalaccess", "FontSizeCategory"], Duration::from_secs(3));
        v.map_or(100, |t| parse_text_size(&t))
    }
    fn drives_key(&self) -> u64 {
        crate::drives::macos::key()
    }
    /// VoiceOver.
    fn screen_reader(&self) -> bool {
        let v = unix::run_capture("/usr/bin/defaults", &["read", "com.apple.universalaccess", "voiceOverOnOffKey"], Duration::from_secs(3));
        v.is_some_and(|t| t.trim() == "1")
    }
    /// The host name of a Mac changes with the network; this one is set in System Settings.
    fn computer_name(&self) -> String {
        static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        let ask = || {
            let n = unix::run_capture("/usr/sbin/scutil", &["--get", "ComputerName"], Duration::from_secs(3)).unwrap_or_default();
            Some(n.trim().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| "Mac".into())
        };
        NAME.get_or_init(ask).clone()
    }
    fn os_line(&self) -> String {
        let v = unix::run_capture("/usr/bin/sw_vers", &["-productVersion"], Duration::from_secs(3)).map(|s| s.trim().to_string()).unwrap_or_default();
        let arch = if cfg!(target_arch = "aarch64") { "Apple Silicon" } else { "Intel" };
        format!("macOS {v} ({arch})").replace("  ", " ")
    }
    fn free_bytes(&self, path: &Path) -> Result<u64> {
        unix::free_bytes(path)
    }
    fn hardware(&self) -> Result<crate::hardware::Hardware> {
        use crate::hardware::{mac_gpus, one_line, Hardware};
        let ask = |program: &str, args: &[&str]| unix::run_capture(program, args, Duration::from_secs(8)).unwrap_or_default();
        Ok(Hardware {
            os_version: self::version(),
            cpu: one_line(&ask("/usr/sbin/sysctl", &["-n", "machdep.cpu.brand_string"])),
            ram_bytes: self.total_ram_bytes().ok(),
            gpus: mac_gpus(&ask("/usr/sbin/system_profiler", &["SPDisplaysDataType", "-json"])),
            ..Hardware::new(Os::Macos)
        })
    }
    fn drives(&self) -> Result<Vec<crate::drives::DriveInfo>> {
        crate::drives::macos::list()
    }
    #[allow(unsafe_code, reason = "libc call")]
    fn idle_this_thread(&self) {
        // SAFETY: only changes the calling thread's class; background QoS also slows its disk access.
        unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_BACKGROUND, 0) };
    }
    fn utc_offset_min(&self) -> Result<i32> {
        unix::utc_offset_min()
    }
    fn total_ram_bytes(&self) -> Result<u64> {
        unix::run_capture("/usr/sbin/sysctl", &["-n", "hw.memsize"], Duration::from_secs(3))
            .and_then(|s| s.trim().parse().ok())
            .ok_or_else(|| PlatformError::Other("sysctl hw.memsize failed".into()))
    }
}

// ---- gamepads ------------------------------------------------------------------------------------------------------------------------

mod hid {
    use crate::caps::{GamepadIo, PadDevice, PadWriter, Support};
    use crate::error::{PlatformError, Result};
    use crate::gamepad::{identify, is_sony, PadConn};
    use std::sync::Mutex;

    /// DualSense / DualShock 4 over IOKit. The HidApi context is created on first use and refreshed on each scan.
    #[derive(Default)]
    pub struct HidPads {
        api: Mutex<Option<hidapi::HidApi>>,
    }

    struct Dev(hidapi::HidDevice);

    impl PadWriter for Dev {
        fn write(&mut self, report: &[u8]) -> Result<()> {
            self.0.write(report).map(drop).map_err(|e| PlatformError::Other(format!("hid write: {e}")))
        }
    }

    fn hid_err(e: hidapi::HidError) -> PlatformError {
        PlatformError::Other(format!("hidapi: {e}"))
    }

    impl GamepadIo for HidPads {
        fn support(&self) -> Support {
            Support::Partial("Sony pads over HID; Xbox rumble needs the GameController framework")
        }

        fn enumerate(&self) -> Result<Vec<PadDevice>> {
            let mut g = self.api.lock().unwrap_or_else(|p| p.into_inner());
            match g.as_mut() {
                Some(api) => api.refresh_devices().map_err(hid_err)?,
                None => *g = Some(hidapi::HidApi::new().map_err(hid_err)?),
            }
            let api = g.as_ref().expect("set above");
            let mut out: Vec<PadDevice> = api
                .device_list()
                .filter(|d| is_sony(identify(d.vendor_id(), d.product_id())))
                .map(|d| PadDevice {
                    id: d.path().to_string_lossy().into_owned(),
                    kind: identify(d.vendor_id(), d.product_id()),
                    conn: match d.bus_type() {
                        hidapi::BusType::Usb => PadConn::Usb,
                        hidapi::BusType::Bluetooth => PadConn::Bluetooth,
                        _ => PadConn::Unknown,
                    },
                    name: d.product_string().unwrap_or("Controller").to_string(),
                })
                .collect();
            out.sort_by(|a, b| a.id.cmp(&b.id));
            out.dedup_by(|a, b| a.id == b.id);
            Ok(out)
        }

        fn open(&self, pad: &PadDevice) -> Result<Box<dyn PadWriter>> {
            let mut g = self.api.lock().unwrap_or_else(|p| p.into_inner());
            if g.is_none() {
                *g = Some(hidapi::HidApi::new().map_err(hid_err)?);
            }
            let path = std::ffi::CString::new(pad.id.clone()).map_err(|_| PlatformError::Invalid("device path".into()))?;
            let dev = g.as_ref().expect("set above").open_path(&path).map_err(hid_err)?;
            Ok(Box::new(Dev(dev)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_folders_are_opened() {
        let d = std::env::temp_dir().join(format!("hex-open-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for sub in ["Portal 2.0", "Game.app/Contents", "GAME.APP", "Renamed/Contents", "Game.app/Contents/Data"] {
            std::fs::create_dir_all(d.join(sub)).unwrap();
        }
        std::fs::write(d.join("Renamed/Contents/Info.plist"), "").unwrap();
        std::fs::write(d.join("run.command"), "").unwrap();
        std::os::unix::fs::symlink(d.join("Game.app"), d.join("link")).unwrap();
        let ok = |s: &str| is_plain_folder(&d.join(s));
        assert!(ok("Portal 2.0") && ok("Game.app/Contents/Data"));
        for bad in ["Game.app", "Game.app/", "GAME.APP", "Renamed", "run.command", "link", "gone"] {
            assert!(!ok(bad), "{bad}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_client_that_is_asked_for_work_stays_behind_hex() {
        for uri in [
            "steam://rungameid/570",
            "steam://run/570//-novid/",
            "steam://install/570",
            "com.epicgames.launcher://apps/Sugar?action=launch&silent=true",
            "com.epicgames.launcher://apps/a%3Ab%3ASugar?silent=true&action=launch",
            "heroic://launch?appName=x&runner=gog",
            "heroic://launch/gog/1",
        ] {
            assert!(stays_behind(uri), "{uri}");
        }
        for uri in [
            "steam://open/games",
            "steam://friends/message/1",
            "steam://store/570",
            "com.epicgames.launcher://store/library",
            "com.epicgames.launcher://apps/Sugar?action=show",
            "https://example.org/?action=launch",
            "itch://library",
            "roblox://placeId=1",
        ] {
            assert!(!stays_behind(uri), "{uri}");
        }
    }

    #[test]
    fn ps_output_is_parsed() {
        let p = parse_ps("    1 /sbin/launchd\n  412 /Applications/Steam.app/Contents/MacOS/steam_osx\n  9 kernel_task\n\n garbage\n");
        assert_eq!(p.len(), 3);
        assert_eq!(p[1].pid, 412);
        assert_eq!(p[1].name, "steam_osx");
        assert_eq!(p[1].image.as_deref(), Some(Path::new("/Applications/Steam.app/Contents/MacOS/steam_osx")));
        assert!(p[2].image.is_none());
        let w = parse_ps("  77 C:\\Program Files (x86)\\Steam\\steamapps\\common\\Hades\\x64\\Hades.exe\n");
        assert_eq!((w[0].pid, w[0].name.as_str(), w[0].image.is_some()), (77, "Hades.exe", true));
    }

    #[test]
    fn apple_languages() {
        assert_eq!(parse_apple_languages("(\n    \"ru-RU\",\n    en\n)\n").as_deref(), Some("ru-RU"));
        assert_eq!(parse_apple_languages("(\n    \"en-US\"\n)").as_deref(), Some("en-US"));
        assert_eq!(parse_apple_languages("()"), None);
        assert_eq!(parse_text_size("{\n    \"com.apple.mail\" = XXL;\n    global = DEFAULT;\n}"), 100);
        assert_eq!(parse_text_size("{\n    global = XXL;\n}"), 120);
        assert_eq!(parse_text_size("{\n    \"global\" = UICTContentSizeCategoryAccessibilityL;\n}"), 135);
        assert_eq!(parse_text_size(""), 100);
    }

    #[test]
    fn real_system_answers() {
        let me = std::process::id();
        assert!(OpenLauncher.processes().unwrap().iter().any(|p| p.pid == me));
        let s = MacSystem;
        assert!(s.total_ram_bytes().unwrap() > 1 << 30);
        assert!((-14 * 60..=14 * 60).contains(&s.utc_offset_min().unwrap()));
        assert!(s.os_line().starts_with("macOS "));
        assert!(hex_core::Lang::ALL.iter().any(|l| l.code() == s.language()));
        assert!(s.free_bytes(Path::new("/")).unwrap() > 0);
    }

    #[test]
    fn native_parts_are_consistent() {
        let p = crate::Platform::native();
        assert_eq!(p.os(), Os::Macos);
        assert!(!p.supports(crate::Capability::DisplayControl));
        assert!(p.supports(crate::Capability::Tray));
        assert_eq!(p.stores().len(), 5);
        assert!(p.paths().data_dir().ends_with("Library/Application Support/Hex Launcher") || std::env::var_os("HEX_DATA").is_some());
        assert!(matches!(OpenLauncher.open_uri("file:///etc/hosts"), Err(PlatformError::Invalid(_))));
    }
}
