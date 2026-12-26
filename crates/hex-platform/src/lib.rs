//! hex-platform: the operating system as a pluggable adapter.
//!
//! The app talks to small capability traits ([`caps`]) through one [`Platform`] value. [`Platform::native`] picks the
//! adapter for the OS this binary was built for (`cfg(target_os)`): [`windows`], [`linux`] or [`macos`].
//! A capability the OS cannot provide answers with the typed [`PlatformError::Unsupported`], and
//! [`Platform::capabilities`] lists them up front so the UI can hide the matching features instead of failing later.
//!
//! The Windows adapter owns display modes, HID / XInput haptics, toasts, UAC and the Vibepollo lookup (`windows/`).
//! `Platform::with_*` swaps any piece, e.g. in tests.
//!
//! Pure logic (paths, Heroic / Lutris readers, autostart files, gamepad ids, sealing) is compiled on every OS so its
//! tests run on any machine; only the parts that call the OS are behind `cfg`.

pub mod activation;
pub mod autostart;
pub mod awake;
#[cfg(target_os = "linux")]
mod awake_linux;
#[cfg(target_os = "macos")]
mod awake_macos;
pub mod bluetooth;
pub mod caps;
pub mod clientwin;
#[cfg(target_os = "linux")]
mod clientwin_linux;
#[cfg(target_os = "macos")]
pub mod clientwin_macos;
pub mod clouds;
#[cfg(target_os = "macos")]
mod coreaudio;
pub mod couch;
#[cfg(target_os = "linux")]
pub mod couch_linux;
#[cfg(target_os = "macos")]
pub mod couch_macos;
pub mod cputime;
pub mod desk;
#[cfg(target_os = "linux")]
pub mod desktop;
#[cfg(target_os = "linux")]
mod display_linux;
pub mod drives;
pub mod error;
pub mod fakepc;
pub mod files;
#[cfg(windows)]
pub use windows::folderrights;
/// Only Windows asks for rights on the folder of a web engine.
#[cfg(not(windows))]
pub mod folderrights {
    pub fn rights_missing(_: &std::path::Path) -> Vec<&'static str> {
        Vec::new()
    }
    pub fn ensure_rights(_: &std::path::Path) -> Result<bool, String> {
        Ok(false)
    }
}
pub mod folders;
pub mod frames;
pub mod gamefiles;
pub mod gamepad;
pub mod geforcenow;
pub mod hardware;
pub mod host;
pub mod kscreen;
pub mod lan;
pub mod lnk;
#[cfg(target_os = "macos")]
mod macos_setups;
pub mod modtools;
pub mod moonlight;
pub mod mutter;
pub mod packages;
pub mod padcall;
pub mod padread;
#[cfg(target_os = "linux")]
mod padread_linux;
#[cfg(target_os = "macos")]
mod padread_macos;
pub mod panel;
pub mod paths;
pub mod pointer;
#[cfg(target_os = "linux")]
mod pointer_linux;
#[cfg(target_os = "macos")]
mod pointer_macos;
pub mod prefixes;
pub mod qini;
pub mod reg;
pub mod screens;
pub mod secret;
pub mod setups;
pub mod shortcut;
pub mod steam;
#[cfg(target_os = "linux")]
mod steam_linux;
#[cfg(target_os = "macos")]
mod steam_macos;
pub mod stores;
pub mod streaming;
pub mod surface;
#[cfg(target_os = "macos")]
mod surface_macos;
pub mod tool;
pub mod unsupported;
pub mod vdf;
pub mod winepath;

#[cfg(target_os = "macos")]
mod imageio_macos;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod keyring_store;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "macos")]
pub mod macos_desk;
#[cfg(target_os = "macos")]
mod macos_login;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
pub mod windows;
pub mod xrandr;

pub mod pictures;
mod platform;

pub use bluetooth::BluetoothPage;
pub use caps::*;
pub use clientwin::ClientWindows;
pub use clouds::{CloudFolder, CloudFolders, CloudKind, FileState};
pub use couch::{AudioControl, PowerControl, SystemStatus};
pub use desk::{Clipboard, Dialogs};
pub use drives::{DriveInfo, DriveKind};
pub use error::{Capability, PlatformError, Reason, Result};
pub use folders::{CaptureFolders, KnownFolders, UserFolders};
pub use frames::{FrameAccess, FrameReader, FrameSource};
pub use geforcenow::CloudPlay;
pub use hardware::{Gpu, Hardware, ValveOs};
pub use host::{app_exe, host_command};
pub use moonlight::StreamClient;
pub use padread::PadReader;
pub use pictures::{HdrPictures, Trash};
pub use platform::{CapabilityStatus, Os, Parts, Platform};
pub use pointer::PointerControl;
pub use steam::{StaysUp, SteamClient};
pub use stores::{ExternalGame, StoreId, StoreInstall};
pub use surface::OverlaySurface;
