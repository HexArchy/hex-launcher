//! Read-only process listing for game tracking.
//!
//! Anti-cheat safety: nothing here opens a process handle (no OpenProcess, module snapshots, memory or token access).
//! The implementations live in hex-platform.

/// One process: pid, executable name and, when the OS gives it without a handle, the full image path.
pub use hex_platform::ProcInfo;

/// Source of process snapshots; faked in tests.
pub trait ProcessSource: Send + Sync + 'static {
    fn snapshot(&self) -> Vec<ProcInfo>;
}

/// The platform's process list.
pub struct SystemProcesses;

impl ProcessSource for SystemProcesses {
    fn snapshot(&self) -> Vec<ProcInfo> {
        hex_platform::Platform::shared().launcher().processes().unwrap_or_default()
    }
}

#[cfg(all(test, any(windows, target_os = "linux", target_os = "macos")))]
mod tests {
    use super::*;

    #[test]
    fn snapshot_sees_this_process_with_its_full_path() {
        let me = std::process::id();
        let exe = std::env::current_exe().unwrap();
        let snap = SystemProcesses.snapshot();
        assert!(snap.len() > 10, "got {} processes", snap.len());
        let mine = snap.iter().find(|p| p.pid == me).expect("own pid in snapshot");
        let img = mine.image.as_ref().expect("image path resolved without a handle");
        let norm =
            |p: &std::path::Path| if cfg!(windows) { p.to_string_lossy().to_lowercase().replace("\\\\?\\", "") } else { p.to_string_lossy().into_owned() };
        assert_eq!(norm(img), norm(&exe));
        // elsewhere other users' processes hide their exe path
        if cfg!(windows) {
            let resolved = snap.iter().filter(|p| p.image.is_some()).count();
            assert!(resolved * 2 > snap.len(), "only {resolved}/{} resolved", snap.len());
        }
    }
}
