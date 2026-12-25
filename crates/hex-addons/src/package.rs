//! Reading an addon package (a folder, or a `.hexaddon` zip) into memory with every check done BEFORE anything touches the disk:
//! safe paths, size limits, no native code, a valid manifest, the entry script present. Then installing it into `<addons>/<id>/`.

use crate::manifest::{ext_of, safe_rel_path, Manifest, MANIFEST_FILE};
use crate::sign::{self, Signer};
use std::io::Read;
use std::path::Path;

pub const MAX_FILES: usize = 200;
/// Folders inside each other.
const MAX_DEPTH: usize = 6;
pub const MAX_TOTAL: u64 = 8 * 1024 * 1024;
pub const MAX_FILE: u64 = 2 * 1024 * 1024;
pub const MAX_ENTRY: usize = 512 * 1024;
/// Data and scripts only. Anything else (exe, dll, wasm, bat, ps1, lnk, svg ...) refuses the package: addons carry no native code.
pub const ALLOWED_EXTS: [&str; 9] = ["js", "json", "png", "jpg", "jpeg", "webp", "gif", "txt", "md"];

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PackageError {
    #[error("manifest: {0}")]
    Manifest(String),
    #[error("not a hexaddon package: {0}")]
    Format(String),
    #[error("unsafe path in the package: {0}")]
    Path(String),
    #[error("file type not allowed in an addon: {0}")]
    FileType(String),
    #[error("the package is too large")]
    TooLarge,
    #[error("the author's signature is not valid: {0}")]
    Signature(String),
    #[error("{0}")]
    Io(String),
}

#[derive(Debug, Clone)]
pub struct Package {
    pub manifest: Manifest,
    /// `(relative path with /, bytes)`; dotfiles are skipped.
    pub files: Vec<(String, Vec<u8>)>,
    /// Who signed it, checked. `None`: not signed.
    pub signer: Option<Signer>,
}

/// Programs and archives whatever they are called: Windows, Linux, macOS (both byte orders, 32 and 64 bit, universal), WebAssembly, zip.
fn looks_native(b: &[u8]) -> bool {
    const HEADS: [&[u8]; 10] = [
        b"MZ",
        b"\x7fELF",
        b"\xcf\xfa\xed\xfe",
        b"\xce\xfa\xed\xfe",
        b"\xfe\xed\xfa\xcf",
        b"\xfe\xed\xfa\xce",
        b"\xca\xfe\xba\xbe",
        b"\xca\xfe\xba\xbf",
        b"\0asm",
        b"PK\x03\x04",
    ];
    HEADS.iter().any(|h| b.starts_with(h))
}

/// Checks a set of files and builds the package.
pub fn from_files(mut files: Vec<(String, Vec<u8>)>) -> Result<Package, PackageError> {
    // the signature file is not counted: signing must not push a package over the limit
    if files.iter().filter(|(p, _)| p.rsplit('/').next() != Some(sign::SIGNATURE_FILE)).count() > MAX_FILES {
        return Err(PackageError::TooLarge);
    }
    if files.iter().map(|(_, b)| b.len() as u64).sum::<u64>() > MAX_TOTAL {
        return Err(PackageError::TooLarge);
    }
    // a zip made from a folder keeps the folder as the only top-level entry: strip it
    if !files.iter().any(|(p, _)| p == MANIFEST_FILE) {
        let top: Vec<&str> = files.iter().filter_map(|(p, _)| p.split_once('/').map(|(a, _)| a)).collect();
        if !top.is_empty() && top.len() == files.len() && top.iter().all(|t| *t == top[0]) {
            let prefix = format!("{}/", top[0]);
            for (p, _) in files.iter_mut() {
                *p = p[prefix.len()..].to_string();
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    for (p, b) in &files {
        if !safe_rel_path(p) {
            return Err(PackageError::Path(p.clone()));
        }
        if p.matches('/').count() > MAX_DEPTH {
            return Err(PackageError::TooLarge);
        }
        // Windows and macOS take names that differ only in capitals for one file
        if !seen.insert(p.to_lowercase()) {
            return Err(PackageError::Path(format!("{p} twice")));
        }
        if !ALLOWED_EXTS.contains(&ext_of(p).as_str()) {
            return Err(PackageError::FileType(p.clone()));
        }
        if b.len() as u64 > MAX_FILE {
            return Err(PackageError::TooLarge);
        }
        if looks_native(b) {
            return Err(PackageError::FileType(format!("{p} (binary content)")));
        }
    }
    let raw =
        files.iter().find(|(p, _)| p == MANIFEST_FILE).ok_or_else(|| PackageError::Format(format!("{MANIFEST_FILE} not found at the top of the package")))?;
    let text = std::str::from_utf8(&raw.1).map_err(|_| PackageError::Manifest("not UTF-8".into()))?;
    let manifest = Manifest::parse(text).map_err(|e| PackageError::Manifest(e.to_string()))?;
    let has = |p: &str| files.iter().any(|(q, _)| q == p);
    if let Some(e) = &manifest.entry {
        match files.iter().find(|(q, _)| q == e) {
            None => return Err(PackageError::Format(format!("entry {e} is missing"))),
            Some((_, b)) if b.len() > MAX_ENTRY => return Err(PackageError::TooLarge),
            Some((_, b)) if std::str::from_utf8(b).is_err() => return Err(PackageError::Format("entry is not UTF-8 text".into())),
            _ => {}
        }
    }
    if let Some(i) = &manifest.icon {
        if !has(i) {
            return Err(PackageError::Format(format!("icon {i} is missing")));
        }
    }
    for w in &manifest.contributes.wallpapers {
        if !has(&w.image) {
            return Err(PackageError::Format(format!("wallpaper image {} is missing", w.image)));
        }
    }
    for p in manifest.contributes.locales.values() {
        match files.iter().find(|(q, _)| q == p) {
            None => return Err(PackageError::Format(format!("language file {p} is missing"))),
            Some((_, b)) if b.len() > 64 * 1024 => return Err(PackageError::TooLarge),
            Some((_, b)) if serde_json::from_slice::<std::collections::BTreeMap<String, serde_json::Value>>(b).is_err() => {
                return Err(PackageError::Format(format!("language file {p} must be a JSON object of texts")));
            }
            _ => {}
        }
    }
    let signer = sign::check(&files, &manifest.id, &manifest.version)?;
    Ok(Package { manifest, files, signer })
}

/// A file of an installed package, only when it really lies inside the package's folder (no link leads out of it) and is not too large.
pub(crate) fn file_in(dir: &Path, rel: &str, max: u64) -> Option<std::path::PathBuf> {
    if !safe_rel_path(rel) {
        return None;
    }
    let (base, file) = (std::fs::canonicalize(dir).ok()?, std::fs::canonicalize(dir.join(rel)).ok()?);
    let meta = std::fs::metadata(&file).ok()?;
    (file.starts_with(&base) && meta.is_file() && meta.len() <= max).then_some(file)
}

/// What `hex-addon test` tells an add-on: settings, a made-up web, a made-up library.
pub const TEST_FILE: &str = "hexaddon.test.json";

/// Files an addon's author keeps next to the code (types, sources, tool settings, finished packages). They are left out when a folder is
/// read or packed, and in an archive too: what is installed is read from its folder at the next start, and both must see the same files.
/// Those of a type no addon may have (`.ts`, `.map`...) still refuse an archive.
pub fn is_dev_only(name: &str, dir: bool) -> bool {
    let n = name.to_ascii_lowercase();
    if dir {
        return n == "node_modules";
    }
    ["package.json", "package-lock.json", "jsconfig.json", "tsconfig.json", "hexaddon.schema.json", TEST_FILE, sign::HANDOVER_FILE].contains(&n.as_str())
        || [".ts", ".map", ".hexaddon", ".sha256"].iter().any(|x| n.ends_with(x))
}

/// What `folder_files` would pass over, for a path in an archive (names with a dot in front are dealt with before).
fn passed_over(path: &str) -> bool {
    let mut parts = path.rsplit('/');
    let file = parts.next().unwrap_or_default();
    ALLOWED_EXTS.contains(&ext_of(file).as_str()) && (is_dev_only(file, false) || parts.any(|dir| is_dev_only(dir, true)))
}

/// The archive of a checked package.
pub fn write_zip(pkg: &Package) -> Result<Vec<u8>, PackageError> {
    use std::io::Write;
    let io = |e: std::io::Error| PackageError::Io(e.to_string());
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in &pkg.files {
        w.start_file(name.as_str(), zip::write::SimpleFileOptions::default()).map_err(|e| PackageError::Io(e.to_string()))?;
        w.write_all(bytes).map_err(io)?;
    }
    Ok(w.finish().map_err(|e| PackageError::Io(e.to_string()))?.into_inner())
}

/// A package folder (symbolic links are refused, depth and size are limited).
pub fn read_folder(dir: &Path) -> Result<Package, PackageError> {
    from_files(folder_files(dir)?)
}

/// The folder an author works in. A signature left there (an unpacked package) says nothing about files that are being changed.
pub fn read_source(dir: &Path) -> Result<Package, PackageError> {
    let mut files = folder_files(dir)?;
    files.retain(|(p, _)| p != sign::SIGNATURE_FILE);
    from_files(files)
}

fn folder_files(dir: &Path) -> Result<Vec<(String, Vec<u8>)>, PackageError> {
    fn walk(base: &Path, dir: &Path, depth: usize, out: &mut Vec<(String, Vec<u8>)>, total: &mut u64) -> Result<(), PackageError> {
        if depth > MAX_DEPTH {
            return Err(PackageError::TooLarge);
        }
        let rd = std::fs::read_dir(dir).map_err(|e| PackageError::Io(e.to_string()))?;
        for e in rd {
            let e = e.map_err(|e| PackageError::Io(e.to_string()))?;
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let meta = std::fs::symlink_metadata(e.path()).map_err(|e| PackageError::Io(e.to_string()))?;
            if is_dev_only(&name, meta.is_dir()) {
                continue;
            }
            if meta.file_type().is_symlink() {
                return Err(PackageError::Path(format!("{name} is a link")));
            }
            if meta.is_dir() {
                walk(base, &e.path(), depth + 1, out, total)?;
            } else if meta.is_file() {
                *total += meta.len();
                if out.len() > MAX_FILES || *total > MAX_TOTAL || meta.len() > MAX_FILE {
                    return Err(PackageError::TooLarge);
                }
                let rel = e.path().strip_prefix(base).map(|p| p.to_string_lossy().replace('\\', "/")).map_err(|_| PackageError::Path(name.clone()))?;
                out.push((rel, std::fs::read(e.path()).map_err(|e| PackageError::Io(e.to_string()))?));
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    walk(dir, dir, 0, &mut files, &mut 0)?;
    Ok(files)
}

/// A `.hexaddon` archive from memory.
pub fn read_zip(bytes: &[u8]) -> Result<Package, PackageError> {
    if bytes.len() as u64 > MAX_TOTAL * 2 {
        return Err(PackageError::TooLarge);
    }
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| PackageError::Format(e.to_string()))?;
    if zip.len() > MAX_FILES * 2 {
        return Err(PackageError::TooLarge);
    }
    let (mut files, mut total) = (Vec::new(), 0u64);
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| PackageError::Format(e.to_string()))?;
        if f.is_dir() {
            continue;
        }
        let name = f.name().map_err(|e| PackageError::Format(e.to_string()))?.into_owned();
        if let Some(mode) = f.unix_mode() {
            if mode & 0o170000 == 0o120000 {
                return Err(PackageError::Path(format!("{name} is a link")));
            }
        }
        if name.rsplit('/').next().is_some_and(|n| n.starts_with('.')) || name.starts_with("__MACOSX/") {
            continue;
        }
        if !safe_rel_path(&name) {
            return Err(PackageError::Path(name));
        }
        if passed_over(&name) {
            continue;
        }
        if f.size() > MAX_FILE {
            return Err(PackageError::TooLarge);
        }
        let mut buf = Vec::new();
        // the declared size is not trusted: read at most one byte past the limit
        f.by_ref().take(MAX_FILE + 1).read_to_end(&mut buf).map_err(|e| PackageError::Format(e.to_string()))?;
        if buf.len() as u64 > MAX_FILE {
            return Err(PackageError::TooLarge);
        }
        total += buf.len() as u64;
        if total > MAX_TOTAL {
            return Err(PackageError::TooLarge);
        }
        files.push((name, buf));
    }
    from_files(files)
}

/// Writes the package to `<root>/<id>/` (through a scratch folder, replacing an older version in one rename).
pub fn install(root: &Path, pkg: &Package) -> Result<(), PackageError> {
    install_keeping(root, pkg, false)
}

/// Where an update keeps the version before it until the new one has started.
pub(crate) fn previous(root: &Path, id: &str) -> std::path::PathBuf {
    root.join(format!(".prev-{id}"))
}

/// The version before an update comes back in the place of the new one.
pub(crate) fn put_back(root: &Path, id: &str) -> std::io::Result<()> {
    let (prev, dest, bad) = (previous(root, id), root.join(id), root.join(format!(".tmp-{id}")));
    if !prev.is_dir() {
        return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "the version before is gone"));
    }
    let _ = std::fs::remove_dir_all(&bad);
    if dest.exists() {
        std::fs::rename(&dest, &bad)?;
    }
    if let Err(e) = std::fs::rename(&prev, &dest) {
        let _ = std::fs::rename(&bad, &dest);
        return Err(e);
    }
    let _ = std::fs::remove_dir_all(&bad);
    Ok(())
}

/// `keep`: the old version stays as [`previous`].
pub(crate) fn install_keeping(root: &Path, pkg: &Package, keep: bool) -> Result<(), PackageError> {
    let io = |e: std::io::Error| PackageError::Io(e.to_string());
    std::fs::create_dir_all(root).map_err(io)?;
    let tmp = root.join(format!(".tmp-{}", pkg.manifest.id));
    let _ = std::fs::remove_dir_all(&tmp);
    let written = (|| -> std::io::Result<()> {
        for (rel, bytes) in &pkg.files {
            let p = tmp.join(rel);
            if let Some(d) = p.parent() {
                std::fs::create_dir_all(d)?;
            }
            std::fs::write(&p, bytes)?;
        }
        Ok(())
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(io(e));
    }
    let dest = root.join(&pkg.manifest.id);
    // the old version is moved aside, not deleted, until the new one is in place
    let bak = root.join(format!(".old-{}", pkg.manifest.id));
    let _ = std::fs::remove_dir_all(&bak);
    let had_old = dest.exists() && std::fs::rename(&dest, &bak).is_ok();
    if dest.exists() {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(PackageError::Io("the old version is in use".into()));
    }
    if let Err(e) = std::fs::rename(&tmp, &dest) {
        if had_old {
            let _ = std::fs::rename(&bak, &dest);
        }
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(io(e));
    }
    if keep && had_old {
        let prev = previous(root, &pkg.manifest.id);
        let _ = std::fs::remove_dir_all(&prev);
        let _ = std::fs::rename(&bak, &prev);
    }
    let _ = std::fs::remove_dir_all(&bak);
    Ok(())
}

/// Puts back what an update that was cut off between its two renames left behind. Only before anything can be installed (at the start).
pub fn finish_interrupted(root: &Path) {
    let Ok(rd) = std::fs::read_dir(root) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if let Some(id) = name.strip_prefix(".old-").filter(|id| !id.is_empty()) {
            let dest = root.join(id);
            if dest.exists() {
                let _ = std::fs::remove_dir_all(e.path());
            } else {
                let _ = std::fs::rename(e.path(), dest);
            }
        } else if name.starts_with(".tmp-") {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

#[cfg(test)]
pub(crate) mod testkit {
    use std::io::Write;

    pub fn manifest(id: &str, extra: &str) -> String {
        format!(r#"{{ "id": "{id}", "name": "T", "version": "1.0.0", "apiVersion": 1, "author": "t" {extra} }}"#)
    }

    pub fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (n, b) in files {
            w.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(b).unwrap();
        }
        w.finish().unwrap().into_inner()
    }
}

#[cfg(test)]
mod tests {
    use super::testkit::*;
    use super::*;

    fn pkg(files: &[(&str, &[u8])]) -> Result<Package, PackageError> {
        from_files(files.iter().map(|(n, b)| (n.to_string(), b.to_vec())).collect())
    }

    #[test]
    fn a_theme_only_package_needs_no_code() {
        let m = manifest("dev.t.theme", r##", "permissions": ["theme"], "contributes": {"themes": [{"id":"a","name":"A","vars":{"--bg-base":"#101010"}}]}"##);
        assert!(pkg(&[("hexaddon.json", m.as_bytes())]).is_ok());
    }

    #[test]
    fn refuses_native_code_and_odd_files() {
        let m = manifest("dev.t.x", "");
        for bad in ["evil.exe", "a.dll", "a.wasm", "run.bat", "a.ps1", "a.lnk", "a.svg", "a.html", "noext"] {
            assert!(matches!(pkg(&[("hexaddon.json", m.as_bytes()), (bad, b"x")]), Err(PackageError::FileType(_))), "{bad}");
        }
        // a binary renamed to .js / .png / .json
        assert!(matches!(pkg(&[("hexaddon.json", m.as_bytes()), ("a.js", b"MZ\x90\0")]), Err(PackageError::FileType(_))));
        assert!(matches!(pkg(&[("hexaddon.json", m.as_bytes()), ("a.png", b"\x7fELF....")]), Err(PackageError::FileType(_))));
        for head in [&b"PK\x03\x04.."[..], b"\xca\xfe\xba\xbe..", b"\xfe\xed\xfa\xcf.."] {
            assert!(matches!(pkg(&[("hexaddon.json", m.as_bytes()), ("a.json", head)]), Err(PackageError::FileType(_))));
        }
        assert!(matches!(pkg(&[("hexaddon.json", m.as_bytes()), ("Ä.js", b"1"), ("ä.js", b"2")]), Err(PackageError::Path(_))), "one file on Windows and macOS");
    }

    #[test]
    fn refuses_unsafe_paths() {
        let m = manifest("dev.t.x", "");
        for bad in
            ["../x.js", "/x.js", "a/../../x.js", "C:/x.js", "a\\b.js", "con.js", "img/COM1.png", "nul.tar.js", "a?.js", "a /b.js", " a.js", "a\u{202e}b.js"]
        {
            assert!(matches!(pkg(&[("hexaddon.json", m.as_bytes()), (bad, b"x")]), Err(PackageError::Path(_))), "{bad}");
        }
    }

    #[test]
    fn manifest_and_entry_must_exist() {
        assert!(matches!(pkg(&[("main.js", b"1")]), Err(PackageError::Format(_))));
        let m = manifest("dev.t.x", r#", "entry": "main.js""#);
        assert!(matches!(pkg(&[("hexaddon.json", m.as_bytes())]), Err(PackageError::Format(_))));
        assert!(pkg(&[("hexaddon.json", m.as_bytes()), ("main.js", b"1")]).is_ok());
        let m = manifest("dev.t.x", r#", "icon": "i.png""#);
        assert!(matches!(pkg(&[("hexaddon.json", m.as_bytes())]), Err(PackageError::Format(_))));
        assert!(matches!(pkg(&[("hexaddon.json", br#"{"id":"x"}"#)]), Err(PackageError::Manifest(_))));
    }

    #[test]
    fn size_limits() {
        let m = manifest("dev.t.x", "");
        let big = vec![b'a'; (MAX_FILE + 1) as usize];
        assert!(matches!(pkg(&[("hexaddon.json", m.as_bytes()), ("big.txt", &big)]), Err(PackageError::TooLarge)));
        let entry = vec![b'a'; MAX_ENTRY + 1];
        let m2 = manifest("dev.t.x", r#", "entry": "main.js""#);
        assert!(matches!(pkg(&[("hexaddon.json", m2.as_bytes()), ("main.js", &entry)]), Err(PackageError::TooLarge)));
    }

    #[test]
    fn zip_roundtrip_and_top_folder() {
        let m = manifest("dev.t.zip", r#", "entry": "main.js""#);
        let z = zip_of(&[("hexaddon.json", m.as_bytes()), ("main.js", b"hex.on('x', () => 1)")]);
        let p = read_zip(&z).unwrap();
        assert_eq!(p.manifest.id, "dev.t.zip");
        assert_eq!(p.files.len(), 2);
        let z2 = zip_of(&[("my-addon/hexaddon.json", m.as_bytes()), ("my-addon/main.js", b"1")]);
        assert_eq!(read_zip(&z2).unwrap().manifest.id, "dev.t.zip");
        assert!(read_zip(b"not a zip").is_err());
        let evil = zip_of(&[("hexaddon.json", m.as_bytes()), ("../../evil.js", b"1")]);
        assert!(matches!(read_zip(&evil), Err(PackageError::Path(_))));
    }

    #[test]
    fn bundled_examples_are_valid() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/addons");
        let mut n = 0;
        for e in std::fs::read_dir(&base).unwrap().flatten() {
            read_folder(&e.path()).unwrap_or_else(|err| panic!("{:?}: {err}", e.path()));
            n += 1;
        }
        assert!(n >= 2);
    }

    #[test]
    fn install_replaces_and_reads_back() {
        let root = std::env::temp_dir().join(format!("hexaddon-pk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let m = manifest("dev.t.inst", r#", "entry": "main.js""#);
        let p = pkg(&[("hexaddon.json", m.as_bytes()), ("main.js", b"1"), ("img/a.png", b"\x89PNG")]).unwrap();
        install(&root, &p).unwrap();
        install(&root, &p).unwrap();
        let back = read_folder(&root.join("dev.t.inst")).unwrap();
        assert_eq!(back.files.len(), 3);
        assert!(!root.join(".tmp-dev.t.inst").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_update_cut_off_half_way_keeps_the_old_version() {
        let root = std::env::temp_dir().join(format!("hexaddon-cut-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let m = manifest("dev.t.cut", r#", "entry": "main.js""#);
        install(&root, &pkg(&[("hexaddon.json", m.as_bytes()), ("main.js", b"1")]).unwrap()).unwrap();
        // the power went between the two renames
        let (dest, old, tmp) = (root.join("dev.t.cut"), root.join(".old-dev.t.cut"), root.join(".tmp-dev.t.cut"));
        std::fs::rename(&dest, &old).unwrap();
        std::fs::create_dir_all(&tmp).unwrap();
        let host = crate::AddonHost::open(&root);
        assert!(host.info("dev.t.cut").is_some());
        assert!(dest.is_dir() && !old.exists() && !tmp.exists());
        // after the second rename the new version is in place: the old one only takes up room
        std::fs::create_dir_all(&old).unwrap();
        finish_interrupted(&root);
        assert!(dest.is_dir() && !old.exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
