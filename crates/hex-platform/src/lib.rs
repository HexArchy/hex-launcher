//! hex-platform: the operating system as a pluggable adapter.
//!
//! The app talks to small capability traits ([`caps`]) through one [`Platform`] value. [`Platform::native`] picks the
//! adapter for the OS this binary was built for (`cfg(target_os)`): [`windows`], [`linux`] or [`macos`].
//! A capability the OS cannot provide answers with the typed [`PlatformError::Unsupported`], and
//! [`Platform::capabilities`] lists them up front so the UI can hide the matching features instead of failing later.
//!
//! Phase 1 (see docs/platform.md): the crate stands beside the existing code. The Windows adapter wraps the functions
//! that already exist in hex-sources / hex-store; the pieces that still live inside the hex-app binary (display modes,
//! HID haptics, toasts, UAC, Vibepollo) are reported as [`Reason::ProvidedByApp`] and can be plugged in with the
//! `Platform::with_*` setters. Phase 2 moves the call sites over.
//!
//! Pure logic (paths, Heroic / Lutris readers, autostart files, gamepad ids, sealing) is compiled on every OS so its
//! tests run on any machine; only the parts that call the OS are behind `cfg`.

pub mod autostart;
pub mod caps;
pub mod error;
pub mod gamepad;
pub mod paths;
pub mod secret;
pub mod stores;
pub mod streaming;
pub mod unsupported;

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod keyring_store;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
pub mod windows;

mod platform;

pub use caps::*;
pub use error::{Capability, PlatformError, Reason, Result};
pub use platform::{CapabilityStatus, Os, Parts, Platform};
pub use stores::{ExternalGame, StoreId, StoreInstall};
