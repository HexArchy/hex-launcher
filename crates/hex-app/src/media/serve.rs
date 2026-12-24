//! The gallery's side of the `heximg:` protocol: pictures, small copies, stills of clips and clips in pieces (HTTP ranges).

use super::{last_look, scan, Media};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use tauri::http::{response::Builder, Response};
use tauri::Manager;

/// Size limit of `media-thumbs` (small pictures and stills).
const THUMBS_MAX: u64 = 200 * 1024 * 1024;
/// A clip goes out in pieces of at most this size, so a 4 GB recording never sits in memory.
const PIECE: u64 = 2 * 1024 * 1024;

/// Prunes on the first new file of a run and on every 64th after it.
pub fn prune_sometimes(dir: &Path) {
    static MADE: AtomicUsize = AtomicUsize::new(0);
    if MADE.fetch_add(1, Ordering::Relaxed).is_multiple_of(64) {
        hex_store::images::prune_thumbs(dir, THUMBS_MAX);
    }
}

/// File name of a clip's still: changes with the clip's path, size and date.
pub fn poster_name(real: &Path) -> Option<String> {
    use std::hash::{Hash, Hasher};
    let m = std::fs::metadata(real).ok()?;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (real, m.len(), m.modified().ok()).hash(&mut h);
    Some(format!("v{:016x}.jpg", h.finish()))
}

/// `bytes=a-b` / `bytes=a-` / `bytes=-n` against a file of `len` bytes: the inclusive piece to send. None = not satisfiable.
fn piece(range: Option<&str>, len: u64) -> Option<(u64, u64)> {
    let last = len.checked_sub(1)?;
    let spec = range.and_then(|r| r.trim().strip_prefix("bytes=")).map_or("0-", |r| r.split(',').next().unwrap_or("0-").trim());
    let (a, b) = spec.split_once('-')?;
    let (a, b) =
        if a.is_empty() { (len.saturating_sub(b.parse().ok()?), last) } else { (a.parse::<u64>().ok()?, if b.is_empty() { last } else { b.parse().ok()? }) };
    let b = b.min(last);
    (a <= b).then(|| (a, b.min(a.saturating_add(PIECE - 1))))
}

fn read_piece(p: &Path, a: u64, b: u64) -> std::io::Result<Vec<u8>> {
    let mut f = std::fs::File::open(p)?;
    f.seek(SeekFrom::Start(a))?;
    let mut out = Vec::with_capacity((b - a + 1) as usize);
    f.take(b - a + 1).read_to_end(&mut out)?;
    Ok(out)
}

/// How wide the picture is that stands in for an HDR one in the viewer: enough for a 4K screen.
const HDR_WIDTH: u32 = 3840;

/// An HDR screenshot as an ordinary JPEG beside the small copies; made once. None: this system cannot read it.
pub fn hdr_copy(real: &Path, w: Option<u32>, dir: &Path) -> Option<std::path::PathBuf> {
    let step = w.map_or(HDR_WIDTH, hex_store::images::thumb_step);
    let file = dir.join(poster_name(real)?.replacen('v', &format!("h{step}-"), 1));
    if file.is_file() {
        return Some(file);
    }
    let hdr = crate::platform::get().hdr_pictures();
    if !hdr.support().is_usable() {
        return None;
    }
    let _slot = crate::images::Slot::take();
    let p = hdr.read(&hex_platform::files::plain(real), step).ok()?;
    let jpeg = hex_store::images::jpeg_of(&p.rgb, p.width as u32, p.height as u32, 90)?;
    std::fs::create_dir_all(dir).ok()?;
    let tmp = file.with_extension("tmp");
    std::fs::write(&tmp, jpeg).ok()?;
    std::fs::rename(&tmp, &file).ok()?;
    prune_sometimes(dir);
    Some(file)
}

/// The small copies and stills made of one file.
pub fn copies(real: &Path, dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = hex_store::images::thumbs_of(real, dir);
    if let Some(still) = poster_name(real) {
        let hdr = still.trim_start_matches('v').to_string();
        let mine = |n: &str| n == still || (n.starts_with('h') && n.ends_with(&hdr));
        out.extend(std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.file_name().to_str().is_some_and(mine)).map(|e| e.path()));
    }
    out
}

/// Bytes of all small copies, and deleting them (they are made again).
pub fn thumbs_size(dir: &Path) -> u64 {
    std::fs::read_dir(dir).map(|rd| rd.flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum()).unwrap_or(0)
}
pub fn clear_thumbs(dir: &Path) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let _ = std::fs::remove_file(e.path());
    }
}

fn video_mime(p: &Path) -> &'static str {
    match p.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("webm") => "video/webm",
        // Chromium plays QuickTime files with the usual codecs only when they are called mp4
        _ => "video/mp4",
    }
}

/// None = not one of the gallery's files; the caller goes on with its own rules.
pub fn serve(app: &tauri::AppHandle, path: &Path, w: Option<u32>, range: Option<&str>, origin: Option<&str>) -> Option<Response<Vec<u8>>> {
    let m = app.try_state::<Media>()?;
    let look = last_look(app);
    let name = path.file_name()?.to_str()?;
    // a piece of a Steam recording is served when the list beside it is
    let listed = if scan::is_piece(name) { path.with_file_name("session.mpd") } else { path.to_path_buf() };
    let mut real = look.check(&listed).filter(|_| !crate::family::is_locked())?;
    if listed != path {
        real.set_file_name(name);
        if !real.symlink_metadata().is_ok_and(|m| m.is_file()) {
            return None;
        }
    }
    let head = |code: u16, mime: &str| -> Builder {
        let b = Response::builder().status(code).header("Content-Type", mime).header("X-Content-Type-Options", "nosniff").header("Vary", "Origin");
        match origin {
            Some(o) => b.header("Access-Control-Allow-Origin", o),
            None => b,
        }
    };
    let empty = |code: u16| head(code, "text/plain").body(Vec::new()).ok();
    let thumbs = m.thumbs();
    if w.is_none() && (scan::is_recording(name) || scan::is_piece(name)) {
        // whole: the pieces are a few seconds each
        const MAX: u64 = 64 * 1024 * 1024;
        let small = std::fs::metadata(&real).is_ok_and(|m| m.len() <= MAX);
        let mime = if scan::is_recording(name) { "application/dash+xml" } else { "video/mp4" };
        return match small.then(|| std::fs::read(&real)) {
            Some(Ok(b)) => head(200, mime).header("Cache-Control", "no-store").body(b).ok(),
            _ => empty(404),
        };
    }
    if scan::is_video(name) {
        if w.is_some() {
            // the still of a clip: 404 until the page has drawn one
            return match poster_name(&real).and_then(|n| std::fs::read(thumbs.join(n)).ok()) {
                Some(b) => head(200, "image/jpeg").header("Cache-Control", "no-cache").body(b).ok(),
                None => empty(404),
            };
        }
        let Ok(len) = std::fs::metadata(&real).map(|m| m.len()) else { return empty(404) };
        let Some((a, b)) = piece(range, len) else {
            return head(416, "text/plain").header("Content-Range", format!("bytes */{len}")).body(Vec::new()).ok();
        };
        return match read_piece(&real, a, b) {
            Ok(bytes) => head(206, video_mime(&real))
                .header("Accept-Ranges", "bytes")
                .header("Content-Range", format!("bytes {a}-{b}/{len}"))
                .header("Cache-Control", "no-store")
                .body(bytes)
                .ok(),
            Err(_) => empty(404),
        };
    }
    let file = match w {
        w if scan::is_hdr(name) => match hdr_copy(&real, w, &thumbs) {
            Some(f) => f,
            None => return empty(404),
        },
        Some(w) => {
            let _slot = crate::images::Slot::take();
            match hex_store::images::thumbnail(&real, w, &thumbs) {
                Ok(Some(t)) => {
                    prune_sometimes(&thumbs);
                    t
                }
                _ => real,
            }
        }
        None => real,
    };
    match std::fs::read(&file) {
        Ok(b) => head(200, crate::images::mime(&file)).header("Cache-Control", "max-age=86400").body(b).ok(),
        Err(_) => empty(404),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(piece(None, 10), Some((0, 9)));
        assert_eq!(piece(Some("bytes=0-"), PIECE * 3), Some((0, PIECE - 1)));
        assert_eq!(piece(Some("bytes=4-6"), 10), Some((4, 6)));
        assert_eq!(piece(Some("bytes=4-600"), 10), Some((4, 9)));
        assert_eq!(piece(Some("bytes=-3"), 10), Some((7, 9)));
        for r in ["bytes=10-", "bytes=6-4", "bytes=x-", "bytes=5"] {
            assert_eq!(piece(Some(r), 10), None, "{r}");
        }
        assert_eq!(piece(None, 0), None);
    }
}
