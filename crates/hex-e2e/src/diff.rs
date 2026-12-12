//! Perceptual screenshot diff: compares 8x8 pixel blocks by their mean luma/colour difference, so single-pixel
//! anti-aliasing noise is ignored but moved or changed UI is not.
use crate::cdp::Res;
use std::io::Cursor;

pub struct Img {
    pub w: u32,
    pub h: u32,
    /// 3 bytes per pixel
    pub rgb: Vec<u8>,
}

pub struct Diff {
    /// percent of 8x8 blocks that changed
    pub changed_pct: f64,
    pub changed_blocks: usize,
    pub total_blocks: usize,
    /// PNG: dimmed actual image with changed blocks in red
    pub image: Vec<u8>,
}

const BLOCK: u32 = 8;
/// mean absolute channel difference (0..255) of a block that counts as changed
const BLOCK_LIMIT: f64 = 5.0;

pub fn decode(bytes: &[u8]) -> Res<Img> {
    let mut dec = png::Decoder::new(Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND);
    let mut r = dec.read_info()?;
    let mut buf = vec![0u8; r.output_buffer_size().ok_or("png too large")?];
    let info = r.next_frame(&mut buf)?;
    if info.bit_depth != png::BitDepth::Eight {
        return Err("only 8-bit PNG is supported".into());
    }
    let n = match info.color_type {
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        _ => return Err("unexpected PNG colour type".into()),
    };
    let mut rgb = Vec::with_capacity((info.width * info.height * 3) as usize);
    for px in buf[..info.buffer_size()].chunks_exact(n) {
        match n {
            1 | 2 => rgb.extend_from_slice(&[px[0], px[0], px[0]]),
            _ => rgb.extend_from_slice(&px[..3]),
        }
    }
    Ok(Img { w: info.width, h: info.height, rgb })
}

pub fn encode(img: &Img) -> Res<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, img.w, img.h);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()?.write_image_data(&img.rgb)?;
    }
    Ok(out)
}

/// Both images must have the same size (the caller checks).
pub fn compare(base: &Img, actual: &Img) -> Res<Diff> {
    if base.w != actual.w || base.h != actual.h {
        return Err(format!("size differs: baseline {}x{}, actual {}x{}", base.w, base.h, actual.w, actual.h).into());
    }
    let (w, h) = (base.w, base.h);
    let (bw, bh) = (w.div_ceil(BLOCK), h.div_ceil(BLOCK));
    let mut out = Img { w, h, rgb: actual.rgb.iter().map(|v| v / 3).collect() };
    let mut changed = 0usize;
    for by in 0..bh {
        for bx in 0..bw {
            let (x0, y0) = (bx * BLOCK, by * BLOCK);
            let (x1, y1) = ((x0 + BLOCK).min(w), (y0 + BLOCK).min(h));
            let (mut sum, mut cnt) = (0u64, 0u64);
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = ((y * w + x) * 3) as usize;
                    for c in 0..3 {
                        sum += (base.rgb[i + c] as i32 - actual.rgb[i + c] as i32).unsigned_abs() as u64;
                    }
                    cnt += 3;
                }
            }
            if (sum as f64 / cnt as f64) > BLOCK_LIMIT {
                changed += 1;
                for y in y0..y1 {
                    for x in x0..x1 {
                        let i = ((y * w + x) * 3) as usize;
                        let d: i32 = (0..3).map(|c| (base.rgb[i + c] as i32 - actual.rgb[i + c] as i32).abs()).sum();
                        if d > 24 {
                            out.rgb[i] = 255;
                            out.rgb[i + 1] = 40;
                            out.rgb[i + 2] = 40;
                        }
                    }
                }
            }
        }
    }
    let total = (bw * bh) as usize;
    Ok(Diff { changed_pct: changed as f64 * 100.0 / total as f64, changed_blocks: changed, total_blocks: total, image: encode(&out)? })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(w: u32, h: u32, v: u8) -> Img {
        Img { w, h, rgb: vec![v; (w * h * 3) as usize] }
    }

    #[test]
    fn identical_images_do_not_differ() {
        let d = compare(&flat(64, 64, 30), &flat(64, 64, 30)).unwrap();
        assert_eq!(d.changed_blocks, 0);
    }

    #[test]
    fn single_noisy_pixel_is_ignored_but_a_moved_block_is_not() {
        let a = flat(64, 64, 30);
        let mut b = flat(64, 64, 30);
        b.rgb[0] = 255; // one pixel: averaged away
        assert_eq!(compare(&a, &b).unwrap().changed_blocks, 0);
        for y in 0..16 {
            for x in 0..16 {
                let i = ((y * 64 + x) * 3) as usize;
                b.rgb[i..i + 3].copy_from_slice(&[200, 200, 200]);
            }
        }
        let d = compare(&a, &b).unwrap();
        assert_eq!(d.changed_blocks, 4);
        assert!(d.changed_pct > 6.0 && d.changed_pct < 6.5);
    }

    #[test]
    fn size_mismatch_is_an_error_and_png_round_trips() {
        assert!(compare(&flat(8, 8, 0), &flat(16, 8, 0)).is_err());
        let img = flat(10, 7, 99);
        let back = decode(&encode(&img).unwrap()).unwrap();
        assert_eq!((back.w, back.h, back.rgb), (10, 7, img.rgb));
    }
}
