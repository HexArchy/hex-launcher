//! hex-store: persistence, merging of scans with user state, image whitelist, Playnite import,
//! and the launch service.
//!
//! On disk (the data root (`HEX_DATA`, else `<exe dir>\data`, else `%USERPROFILE%\.hex-launcher`)): `library.json`, `settings.json`, `covers/`. Every JSON file has
//! `schemaVersion` and is written atomically (temp file + rename).

mod error;
pub mod artlink;
pub mod components;
pub mod custom;
pub mod enhance;
pub mod group;
pub mod heroes;
pub mod images;
pub mod launch;
pub mod overrides;
pub mod persist;
pub mod playnite;
pub mod procs;
pub mod quit;
pub mod squareart;
pub mod steamart;
mod store;

pub use error::StoreError;
pub use group::normalize_title;
pub use launch::{LaunchError, LaunchOptions, LaunchService, LaunchSink, StoreSink};
pub use playnite::{ImportOptions, ImportReport};
pub use store::{now_unix, run_pending_cover_checks, ArtSet, ImageIndex, Paths, SharedStore, Store};
