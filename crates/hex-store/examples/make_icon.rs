//! Draws the Hex Launcher app icon: cargo run -p hex-store --example make_icon -- <out-dir>
//! Writes icon.png (256), 32x32.png, icon.ico (PNG-compressed entries 16..256).
use image::{ImageBuffer, ImageEncoder, Rgba, RgbaImage};

fn seg_dist(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((px - a.0) * dx + (py - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    ((px - a.0 - t * dx).powi(2) + (py - a.1 - t * dy).powi(2)).sqrt()
}

fn render(size: u32) -> RgbaImage {
    let ss = 4u32;
    let n = size * ss;
    let mut img: RgbaImage = ImageBuffer::new(size, size);
    let (plate, ink) = ([11.0f32, 11.0, 13.0], [255.0f32, 255.0, 255.0]);
    // pointy-top regular hexagon, outline only
    let (rad, half_w) = (0.30f32, 0.034f32);
    let verts: Vec<(f32, f32)> = (0..6)
        .map(|i| {
            let a = (-90.0 + 60.0 * i as f32).to_radians();
            (0.5 + rad * a.cos(), 0.5 + rad * a.sin())
        })
        .collect();
    for y in 0..size {
        for x in 0..size {
            let (mut acc, mut cov) = ([0.0f32; 3], 0.0f32);
            for sy in 0..ss {
                for sx in 0..ss {
                    let u = (x * ss + sx) as f32 / n as f32;
                    let v = (y * ss + sy) as f32 / n as f32;
                    // rounded square plate
                    let (cx, cy, hw, r) = (u - 0.5, v - 0.5, 0.46f32, 0.22f32);
                    let qx = cx.abs() - (hw - r);
                    let qy = cy.abs() - (hw - r);
                    let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r;
                    if d > 0.0 {
                        continue;
                    }
                    let dh = (0..6).map(|i| seg_dist(u, v, verts[i], verts[(i + 1) % 6])).fold(f32::MAX, f32::min);
                    let col = if dh < half_w { ink } else { plate };
                    for i in 0..3 {
                        acc[i] += col[i];
                    }
                    cov += 1.0;
                }
            }
            let total = (ss * ss) as f32;
            if cov > 0.0 {
                let p = Rgba([(acc[0] / cov) as u8, (acc[1] / cov) as u8, (acc[2] / cov) as u8, (cov / total * 255.0) as u8]);
                img.put_pixel(x, y, p);
            }
        }
    }
    img
}

fn png(img: &RgbaImage) -> Vec<u8> {
    let mut out = Vec::new();
    image::codecs::png::PngEncoder::new(&mut out)
        .write_image(img.as_raw(), img.width(), img.height(), image::ExtendedColorType::Rgba8)
        .unwrap();
    out
}

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("out dir"));
    std::fs::create_dir_all(&dir).unwrap();
    let sizes = [16u32, 24, 32, 48, 64, 128, 256];
    let pngs: Vec<(u32, Vec<u8>)> = sizes.iter().map(|&s| (s, png(&render(s)))).collect();
    std::fs::write(dir.join("icon.png"), &pngs[6].1).unwrap();
    std::fs::write(dir.join("32x32.png"), &pngs[2].1).unwrap();
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut offset = 6 + 16 * sizes.len();
    for (s, data) in &pngs {
        let b = if *s >= 256 { 0 } else { *s as u8 };
        ico.extend([b, b, 0, 0, 1, 0, 32, 0]);
        ico.extend((data.len() as u32).to_le_bytes());
        ico.extend((offset as u32).to_le_bytes());
        offset += data.len();
    }
    for (_, d) in &pngs {
        ico.extend(d);
    }
    std::fs::write(dir.join("icon.ico"), ico).unwrap();
}
