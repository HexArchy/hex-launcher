//! neon-store: persistence, merging of scans with user state, image whitelist, Playnite import,
//! and the launch service.
//!
//! On disk (`%LOCALAPPDATA%\Neon`): `library.json`, `settings.json`, `covers/`. Every JSON file has
//! `schemaVersion` and is written atomically (temp file + rename).

mod error;
pub mod launch;
pub mod persist;
pub mod playnite;
mod store;

pub use error::StoreError;
pub use launch::{LaunchError, LaunchService, LaunchSink};
pub use playnite::ImportReport;
pub use store::{now_unix, Paths, Store};
