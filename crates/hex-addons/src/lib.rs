//! Hex Launcher addon framework (pure logic: no Tauri, no UI).
//!
//! An addon is a folder or a `.hexaddon` (zip) with a manifest `hexaddon.json`. Its JavaScript never runs in the launcher's own page: the
//! UI starts it inside a sandboxed frame / worker with no access to the launcher's IPC and talks to it only through the versioned message
//! API `hex.*`. Every privileged call lands in [`AddonHost::call`], which is the single place that checks:
//!
//! * the addon exists, is enabled, and the method is known,
//! * the permission the method needs is declared in the manifest AND granted by the user (revocable),
//! * rate limits, parameter shapes and storage quotas.
//!
//! Everything an addon sends back for display (tiles, games, theme variables, settings) goes through the sanitisers in [`content`],
//! [`theme`] and [`schema`], so the UI never renders addon-supplied markup. Packages are checked by [`package`]; registry indexes,
//! sha-256 and ed25519 publisher signatures by [`registry`]. See `docs/addons.md`.

pub mod content;
pub mod dev;
pub mod events;
pub mod host;
pub mod links;
pub mod lint;
pub mod logs;
pub mod manifest;
pub mod net;
pub mod package;
pub mod perms;
pub mod programs;
pub mod providers;
pub mod ratelimit;
pub mod registry;
pub mod schema;
pub mod semver;
pub mod storage;
pub mod store;
#[cfg(test)]
mod sync;
pub mod theme;
pub mod uikit;

pub use host::{AddonHost, AddonInfo, ApiError, FetchRequest, InstallOutcome, Outcome};
pub use manifest::{Manifest, ManifestError};
pub use perms::{Permission, Risk};

/// Newest version of the `hex.*` API this build speaks. Every older version keeps working; a manifest with a higher `apiVersion` is
/// refused. The compatibility rules are in docs/addons.md.
pub const API_VERSION: u32 = 2;
