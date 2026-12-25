//! Persistence, merging of scans with user state, the image allow-list, art, Playnite import and the launch service.
//!
//! The data root (see [`Paths::default_root`]) holds `library.json`, `settings.json` and `covers/`. Every JSON file has
//! `schemaVersion` and is written atomically (temp file + rename).

pub mod artlink;
mod batch;
pub mod components;
pub mod custom;
pub mod diskuse;
pub mod enhance;
mod error;
pub mod folderscan;
pub mod group;
pub mod heroes;
pub mod images;
pub mod itchart;
pub mod launch;
pub mod libdata;
pub mod libsync;
pub mod logo;
pub mod mods;
pub mod mp4cut;
pub mod outside;
pub mod overrides;
pub mod persist;
pub mod playlog;
pub mod playnext;
pub mod playnite;
pub mod prelaunch;
pub mod procs;
pub mod quit;
pub mod saves;
pub mod sealed;
mod shelves;
pub mod smart;
pub mod squareart;
pub mod steamart;
mod steamassets;
mod store;
pub mod suggest;
pub mod syncmore;
pub mod sysdir;
pub mod undo;
pub mod wrapup;
pub mod zone;

pub use batch::{BatchChange, BatchResult};
pub use error::StoreError;
pub use group::normalize_title;
pub use launch::{LaunchError, LaunchOptions, LaunchService, LaunchSink, StoreSink};
pub use playnite::{ImportOptions, ImportReport};
pub use shelves::{ShelfPreview, ShelvesPreview, Taken};
pub use store::captures::{CaptureGame, Sight};
pub use store::copies::CopyInfo;
pub use store::playrows::{LogGame, LogRow, PlayLog, Played};
pub use store::useredits::sha_of as sealed_sha;
pub use store::useredits::{check_picture, prepare_icon_from_cover, prepare_picture, read_picture, EditField};
pub use store::{
    mended, now_unix, run_pending_cover_checks, settings_for_disk, settings_from_disk, ArtSet, Bell, ImageIndex, Paths, PendingSave, SharedStore, Store, View,
};

/// A network path (`\\server\share`, `\\?\UNC\...`, `//host/x`). Never served, launched or added: opening one leaks NTLM hashes over SMB.
pub fn is_unc(path: &std::path::Path) -> bool {
    let s = path.to_string_lossy();
    if let Some(rest) = s.strip_prefix("\\\\?\\") {
        return rest.to_ascii_uppercase().starts_with("UNC\\"); // `\\?\C:\x` is a local path
    }
    s.starts_with("\\\\") || s.starts_with("//")
}

#[cfg(test)]
mod unc_tests {
    use super::is_unc;
    use std::path::Path;

    #[test]
    fn unc_paths_are_detected() {
        for p in ["\\\\srv\\share\\a.png", "\\\\?\\UNC\\srv\\s\\a.exe", "//srv/share/a.png"] {
            assert!(is_unc(Path::new(p)), "{p}");
        }
        for p in ["C:\\Games\\a.exe", "\\\\?\\C:\\Games\\a.exe", "rel\\a.png", ""] {
            assert!(!is_unc(Path::new(p)), "{p}");
        }
    }
}
