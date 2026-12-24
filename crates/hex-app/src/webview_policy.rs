//! When the WebView2 runtime of this PC may be installed or repaired. Pure decisions; `main.rs` and `webview_rt.rs` act on them.

use std::sync::OnceLock;

static TEST_RUN: OnceLock<bool> = OnceLock::new();

/// Called once at the start of `main` with the identifier from the Tauri config.
pub fn init(identifier: &str) {
    // HEX_OFFSCREEN is read raw, not through `devenv`: here it can only forbid something, so any build may honour it
    let _ = TEST_RUN.set(is_test_run(identifier, cfg!(debug_assertions), std::env::var_os("HEX_OFFSCREEN").is_some()));
}

fn is_test_run(identifier: &str, debug: bool, offscreen: bool) -> bool {
    debug || offscreen || identifier.starts_with("local.hex.selftest")
}

/// The web engine behind the window, for the log.
pub fn engine(os: hex_platform::Os) -> &'static str {
    match os {
        hex_platform::Os::Windows => "WebView2",
        hex_platform::Os::Macos => "WKWebView",
        hex_platform::Os::Linux => "WebKitGTK",
    }
}

/// Why this process must not download, install or repair a runtime, nor ask anything. `None` = it may.
pub fn forbidden() -> Option<&'static str> {
    reason(*TEST_RUN.get().unwrap_or(&true), interactive_desktop())
}

fn reason(test_run: bool, interactive: bool) -> Option<&'static str> {
    if !interactive {
        Some("this session has no interactive desktop")
    } else if test_run {
        Some("debug, selftest or off-screen run")
    } else {
        None
    }
}

/// Session 0 (services, scheduled tasks, SSH) and invisible window stations cannot show a window whatever the runtime does.
#[cfg(windows)]
#[allow(unsafe_code, reason = "Win32 session and window station queries")]
fn interactive_desktop() -> bool {
    use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    use windows_sys::Win32::System::StationsAndDesktops::{GetProcessWindowStation, GetUserObjectInformationW, UOI_FLAGS, USEROBJECTFLAGS};
    const WSF_VISIBLE: u32 = 1;
    // SAFETY: the out-pointers are valid for the calls, the size is that of `flags`; the station handle is borrowed, not closed.
    unsafe {
        let mut session = 0u32;
        if ProcessIdToSessionId(std::process::id(), &mut session) != 0 && session == 0 {
            return false;
        }
        let mut flags: USEROBJECTFLAGS = std::mem::zeroed();
        let size = std::mem::size_of::<USEROBJECTFLAGS>() as u32;
        let ok = GetUserObjectInformationW(GetProcessWindowStation() as _, UOI_FLAGS, (&raw mut flags).cast(), size, std::ptr::null_mut());
        // a failed query says nothing: a real user keeps the repair
        ok == 0 || flags.dwFlags & WSF_VISIBLE != 0
    }
}

#[cfg(not(windows))]
fn interactive_desktop() -> bool {
    true
}

/// Window errors that a new runtime does not cure: they come from the window, the profile folder or the PC's resources.
const NOT_THE_RUNTIME: [u32; 9] = [
    0x8007_0578, // invalid window handle
    0x8007_0005, // access denied (profile folder)
    0x8007_0020, // file in use
    0x8007_139F, // the profile is open with other options
    0x8007_0070, // disk full
    0x8007_0027, // disk full (handle)
    0x8007_000E, // out of memory
    0x8007_05AA, // no system resources
    0x8007_0050, // a file is in the place of the profile folder
];

/// Whether the failed ways to open the window point at the runtime. `found` = WebView2 reports an installed version.
/// An unknown error counts as the runtime's, and so does one bad code among several.
pub fn runtime_at_fault(found: bool, errors: &[String]) -> bool {
    let codes: Vec<u32> = errors.iter().filter_map(|e| hresult(e)).collect();
    !found || codes.is_empty() || codes.iter().any(|c| !NOT_THE_RUNTIME.contains(c))
}

/// The first `0x8.......` in an error text.
fn hresult(text: &str) -> Option<u32> {
    text.match_indices("0x").find_map(|(i, _)| u32::from_str_radix(text.get(i + 2..i + 10)?, 16).ok().filter(|c| c >> 31 == 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn errs(codes: &[&str]) -> Vec<String> {
        codes.iter().map(|c| format!("WebView2 error: WindowsError(Error {{ code: HRESULT({c}), message: \"x\" }})")).collect()
    }

    #[test]
    fn test_runs_never_install() {
        for (id, debug, offscreen) in
            [("local.hex.launcher", true, false), ("local.hex.selftest.reliability", false, false), ("local.hex.launcher", false, true)]
        {
            assert!(is_test_run(id, debug, offscreen), "{id} {debug} {offscreen}");
        }
        assert!(!is_test_run("local.hex.launcher", false, false));
        assert!(reason(true, true).is_some());
    }

    #[test]
    fn no_build_installs_without_a_desktop() {
        assert!(reason(false, false).is_some());
        assert!(reason(true, false).is_some());
        assert_eq!(reason(false, true), None, "a real user keeps the repair");
    }

    #[test]
    fn this_debug_test_process_is_refused() {
        assert!(forbidden().is_some());
        assert!(crate::webview_rt::repair_with_progress().is_err());
        assert!(crate::webview_rt::install_with_progress().is_err());
    }

    #[test]
    fn a_healthy_runtime_is_left_alone() {
        assert!(!runtime_at_fault(true, &errs(&["0x80070578", "0x80070578"])));
        assert!(!runtime_at_fault(true, &errs(&["0x80070005", "0x8007139F"])));
    }

    #[test]
    fn a_missing_or_broken_runtime_is_repaired() {
        assert!(runtime_at_fault(false, &errs(&["0x80070578"])), "not installed");
        assert!(runtime_at_fault(true, &errs(&["0x80080005"])), "installed but does not start");
        assert!(runtime_at_fault(true, &errs(&["0x80070005", "0x80080005"])), "one way shows the real cause");
        assert!(runtime_at_fault(true, &errs(&["0x80004005"])), "unknown code");
        assert!(runtime_at_fault(true, &["no code".into()]));
    }

    #[test]
    fn codes_are_read_from_error_texts() {
        assert_eq!(hresult(&errs(&["0x80070578"])[0]), Some(0x8007_0578));
        assert_eq!(hresult("at 0x12 and 0x8007139F"), Some(0x8007_139F));
        assert_eq!(hresult("0x8007é"), None);
    }
}
