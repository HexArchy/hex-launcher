//! Downloads through the store clients: Hex shows and steers them, the client does the work.
//!
//! - One backend per store ([`steam`], [`epic`], [`riot`], [`battlenet`], [`official`]) reads the client's local files and answers
//!   a request with data ([`hex_core::BackendStep`]). A backend never writes and never starts anything.
//! - [`service::DownloadService`] keeps the queue and the history, polls, and carries the steps out.
//! - [`safe`] is the only place that writes to files of another launcher: journal, backup, atomic write, read back, roll back.
//! - [`relocate`] copies a game folder to another drive.
//! - [`butler`] is the one store Hex drives itself: itch.io, with the store's own command-line tool and no store window.
//!
//! What Hex never does here: kill a client, close it while a game runs or something downloads, or install past an ownership check,
//! a licence agreement or a purchase (those installs go to the store's own window).

pub mod acf;
pub mod battlenet;
pub mod butler;
pub mod clients;
pub mod epic;
pub mod heroic;
pub mod legendary;
pub mod official;
pub mod place;
pub mod relocate;
pub mod riot;
pub mod safe;
pub mod service;
pub mod steam;
pub mod steamlog;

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
