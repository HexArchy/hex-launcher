//! Cover cache: copies art into `covers/<game>/`, shrinks oversized pictures, and spots Steam's stand-in covers.

use image::{imageops::FilterType, ImageReader};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Copied byte for byte.
    Copied,
    /// Decoded, scaled down and written as JPEG.
    Resized,
    /// Destination was already up to date.
    Cached,
}

/// Folder name for a game id: `steam:578080` -> `steam_578080`.
pub fn dir_name(id: &str) -> String {
    id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect()
}

/// Decoder limits for pictures from the network or a game folder: at most 16384 px per side and 512 MiB of memory.
pub fn limits() -> image::Limits {
    let mut l = image::Limits::default();
    l.max_image_width = Some(16_384);
    l.max_image_height = Some(16_384);
    l.max_alloc = Some(512 * 1024 * 1024);
    l
}

/// Applies [`limits`] to an `ImageReader` in a chain.
pub trait Limited: Sized {
    fn lim(self) -> Self;
}
impl<R: std::io::BufRead + std::io::Seek> Limited for ImageReader<R> {
    fn lim(mut self) -> Self {
        self.limits(limits());
        self
    }
}

/// Decodes bytes under [`limits`].
pub fn decode_bytes(bytes: &[u8]) -> image::ImageResult<image::DynamicImage> {
    ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?.lim().decode()
}

/// A picture to carry inside another file: as it is when it is small, else as a JPEG of the same size. `None`: not a picture.
pub fn compact(bytes: Vec<u8>) -> Option<Vec<u8>> {
    const SMALL: usize = 1536 * 1024;
    let img = decode_bytes(&bytes).ok()?;
    if bytes.len() <= SMALL {
        return Some(bytes);
    }
    if img.color().has_alpha() && img.to_rgba8().pixels().any(|p| p.0[3] < 255) {
        return Some(bytes); // a logo: a JPEG would fill what is see-through
    }
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88).encode_image(&img.to_rgb8()).ok()?;
    Some(if out.len() < bytes.len() { out } else { bytes })
}

/// Plain pixels as a JPEG.
pub fn jpeg_of(rgb: &[u8], w: u32, h: u32, quality: u8) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality).encode(rgb, w, h, image::ExtendedColorType::Rgb8).ok()?;
    Some(out)
}

/// Writes a picture as PNG, at most `w` wide. For programs that take nothing else.
pub fn png_cover(src: &Path, dest: &Path, w: u32) -> io::Result<()> {
    if newer_or_equal(dest, src) {
        return Ok(());
    }
    let bad = |e: image::ImageError| io::Error::other(e.to_string());
    let mut img = ImageReader::open(src)?.with_guessed_format()?.lim().decode().map_err(bad)?;
    if img.width() > w {
        img = img.resize(w, w * 3, FilterType::Lanczos3);
    }
    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(img.to_rgba8()).write_to(&mut io::Cursor::new(&mut out), image::ImageFormat::Png).map_err(bad)?;
    write_whole(dest, &out)
}

/// The file is there as a whole or as it was before: a full disk leaves no cut picture that would count as done, and two makers of
/// one file do not write into each other's.
pub(crate) fn write_whole(dest: &Path, bytes: &[u8]) -> io::Result<()> {
    static MAKERS: AtomicU64 = AtomicU64::new(0);
    let tmp = dest.with_extension(format!("{}-{}.part", std::process::id(), MAKERS.fetch_add(1, Ordering::Relaxed)));
    let r = fs::write(&tmp, bytes).and_then(|()| fs::rename(&tmp, dest));
    if r.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    r
}

/// [`write_whole`] of a picture as JPEG.
pub(crate) fn save_jpeg(img: &image::RgbImage, dest: &Path, quality: u8) -> io::Result<()> {
    if let Some(p) = dest.parent() {
        fs::create_dir_all(p)?;
    }
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality).encode_image(img).map_err(|e| io::Error::other(e.to_string()))?;
    write_whole(dest, &out)
}

/// The middle of a picture as a PNG of `side` x `side`. `None`: not a picture, or its short side is under `least`.
pub fn square_png(src: &Path, side: u32, least: u32) -> Option<Vec<u8>> {
    let img = ImageReader::open(src).ok()?.with_guessed_format().ok()?.lim().decode().ok()?;
    let short = img.width().min(img.height());
    if short < least.max(1) {
        return None;
    }
    let out = img.resize_to_fill(side, side, FilterType::Lanczos3).to_rgba8();
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(out).write_to(&mut io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
    Some(png)
}

fn newer_or_equal(dest: &Path, src: &Path) -> bool {
    match (fs::metadata(dest).and_then(|m| m.modified()), fs::metadata(src).and_then(|m| m.modified())) {
        (Ok(d), Ok(s)) => d >= s,
        _ => false,
    }
}

/// Puts `src` into `dir` as `<stem>.<ext>`, scaled down to fit `max` (w, h) when larger.
/// Small pictures, icons and undecodable files are copied as they are; up-to-date destinations are left alone.
pub fn cache_image(src: &Path, dir: &Path, stem: &str, max: (u32, u32)) -> io::Result<(PathBuf, Outcome)> {
    fs::create_dir_all(dir)?;
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let plain = |ext: &str| -> io::Result<(PathBuf, Outcome)> {
        let dest = dir.join(format!("{stem}.{ext}"));
        if newer_or_equal(&dest, src) && fs::metadata(&dest)?.len() == fs::metadata(src)?.len() {
            return Ok((dest, Outcome::Cached));
        }
        fs::copy(src, &dest)?;
        Ok((dest, Outcome::Copied))
    };
    if !matches!(ext.as_str(), "jpg" | "jpeg" | "png") {
        return plain(if ext.is_empty() { "img" } else { &ext });
    }
    let Ok((w, h)) = image::image_dimensions(src) else { return plain(&ext) };
    if w <= max.0 && h <= max.1 {
        return plain(&ext);
    }
    let dest = dir.join(format!("{stem}.jpg"));
    if newer_or_equal(&dest, src) {
        return Ok((dest, Outcome::Cached));
    }
    let Ok(Ok(img)) = ImageReader::open(src).and_then(ImageReader::with_guessed_format).map(|r| r.lim().decode()) else { return plain(&ext) };
    let small = img.resize(max.0, max.1, FilterType::CatmullRom).to_rgb8();
    save_jpeg(&small, &dest, 88)?;
    Ok((dest, Outcome::Resized))
}

/// Widths a thumbnail may have (`heximg://...?w=<px>` requests are rounded up), so the cache stays small and is shared between screens.
pub const THUMB_STEPS: [u32; 8] = [256, 384, 512, 768, 1024, 1536, 1920, 2560];

/// The step that covers `w` pixels (the largest one for anything bigger).
pub fn thumb_step(w: u32) -> u32 {
    THUMB_STEPS.iter().copied().find(|s| *s >= w).unwrap_or(THUMB_STEPS[THUMB_STEPS.len() - 1])
}

fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// Wider steps for pictures that fill the window (requests with a height): there a 4K screen gets its own size.
const WINDOW_STEPS: [u32; 2] = [3840, 5120];
/// Heights a copy cut to the window may have.
const HEIGHT_STEPS: [u32; 10] = [540, 720, 800, 900, 1080, 1200, 1440, 1600, 2160, 2880];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cut {
    /// The whole picture, this wide.
    Width(u32),
    /// The full height and the middle of the width.
    Middle { w: u32, h: u32 },
}

impl Cut {
    fn key(self) -> String {
        match self {
            Cut::Width(w) => w.to_string(),
            Cut::Middle { w, h } => format!("{w}x{h}"),
        }
    }
}

/// The copy of a `sw` x `sh` picture for a request; `None`: the original does.
/// With a height the picture has to fill the box `w` x `h`: it is scaled to cover it, never enlarged, and one wider than the box is cut
/// to the box and 30 % of what is left over. The page moves a wide picture between 35 and 65 % of its way, which is just that part.
fn cut_for((sw, sh): (u32, u32), w: u32, h: Option<u32>) -> Option<Cut> {
    let (sw, sh, w) = (u64::from(sw), u64::from(sh), u64::from(w));
    let whole = |step: u32| (sw * 10 > u64::from(step) * 14).then_some(Cut::Width(step));
    let Some(h) = h.map(u64::from).filter(|h| *h > 0 && sw > 0 && sh > 0) else { return whole(thumb_step(w as u32)) };
    // the shape of the box in twentieths, rounded up: a window that is resized makes few copies, and none is too narrow
    let shape = (w * 20).div_ceil(h);
    if shape * sh >= sw * 20 {
        // not wider than the box; 3 % too small is not seen and not worth the next step
        let need = w.max(sw * h * 97 / (sh * 100));
        return THUMB_STEPS.into_iter().chain(WINDOW_STEPS).find(|s| u64::from(*s) >= need).and_then(whole);
    }
    let ch = HEIGHT_STEPS.into_iter().map(u64::from).find(|s| *s >= h).unwrap_or(sh).min(sh);
    let (full, view) = (sw * ch / sh, (ch * shape).div_ceil(20));
    let cw = (view + full.saturating_sub(view) * 3 / 10).min(full);
    // under 4 MB of decoded pixels saved: not worth a second compression
    (cw * ch + 1_000_000 < sw * sh).then_some(Cut::Middle { w: cw as u32, h: ch as u32 })
}

/// A cached copy of `src` for a request of `w` device pixels (and `h`, see [`cut_for`]), or `None` when the original should be served: not a
/// jpg / png, undecodable, or less than 40 % wider than the step (not worth a second copy). Alpha pictures stay PNG, the rest becomes JPEG.
/// Pays off for big heroes: a 5000 px one is 45 MB decoded, its 1920 px copy 9 MB.
pub fn thumbnail(src: &Path, w: u32, h: Option<u32>, dir: &Path) -> io::Result<Option<PathBuf>> {
    let (key, cut) = match thumb_lookup(src, w, h, dir)? {
        Thumb::Ready(p) => return Ok(Some(p)),
        Thumb::Original => return Ok(None),
        Thumb::Make { key, cut } => (key, cut),
    };
    let Ok(Ok(img)) = ImageReader::open(src).and_then(ImageReader::with_guessed_format).map(|r| r.lim().decode()) else { return Ok(None) };
    fs::create_dir_all(dir)?;
    let (small, quality) = match cut {
        Cut::Width(w) => (img.resize(w, u32::MAX, FilterType::CatmullRom), 88),
        Cut::Middle { w, h } => {
            let part = (u64::from(w) * u64::from(img.height()) / u64::from(h)).clamp(1, u64::from(img.width())) as u32;
            let mid = img.crop_imm((img.width() - part) / 2, 0, part, img.height());
            // often the size of the original: better quality, so that it does not lose by being cut
            (if (mid.width(), mid.height()) == (w, h) { mid } else { mid.resize_exact(w, h, FilterType::CatmullRom) }, 92)
        }
    };
    drop(img);
    let alpha = small.color().has_alpha();
    let dest = dir.join(format!("{key}.{}", if alpha { "png" } else { "jpg" }));
    // a name of its own: two makers of one copy must not write into each other's file
    static MAKERS: AtomicU64 = AtomicU64::new(0);
    let tmp = dir.join(format!("{key}.{}-{}.tmp", std::process::id(), MAKERS.fetch_add(1, Ordering::Relaxed)));
    let written = (|| {
        let mut f = io::BufWriter::new(fs::File::create(&tmp)?);
        let bad = |e: image::ImageError| io::Error::other(e.to_string());
        if alpha {
            small.write_to(&mut f, image::ImageFormat::Png).map_err(bad)?;
        } else {
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut f, quality).encode_image(&small.to_rgb8()).map_err(bad)?;
        }
        io::Write::flush(&mut f)?;
        drop(f);
        fs::rename(&tmp, &dest)
    })();
    if let Err(e) = written {
        let _ = fs::remove_file(&tmp);
        // the other maker was first and its copy is being read
        return if dest.is_file() { Ok(Some(dest)) } else { Err(e) };
    }
    Ok(Some(dest))
}

/// How the names of all copies of `src` begin: they change with its path, size and date.
fn thumb_stem(src: &Path) -> io::Result<String> {
    let meta = fs::metadata(src)?;
    let stamp = meta.modified().ok().and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    Ok(format!("{:016x}-{stamp:x}-{:x}-", fnv(&src.to_string_lossy()), meta.len()))
}

/// Every small copy there is of `src`; asked while `src` is still there, since they are found by its size and date.
pub fn thumbs_of(src: &Path, dir: &Path) -> Vec<PathBuf> {
    let (Ok(stem), Ok(rd)) = (thumb_stem(src), fs::read_dir(dir)) else { return Vec::new() };
    rd.flatten().filter(|e| e.file_name().to_str().is_some_and(|n| n.starts_with(&stem))).map(|e| e.path()).collect()
}

/// What [`thumbnail`] will answer, found without decoding anything.
pub enum Thumb {
    /// The cached copy.
    Ready(PathBuf),
    /// The original is served as it is.
    Original,
    /// A copy has to be made: the slow case.
    Make { key: String, cut: Cut },
}

/// A copy with this key. [`prune_thumbs`] goes by the date, so one still in use gets a new one, once a day.
fn ready(dir: &Path, key: &str) -> Option<PathBuf> {
    let (p, m) = ["jpg", "png"].iter().find_map(|e| {
        let p = dir.join(format!("{key}.{e}"));
        fs::metadata(&p).ok().map(|m| (p, m))
    })?;
    if m.modified().is_ok_and(|t| t.elapsed().is_ok_and(|a| a.as_secs() > 24 * 3600)) {
        let _ = fs::File::options().write(true).open(&p).and_then(|f| f.set_modified(std::time::SystemTime::now()));
    }
    Some(p)
}

/// Looks a thumbnail up (a few `stat` calls and the picture's header).
pub fn thumb_lookup(src: &Path, w: u32, h: Option<u32>, dir: &Path) -> io::Result<Thumb> {
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if !matches!(ext.as_str(), "jpg" | "jpeg" | "png") {
        return Ok(Thumb::Original);
    }
    let stem = thumb_stem(src)?;
    // without a height the name follows from the request alone
    if h.is_none() {
        if let Some(p) = ready(dir, &format!("{stem}{}", thumb_step(w))) {
            return Ok(Thumb::Ready(p));
        }
    }
    let Some(cut) = image::image_dimensions(src).ok().and_then(|size| cut_for(size, w, h)) else { return Ok(Thumb::Original) };
    let key = format!("{stem}{}", cut.key());
    Ok(match ready(dir, &key).filter(|_| h.is_some()) {
        Some(p) => Thumb::Ready(p),
        None => Thumb::Make { key, cut },
    })
}

/// Keeps the thumbnail folder under `max_bytes`: the files longest not used go first (see [`ready`]).
pub fn prune_thumbs(dir: &Path, max_bytes: u64) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> =
        rd.flatten().filter_map(|e| e.metadata().ok().map(|m| (m.modified().unwrap_or(std::time::UNIX_EPOCH), m.len(), e.path()))).collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    if total <= max_bytes {
        return;
    }
    files.sort_by_key(|f| f.0);
    for (_, len, p) in files {
        if total <= max_bytes * 8 / 10 {
            break;
        }
        if fs::remove_file(&p).is_ok() {
            total -= len;
        }
    }
}

/// Below this mean difference (0..255) a cover counts as Steam's stand-in.
const PLACEHOLDER_MAX_SCORE: f32 = 15.0;
/// Largest mean vertical step (0..255, on the 60 px wide copy) in the smeared rows around the pasted header.
const MAX_SMEAR_STEP: f32 = 3.0;
/// A header whose luma deviation (on the 60 px copy) is below this has no picture to match.
const MIN_HEADER_STD: f32 = 4.0;

/// Sum of the absolute channel differences of two pixels.
fn rgb_diff(a: [u8; 3], b: [u8; 3]) -> u64 {
    (0..3).map(|i| u64::from(a[i].abs_diff(b[i]))).sum()
}

/// Steam's stand-in for a game without portrait art is its wide header pasted into a 600x900 canvas with the rows above and below
/// smeared. Scales the header to the cover's width and looks for it in the cover; returns the smallest mean difference (0..255).
pub fn header_match(cover: &image::DynamicImage, header: &image::DynamicImage) -> f32 {
    const W: u32 = 60;
    let ch = ((W as u64 * cover.height() as u64) / cover.width().max(1) as u64).max(1) as u32;
    let hh = ((W as u64 * header.height() as u64) / header.width().max(1) as u64).max(1) as u32;
    if hh >= ch {
        return 255.0;
    }
    let c = cover.resize_exact(W, ch, FilterType::Triangle).to_rgb8();
    let h = header.resize_exact(W, hh, FilterType::Triangle).to_rgb8();
    // a header with (almost) no picture matches any dark or flat cover by mean difference alone
    let lum = |p: &image::Rgb<u8>| (p.0[0] as f32 + p.0[1] as f32 + p.0[2] as f32) / 3.0;
    let mean = h.pixels().map(lum).sum::<f32>() / (W * hh) as f32;
    let var = h.pixels().map(|p| (lum(p) - mean).powi(2)).sum::<f32>() / (W * hh) as f32;
    if var.sqrt() < MIN_HEADER_STD {
        return 255.0;
    }
    let (mut best, mut best_off) = (255f32, 0u32);
    for off in 0..=(ch - hh) {
        let mut sum = 0u64;
        for y in 0..hh {
            for x in 0..W {
                sum += rgb_diff(c.get_pixel(x, y + off).0, h.get_pixel(x, y).0);
            }
        }
        let score = sum as f32 / (W * hh * 3) as f32;
        if score < best {
            (best, best_off) = (score, off);
        }
    }
    // Steam smears the header's edge rows over the rest of the canvas, so outside the match window columns barely change
    // from row to row. Real art has detail all over.
    let step = |y0: u32, y1: u32| -> f32 {
        let mut sum = 0u64;
        for x in 0..W {
            sum += rgb_diff(c.get_pixel(x, y0).0, c.get_pixel(x, y1).0);
        }
        sum as f32 / (W * 3) as f32
    };
    let (mut total, mut n) = (0f32, 0u32);
    for y in best_off + hh..ch {
        total += step(y - 1, y);
        n += 1;
    }
    for y in 0..best_off {
        total += step(y, y + 1);
        n += 1;
    }
    let smear = if n > 0 { total / n as f32 } else { 0.0 };
    if smear > MAX_SMEAR_STEP {
        return 255.0;
    }
    best
}

/// The `header.jpg` (or localised `header_<language>.jpg`) next to a Steam library cover: same folder, the app folder, or its hash-named sub folders.
pub fn steam_header_beside(cover: &Path) -> Option<PathBuf> {
    let is_header = |p: &Path| {
        p.is_file()
            && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                let n = n.to_ascii_lowercase();
                n == "header.jpg" || (n.starts_with("header_") && n.ends_with(".jpg"))
            })
    };
    let dir = cover.parent()?;
    let mut dirs = vec![dir.to_path_buf()];
    if let Some(app) = dir.parent().filter(|a| a.file_name().is_some_and(|n| n.to_string_lossy().chars().all(|c| c.is_ascii_digit()))) {
        dirs.push(app.to_path_buf());
    }
    for d in dirs {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        let mut found: Vec<PathBuf> = Vec::new();
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if let Ok(sub) = fs::read_dir(&p) {
                    found.extend(sub.flatten().map(|s| s.path()).filter(|s| is_header(s)));
                }
            } else if is_header(&p) {
                found.push(p);
            }
        }
        found.sort();
        if let Some(h) = found.into_iter().next() {
            return Some(h);
        }
    }
    None
}

pub(crate) fn decode(path: &Path) -> Option<image::DynamicImage> {
    ImageReader::open(path).ok()?.with_guessed_format().ok()?.lim().decode().ok()
}

/// [`header_match`] of a portrait cover against a header; `None` when either does not decode or the cover is not portrait.
pub fn placeholder_score_with(cover: &Path, header: &Path) -> Option<f32> {
    let (c, h) = (decode(cover)?, decode(header)?);
    (c.height() > c.width()).then(|| header_match(&c, &h))
}

/// [`is_steam_placeholder_cover_with`] for a header that is decoded already.
pub(crate) fn is_stand_in_of(cover: &Path, header: &image::DynamicImage) -> bool {
    decode(cover).is_some_and(|c| c.height() > c.width() && header_match(&c, header) < PLACEHOLDER_MAX_SCORE)
}

/// [`placeholder_score_with`] against the header next to a Steam library cover.
pub fn placeholder_score(cover: &Path) -> Option<f32> {
    placeholder_score_with(cover, &steam_header_beside(cover)?)
}

/// True when `cover` is Steam's generated stand-in, checked against `header` or else the header next to the cover.
pub fn is_steam_placeholder_cover_with(cover: &Path, header: Option<&Path>) -> bool {
    header.map_or_else(|| placeholder_score(cover), |h| placeholder_score_with(cover, h)).is_some_and(|s| s < PLACEHOLDER_MAX_SCORE)
}

/// [`is_steam_placeholder_cover_with`] using the header next to the cover.
pub fn is_steam_placeholder_cover(cover: &Path) -> bool {
    is_steam_placeholder_cover_with(cover, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-test-img-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// A disk that takes the file but not its bytes, as a full one does: Windows refuses to write into a part another handle has locked.
    #[cfg(windows)]
    #[test]
    fn a_picture_that_could_not_be_written_does_not_count_as_there() {
        let d = tmp("unwritten");
        let src = d.join("src.png");
        image::RgbImage::from_pixel(80, 40, image::Rgb([9, 90, 200])).save(&src).unwrap();
        let held = |p: PathBuf| {
            let f = fs::File::create(p).unwrap();
            f.lock().unwrap();
            f
        };
        let whole = |p: &Path| image::open(p).is_ok();
        let small = image::RgbImage::new(20, 20);
        let _a = held(d.join("a.jpg.part"));
        assert!(save_jpeg(&small, &d.join("a.jpg"), 90).is_err() || whole(&d.join("a.jpg")), "square");
        let _b = held(d.join("b.jpg.tmp"));
        assert!(cache_image(&src, &d, "b", (20, 20)).is_err() || whole(&d.join("b.jpg")), "taken over");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn two_makers_of_one_picture_leave_a_whole_one() {
        let d = tmp("two");
        let dest = d.join("art-square.jpg");
        std::thread::scope(|s| {
            for n in [40u32, 900] {
                let dest = &dest;
                s.spawn(move || {
                    let img = image::RgbImage::from_fn(n, n, |x, y| image::Rgb([(x * 7) as u8, (y * 13) as u8, (x * y) as u8]));
                    for _ in 0..40 {
                        if save_jpeg(&img, dest, 90).is_ok() {
                            if let Ok(b) = fs::read(dest) {
                                assert!(b.starts_with(&[0xff, 0xd8]) && b.ends_with(&[0xff, 0xd9]) && image::load_from_memory(&b).is_ok(), "mixed or cut");
                            }
                        }
                    }
                });
            }
        });
        assert_eq!(fs::read_dir(&d).unwrap().count(), 1, "nothing is left beside it");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn dir_names_are_filesystem_safe() {
        assert_eq!(dir_name("steam:578080"), "steam_578080");
        assert_eq!(dir_name("epic:a/b\\c.."), "epic_a_b_c__");
    }

    #[test]
    fn an_icon_is_the_middle_of_a_picture() {
        let d = tmp("square");
        let mut cover = image::RgbImage::from_pixel(100, 300, image::Rgb([255, 0, 0]));
        (100..200).for_each(|y| (0..100).for_each(|x| cover.put_pixel(x, y, image::Rgb([0, 255, 0]))));
        cover.save(d.join("c.png")).unwrap();
        let png = decode_bytes(&square_png(&d.join("c.png"), 256, 64).unwrap()).unwrap().to_rgb8();
        assert_eq!((png.dimensions(), png.get_pixel(128, 128).0), ((256, 256), [0, 255, 0]));
        assert!(square_png(&d.join("c.png"), 256, 101).is_none() && square_png(&d.join("none.png"), 256, 1).is_none());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_cover_for_other_programs_is_a_png() {
        let d = std::env::temp_dir().join(format!("hex-test-pngcover-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        image::RgbImage::from_pixel(1200, 1800, image::Rgb([9, 8, 7])).save(d.join("a.jpg")).unwrap();
        png_cover(&d.join("a.jpg"), &d.join("a.png"), 600).unwrap();
        assert_eq!(image::image_dimensions(d.join("a.png")).unwrap(), (600, 900));
        assert!(fs::read(d.join("a.png")).unwrap().starts_with(b"\x89PNG"));
        assert!(png_cover(&d.join("none.jpg"), &d.join("b.png"), 600).is_err() && !d.join("b.png").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn big_png_becomes_screen_sized_jpeg_small_is_copied() {
        let d = tmp("resize");
        let big = d.join("big.png");
        image::RgbaImage::from_pixel(3200, 1800, image::Rgba([200, 30, 90, 255])).save(&big).unwrap();
        let small = d.join("small.jpg");
        image::RgbImage::from_pixel(600, 900, image::Rgb([10, 20, 30])).save(&small).unwrap();
        let ico = d.join("i.ico");
        fs::write(&ico, b"\0\0\x01\0").unwrap();
        let out = d.join("out");

        let (p, o) = cache_image(&big, &out, "hero", (2560, 1440)).unwrap();
        assert_eq!(o, Outcome::Resized);
        assert_eq!(p.extension().unwrap(), "jpg");
        assert_eq!(image::image_dimensions(&p).unwrap(), (2560, 1440));
        assert!(fs::metadata(&p).unwrap().len() < fs::metadata(&big).unwrap().len());
        assert_eq!(cache_image(&big, &out, "hero", (2560, 1440)).unwrap().1, Outcome::Cached);

        let (p, o) = cache_image(&small, &out, "cover", (1200, 1800)).unwrap();
        assert_eq!((o, fs::read(&p).unwrap() == fs::read(&small).unwrap()), (Outcome::Copied, true));
        assert_eq!(cache_image(&small, &out, "cover", (1200, 1800)).unwrap().1, Outcome::Cached);
        let (p, _) = cache_image(&ico, &out, "icon", (256, 256)).unwrap();
        assert_eq!(p.extension().unwrap(), "ico");

        // garbage named .jpg is copied, not an error
        let bad = d.join("bad.jpg");
        fs::write(&bad, b"not a jpeg").unwrap();
        assert_eq!(cache_image(&bad, &out, "x", (10, 10)).unwrap().1, Outcome::Copied);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn thumbnails_are_display_sized_cached_and_keep_alpha() {
        let d = tmp("thumb");
        let big = d.join("hero.jpg");
        image::RgbImage::from_pixel(5000, 2300, image::Rgb([10, 90, 200])).save(&big).unwrap();
        let near = d.join("near.jpg");
        image::RgbImage::from_pixel(600, 900, image::Rgb([1, 2, 3])).save(&near).unwrap();
        let logo = d.join("logo.png");
        image::RgbaImage::from_pixel(1600, 900, image::Rgba([255, 255, 255, 0])).save(&logo).unwrap();
        let out = d.join("thumbs");

        assert_eq!(thumb_step(1), 256);
        assert_eq!(thumb_step(1000), 1024);
        assert_eq!(thumb_step(99_999), 2560);

        let p = thumbnail(&big, 1900, None, &out).unwrap().expect("a 1920 px copy");
        assert_eq!(image::image_dimensions(&p).unwrap(), (1920, 883));
        assert_eq!(thumbnail(&big, 1900, None, &out).unwrap().as_deref(), Some(p.as_path()), "second call hits the cache");
        // 600 px for a 512 px slot: within 40 %, the original is served
        assert!(thumbnail(&near, 500, None, &out).unwrap().is_none());
        // a transparent logo stays PNG
        let l = thumbnail(&logo, 512, None, &out).unwrap().unwrap();
        assert_eq!(l.extension().unwrap(), "png");
        assert_eq!(image::image_dimensions(&l).unwrap().0, 512);
        // not an image / not a supported kind
        fs::write(d.join("x.jpg"), b"nope").unwrap();
        assert!(thumbnail(&d.join("x.jpg"), 256, None, &out).unwrap().is_none());
        prune_thumbs(&out, 1);
        assert!(fs::read_dir(&out).unwrap().count() <= 1);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_copy_cut_to_the_window_covers_it_and_keeps_room_to_move() {
        const HERO: (u32, u32) = (3840, 1240);
        let mid = |w, h| Some(Cut::Middle { w, h });
        assert_eq!(cut_for(HERO, 1920, Some(1080)), mid(2364, 1080));
        // taller windows than the picture: its own height, one copy for both
        assert_eq!(cut_for(HERO, 2560, Some(1440)), mid(2714, 1240));
        assert_eq!(cut_for(HERO, 3840, Some(2160)), mid(2714, 1240));
        assert_eq!(cut_for(HERO, 1024, Some(768)), mid(1499, 800));
        assert_eq!(cut_for((5000, 1240), 3440, Some(1440)), mid(3583, 1240));
        // 32:9 is wider than the picture, which has no more pixels to give
        assert_eq!(cut_for(HERO, 5120, Some(1440)), None);
        // nothing much to save
        assert_eq!(cut_for((1920, 620), 1920, Some(1080)), None);
        // as wide as the window or narrower: whole, the same copy as without a height
        assert_eq!(cut_for((3840, 2160), 1920, Some(1080)), Some(Cut::Width(1920)));
        assert_eq!(cut_for((3840, 2160), 1920, Some(1032)), Some(Cut::Width(1920)));
        assert_eq!(cut_for((3840, 2160), 3840, Some(2160)), None, "a 4K picture on a 4K screen is not made smaller");
        assert_eq!(cut_for((1200, 1800), 256, Some(100)), Some(Cut::Width(256)));
        assert_eq!((cut_for(HERO, 1920, None), cut_for(HERO, 1920, Some(0))), (Some(Cut::Width(1920)), Some(Cut::Width(1920))));
        assert_eq!(cut_for((0, 0), 1920, Some(1080)), None);
        for (sw, sh) in [HERO, (3840, 2160), (5120, 1440), (2000, 3000), (7680, 1000), (16_000, 300), (300, 16_000)] {
            for (w, h) in [(1920u32, 1080u32), (3440, 1440), (5120, 1440), (1024, 768), (1280, 800), (3840, 2160), (900, 1600), (16_384, 16)] {
                // how much the original has to be enlarged to fill the box, and how much the copy
                let up = |cw: u32, ch: u32| (f64::from(w) / f64::from(cw)).max(f64::from(h) / f64::from(ch));
                let own = up(sw, sh).max(1.0);
                let Some(cut) = cut_for((sw, sh), w, Some(h)) else { continue };
                let (cw, ch) = match cut {
                    Cut::Width(cw) => (cw, (f64::from(cw) * f64::from(sh) / f64::from(sw)) as u32),
                    Cut::Middle { w, h } => (w, h),
                };
                assert!(cw <= sw && ch <= sh, "never enlarged: {sw}x{sh} for {w}x{h}: {cut:?}");
                assert!(up(cw, ch) <= own * 1.04, "as sharp as the original: {sw}x{sh} for {w}x{h}: {cut:?}");
            }
        }
    }

    #[test]
    fn the_cut_is_the_middle_and_every_copy_is_found_again() {
        let d = tmp("cut");
        let (src, out) = (d.join("hero.png"), d.join("thumbs"));
        // three stripes: the outer ones are 15 % of the width each, outside the part that is kept
        image::RgbImage::from_fn(2400, 400, |x, _| if (360..2040).contains(&x) { image::Rgb([0, 200, 0]) } else { image::Rgb([200, 0, 0]) })
            .save(&src)
            .unwrap();
        assert!(thumbnail(&src, 640, Some(360), &out).unwrap().is_none(), "small: the original");
        image::RgbImage::from_fn(4800, 800, |x, _| if (720..4080).contains(&x) { image::Rgb([0, 200, 0]) } else { image::Rgb([200, 0, 0]) })
            .save(&src)
            .unwrap();
        let p = thumbnail(&src, 640, Some(360), &out).unwrap().unwrap();
        let i = decode(&p).unwrap().to_rgb8();
        assert_eq!(i.dimensions(), (1652, 540));
        for x in [0, 800, 1651] {
            assert!(i.get_pixel(x, 200).0[1] > 180, "column {x}: {:?}", i.get_pixel(x, 200));
        }
        assert_eq!(thumbnail(&src, 640, Some(360), &out).unwrap().as_deref(), Some(p.as_path()));
        thumbnail(&src, 640, None, &out).unwrap().unwrap();
        assert_eq!(thumbs_of(&src, &out).len(), 2, "both go when the picture is deleted");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn two_makers_of_one_copy_leave_one_whole_file() {
        let d = tmp("twice");
        let (src, out) = (d.join("a.jpg"), d.join("thumbs"));
        image::RgbImage::from_fn(900, 1350, |x, y| image::Rgb([(x % 251) as u8, (y % 241) as u8, 90])).save(&src).unwrap();
        for _ in 0..4 {
            let _ = fs::remove_dir_all(&out);
            let gate = std::sync::Barrier::new(4);
            std::thread::scope(|s| {
                for _ in 0..4 {
                    s.spawn(|| {
                        gate.wait();
                        let p = thumbnail(&src, 256, None, &out).unwrap().expect("a copy");
                        assert_eq!(decode(&p).expect("whole").width(), 256);
                    });
                }
            });
            assert_eq!(fs::read_dir(&out).unwrap().count(), 1, "nothing half made is left");
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn copies_in_use_outlive_new_ones_nobody_asked_for_again() {
        let d = tmp("used");
        let (src, out) = (d.join("a.jpg"), d.join("thumbs"));
        image::RgbImage::from_pixel(900, 900, image::Rgb([1, 2, 3])).save(&src).unwrap();
        let used = thumbnail(&src, 256, None, &out).unwrap().unwrap();
        let day = std::time::Duration::from_secs(24 * 3600);
        let date = |p: &Path, days: u32| fs::File::options().write(true).open(p).unwrap().set_modified(std::time::SystemTime::now() - day * days).unwrap();
        date(&used, 90);
        for i in 0..20 {
            let p = out.join(format!("old{i}.jpg"));
            fs::write(&p, vec![0; 10_000]).unwrap();
            date(&p, 2);
        }
        assert!(thumbnail(&src, 256, None, &out).unwrap().is_some());
        prune_thumbs(&out, 100_000);
        assert!(used.is_file());
        assert!(fs::read_dir(&out).unwrap().count() < 12);
        let _ = fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod placeholder_tests {
    use super::*;
    use image::{DynamicImage, Rgb, RgbImage};

    fn header() -> RgbImage {
        RgbImage::from_fn(460, 215, |x, y| Rgb([(x * 255 / 460) as u8, (y * 255 / 215) as u8, ((x ^ y) & 0xff) as u8]))
    }

    #[test]
    fn steam_stand_in_is_found_and_real_art_is_not() {
        let hd = header();
        // Steam's stand-in: the header scaled to 600 wide in the middle, its edge rows smeared above and below
        let scaled = image::imageops::resize(&hd, 600, 280, FilterType::Triangle);
        let mut stand_in = RgbImage::new(600, 900);
        for y in 0..900u32 {
            for x in 0..600u32 {
                let sy = y.saturating_sub(300).min(279);
                stand_in.put_pixel(x, y, *scaled.get_pixel(x, sy));
            }
        }
        let real = RgbImage::from_fn(600, 900, |x, y| Rgb([((x * y) % 251) as u8, (y / 4) as u8, (x / 3) as u8]));
        let h = DynamicImage::ImageRgb8(hd);
        assert!(header_match(&DynamicImage::ImageRgb8(stand_in), &h) < PLACEHOLDER_MAX_SCORE);
        assert!(header_match(&DynamicImage::ImageRgb8(real), &h) > PLACEHOLDER_MAX_SCORE);
    }

    /// The same stand-in construction as above, for any header.
    fn stand_in_of(hd: &RgbImage) -> RgbImage {
        let scaled = image::imageops::resize(hd, 600, 280, FilterType::Triangle);
        RgbImage::from_fn(600, 900, |x, y| *scaled.get_pixel(x, y.saturating_sub(300).min(279)))
    }

    #[test]
    fn dark_real_cover_is_not_a_stand_in_of_a_dark_header() {
        // dark, low contrast header with some texture
        let hd = RgbImage::from_fn(460, 215, |x, y| {
            let v = 8 + ((x / 60 + y / 40) % 3) as u8 * 12;
            Rgb([v, v, v + 2])
        });
        let h = DynamicImage::ImageRgb8(hd.clone());
        // the synthetic stand-in of this dark header is still found
        assert!(header_match(&DynamicImage::ImageRgb8(stand_in_of(&hd)), &h) < PLACEHOLDER_MAX_SCORE);
        // a dark real cover with detail all over is close in mean difference but is not smeared
        let real = RgbImage::from_fn(600, 900, |x, y| {
            let v = 6 + ((x / 40 + y / 25) % 5) as u8 * 6;
            Rgb([v, v, v])
        });
        let real = DynamicImage::ImageRgb8(real);
        assert!(header_match(&real, &h) > PLACEHOLDER_MAX_SCORE);
        // an all black real cover against an all black header: the header has nothing to match
        let flat = DynamicImage::ImageRgb8(RgbImage::from_pixel(460, 215, Rgb([5, 5, 5])));
        let black = DynamicImage::ImageRgb8(RgbImage::from_pixel(600, 900, Rgb([4, 4, 4])));
        assert!(header_match(&black, &flat) > PLACEHOLDER_MAX_SCORE);
    }

    #[test]
    fn header_is_found_beside_flat_and_nested_covers() {
        let d = std::env::temp_dir().join(format!("hex-ph-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let flat = d.join("111");
        fs::create_dir_all(&flat).unwrap();
        fs::write(flat.join("library_600x900.jpg"), b"x").unwrap();
        fs::write(flat.join("header_russian.jpg"), b"x").unwrap();
        assert_eq!(steam_header_beside(&flat.join("library_600x900.jpg")), Some(flat.join("header_russian.jpg")));
        let nested = d.join("222");
        fs::create_dir_all(nested.join("aa")).unwrap();
        fs::create_dir_all(nested.join("bb")).unwrap();
        fs::write(nested.join("aa").join("library_600x900.jpg"), b"x").unwrap();
        fs::write(nested.join("bb").join("header.jpg"), b"x").unwrap();
        assert_eq!(steam_header_beside(&nested.join("aa").join("library_600x900.jpg")), Some(nested.join("bb").join("header.jpg")));
        let _ = fs::remove_dir_all(&d);
    }
}
