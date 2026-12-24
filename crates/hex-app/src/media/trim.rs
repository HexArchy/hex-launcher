//! "Trim": a piece of a clip as a new file beside it. The original is only read (hex-store's `mp4cut` copies the piece, nothing is encoded
//! again); the new file never takes a name that is in use, and appears only when it is complete.

use super::{err, known, scan, CmdResult, Media};
use hex_store::mp4cut::{Clip, CutError};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::PoisonError;
use tauri::{AppHandle, Manager};

/// Shorter clips have nothing to cut away.
const LONG_ENOUGH: f64 = 2.0;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrimInfo {
    secs: f64,
    /// Where a piece can begin, in seconds.
    starts: Vec<f64>,
}

fn can_be(name: &str) -> bool {
    Path::new(name).extension().and_then(|e| e.to_str()).is_some_and(|e| ["mp4", "m4v", "mov"].iter().any(|k| e.eq_ignore_ascii_case(k)))
}

/// What the page for trimming needs; None: this one cannot be cut, so it is not offered.
#[tauri::command(async)]
pub fn media_trim_info(app: AppHandle, path: String) -> CmdResult<Option<TrimInfo>> {
    let real = known(&app, &path)?;
    if !can_be(&path) {
        return Ok(None);
    }
    Ok(match Clip::open(&real) {
        Ok(c) => Some(TrimInfo { secs: c.secs(), starts: c.starts() }).filter(|t| t.secs >= LONG_ENOUGH && !t.starts.is_empty()),
        Err(e) => {
            crate::diag::step(&format!("trim is not offered: {e}"));
            None
        }
    })
}

#[derive(Serialize)]
pub struct NewClip {
    name: String,
    at: i64,
    size: u64,
}

/// Saves the piece. Errors the page has words for: `full`, `folder`.
#[tauri::command(async)]
pub fn media_trim(app: AppHandle, path: String, from: f64, to: f64) -> CmdResult<NewClip> {
    let real = known(&app, &path)?;
    if !can_be(&path) {
        return Err("kind".into());
    }
    let new = save(&real, from, to).map_err(|e| match e {
        CutError::Io(e) if e.kind() == std::io::ErrorKind::StorageFull => "full".to_string(),
        CutError::Io(e) if matches!(e.kind(), std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem) => "folder".to_string(),
        e => err(e),
    })?;
    let name = new.file_name().and_then(|n| n.to_str()).ok_or("name")?.to_string();
    let size = std::fs::metadata(&new).map_err(err)?.len();
    let at = app.state::<Media>().add_beside(Path::new(&path), &name, size).ok_or("gone")?;
    Ok(NewClip { name, at, size })
}

/// Takes the half-written file away on every way out.
struct Half(PathBuf);
impl Drop for Half {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn save(real: &Path, from: f64, to: f64) -> Result<PathBuf, CutError> {
    let mut clip = Clip::open(real)?;
    let (Some(dir), Some(name)) = (real.parent(), real.file_name().and_then(|n| n.to_str())) else { return Err(CutError::Kind("no name")) };
    // no other program and no scan takes this for a clip
    let half = dir.join(format!(".hex-clip-{}.tmp", std::process::id()));
    let _ = std::fs::remove_file(&half);
    let mut f = std::fs::File::create_new(&half)?;
    let half = Half(half);
    clip.save(from, to, &mut f)?;
    // the time of the original: the clip stays beside it, and with the game that was played then
    if let Ok(t) = std::fs::metadata(real).and_then(|m| m.modified()) {
        f.set_modified(t)?;
    }
    f.sync_all()?;
    drop(f);
    let ext = Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or("mp4");
    let stem = scan::uncut(scan::stem(name));
    for n in 1..1000 {
        let to = dir.join(if n == 1 { format!("{stem}{}.{ext}", scan::CUT) } else { format!("{stem}{} {n}.{ext}", scan::CUT) });
        // the name is taken with an empty file first: nobody else's is ever written over
        match std::fs::File::create_new(&to) {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
        return match std::fs::rename(&half.0, &to) {
            Ok(()) => Ok(to),
            Err(e) => {
                let _ = std::fs::remove_file(&to);
                Err(e.into())
            }
        };
    }
    Err(CutError::Kind("no free name"))
}

impl Media {
    /// Puts a file that was just made into the index, before the one it came from. Its time, or None when that one is gone.
    fn add_beside(&self, of: &Path, name: &str, size: u64) -> Option<i64> {
        // a walk that is under way may have passed this folder already: its result comes first
        let _one = self.walk.lock().unwrap_or_else(PoisonError::into_inner);
        let mut gone = self.gone.lock().unwrap_or_else(PoisonError::into_inner);
        let l = self.loaded();
        let i = *l.by_path.get(of)?;
        let mut ix = l.ix.clone();
        let (dir, at) = (ix.entries[i].dir, ix.entries[i].at);
        let path = ix.dirs[dir].path.join(name);
        gone.remove(&path);
        if !l.by_path.contains_key(&path) {
            ix.entries.insert(i, scan::Entry { dir, name: name.to_string(), at, size });
            self.save_index(&ix);
            self.store(ix);
        }
        Some(at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::scan::{Kind, Root};

    const CLIP: &[u8] = include_bytes!("../../../hex-store/tests/data/clip.mp4");

    #[test]
    fn a_new_clip_beside_the_original_and_nothing_written_over() {
        let d = std::env::temp_dir().join(format!("hex-media-trim-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("rec")).unwrap();
        let of = d.join("rec").join("2024-05-01 21-04-11.mp4");
        std::fs::write(&of, CLIP).unwrap();
        let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_714_597_451);
        std::fs::File::options().write(true).open(&of).unwrap().set_modified(old).unwrap();
        let taken = d.join("rec").join("2024-05-01 21-04-11 - clip.mp4");
        std::fs::write(&taken, b"mine").unwrap();

        let two = save(&of, 1.0, 3.0).unwrap();
        assert_eq!(two.file_name().unwrap(), "2024-05-01 21-04-11 - clip 2.mp4");
        assert_eq!((std::fs::read(&of).unwrap(), std::fs::read(&taken).unwrap()), (CLIP.to_vec(), b"mine".to_vec()));
        assert_eq!(std::fs::metadata(&two).unwrap().modified().unwrap(), old);
        assert_eq!(save(&two, 0.0, 1.0).unwrap().file_name().unwrap(), "2024-05-01 21-04-11 - clip 3.mp4", "a piece of a piece");
        assert!(save(&of, 1.0, 1.1).is_err() && save(&taken, 0.0, 1.0).is_err());
        assert_eq!(std::fs::read_dir(d.join("rec")).unwrap().count(), 4, "nothing half-written stays");

        // OBS files are taken by their name: the new one too, and it is there before the next walk
        let m = Media::at(d.clone());
        let all = |ix: &scan::Index| ix.entries.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
        let roots = vec![Root { kind: Kind::Obs, path: d.join("rec") }];
        let walked = scan::collect(roots, &|t| t == 1_714_597_451, &|| {});
        assert_eq!(all(&walked).len(), 3, "{:?}", all(&walked));
        let mut before = walked.clone();
        before.entries.retain(|e| !e.name.contains("clip"));
        m.store(before);
        assert_eq!(m.add_beside(&of, "2024-05-01 21-04-11 - clip 2.mp4", 5), Some(1_714_597_451));
        // a walk from before a file was deleted does not bring it back
        m.drop_entry(&two);
        assert!(!m.settle(m.loaded().ix.clone()) && m.settle(walked.clone()));
        assert!(!all(&m.loaded().ix).contains(&"2024-05-01 21-04-11 - clip 2.mp4".to_string()));
        let mut before = walked;
        before.entries.retain(|e| !e.name.contains("clip"));
        m.store(before);
        assert_eq!(m.add_beside(&of, "2024-05-01 21-04-11 - clip 2.mp4", 5), Some(1_714_597_451));
        assert_eq!(m.add_beside(&d.join("none.mp4"), "x.mp4", 5), None);
        assert_eq!(all(&m.loaded().ix), ["2024-05-01 21-04-11 - clip 2.mp4", "2024-05-01 21-04-11.mp4"]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
