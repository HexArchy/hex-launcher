//! Before/after crop: left = the original stretched with a plain smooth filter (what the screen would do), right = the enhanced file.
//!
//!   cargo run --release -p hex-store --example crop_compare -- <original> <enhanced> <out.png> [cx cy] (centre of the crop, 0..1)
use image::{imageops, GenericImageView, RgbImage};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 3 {
        eprintln!("usage: crop_compare <original> <enhanced> <out.png> [cx cy]");
        std::process::exit(2);
    }
    let (cx, cy): (f32, f32) = (a.get(3).and_then(|v| v.parse().ok()).unwrap_or(0.5), a.get(4).and_then(|v| v.parse().ok()).unwrap_or(0.5));
    let o = image::open(&a[0]).expect("original").to_rgb8();
    let e = image::open(&a[1]).expect("enhanced").to_rgb8();
    // show the enhanced picture at its own pixel size: a window of 800x600 device px, the same area of the original
    let (cw, ch) = (800u32.min(e.width()), 600u32.min(e.height()));
    let x = ((e.width() as f32 * cx) as i64 - cw as i64 / 2).clamp(0, (e.width() - cw) as i64) as u32;
    let y = ((e.height() as f32 * cy) as i64 - ch as i64 / 2).clamp(0, (e.height() - ch) as i64) as u32;
    let right = e.view(x, y, cw, ch).to_image();
    let fx = o.width() as f32 / e.width() as f32;
    let fy = o.height() as f32 / e.height() as f32;
    let (ox, oy, ow, oh) = ((x as f32 * fx) as u32, (y as f32 * fy) as u32, ((cw as f32 * fx) as u32).max(1), ((ch as f32 * fy) as u32).max(1));
    let (ow, oh) = (ow.min(o.width() - ox.min(o.width() - 1)), oh.min(o.height() - oy.min(o.height() - 1)));
    let left = imageops::resize(&o.view(ox, oy, ow, oh).to_image(), cw, ch, imageops::FilterType::Triangle);
    let mut out = RgbImage::new(cw * 2 + 8, ch);
    imageops::replace(&mut out, &left, 0, 0);
    imageops::replace(&mut out, &right, (cw + 8) as i64, 0);
    out.save(&a[2]).expect("save");
    println!("original {}x{}  enhanced {}x{}  crop {}x{} at {x},{y}", o.width(), o.height(), e.width(), e.height(), cw, ch);
}
