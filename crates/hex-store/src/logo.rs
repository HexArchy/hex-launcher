//! "Is this picture a logo / wordmark instead of key art?" - the guard every background (hero) candidate goes through.
//!
//! Some launchers (Epic via Playnite, Battle.net, user imports) hand over a game's title lettering as its "background": white
//! letters on a transparent PNG, which turns into huge black-and-white shapes once the alpha is dropped or the picture is
//! stretched over the whole screen. Real key art never looks like that, so the test is generic (no game names):
//!
//! * a large share of the pixels is transparent, or
//! * nearly every pixel is near-pure black or near-pure white and almost nothing has any colour, or
//!
//! The pixel statistics run on a strided sample of the full-resolution picture (no smoothing, so thin letters keep their
//! pure black/white pixels).

use image::{DynamicImage, GenericImageView};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

/// About this many pixels are looked at, whatever the picture size.
const SAMPLES: u32 = 48_000;
/// Share of transparent pixels (alpha < 32) from which a picture is a cut-out logo.
const TRANSPARENT_SHARE: f32 = 0.40;
/// Share of near-pure black plus near-pure white pixels ...
const EXTREME_SHARE: f32 = 0.90;
/// ... together with at most this share of coloured pixels makes a monochrome logo.
const COLOUR_SHARE: f32 = 0.03;

/// The verdict for an already decoded picture.
pub fn looks_like_logo(img: &DynamicImage) -> bool {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return false;
    }
    let rgba = img.to_rgba8();
    let step = (((w as u64 * h as u64) / SAMPLES as u64) as f64).sqrt().ceil().max(1.0) as u32;
    let (mut n, mut clear, mut extreme, mut colour) = (0u32, 0u32, 0u32, 0u32);
    let mut y = step / 2;
    while y < h {
        let mut x = step / 2;
        while x < w {
            let [r, g, b, a] = rgba.get_pixel(x, y).0;
            n += 1;
            if a < 32 {
                clear += 1;
            } else {
                let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
                if mn >= 235 || mx <= 24 {
                    extreme += 1;
                }
                if mx - mn >= 40 {
                    colour += 1;
                }
            }
            x += step;
        }
        y += step;
    }
    if n == 0 {
        return false;
    }
    let nf = n as f32;
    if clear as f32 / nf >= TRANSPARENT_SHARE {
        return true;
    }
    let opaque = (n - clear).max(1) as f32;
    (extreme as f32 / opaque) >= EXTREME_SHARE && (colour as f32 / opaque) <= COLOUR_SHARE
}

/// Decodes `path` and judges it. `None`: the file cannot be read as a picture (not a logo verdict, just no verdict).
pub fn check_file(path: &Path) -> Option<bool> {
    let img = crate::images::decode(path)?;
    Some(looks_like_logo(&img))
}

/// Modification time (seconds) and length: what a verdict rests on.
pub fn stamp(path: &Path) -> Option<(u64, i64)> {
    let m = std::fs::metadata(path).ok()?;
    let t = m.modified().ok()?.duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    Some((m.len(), t))
}

static MEMO: Mutex<Option<HashMap<PathBuf, ((u64, i64), bool)>>> = Mutex::new(None);

/// [`check_file`] remembered for this run (keyed by path, length and mtime). A picture that cannot be decoded counts as no logo.
pub fn is_logo_file(path: &Path) -> bool {
    let Some(st) = stamp(path) else { return false };
    if let Ok(g) = MEMO.lock() {
        if let Some((s, v)) = g.as_ref().and_then(|m| m.get(path)) {
            if *s == st {
                return *v;
            }
        }
    }
    let v = check_file(path).unwrap_or(false);
    if let Ok(mut g) = MEMO.lock() {
        g.get_or_insert_with(HashMap::new).insert(path.to_path_buf(), (st, v));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage, Rgba, RgbaImage};

    /// White block letters on `bg`.
    fn wordmark(bg: Rgba<u8>) -> RgbaImage {
        let mut im = RgbaImage::from_pixel(1976, 551, bg);
        for (i, x0) in [200u32, 520, 840, 1160, 1480].iter().enumerate() {
            for y in 150..400 {
                for x in *x0..*x0 + 220 {
                    // a hollow box per "letter": thick strokes, like a heavy wordmark
                    let inner = x > *x0 + 70 && x < *x0 + 150 && y > 220 && y < 330 && i % 2 == 0;
                    if !inner {
                        im.put_pixel(x, y, Rgba([255, 255, 255, 255]));
                    }
                }
            }
        }
        im
    }

    /// A busy, colourful "key art" stand-in: gradients with noise-like stripes.
    fn art() -> RgbImage {
        RgbImage::from_fn(1920, 1080, |x, y| Rgb([((x * 7 + y * 3) % 256) as u8, ((x / 3 + y * 5) % 256) as u8, ((x * y / 997) % 256) as u8]))
    }

    #[test]
    fn white_letters_on_transparent_are_a_logo() {
        assert!(looks_like_logo(&DynamicImage::ImageRgba8(wordmark(Rgba([0, 0, 0, 0])))));
    }

    #[test]
    fn white_letters_on_flattened_black_are_a_logo() {
        // what the transparent logo becomes once the alpha is dropped (JPEG): the huge black-and-white shapes of the bug
        assert!(looks_like_logo(&DynamicImage::ImageRgba8(wordmark(Rgba([0, 0, 0, 255])))));
    }

    #[test]
    fn black_letters_on_white_are_a_logo() {
        let mut im = wordmark(Rgba([255, 255, 255, 255]));
        for p in im.pixels_mut() {
            if p.0 == [255, 255, 255, 255] {
                *p = Rgba([0, 0, 0, 255]);
            } else {
                *p = Rgba([255, 255, 255, 255]);
            }
        }
        assert!(looks_like_logo(&DynamicImage::ImageRgba8(im)));
    }

    #[test]
    fn flat_white_or_black_picture_is_not_usable_art() {
        assert!(looks_like_logo(&DynamicImage::ImageRgb8(RgbImage::from_pixel(640, 360, Rgb([255, 255, 255])))));
        assert!(looks_like_logo(&DynamicImage::ImageRgb8(RgbImage::from_pixel(640, 360, Rgb([0, 0, 0])))));
    }

    #[test]
    fn colourful_art_is_not_a_logo() {
        assert!(!looks_like_logo(&DynamicImage::ImageRgb8(art())));
    }

    #[test]
    fn dark_scene_with_colour_is_not_a_logo() {
        // 80 % black, a coloured lit area: a night scene, not lettering
        let im = RgbImage::from_fn(1920, 1080, |x, y| if x > 1500 && y < 700 { Rgb([200, ((x + y) % 200) as u8, 60]) } else { Rgb([4, 4, 6]) });
        assert!(!looks_like_logo(&DynamicImage::ImageRgb8(im)));
    }

    #[test]
    fn opaque_art_with_a_small_transparent_corner_is_fine() {
        let mut im = DynamicImage::ImageRgb8(art()).to_rgba8();
        for y in 0..200 {
            for x in 0..300 {
                im.put_pixel(x, y, Rgba([0, 0, 0, 0]));
            }
        }
        assert!(!looks_like_logo(&DynamicImage::ImageRgba8(im)));
    }

    #[test]
    fn files_are_judged_and_remembered() {
        let d = std::env::temp_dir().join(format!("hex-logo-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (a, b) = (d.join("logo.png"), d.join("art.jpg"));
        wordmark(Rgba([0, 0, 0, 0])).save(&a).unwrap();
        art().save(&b).unwrap();
        assert_eq!(check_file(&a), Some(true));
        assert_eq!(check_file(&b), Some(false));
        assert!(is_logo_file(&a) && is_logo_file(&a));
        assert!(!is_logo_file(&b));
        assert!(!is_logo_file(&d.join("missing.png")));
        assert_eq!(check_file(&d.join("missing.png")), None);
        let _ = std::fs::remove_dir_all(&d);
    }
}
