//! Test and design switches read from environment variables (`HEX_ROUTE`, `HEX_DRY_RUN`, `HEX_NO_UPDATE`, `HEX_ADDONS_REGISTRY`,
//! `HEX_ADDONS_REGISTRY_KEY`, `HEX_WINDOW`, `HEX_OFFSCREEN`, `HEX_WEBVIEW_FORCE_FAIL`, `HEX_ACCOUNTS_PROBE`, `HEX_SIGNIN_TRACE`, `HEX_TRAY`,
//! `HEX_SHOTS`, `HEX_OFFLINE`, `HEX_ITCH_CLIENT_ID`, `HEX_MEDIA_HOME`, `HEX_BROWSER_ARGS`, `HEX_NO_SCAN`, `HEX_BROWSE`).
//!
//! They change security-relevant behaviour (the updater, the add-on registry, what a launch does), so a release build ignores them
//! (audit L10). They work in debug builds and in a *selftest* build: one whose Tauri identifier starts with `local.hex.selftest`
//! (`TAURI_CONFIG='{"identifier":"local.hex.selftest.<name>"}'`, see docs/testing.md), which is what the e2e and screenshot tools use.

use std::sync::OnceLock;

static ON: OnceLock<bool> = OnceLock::new();

/// Called once at the start of `main` with the identifier from the Tauri config.
pub fn init(identifier: &str) {
    let _ = ON.set(allowed(identifier, cfg!(debug_assertions)));
}

fn allowed(identifier: &str, debug: bool) -> bool {
    debug || identifier.starts_with("local.hex.selftest")
}

pub fn on() -> bool {
    *ON.get().unwrap_or(&cfg!(debug_assertions))
}

/// The variable's value, or None when unset or when switches are off in this build.
pub fn var(name: &str) -> Option<String> {
    if on() {
        std::env::var(name).ok()
    } else {
        None
    }
}

pub fn is_set(name: &str) -> bool {
    on() && std::env::var_os(name).is_some()
}

#[cfg(test)]
mod tests {
    use super::allowed;

    #[test]
    fn only_debug_and_selftest_builds_read_the_switches() {
        assert!(allowed("local.hex.launcher", true));
        assert!(allowed("local.hex.selftest.next", false));
        assert!(!allowed("local.hex.launcher", false));
        assert!(!allowed("evil.local.hex.selftest", false));
    }
}
