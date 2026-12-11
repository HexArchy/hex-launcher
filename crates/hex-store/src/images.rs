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
    let img = match ImageReader::open(src).and_then(|r| r.with_guessed_format()).map(|r| r.decode()) {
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
