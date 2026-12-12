//! Cover cache: copies art into `covers/<game>/` and shrinks oversized pictures to screen size.

use image::{imageops::FilterType, ImageReader};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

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

/// Decoder limits for pictures that come from the network or a game folder (audit L9): at most 64 megapixels, 512 MiB of memory.
pub fn limits() -> image::Limits {
    let mut l = image::Limits::default();
    l.max_image_width = Some(16_384);
    l.max_image_height = Some(16_384);
    l.max_alloc = Some(512 * 1024 * 1024);
    l
}

/// `ImageReader::limits` as a chainable step.
pub trait Limited: Sized {
    fn lim(self) -> Self;
}
impl<R: std::io::BufRead + std::io::Seek> Limited for ImageReader<R> {
    fn lim(mut self) -> Self {
        self.limits(limits());
        self
    }
}

/// Decode bytes with the limits.
pub fn decode_bytes(bytes: &[u8]) -> image::ImageResult<image::DynamicImage> {
    ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?.lim().decode()
}

fn newer_or_equal(dest: &Path, src: &Path) -> bool {
    match (fs::metadata(dest).and_then(|m| m.modified()), fs::metadata(src).and_then(|m| m.modified())) {
        (Ok(d), Ok(s)) => d >= s,
        _ => false,
    }
}

/// Put `src` into `dir` as `<stem>.<ext>`, scaled to fit `max` (w, h) when it is larger.
/// Pictures within the limit (and icons) are copied unchanged; undecodable ones are copied as they are.
/// Returns the destination path. Unchanged files are not rewritten.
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
    let (w, h) = match image::image_dimensions(src) {
        Ok(d) => d,
        Err(_) => return plain(&ext),
    };
    if w <= max.0 && h <= max.1 {
        return plain(&ext);
    }
    let dest = dir.join(format!("{stem}.jpg"));
    if newer_or_equal(&dest, src) {
        return Ok((dest, Outcome::Cached));
    }
    let img = match ImageReader::open(src).and_then(|r| r.with_guessed_format()).map(|r| r.lim().decode()) {
        Ok(Ok(i)) => i,
        _ => return plain(&ext),
    };
    let small = img.resize(max.0, max.1, FilterType::CatmullRom).to_rgb8();
    let tmp = dir.join(format!("{stem}.jpg.tmp"));
    {
        let f = io::BufWriter::new(fs::File::create(&tmp)?);
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(f, 88);
        enc.encode_image(&small).map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))?;
    }
    fs::rename(&tmp, &dest)?;
    Ok((dest, Outcome::Resized))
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

    #[test]
    fn dir_names_are_filesystem_safe() {
        assert_eq!(dir_name("steam:578080"), "steam_578080");
        assert_eq!(dir_name("epic:a/b\\c.."), "epic_a_b_c__");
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
}

/// Steam's own stand-in for a game without portrait art is its wide header pasted into a 600x900 canvas, with
/// the rows above and below smeared. Real cover art never contains the header picture as it is, so: scale the
/// header to the cover's width and look for it in the cover. Returns the smallest mean difference (0..255).
pub fn header_match(cover: &image::DynamicImage, header: &image::DynamicImage) -> f32 {
    const W: u32 = 60;
    let ch = ((W as u64 * cover.height() as u64) / cover.width().max(1) as u64).max(1) as u32;
    let hh = ((W as u64 * header.height() as u64) / header.width().max(1) as u64).max(1) as u32;
    if hh >= ch {
        return 255.0;
    }
    let c = cover.resize_exact(W, ch, FilterType::Triangle).to_rgb8();
    let h = header.resize_exact(W, hh, FilterType::Triangle).to_rgb8();
    // a header with (almost) no picture in it matches any dark or flat cover by mean difference alone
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
                let (a, b) = (c.get_pixel(x, y + off).0, h.get_pixel(x, y).0);
                sum += (0..3).map(|i| (a[i] as i32 - b[i] as i32).unsigned_abs() as u64).sum::<u64>();
            }
        }
        let score = sum as f32 / (W * hh * 3) as f32;
        if score < best {
            (best, best_off) = (score, off);
        }
    }
    // Steam smears (blurs) the header's edge rows over the rest of the canvas: below and above the window every column
    // hardly changes from row to row. Real art has detail all over.
    let step = |y0: u32, y1: u32| -> f32 {
        let mut sum = 0u64;
        for x in 0..W {
            let (a, b) = (c.get_pixel(x, y0).0, c.get_pixel(x, y1).0);
            sum += (0..3).map(|i| (a[i] as i32 - b[i] as i32).unsigned_abs() as u64).sum::<u64>();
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

/// The `header.jpg` next to a Steam library cover (same folder, or one of its hash-named sub folders).
pub fn steam_header_beside(cover: &Path) -> Option<PathBuf> {
    // header.jpg, or a localised header_<language>.jpg, flat in the app folder or in one of its hash-named sub folders
    let is_header = |p: &Path| p.is_file() && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| { let n = n.to_ascii_lowercase(); n == "header.jpg" || (n.starts_with("header_") && n.ends_with(".jpg")) });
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
                if let Ok(sub) = fs::read_dir(&p) { found.extend(sub.flatten().map(|s| s.path()).filter(|s| is_header(s))); }
            } else if is_header(&p) {
                found.push(p);
            }
        }
        found.sort();
        if let Some(h) = found.into_iter().next() { return Some(h); }
    }
    None
}

fn decode(path: &Path) -> Option<image::DynamicImage> {
    ImageReader::open(path).ok()?.with_guessed_format().ok()?.lim().decode().ok()
}

/// Header match score of a cover against a Steam header picture (see [`header_match`]); None when either does not decode or the cover is not portrait.
pub fn placeholder_score_with(cover: &Path, header: &Path) -> Option<f32> {
    let (c, h) = (decode(cover)?, decode(header)?);
    (c.height() > c.width()).then(|| header_match(&c, &h))
}

/// [`placeholder_score_with`] against the header next to a Steam library cover.
pub fn placeholder_score(cover: &Path) -> Option<f32> {
    placeholder_score_with(cover, &steam_header_beside(cover)?)
}

/// True when `cover` is Steam's generated stand-in (its header pasted onto a smeared canvas): checked against
/// `header` when given, else against the header next to the cover.
pub fn is_steam_placeholder_cover_with(cover: &Path, header: Option<&Path>) -> bool {
    match header {
        Some(h) => placeholder_score_with(cover, h),
        None => placeholder_score(cover),
    }
    .is_some_and(|s| s < PLACEHOLDER_MAX_SCORE)
}

pub fn is_steam_placeholder_cover(cover: &Path) -> bool {
    is_steam_placeholder_cover_with(cover, None)
}

const PLACEHOLDER_MAX_SCORE: f32 = 15.0;
/// Largest mean vertical step (0..255, on the 60 px wide copy) in the smeared rows around the pasted header.
const MAX_SMEAR_STEP: f32 = 3.0;
/// A header whose luma deviation (on the 60 px copy) is below this has no picture to match.
const MIN_HEADER_STD: f32 = 4.0;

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
        let hd = RgbImage::from_fn(460, 215, |x, y| { let v = 8 + ((x / 60 + y / 40) % 3) as u8 * 12; Rgb([v, v, v + 2]) });
        let h = DynamicImage::ImageRgb8(hd.clone());
        // the synthetic stand-in of this dark header is still found
        assert!(header_match(&DynamicImage::ImageRgb8(stand_in_of(&hd)), &h) < PLACEHOLDER_MAX_SCORE);
        // a dark real cover with detail all over is close in mean difference but is not smeared
        let real = RgbImage::from_fn(600, 900, |x, y| { let v = 6 + ((x / 40 + y / 25) % 5) as u8 * 6; Rgb([v, v, v]) });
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
