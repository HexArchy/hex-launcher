//! A company's disk image: attached read-only in Hex's own folder, the program in it checked, then shown in Finder, where the person
//! drags it to Applications as always.

use crate::error::{PlatformError, Result};
use crate::setups::{Setup, Signer, VendorSetups};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub struct MacSetups;

const MOUNT: &str = "mount";
const QUARANTINE: &str = "com.apple.quarantine";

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

/// What a browser sets on a download: macOS then checks the program itself when the person opens it, also the copy in Applications.
fn mark(file: &Path) -> Result<()> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let value = format!("0081;{now:x};Hex Launcher;");
    run("/usr/bin/xattr", &["-w".as_ref(), QUARANTINE.as_ref(), value.as_ref(), file.as_ref()])?;
    // read again: a drive that cannot keep it must not pass
    let out = Command::new("/usr/bin/xattr").args(["-p", QUARANTINE]).arg(file).stdin(Stdio::null()).output()?;
    if out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == value {
        return Ok(());
    }
    Err(PlatformError::Other("the image cannot be marked as a download".into()))
}

/// The one program of the image. Nothing else that opens as a program, package or script may lie beside it, and no link but the one
/// to Applications: only the program is checked. (Steam: an alias file; Epic: a link; both a hidden folder with the picture.)
fn only_app(at: &Path) -> Result<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    const RUNS: [&str; 16] =
        ["pkg", "mpkg", "command", "tool", "sh", "zsh", "terminal", "scpt", "scptd", "applescript", "workflow", "action", "jar", "py", "dmg", "prefpane"];
    let mut app = None;
    for e in std::fs::read_dir(at)? {
        let p = e?.path();
        let ext = p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        let kind = std::fs::symlink_metadata(&p)?;
        let ok = if kind.is_symlink() {
            std::fs::read_link(&p)? == Path::new("/Applications")
        } else if ext == "app" {
            kind.is_dir() && app.replace(p.clone()).is_none()
        } else {
            !RUNS.contains(&ext.as_str()) && (kind.is_dir() || kind.permissions().mode() & 0o111 == 0)
        };
        if !ok {
            return Err(PlatformError::Invalid(format!("besides the program in the image: {}", p.display())));
        }
    }
    app.ok_or_else(|| PlatformError::Invalid("no program in the image".into()))
}

/// Apple's own chain, a Developer ID certificate and this team, then Gatekeeper's word: notarised, not withdrawn.
fn signed(app: &Path, team: &str) -> Result<()> {
    let rule = format!("=anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] exists and certificate leaf[subject.OU] = \"{team}\"");
    // not the whole of `--strict`: it also refuses Finder's own notes on the files, which Epic's program carries
    run("/usr/bin/codesign", &["--verify".as_ref(), "--deep".as_ref(), "--strict=symlinks".as_ref(), "-R".as_ref(), rule.as_ref(), app.as_ref()])
        .and_then(|()| run("/usr/sbin/spctl", &["--assess".as_ref(), "--type".as_ref(), "execute".as_ref(), app.as_ref()]))
        .map_err(|e| PlatformError::Invalid(format!("signature: {e}")))
}

impl VendorSetups for MacSetups {
    fn check(&self, file: &Path, signer: Signer) -> Result<Box<dyn Setup>> {
        let Signer::Team(team) = signer else { return Err(PlatformError::Invalid("no team to check".into())) };
        // before it is attached: everything copied out of a marked image is marked too
        mark(file)?;
        let at = file.with_file_name(MOUNT);
        std::fs::create_dir_all(&at)?;
        run(
            "/usr/bin/hdiutil",
            &["attach".as_ref(), "-readonly".as_ref(), "-nobrowse".as_ref(), "-quiet".as_ref(), "-mountpoint".as_ref(), at.as_ref(), file.as_ref()],
        )?;
        let image = Image { at };
        signed(&only_app(&image.at)?, team)?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-image-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_download_is_marked_like_a_browsers() {
        let d = folder("mark");
        let f = d.join("x.dmg");
        std::fs::write(&f, b"x").unwrap();
        mark(&f).unwrap();
        assert!(mark(&d.join("none.dmg")).is_err());
        // one that cannot be marked is not even attached, and that is no word about its signature
        let e = MacSetups.check(&d.join("none.dmg"), Signer::Team("MXGJJ98X76")).err().unwrap();
        assert!(!matches!(e, PlatformError::Invalid(_)) && !d.join(MOUNT).exists(), "{e}");
        std::fs::remove_dir_all(d).unwrap();
    }

    /// The top of Steam's and Epic's images as they were on 24 December 2026, and what may not lie there.
    #[test]
    fn one_program_and_nothing_else_that_runs() {
        let d = folder("top");
        assert!(only_app(&d).is_err(), "no program");
        std::fs::create_dir_all(d.join("Steam.app")).unwrap();
        std::fs::create_dir_all(d.join(".background")).unwrap();
        std::fs::write(d.join(".DS_Store"), b"x").unwrap();
        std::fs::write(d.join("Applications"), b"alias").unwrap();
        assert_eq!(only_app(&d).unwrap(), d.join("Steam.app"));
        std::fs::remove_file(d.join("Applications")).unwrap();
        symlink("/Applications", d.join("Applications")).unwrap();
        assert!(only_app(&d).is_ok());
        for bad in ["Install.pkg", "Read me.COMMAND", ".x.sh"] {
            std::fs::write(d.join(bad), b"x").unwrap();
            assert!(only_app(&d).is_err(), "{bad}");
            std::fs::remove_file(d.join(bad)).unwrap();
        }
        std::fs::create_dir(d.join("Second.App")).unwrap();
        assert!(only_app(&d).is_err());
        std::fs::remove_dir(d.join("Second.App")).unwrap();
        symlink(".background/other", d.join("Start here")).unwrap();
        assert!(only_app(&d).is_err(), "a link to something hidden");
        std::fs::remove_file(d.join("Start here")).unwrap();
        std::fs::write(d.join("run"), b"x").unwrap();
        assert!(only_app(&d).is_ok(), "a plain file");
        std::fs::set_permissions(d.join("run"), std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(only_app(&d).is_err());
        std::fs::remove_dir_all(d).unwrap();
    }
}
