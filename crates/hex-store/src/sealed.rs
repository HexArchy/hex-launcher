//! Files that travel between PCs (backups, sync): one JSON object that ends with a SHA-256 of everything before it, so a file
//! that was cut short, half copied or damaged is recognised and never applied.

use crate::StoreError;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::Path;

pub const MAX_BYTES: u64 = 64 * 1024 * 1024;
const MARK: &str = ",\"sha256\":\"";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadFile {
    TooBig,
    /// Not JSON, cut short, or the checksum does not match.
    Damaged,
    /// Readable JSON, but not one of our files.
    NotOurs,
    /// Needs a newer Hex Launcher.
    Newer,
    /// Not there, locked, or the drive does not answer.
    Unreadable,
}

impl BadFile {
    pub fn code(self) -> &'static str {
        match self {
            BadFile::TooBig => "tooBig",
            BadFile::Damaged => "damaged",
            BadFile::NotOurs => "notOurs",
            BadFile::Newer => "newer",
            BadFile::Unreadable => "unreadable",
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

pub fn seal(mut o: Map<String, Value>) -> Result<Vec<u8>, StoreError> {
    o.remove("sha256");
    o.entry("app").or_insert_with(|| "hex-launcher".into());
    let mut out = serde_json::to_string(&o)?;
    out.pop(); // the closing brace
    let sum = hex(out.as_bytes());
    out.push_str(MARK);
    out.push_str(&sum);
    out.push_str("\"}");
    Ok(out.into_bytes())
}

/// Parses and checks. A file without a checksum (older versions wrote none) is returned with `false`.
pub fn unseal(bytes: &[u8]) -> Result<(Map<String, Value>, bool), BadFile> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(BadFile::TooBig);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| BadFile::Damaged)?.trim_start_matches('\u{feff}').trim();
    let v: Value = serde_json::from_str(text).map_err(|_| BadFile::Damaged)?;
    let Value::Object(mut o) = v else { return Err(BadFile::NotOurs) };
    let Some(sum) = o.remove("sha256") else { return Ok((o, false)) };
    let body = text.rfind(MARK).map(|i| &text[..i]).ok_or(BadFile::Damaged)?;
    if sum.as_str() != Some(hex(body.as_bytes()).as_str()) {
        return Err(BadFile::Damaged);
    }
    Ok((o, true))
}

/// Reads a file with a size limit that also holds when the file grows meanwhile.
pub fn read_limited(path: &Path) -> Result<Vec<u8>, BadFile> {
    // asked before opening: opening a pipe would wait for ever
    if !std::fs::metadata(path).is_ok_and(|m| m.is_file()) {
        return Err(BadFile::Unreadable);
    }
    let f = std::fs::File::open(path).map_err(|_| BadFile::Unreadable)?;
    if !f.metadata().is_ok_and(|m| m.is_file()) {
        return Err(BadFile::Unreadable);
    }
    let mut out = Vec::new();
    f.take(MAX_BYTES + 1).read_to_end(&mut out).map_err(|_| BadFile::Unreadable)?;
    if out.len() as u64 > MAX_BYTES {
        return Err(BadFile::TooBig);
    }
    Ok(out)
}

/// Temp file beside the target, fsync, rename. Unlike `persist::write_json_atomic` it leaves no `.bak` (the folder may be synced
/// or shared) and never creates the folder.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let r = (|| {
        // never through a link that somebody else left under this name in a shared folder
        let _ = std::fs::remove_file(&tmp);
        let mut f = std::fs::File::create_new(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        let mut tries = 0;
        loop {
            match std::fs::rename(&tmp, path) {
                // a sync client or an antivirus may hold the old file for a moment
                Err(_) if tries < 4 => {
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(50 * tries));
                }
                r => return r,
            }
        }
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_link_left_in_the_folder_is_not_written_through() {
        let d = std::env::temp_dir().join(format!("hex-sealed-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let (mine, to) = (d.join("mine.txt"), d.join("a.json"));
        std::fs::write(&mine, "mine").unwrap();
        std::fs::hard_link(&mine, to.with_extension(format!("{}.tmp", std::process::id()))).unwrap();
        write_atomic(&to, b"new").unwrap();
        assert_eq!((std::fs::read(&mine).unwrap(), std::fs::read(&to).unwrap()), (b"mine".to_vec(), b"new".to_vec()));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn seals_and_finds_every_kind_of_damage() {
        let o = json!({ "a": 1, "note": "x\",\"sha256\":\"fake", "f": 0.1 }).as_object().cloned().unwrap();
        let b = seal(o.clone()).unwrap();
        let (back, sealed) = unseal(&b).unwrap();
        assert!(sealed);
        assert_eq!((back["a"].clone(), back["note"].clone(), back["app"].clone()), (json!(1), o["note"].clone(), json!("hex-launcher")));
        for n in 0..b.len() {
            assert!(unseal(&b[..n]).is_err(), "cut at {n}");
        }
        let mut zeros = b.clone();
        let half = zeros.len() / 2;
        zeros[half..].fill(0);
        assert_eq!(unseal(&zeros).unwrap_err(), BadFile::Damaged);
        let changed = String::from_utf8(b).unwrap().replace("\"a\":1", "\"a\":2");
        assert_eq!(unseal(changed.as_bytes()).unwrap_err(), BadFile::Damaged);
        assert!(!unseal(br#"{"app":"hex-launcher"}"#).unwrap().1, "old files carry no checksum");
        assert_eq!(unseal(b"[1]").unwrap_err(), BadFile::NotOurs);
    }
}
