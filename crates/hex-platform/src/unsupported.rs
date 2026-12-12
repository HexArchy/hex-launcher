//! The "not here" implementation of every optional capability: each call returns the typed `Unsupported` error.

use crate::caps::*;
use crate::error::{Capability, PlatformError, Reason, Result};
use crate::streaming::StreamingHostInfo;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unsupported(pub Reason);

impl Unsupported {
    fn err<T>(&self, c: Capability) -> Result<T> {
        Err(PlatformError::unsupported(c, self.0))
    }
}

impl DisplayControl for Unsupported {
    fn support(&self) -> Support {
        Support::Unsupported(self.0)
    }
    fn hdr_supported(&self) -> Result<bool> {
        self.err(Capability::DisplayControl)
    }
    fn hdr_enabled(&self) -> Result<bool> {
        self.err(Capability::DisplayControl)
    }
    fn set_hdr(&self, _: bool) -> Result<()> {
        self.err(Capability::DisplayControl)
    }
    fn current_mode(&self) -> Result<DisplayMode> {
        self.err(Capability::DisplayControl)
    }
    fn modes(&self) -> Result<Vec<DisplayMode>> {
        self.err(Capability::DisplayControl)
    }
    fn set_mode(&self, _: DisplayMode) -> Result<()> {
        self.err(Capability::DisplayControl)
    }
}

impl GamepadIo for Unsupported {
    fn support(&self) -> Support {
        Support::Unsupported(self.0)
    }
    fn enumerate(&self) -> Result<Vec<PadDevice>> {
        self.err(Capability::Gamepad)
    }
    fn open(&self, _: &PadDevice) -> Result<Box<dyn PadWriter>> {
        self.err(Capability::Gamepad)
    }
}

impl Notifier for Unsupported {
    fn support(&self) -> Support {
        Support::Unsupported(self.0)
    }
    fn notify(&self, _: &str, _: &str) -> Result<()> {
        self.err(Capability::Notifier)
    }
}

impl Elevation for Unsupported {
    fn support(&self) -> Support {
        Support::Unsupported(self.0)
    }
    fn run_elevated(&self, _: &Path, _: &[String]) -> Result<i32> {
        self.err(Capability::Elevation)
    }
}

impl StreamingHost for Unsupported {
    fn support(&self) -> Support {
        Support::Unsupported(self.0)
    }
    fn find(&self) -> Result<Option<StreamingHostInfo>> {
        self.err(Capability::StreamingHost)
    }
}

impl Autostart for Unsupported {
    fn support(&self) -> Support {
        Support::Unsupported(self.0)
    }
    fn is_enabled(&self) -> Result<bool> {
        self.err(Capability::Autostart)
    }
    fn set_enabled(&self, _: bool, _: &Path) -> Result<()> {
        self.err(Capability::Autostart)
    }
}

impl SecretStore for Unsupported {
    fn support(&self) -> Support {
        Support::Unsupported(self.0)
    }
    fn get(&self, _: &str) -> Result<Option<Vec<u8>>> {
        self.err(Capability::SecretStore)
    }
    fn set(&self, _: &str, _: &[u8]) -> Result<()> {
        self.err(Capability::SecretStore)
    }
    fn delete(&self, _: &str) -> Result<()> {
        self.err(Capability::SecretStore)
    }
}

impl Sealer for Unsupported {
    fn support(&self) -> Support {
        Support::Unsupported(self.0)
    }
    fn seal(&self, _: &[u8]) -> Result<Vec<u8>> {
        self.err(Capability::SecretStore)
    }
    fn open(&self, _: &[u8]) -> Result<Vec<u8>> {
        self.err(Capability::SecretStore)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_call_is_a_typed_unsupported() {
        let u = Unsupported(Reason::NotOnThisOs);
        let e = DisplayControl::set_hdr(&u, true).unwrap_err();
        assert!(e.is_unsupported());
        assert!(matches!(e, PlatformError::Unsupported { capability: Capability::DisplayControl, reason: Reason::NotOnThisOs }));
        assert!(GamepadIo::enumerate(&u).unwrap_err().is_unsupported());
        assert!(Notifier::notify(&u, "a", "b").unwrap_err().is_unsupported());
        assert!(!DisplayControl::support(&u).is_usable());
    }
}
