//! Read-only process listing for game tracking.
//!
//! ANTI-CHEAT SAFETY: nothing opens a process handle (no OpenProcess, no module snapshots, no memory or token access); the
//! implementations live in hex-platform (`windows::procs`, `/proc` on Linux, `ps` on macOS) and are documented there.

/// One process: pid, executable file name, full image path when the OS tells it without a handle (shared with hex-platform).
pub use hex_platform::ProcInfo;

/// Source of process snapshots; faked in tests.
pub trait ProcessSource: Send + Sync + 'static {
    fn snapshot(&self) -> Vec<ProcInfo>;
}

/// The real thing: the platform's process list (Windows: Toolhelp + kernel pid query; Linux: /proc; macOS: ps).
pub struct SystemProcesses;

impl ProcessSource for SystemProcesses {
    fn snapshot(&self) -> Vec<ProcInfo> {
        hex_platform::Platform::shared().launcher().processes().unwrap_or_default()
    }
}

#[cfg(all(test, any(windows, target_os = "linux")))]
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
        // On Linux/macOS other users' (root) processes hide their exe path, so only Windows can resolve most of them.
        if cfg!(windows) {
            let resolved = snap.iter().filter(|p| p.image.is_some()).count();
            assert!(resolved * 2 > snap.len(), "only {resolved}/{} resolved", snap.len());
        }
    }
}
