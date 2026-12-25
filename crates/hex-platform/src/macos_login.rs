//! The LaunchAgent as System Settings > Login Items sees it: the person can switch it off there, and the file does not show it.
#![allow(unsafe_code)] // SMAppService, asked for by name

use crate::autostart::FileAutostart;
use crate::caps::Autostart;
use crate::error::{Capability, PlatformError, Reason, Result};
use objc2::runtime::AnyClass;
use objc2::{msg_send, sel};
use objc2_foundation::{NSString, NSURL};
use std::path::{Path, PathBuf};

/// `SMAppServiceStatusRequiresApproval`
const REQUIRES_APPROVAL: isize = 2;

pub struct LoginItem(pub FileAutostart);

/// `SMAppService` is there since macOS 13. The framework is opened at run time, so that Hex still starts on an older one.
fn service() -> Option<&'static AnyClass> {
    static LOADED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let loaded = *LOADED.get_or_init(|| {
        let path = c"/System/Library/Frameworks/ServiceManagement.framework/ServiceManagement";
        // SAFETY: a NUL-terminated path of a framework of the system; it stays open as long as Hex runs.
        !unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_LAZY) }.is_null()
    });
    AnyClass::get(c"SMAppService").filter(|_| loaded)
}

impl Autostart for LoginItem {
    fn is_enabled(&self) -> Result<bool> {
        Ok(self.0.is_enabled()? && !self.blocked())
    }

    fn set_enabled(&self, on: bool, exe: &Path) -> Result<()> {
        self.0.set_enabled(on, exe)
    }

    fn stored_exe(&self) -> Result<Option<PathBuf>> {
        self.0.stored_exe()
    }

    fn outdated(&self) -> bool {
        self.0.outdated()
    }

    fn blocked(&self) -> bool {
        let Some(class) = service().filter(|c| c.class_method(sel!(statusForLegacyURL:)).is_some()) else { return false };
        let url = NSURL::fileURLWithPath(&NSString::from_str(&self.0.file.to_string_lossy()));
        // SAFETY: the class has this method (asked above); it takes an NSURL and answers with an NSInteger.
        let status: isize = unsafe { msg_send![class, statusForLegacyURL: &*url] };
        status == REQUIRES_APPROVAL
    }

    fn open_settings(&self) -> Result<()> {
        let Some(class) = service().filter(|c| c.class_method(sel!(openSystemSettingsLoginItems)).is_some()) else {
            return Err(PlatformError::Unsupported { capability: Capability::Autostart, reason: Reason::NotOnThisOs });
        };
        // SAFETY: the class has this method (asked above); it takes and answers nothing.
        let () = unsafe { msg_send![class, openSystemSettingsLoginItems] };
        Ok(())
    }
}
