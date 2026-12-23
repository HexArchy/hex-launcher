//! Copy a game folder to another drive. The copy is made under a temporary name next to its final place, so a half copy is never
//! taken for a game. The original is only read here, and deleted last by [`delete_tree`].

use hex_core::DownloadIssue;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const SUFFIX: &str = ".hex-moving";
const CHUNK: usize = 1 << 20;

#[derive(Debug, Clone, PartialEq)]
pub struct Listed {
    pub rel: PathBuf,
    pub len: u64,
    pub modified: Option<SystemTime>,
    /// Unix: this is a symbolic link with that target. It is made again, never followed.
    pub link: Option<PathBuf>,
}

/// Would this link mean the same after the folder moved? Native Linux games (`libx.so -> libx.so.1`) and Wine prefixes (`z: -> /`)
/// are full of them. Relative ones have to stay inside the folder, absolute ones have to point outside it.
#[cfg(unix)]
fn portable_link(root: &Path, rel: &Path, target: &Path) -> bool {
    use std::path::Component;
    if target.is_absolute() {
        return !target.starts_with(root);
    }
    let mut depth = rel.components().count() as i64 - 1;
    target.components().all(|c| {
        match c {
            Component::ParentDir => depth -= 1,
            Component::Normal(_) => depth += 1,
            _ => {}
        }
        depth >= 0
    })
}

#[cfg(unix)]
fn read_link(root: &Path, rel: &Path) -> io::Result<PathBuf> {
    let t = fs::read_link(root.join(rel))?;
    if portable_link(root, rel, &t) {
        Ok(t)
    } else {
        Err(io::Error::other("a link that would break"))
    }
}
#[cfg(not(unix))]
fn read_link(_: &Path, _: &Path) -> io::Result<PathBuf> {
    Err(io::Error::other("link inside the folder"))
}

#[cfg(unix)]
fn make_link(target: &Path, at: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, at)
}
#[cfg(not(unix))]
fn make_link(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::Error::other("link inside the folder"))
}

/// Every file under `root`. A link or junction is an error on Windows: following it could copy or delete something that is not the
/// game. On Unix links are listed as links (see `portable_link`).
pub fn list(root: &Path) -> io::Result<Vec<Listed>> {
    if fs::symlink_metadata(root)?.file_type().is_symlink() {
        return Err(io::Error::other("the folder is a link"));
    }
    let (mut out, mut todo) = (Vec::new(), vec![PathBuf::new()]);
    while let Some(rel) = todo.pop() {
        for e in fs::read_dir(root.join(&rel))? {
            let e = e?;
            let (t, r) = (e.file_type()?, rel.join(e.file_name()));
            if t.is_symlink() {
                let link = Some(read_link(root, &r)?);
                out.push(Listed { rel: r, len: 0, modified: None, link });
            } else if t.is_dir() {
                todo.push(r);
            } else {
                let m = e.metadata()?;
                out.push(Listed { rel: r, len: m.len(), modified: m.modified().ok(), link: None });
            }
        }
    }
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    Ok(out)
}

pub fn total(files: &[Listed]) -> u64 {
    files.iter().map(|f| f.len).sum()
}

/// The name the copy has until everything is switched over.
pub fn temp_name(to: &Path) -> PathBuf {
    let mut n = to.file_name().unwrap_or_default().to_os_string();
    n.push(SUFFIX);
    to.with_file_name(n)
}

fn empty_or_missing(p: &Path) -> bool {
    match fs::read_dir(p) {
        Ok(mut d) => d.next().is_none(),
        Err(e) => e.kind() == io::ErrorKind::NotFound,
    }
}

/// Copies `files` of `from` to the temporary name of `to`. `progress` gets the bytes of each step and answers whether to go on.
/// `Ok(false)`: stopped by the user. On anything but `Ok(true)` the partial copy is removed.
pub fn copy(from: &Path, to: &Path, files: &[Listed], progress: &mut dyn FnMut(u64) -> bool) -> Result<bool, DownloadIssue> {
    if !empty_or_missing(to) {
        return Err(DownloadIssue::FolderTaken);
    }
    let tmp = temp_name(to);
    // a leftover of an earlier try: only Hex uses this name
    delete_tree(&tmp).map_err(|_| DownloadIssue::MoveFailed)?;
    let r = copy_files(from, &tmp, files, progress);
    if !matches!(r, Ok(true)) {
        let _ = delete_tree(&tmp);
    }
    r.map_err(|e| if e.kind() == io::ErrorKind::StorageFull { DownloadIssue::NoSpace } else { DownloadIssue::MoveFailed })
}

fn copy_files(from: &Path, tmp: &Path, files: &[Listed], progress: &mut dyn FnMut(u64) -> bool) -> io::Result<bool> {
    fs::create_dir_all(tmp)?;
    let mut buf = vec![0u8; CHUNK];
    for f in files {
        let dst = tmp.join(&f.rel);
        if let Some(d) = dst.parent() {
            fs::create_dir_all(d)?;
        }
        if let Some(t) = &f.link {
            make_link(t, &dst)?;
            if !progress(0) {
                return Ok(false);
            }
            continue;
        }
        let (mut r, mut w) = (fs::File::open(from.join(&f.rel))?, fs::File::create(&dst)?);
        let mut n = 0u64;
        loop {
            let k = r.read(&mut buf)?;
            if k == 0 {
                break;
            }
            w.write_all(&buf[..k])?;
            n += k as u64;
            if !progress(k as u64) {
                return Ok(false);
            }
        }
        if n != f.len {
            return Err(io::Error::other("the file changed while it was copied"));
        }
        // Steam compares times when it verifies; harmless when a file system refuses
        if let Some(t) = f.modified {
            let _ = w.set_modified(t);
        }
        // without its "may be executed" bit a native Linux game does not start; exFAT and NTFS have none to keep
        #[cfg(unix)]
        if let Ok(m) = r.metadata() {
            let _ = w.set_permissions(m.permissions());
        }
        w.sync_data()?;
    }
    Ok(true)
}

/// The original is still what was listed and the copy has every file in full size.
pub fn complete(from: &Path, to: &Path, files: &[Listed]) -> bool {
    let same = |a: &[Listed], b: &[Listed]| a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.rel == y.rel && x.len == y.len && x.link == y.link);
    list(from).is_ok_and(|now| now == files) && list(&temp_name(to)).is_ok_and(|c| same(&c, files))
}

/// Gives the copy its real name.
pub fn settle(to: &Path) -> io::Result<()> {
    if to.is_dir() {
        fs::remove_dir(to)?; // only an empty one goes
    }
    fs::rename(temp_name(to), to)
}

/// Deletes a folder made of plain files and folders; refuses when a link is inside (Windows), removes the link itself (Unix). Missing is fine.
pub fn delete_tree(p: &Path) -> io::Result<()> {
    #[cfg(unix)]
    let looked = fs::symlink_metadata(p).and_then(|m| if m.is_dir() { Ok(()) } else { Err(io::Error::other("not a folder")) });
    #[cfg(not(unix))]
    let looked = list(p).map(drop);
    match looked {
        Ok(()) => fs::remove_dir_all(p),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Undo: removes Hex's copy. With `settled` the copy may already have its real name; it only goes when the original is still there.
pub fn discard_copy(from: &Path, to: &Path, settled: bool) -> io::Result<()> {
    delete_tree(&temp_name(to))?;
    if settled && to.is_dir() && !empty_or_missing(from) {
        delete_tree(to)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::Dir;

    fn game(d: &Dir) -> (PathBuf, PathBuf) {
        d.put("a/G/game.exe", "exe");
        d.put("a/G/data/1.pak", "0123456789");
        std::fs::create_dir_all(d.0.join("b")).unwrap();
        (d.0.join("a/G"), d.0.join("b/G"))
    }

    #[test]
    fn copies_checks_and_settles() {
        let d = Dir::new("rel");
        let (from, to) = game(&d);
        let files = list(&from).unwrap();
        assert_eq!((files.len(), total(&files)), (2, 13));
        let mut n = 0;
        assert_eq!(
            copy(&from, &to, &files, &mut |k| {
                n += k;
                true
            }),
            Ok(true)
        );
        assert_eq!(n, 13);
        assert!(complete(&from, &to, &files) && !to.exists());
        settle(&to).unwrap();
        delete_tree(&from).unwrap();
        assert_eq!(std::fs::read_to_string(to.join("data/1.pak")).unwrap(), "0123456789");
    }

    #[test]
    fn stopping_leaves_the_original_and_no_copy() {
        let d = Dir::new("rel");
        let (from, to) = game(&d);
        let files = list(&from).unwrap();
        assert_eq!(copy(&from, &to, &files, &mut |_| false), Ok(false));
        assert!(!temp_name(&to).exists() && !to.exists() && list(&from).unwrap() == files);
    }

    #[test]
    fn failure_halfway_leaves_the_original_and_no_copy() {
        let d = Dir::new("rel");
        let (from, to) = game(&d);
        let mut files = list(&from).unwrap();
        files.push(Listed { rel: "zz-missing".into(), len: 1, modified: None, link: None });
        assert_eq!(copy(&from, &to, &files, &mut |_| true), Err(DownloadIssue::MoveFailed));
        assert!(!temp_name(&to).exists() && from.join("game.exe").exists());
    }

    #[test]
    fn a_taken_folder_and_a_changed_original_are_noticed() {
        let d = Dir::new("rel");
        let (from, to) = game(&d);
        let files = list(&from).unwrap();
        copy(&from, &to, &files, &mut |_| true).unwrap();
        d.put("a/G/new.save", "x");
        assert!(!complete(&from, &to, &files));
        d.put("b/G/other", "x");
        assert_eq!(copy(&from, &to, &files, &mut |_| true), Err(DownloadIssue::FolderTaken));
        assert!(d.0.join("b/G/other").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_unix_game_keeps_its_links_and_stays_executable() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let d = Dir::new("rel");
        let (from, to) = game(&d);
        d.put("elsewhere/precious", "x");
        let outside = d.0.join("elsewhere");
        std::fs::set_permissions(from.join("game.exe"), std::fs::Permissions::from_mode(0o755)).unwrap();
        symlink("1.pak", from.join("data/latest.pak")).unwrap();
        symlink("../game.exe", from.join("data/run")).unwrap();
        symlink(&outside, from.join("data/z:")).unwrap();
        let files = list(&from).unwrap();
        assert_eq!((files.len(), total(&files)), (5, 13), "a link is not followed");
        copy(&from, &to, &files, &mut |_| true).unwrap();
        assert!(complete(&from, &to, &files));
        settle(&to).unwrap();
        delete_tree(&from).unwrap();
        assert_eq!(std::fs::metadata(to.join("game.exe")).unwrap().permissions().mode() & 0o777, 0o755);
        assert_eq!(std::fs::read_link(to.join("data/latest.pak")).unwrap(), Path::new("1.pak"));
        assert_eq!(std::fs::read_to_string(to.join("data/run")).unwrap(), "exe");
        assert!(outside.join("precious").exists() && !from.exists(), "the link went, not what it points to");
        symlink("../../other", to.join("data/out")).unwrap();
        assert!(list(&to).is_err(), "would point somewhere else after a move");
        std::fs::remove_file(to.join("data/out")).unwrap();
        symlink(to.join("game.exe"), to.join("data/self")).unwrap();
        assert!(list(&to).is_err(), "would point at the old place");
    }

    /// The shape of a Mac app: a framework with version links and a program that must stay executable.
    #[cfg(unix)]
    #[test]
    fn links_inside_and_the_executable_bit_survive() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let d = Dir::new("rel");
        let (from, to) = game(&d);
        d.put("a/G/G.app/Contents/Frameworks/F.framework/Versions/A/F", "lib");
        d.put("a/G/G.app/Contents/MacOS/G", "run");
        std::fs::set_permissions(from.join("G.app/Contents/MacOS/G"), std::fs::Permissions::from_mode(0o755)).unwrap();
        let fw = from.join("G.app/Contents/Frameworks/F.framework");
        symlink("A", fw.join("Versions/Current")).unwrap();
        symlink("Versions/Current/F", fw.join("F")).unwrap();
        let files = list(&from).unwrap();
        assert_eq!(copy(&from, &to, &files, &mut |_| true), Ok(true));
        assert!(complete(&from, &to, &files));
        settle(&to).unwrap();
        delete_tree(&from).unwrap();
        let fw = to.join("G.app/Contents/Frameworks/F.framework");
        assert_eq!(std::fs::read_link(fw.join("Versions/Current")).unwrap(), Path::new("A"));
        assert_eq!(std::fs::read_to_string(fw.join("F")).unwrap(), "lib");
        assert_eq!(std::fs::metadata(to.join("G.app/Contents/MacOS/G")).unwrap().permissions().mode() & 0o777, 0o755);
    }

    #[cfg(unix)]
    #[test]
    fn a_relative_link_that_leaves_the_folder_is_refused() {
        let d = Dir::new("rel");
        let (from, _) = game(&d);
        d.put("a/mine/save", "x");
        for target in ["../mine", "data/../../mine"] {
            std::os::unix::fs::symlink(target, from.join("out")).unwrap();
            assert!(list(&from).is_err(), "{target}");
            std::fs::remove_file(from.join("out")).unwrap();
        }
        assert!(d.0.join("a/mine/save").exists() && from.join("game.exe").exists());
    }

    #[test]
    fn undo_never_removes_the_last_copy() {
        let d = Dir::new("rel");
        let (from, to) = game(&d);
        std::fs::rename(&from, &to).unwrap();
        discard_copy(&from, &to, true).unwrap();
        assert!(to.join("game.exe").exists());
    }
}
