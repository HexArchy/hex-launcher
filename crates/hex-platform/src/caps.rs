//! Capability traits. Each adapter implements the ones its OS supports; the rest come from [`crate::unsupported`].
//!
//! Every trait has `support()`, a cheap static answer used by [`crate::Platform::capabilities`] (no IO, no prompts).

use crate::error::{Capability, PlatformError, Reason, Result};
use crate::stores::{ExternalGame, StoreId, StoreInstall};
use crate::streaming::StreamingHostInfo;
use serde::Serialize;
use std::path::{Path, PathBuf};

/// How well a capability works here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "level", content = "note", rename_all = "camelCase")]
pub enum Support {
    Full,
    /// Works with limits the UI may mention (the note is English, for logs and diagnostics).
    Partial(&'static str),
    Unsupported(Reason),
}

impl Support {
    pub fn is_usable(&self) -> bool {
        !matches!(self, Support::Unsupported(_))
    }
}

// ---- secrets ----------------------------------------------------------------------------------------------------------------------

/// Small named secrets (a master key, a token) in the OS store: Credential Manager / DPAPI files, Secret Service, Keychain.
pub trait SecretStore: Send + Sync {
    fn support(&self) -> Support {
        Support::Full
    }
    fn get(&self, key: &str) -> Result<Option<Vec<u8>>>;
    fn set(&self, key: &str, value: &[u8]) -> Result<()>;
    /// Deleting a missing key is not an error.
    fn delete(&self, key: &str) -> Result<()>;
}

/// Encrypts whole blobs for files on disk (`accounts.dat`). Windows: DPAPI. Linux/macOS: XChaCha20-Poly1305 with a
/// master key kept in the [`SecretStore`] (see [`crate::secret::KeySealer`]).
pub trait Sealer: Send + Sync {
    fn support(&self) -> Support {
        Support::Full
    }
    fn seal(&self, plain: &[u8]) -> Result<Vec<u8>>;
    fn open(&self, sealed: &[u8]) -> Result<Vec<u8>>;
}

// ---- paths ------------------------------------------------------------------------------------------------------------------------

/// Where Hex keeps its own files. See [`crate::paths::AppPaths`] for the per-OS rules.
pub trait Paths: Send + Sync {
    fn support(&self) -> Support {
        Support::Full
    }
    fn home_dir(&self) -> Option<PathBuf>;
    /// Library, settings, profiles.
    fn data_dir(&self) -> PathBuf;
    /// Makes Hex's own folders and closes them to other users of this PC. Windows profiles are private already.
    fn keep_private(&self) {}
    /// Closes one folder of Hex's, wherever it lies, to other users of this PC (a file in it holds a secret).
    fn close_to_others(&self, dir: &Path) -> Result<()>;
}

// ---- processes --------------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcInfo {
    pub pid: u32,
    /// Executable file name.
    pub name: String,
    /// Full executable path when the OS tells it without opening the process.
    pub image: Option<PathBuf>,
}

pub(crate) fn tool_command(exe: &Path, args: &[String], cwd: Option<&Path>) -> std::process::Command {
    use std::process::Stdio;
    let mut c = std::process::Command::new(exe);
    c.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    if let Some(d) = cwd {
        c.current_dir(d);
    }
    c
}

/// Starting things and watching processes. Implementations never open a handle to a game process (anti-cheat safety,
/// see hex-store/src/procs.rs).
pub trait ProcessLauncher: Send + Sync {
    fn support(&self) -> Support {
        Support::Full
    }
    /// Hands a `scheme://` URI to the registered handler (steam://, com.epicgames.launcher://, heroic://, https://).
    fn open_uri(&self, uri: &str) -> Result<()>;
    /// Opens a folder (or file) in the file manager.
    fn open_path(&self, path: &Path) -> Result<()>;
    /// Opens the file manager with this item selected (falls back to its folder).
    fn reveal(&self, path: &Path) -> Result<()>;
    /// Starts a program detached, without a console window. Returns its pid.
    fn spawn(&self, exe: &Path, args: &[String], cwd: Option<&Path>) -> Result<u32>;
    /// Starts a command-line tool of Hex's own that Hex keeps and ends itself: never a window, its output can be read, no input.
    fn spawn_tool(&self, exe: &Path, args: &[String], cwd: Option<&Path>) -> Result<std::process::Child> {
        Ok(tool_command(exe, args, cwd).spawn()?)
    }
    fn processes(&self) -> Result<Vec<ProcInfo>>;
    /// Polite close (WM_CLOSE / SIGTERM). Returns how many were asked.
    fn close_gracefully(&self, pids: &[u32]) -> Result<usize>;
    /// Hard kill. Returns how many were killed.
    fn terminate(&self, pids: &[u32]) -> Result<usize>;
}

// ---- display ----------------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayMode {
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
}

/// One display that is on now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Screen {
    /// The same after a restart, for this display on this connector.
    pub id: String,
    /// What the display calls itself; empty when it does not say (panels of laptops).
    pub name: String,
    /// The one new windows, and so games, open on.
    pub main: bool,
    pub mode: DisplayMode,
    /// HDR on or off; `None`: this display or this system cannot switch it.
    pub hdr: Option<bool>,
}

/// Where a display lies on the desktop, in the pixels windows are placed with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenPlace {
    /// As in [`Screen`].
    pub id: String,
    pub name: String,
    pub x: i32,
    pub y: i32,
}

/// What of a display is put back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayPart {
    Main,
    Mode,
    Hdr,
}

/// Displays: which there are, their modes, HDR, and which is the main one. Every change is one the system forgets by itself (a restart, a
/// new sign-in), except HDR on Windows, which the system keeps per display, and everything where `lasting` says so.
pub trait DisplayControl: Send + Sync {
    fn support(&self) -> Support;
    fn screens(&self) -> Result<Vec<Screen>>;
    /// The names of the displays for whoever places a window. An error where the window system has to do without.
    fn places(&self) -> Result<Vec<ScreenPlace>> {
        Err(crate::PlatformError::unsupported(Capability::DisplayControl, Reason::NotImplemented))
    }
    /// The modes the driver lists for this display.
    fn modes(&self, id: &str) -> Result<Vec<DisplayMode>>;
    /// Asks the driver first; a mode it refuses changes nothing.
    fn set_mode(&self, id: &str, mode: DisplayMode) -> Result<()>;
    fn set_hdr(&self, id: &str, on: bool) -> Result<()>;
    fn set_main(&self, id: &str) -> Result<()>;
    /// The system saves the main display and the mode too, and has them again when a display that was away comes back.
    fn lasting(&self) -> bool {
        false
    }
    /// All displays as they are now, for `put_back`, in words only this adapter reads. `None`: the plain values say it all.
    fn snapshot(&self) -> Option<String> {
        None
    }
    /// Puts one part of display `id` back as it was at the snapshot, with what the plain values leave out: 59.94 Hz or 60, the scale,
    /// where the other displays stand.
    fn put_back(&self, _: DisplayPart, _: &str, _: &str) -> Result<()> {
        Err(crate::PlatformError::unsupported(Capability::DisplayControl, Reason::NotImplemented))
    }
}

// ---- gamepads ---------------------------------------------------------------------------------------------------------------------

/// A pad that can take output reports (rumble, light bar). Report bytes are built by the app (hex-app/src/haptics/report.rs),
/// which is OS-neutral; the platform only finds devices and moves bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PadDevice {
    /// Stable for the session (device path).
    pub id: String,
    pub kind: crate::gamepad::PadKind,
    pub conn: crate::gamepad::PadConn,
    pub name: String,
}

pub trait PadWriter: Send {
    fn write(&mut self, report: &[u8]) -> Result<()>;
}

pub trait GamepadIo: Send + Sync {
    fn support(&self) -> Support;
    fn enumerate(&self) -> Result<Vec<PadDevice>>;
    fn open(&self, pad: &PadDevice) -> Result<Box<dyn PadWriter>>;
    /// One bit per game pad that is plugged in now, cheap enough to ask every second. `None`: not known here.
    fn plugged(&self) -> Option<u32> {
        None
    }
    /// An id for every real game pad that is there now, also those `plugged` cannot see. Opens nothing. `None`: not known here.
    fn present(&self) -> Option<Vec<String>> {
        let slots = self.plugged()?;
        Some((0..32).filter(|i| slots >> i & 1 == 1).map(|i| format!("slot{i}")).collect())
    }
}

// ---- notifications, autostart, elevation ------------------------------------------------------------------------------------------

pub trait Notifier: Send + Sync {
    fn support(&self) -> Support;
    fn notify(&self, title: &str, body: &str) -> Result<()>;
    /// `open` runs, on any thread, when the user clicks it while Hex runs. Where a click cannot be told it is a plain notification.
    fn notify_open(&self, title: &str, body: &str, open: Box<dyn Fn() + Send + Sync>) -> Result<()> {
        drop(open);
        self.notify(title, body)
    }
}

/// "Start with the system". The command line is always `"<exe>" --autostart` (as hex-app/src/setup.rs writes it today).
pub trait Autostart: Send + Sync {
    fn support(&self) -> Support {
        Support::Full
    }
    fn is_enabled(&self) -> Result<bool>;
    fn set_enabled(&self, on: bool, exe: &Path) -> Result<()>;
    /// The program the entry starts now (`None` when there is no entry or it cannot be read). The app uses it to repair an entry whose
    /// program was moved away.
    fn stored_exe(&self) -> Result<Option<PathBuf>> {
        Ok(None)
    }
    /// The entry is of an older Hex and lacks something the system shows now.
    fn outdated(&self) -> bool {
        false
    }
    /// The entry is there, but the person switched it off in the settings of the system; only there can it be switched on again.
    fn blocked(&self) -> bool {
        false
    }
    /// Opens the page of the system for it.
    fn open_settings(&self) -> Result<()> {
        Err(PlatformError::Unsupported { capability: Capability::Autostart, reason: Reason::NotOnThisOs })
    }
}

pub trait Elevation: Send + Sync {
    fn support(&self) -> Support;
    /// Runs a program with administrator rights after the OS prompt and waits. Returns its exit code.
    fn run_elevated(&self, exe: &Path, args: &[String]) -> Result<i32>;
}

// ---- system info ------------------------------------------------------------------------------------------------------------------

pub trait SystemInfo: Send + Sync {
    fn support(&self) -> Support {
        Support::Full
    }
    /// UI language of the user, reduced to what Hex ships: a code of `hex_core::Lang`, `"en"` for every other.
    fn language(&self) -> &'static str;
    /// How the user wants to read the time: `h23`, `h12`, or a locale tag that has the answer; empty when Hex cannot tell.
    fn clock(&self) -> String {
        String::new()
    }
    /// Text size the user chose in the OS, in percent; 100 where Hex cannot tell.
    fn text_scale(&self) -> u32 {
        100
    }
    /// The user asked the OS for more contrast. `false` where the page finds out by itself (Windows, macOS).
    fn high_contrast(&self) -> bool {
        false
    }
    /// A screen reader runs right now (Narrator, NVDA, JAWS, VoiceOver, Orca): the voice of Hex keeps quiet then. `false` where Hex cannot tell.
    fn screen_reader(&self) -> bool {
        false
    }
    /// Says `text` with a voice of the system and drops what was being said; an empty text only stops. For systems whose web view has no
    /// voices (Linux); elsewhere the page speaks by itself. `lang`: "ru" or "en".
    fn speak(&self, _text: &str, _lang: &str) -> Result<()> {
        Err(crate::PlatformError::unsupported(Capability::SystemInfo, Reason::NotOnThisOs))
    }
    /// Does a window learn where it is and may it choose its place? Not on Wayland.
    fn window_positions(&self) -> bool {
        true
    }
    /// Does something on this desktop show tray icons right now? Started with the desktop, Hex may be earlier than the panel.
    fn tray_ready(&self) -> bool {
        true
    }
    /// The tray is out of reach right now although Hex has an icon there (the full screen experience of Windows handhelds).
    fn tray_hidden(&self) -> bool {
        false
    }
    /// Diagonal of the built-in screen in mm, when it is the only one that is on. `None` = not built in, several, or unknown (macOS:
    /// Apple's own screens need no other text size).
    fn panel_mm(&self) -> Option<u32> {
        None
    }
    /// Changes when a drive or a memory card comes or goes. Cheap: the drives themselves are not asked. 0 = cannot tell.
    fn drives_key(&self) -> u64 {
        0
    }
    /// Another Hex with this identifier runs already (Linux: it owns a name on the session bus).
    fn instance_running(&self, _identifier: &str) -> bool {
        false
    }
    /// The name the user knows this computer by; never empty.
    fn computer_name(&self) -> String {
        let name = ["COMPUTERNAME", "HOSTNAME"].iter().find_map(|k| std::env::var(k).ok()).or_else(|| std::fs::read_to_string("/etc/hostname").ok());
        name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| "PC".into())
    }
    /// Tells this computer from a copy of its files on another one.
    fn machine_key(&self) -> String {
        self.computer_name()
    }
    /// One line for diagnostics ("Windows 11 Pro build 26300", "Ubuntu 24.04 LTS", "macOS 15.2").
    fn os_line(&self) -> String;
    fn free_bytes(&self, path: &Path) -> Result<u64>;
    fn total_ram_bytes(&self) -> Result<u64>;
    /// Minutes the local clock is ahead of UTC right now, summer time included. Asked anew every time: the user may travel.
    fn utc_offset_min(&self) -> Result<i32>;
    /// Processor, graphics cards and system version. Cards come and go (an external one), so the answer is not kept for ever.
    fn hardware(&self) -> Result<crate::hardware::Hardware> {
        Err(crate::PlatformError::unsupported(Capability::SystemInfo, Reason::NotImplemented))
    }
    /// Every disk and network share with its space. Bounded: one that does not answer in a few seconds comes back as not ready.
    fn drives(&self) -> Result<Vec<crate::drives::DriveInfo>> {
        Err(crate::PlatformError::unsupported(Capability::SystemInfo, Reason::NotImplemented))
    }
    /// Lowest CPU and disk priority for the calling thread, for its whole life (long background reading on a thread of its own).
    fn idle_this_thread(&self) {}
}

// ---- stores and streaming ---------------------------------------------------------------------------------------------------------

/// Finds one store client and, where Hex has no hex-sources adapter for this OS, reads its installed games.
pub trait StoreLocator: Send + Sync {
    fn store(&self) -> StoreId;
    fn support(&self) -> Support {
        Support::Full
    }
    /// `Ok(None)` = not installed.
    fn locate(&self) -> Result<Option<StoreInstall>>;
    /// Installed games. Stores whose library is read by hex-sources (Steam, Epic) answer `Unsupported(NotImplemented)` here.
    /// `problem` hears of every file that is there and cannot be used: its name and why, without a game in it.
    fn games(&self, _problem: &mut dyn FnMut(&str, &str)) -> Result<Vec<ExternalGame>> {
        Err(crate::PlatformError::unsupported(Capability::StoreLocator, Reason::NotImplemented))
    }
}

/// A Moonlight host Hex can add itself to: Vibepollo / Apollo on Windows, Sunshine on Linux and macOS.
pub trait StreamingHost: Send + Sync {
    fn support(&self) -> Support;
    fn find(&self) -> Result<Option<StreamingHostInfo>>;
    /// Somebody plays from this computer on another device now (or sits at it through remote desktop): screen and sound belong to
    /// that program.
    fn session_active(&self) -> bool {
        false
    }
}

/// Same rule as hex-store's launch validation, plus `scheme:path` URIs (`lutris:rungameid/3`): a known-shaped scheme,
/// never `file:` (that would run arbitrary programs through the file manager) and no control characters.
pub fn check_uri(uri: &str) -> Result<()> {
    let bad = || crate::PlatformError::Invalid("not a launcher URI".into());
    let (scheme, rest) = uri.split_once(':').ok_or_else(bad)?;
    let ok_scheme = scheme.len() >= 2
        && scheme.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    if !ok_scheme || scheme.eq_ignore_ascii_case("file") || rest.is_empty() || uri.chars().any(char::is_control) {
        return Err(bad());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uri_check() {
        for ok in [
            "steam://rungameid/570",
            "heroic://launch?appName=x&runner=gog",
            "heroic://launch?appName=x&runner=gog&gui=false",
            "lutris:rungameid/3",
            "https://store.steampowered.com/app/1",
        ] {
            assert!(check_uri(ok).is_ok(), "{ok}");
        }
        for bad in ["file:///etc/passwd", "FILE:/x", "C:\\Windows\\calc.exe", "/usr/bin/x", "steam:", "steam://a\nb", ""] {
            assert!(check_uri(bad).is_err(), "{bad}");
        }
    }
}
