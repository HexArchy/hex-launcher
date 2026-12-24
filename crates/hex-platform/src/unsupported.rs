//! The "not here" implementation of every optional capability: each call returns the typed `Unsupported` error.

use crate::caps::*;
use crate::clouds::{CloudFolder, CloudFolders};
use crate::desk::{Clipboard, Dialogs, Files, Picture, Window};
use crate::error::{Capability, PlatformError, Reason, Result};
use crate::folders::{KnownFolders, UserFolders};
use crate::pictures::{HdrPictures, Trash};
use crate::streaming::StreamingHostInfo;
use std::path::{Path, PathBuf};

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
    fn screens(&self) -> Result<Vec<Screen>> {
        self.err(Capability::DisplayControl)
    }
    fn modes(&self, _: &str) -> Result<Vec<DisplayMode>> {
        self.err(Capability::DisplayControl)
    }
    fn set_mode(&self, _: &str, _: DisplayMode) -> Result<()> {
        self.err(Capability::DisplayControl)
    }
    fn set_hdr(&self, _: &str, _: bool) -> Result<()> {
        self.err(Capability::DisplayControl)
    }
    fn set_main(&self, _: &str) -> Result<()> {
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

impl crate::setups::VendorSetups for Unsupported {
    fn support(&self) -> Support {
        Support::Unsupported(self.0)
    }
    fn check(&self, _: &Path, _: crate::setups::Signer) -> Result<Box<dyn crate::setups::Setup>> {
        self.err(Capability::VendorSetups)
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

impl UserFolders for Unsupported {
    fn support(&self) -> Support {
        Support::Unsupported(self.0)
    }
    fn known(&self) -> KnownFolders {
        KnownFolders::default()
    }
}

impl CloudFolders for Unsupported {
    fn support(&self) -> Support {
        Support::Unsupported(self.0)
    }
    fn find(&self) -> Vec<CloudFolder> {
        Vec::new()
    }
}

impl Dialogs for Unsupported {
    fn support(&self) -> Support {
        Support::Unsupported(self.0)
    }
    fn pick_folder(&self, _: &Window, _: &str) -> Result<Option<PathBuf>> {
        self.err(Capability::Dialogs)
    }
    fn pick_file(&self, _: &Window, _: &str, _: &str, _: Files) -> Result<Option<PathBuf>> {
        self.err(Capability::Dialogs)
    }
}

impl Clipboard for Unsupported {
    fn support(&self) -> Support {
        Support::Unsupported(self.0)
    }
    fn copy_file(&self, _: &Window, _: &Path, _: &dyn Fn() -> Option<Picture>) -> Result<()> {
        self.err(Capability::Clipboard)
    }
}

impl Trash for Unsupported {
    fn support(&self) -> Support {
        Support::Unsupported(self.0)
    }
    fn put(&self, _: &Path) -> Result<()> {
        self.err(Capability::Trash)
    }
}

impl HdrPictures for Unsupported {
    fn support(&self) -> Support {
        Support::Unsupported(self.0)
    }
    fn read(&self, _: &Path, _: u32) -> Result<Picture> {
        self.err(Capability::HdrPictures)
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

impl crate::BluetoothPage for Unsupported {
    fn support(&self) -> Support {
        Support::Unsupported(self.0)
    }
    fn open(&self) -> Result<()> {
        self.err(Capability::BluetoothPage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_call_is_a_typed_unsupported() {
        let u = Unsupported(Reason::NotOnThisOs);
        let e = DisplayControl::set_hdr(&u, "x", true).unwrap_err();
        assert!(e.is_unsupported());
        assert!(matches!(e, PlatformError::Unsupported { capability: Capability::DisplayControl, reason: Reason::NotOnThisOs }));
        assert!(GamepadIo::enumerate(&u).unwrap_err().is_unsupported());
        assert!(Notifier::notify(&u, "a", "b").unwrap_err().is_unsupported());
        assert!(!DisplayControl::support(&u).is_usable());
    }
}
