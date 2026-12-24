//! The pictures of the overlay as PNG files, without a window: `overlay_shots <folder> [a picture of a game to lay them over]`.
//! Also says how long drawing takes and how much memory it needs.

#[path = "sample/mod.rs"]
mod sample;

use hex_frames::{Live, Word};
use hex_platform::padread::PadFamily;
use hex_platform::surface::{Area, Pixels, Scene};
use hex_platform::Platform;
use hex_play::menu::{Menu, Press};
use hex_play::paint::{self, Hand, Look};
use hex_play::wire::{Corner, Setup};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::Instant;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

struct Picture {
    size: (u32, u32),
    rgb: Vec<u8>,
}

fn read(path: &Path) -> Result<Picture> {
    let mut d = png::Decoder::new(std::io::BufReader::new(File::open(path)?));
    d.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = d.read_info()?;
    let mut bytes = vec![0; r.output_buffer_size().ok_or("too large")?];
    let info = r.next_frame(&mut bytes)?;
    let step = info.color_type.samples();
    if step < 3 {
        return Err("no colours".into());
    }
    Ok(Picture { size: (info.width, info.height), rgb: bytes.chunks_exact(step).flat_map(|p| [p[0], p[1], p[2]]).collect() })
}

/// The game stretched to `size`, or grey.
fn under(game: Option<&Picture>, size: (u32, u32)) -> Picture {
    let mut rgb = vec![96; (size.0 * size.1 * 3) as usize];
    if let Some(g) = game {
        for (i, p) in rgb.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            let (x, y) = (i as u32 % size.0 * g.size.0 / size.0, i as u32 / size.0 * g.size.1 / size.1);
            p.copy_from_slice(&g.rgb[((y * g.size.0 + x) * 3) as usize..][..3]);
        }
    }
    Picture { size, rgb }
}

fn lay(on: &mut Picture, p: &Pixels, (left, top): (u32, u32)) {
    for y in 0..p.height {
        for x in 0..p.width {
            let from = &p.bytes[(y * p.row + x * 4) as usize..][..4];
            let to = &mut on.rgb[(((y + top) * on.size.0 + x + left) * 3) as usize..][..3];
            for c in 0..3 {
                let rest = u32::from(to[c]) * (255 - u32::from(from[3])) / 255;
                to[c] = (u32::from(from[2 - c]) + rest).min(255) as u8;
            }
        }
    }
}

fn write(path: PathBuf, p: &Picture) -> Result<()> {
    let mut e = png::Encoder::new(std::io::BufWriter::new(File::create(path)?), p.size.0, p.size.1);
    e.set_color(png::ColorType::Rgb);
    e.write_header()?.write_image_data(&p.rgb)?;
    Ok(())
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1).map(PathBuf::from);
    let folder = args.next().ok_or("a folder, please")?;
    let game = args.next().map(|p| read(&p)).transpose()?;
    let desk = Platform::shared().overlay();
    println!("before: {} MB", sample::memory());
    let began = Instant::now();
    let mut artist = desk.artist()?;
    let mut shot = |name: &str, scene: &Scene, size: (u32, u32), at: (u32, u32)| -> Result<()> {
        let mut on = under(game.as_ref(), size);
        let (t, c) = (Instant::now(), sample::cpu());
        artist.draw(scene, &mut |_| Ok(()))?;
        let (first, cpu) = (t.elapsed(), sample::cpu() - c);
        let t = Instant::now();
        artist.draw(scene, &mut |p| {
            lay(&mut on, p, at);
            Ok(())
        })?;
        println!("{name}: {first:?} (processor {cpu:?}), {} MB; again with laying over: {:?}", sample::memory(), t.elapsed());
        write(folder.join(format!("{name}.png")), &on)
    };

    let live = Live { fps: 118.0, lost: Some(0.004), word: Some(Word::Smooth) };
    let mut ruler = desk.artist()?;
    let mut measure = |t: &str, s: f32, b: bool| ruler.width(t, s, b);
    let now = 47 * 60 + 18 * 3600;
    let look = |menu: &Menu, setup: &Setup, hand, live, size, measure: &mut dyn FnMut(&str, f32, bool) -> f32| {
        paint::overlay(&Look { menu, setup, hand, live, now }, size, measure)
    };
    let full = (1920, 1080);
    let setup = sample::setup();
    let keyed = |keys: &[Press]| {
        let mut m = Menu::new(sample::page());
        keys.iter().for_each(|k| {
            m.press(*k);
        });
        m
    };
    use Press::{Down, Right, Yes};
    let xbox = Hand::Pad(PadFamily::Xbox);
    for (name, menu, hand, live, size) in [
        ("real-2-overlay", keyed(&[]), xbox, None, full),
        ("real-3-button", keyed(&[Down, Right]), Hand::Pad(PadFamily::Sony), Some(live), full),
        ("real-4-lines", keyed(&[Right, Yes]), Hand::Keys, None, full),
        ("real-5-sound", keyed(&[Down, Right, Right, Right, Yes]), xbox, None, full),
        ("real-6-quit", keyed(&[Down, Right, Right, Right, Right, Yes]), Hand::Pad(PadFamily::Nintendo), None, full),
        ("real-7-child", Menu::new(sample::child()), xbox, None, full),
        ("real-8-deck", keyed(&[]), xbox, None, (1280, 800)),
        ("real-9-wide", keyed(&[]), xbox, None, (3440, 1440)),
        ("real-10-4k", keyed(&[]), xbox, None, (3840, 2160)),
    ] {
        shot(name, &look(&menu, &setup, hand, live, size, &mut measure), size, (0, 0))?;
    }
    let large = Setup { text: 1.25, ..setup.clone() };
    shot("real-11-large-text", &look(&keyed(&[]), &large, xbox, None, full, &mut measure), full, (0, 0))?;
    for (name, corner) in [("real-1-counter", Corner::TopLeft), ("real-1-counter-right", Corner::BottomRight)] {
        let screen = Area { left: 0, top: 0, width: full.0, height: full.1 };
        let area = paint::counter_area(screen, corner, &setup, &mut measure);
        let scene = paint::counter(&live, screen, corner, area, &setup, &mut measure);
        shot(name, &scene, full, (area.left as u32, area.top as u32))?;
    }
    println!("all of it: {:?}", began.elapsed());
    Ok(())
}
