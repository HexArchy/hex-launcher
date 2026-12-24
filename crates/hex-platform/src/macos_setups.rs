//! A company's disk image: attached read-only in Hex's own folder, the program in it checked, then shown in Finder, where the person
//! drags it to Applications as always.

use crate::error::{PlatformError, Result};
use crate::setups::{Setup, Signer, VendorSetups};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub struct MacSetups;

const MOUNT: &str = "mount";

struct Image {
    at: PathBuf,
}

/// No input: an image with a licence text would wait for a "Y", which is the person's to say, not Hex's.
fn run(program: &str, args: &[&std::ffi::OsStr]) -> Result<()> {
    let out = Command::new(program).args(args).stdin(Stdio::null()).output()?;
    if out.status.success() {
        return Ok(());
    }
    Err(PlatformError::Other(format!("{program}: {}", String::from_utf8_lossy(&out.stderr).trim())))
}

/// Without force: while Finder still copies, the image stays.
fn detach(at: &Path) {
    let _ = run("/usr/bin/hdiutil", &["detach".as_ref(), "-quiet".as_ref(), at.as_ref()]);
}

impl Drop for Image {
    fn drop(&mut self) {
        detach(&self.at);
    }
}

/// The one program of the image.
fn only_app(at: &Path) -> Result<PathBuf> {
    let mut apps = std::fs::read_dir(at)?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "app") && !p.is_symlink());
    match (apps.next(), apps.next()) {
        (Some(a), None) => Ok(a),
        _ => Err(PlatformError::Invalid("not one program in the image".into())),
    }
}

impl VendorSetups for MacSetups {
    fn check(&self, file: &Path, signer: Signer) -> Result<Box<dyn Setup>> {
        let Signer::Team(team) = signer else { return Err(PlatformError::Invalid("no team to check".into())) };
        let at = file.with_file_name(MOUNT);
        std::fs::create_dir_all(&at)?;
        run(
            "/usr/bin/hdiutil",
            &["attach".as_ref(), "-readonly".as_ref(), "-nobrowse".as_ref(), "-quiet".as_ref(), "-mountpoint".as_ref(), at.as_ref(), file.as_ref()],
        )?;
        let image = Image { at };
        let app = only_app(&image.at)?;
        // Apple's own chain, a Developer ID certificate, and this team
        let rule = format!("=anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] exists and certificate leaf[subject.OU] = \"{team}\"");
        run("/usr/bin/codesign", &["--verify".as_ref(), "--deep".as_ref(), "--strict".as_ref(), "-R".as_ref(), rule.as_ref(), app.as_ref()])?;
        // and Gatekeeper's word: notarised, not withdrawn
        run("/usr/sbin/spctl", &["--assess".as_ref(), "--type".as_ref(), "execute".as_ref(), app.as_ref()])?;
        Ok(Box::new(image))
    }

    fn tidy(&self, dir: &Path) {
        detach(&dir.join(MOUNT));
        // an image that stays attached is read-only: nothing in it can be removed by this
        let _ = std::fs::remove_dir_all(dir);
    }
}

impl Setup for Image {
    fn open(&mut self) -> Result<()> {
        run("/usr/bin/open", &[self.at.as_ref()])
    }
    fn running(&mut self) -> Option<bool> {
        None
    }
}
