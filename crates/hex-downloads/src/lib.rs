//! Downloads through the store clients: Hex shows and steers them, the client does the work.
//!
//! - One backend per store ([`steam`], [`epic`], [`riot`], [`battlenet`], [`official`]) reads the client's local files and answers
//!   a request with data ([`hex_core::BackendStep`]). A backend never writes and never starts anything.
//! - [`service::DownloadService`] keeps the queue and the history, polls, and carries the steps out.
//! - [`safe`] is the only place that writes to files of another launcher: journal, backup, atomic write, read back, roll back.
//! - [`relocate`] copies a game folder to another drive.
//!
//! What Hex never does here: kill a client, close it while a game runs or something downloads, or install past an ownership check,
//! a licence agreement or a purchase (those installs go to the store's own window).

pub mod acf;
pub mod battlenet;
pub mod epic;
pub mod official;
pub mod relocate;
pub mod riot;
pub mod safe;
pub mod service;
pub mod steam;
pub mod steamlog;

use std::path::Path;

/// `D:` on Windows; elsewhere the name of the disk (`SD` for `/run/media/deck/SD/x`), or the folder for the system disk.
pub fn drive_of(p: &Path) -> String {
    let s = p.to_string_lossy();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
    match s.as_bytes() {
        [d, b':', ..] => format!("{}:", d.to_ascii_uppercase() as char),
        _ => {
            let os = hex_platform::Os::current();
            hex_platform::drives::detached_root(os, p).map_or_else(|| s.to_string(), |d| hex_platform::drives::short_name(os, &d))
        }
    }
}

#[cfg(test)]
pub(crate) mod testdir {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A fresh folder, deleted on drop.
    pub struct Dir(pub PathBuf);
    impl Dir {
        pub fn new(name: &str) -> Dir {
            static N: AtomicU32 = AtomicU32::new(0);
            let p = std::env::temp_dir().join(format!("hex-dl-{name}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Dir(p)
        }
        pub fn put(&self, rel: &str, text: &str) -> PathBuf {
            let p = self.0.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, text).unwrap();
            p
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}
