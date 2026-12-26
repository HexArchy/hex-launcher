//! The pictures of the overlay as PNG files, without a window: `overlay_shots <folder> [a picture of a game to lay them over]`.
//!
//! `overlay_shots cost <width> <height>` instead goes through the life of the helper on a screen of that size: closed, opened, a few
//! steps, closed. No window here either, the pictures lie in memory as they would for the screen. It says how much memory that takes, how
//! long opening and a step take, and how often it woke up while it was closed. A size a process: what the first one has loaded stays.
//!
//! `overlay_shots lines` prints what Hex would tell the helper, for a look at the real one over a program with a window:
//! `(echo <process>; overlay_shots lines; sleep 60) | hex-launcher --frames`, then Ctrl+Shift+H while that program is in front.

#[path = "sample/mod.rs"]
mod sample;

use hex_frames::{Live, Word};
use hex_platform::padread::PadFamily;
use hex_platform::surface::{Area, Part, Pixels, Scene};
use hex_platform::Platform;
use hex_play::menu::{Menu, Press};
use hex_play::paint::{self, Hand, Look};
use hex_play::wire::{Answer, Corner, Said, Setup};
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

/// `wide`: how many pixels of the screen it covers; the shade has a few columns for all of them.
fn lay(on: &mut Picture, p: &Pixels, (left, top): (u32, u32), wide: u32) {
    for y in 0..p.height {
        for x in 0..wide {
            let from = &p.bytes[(y * p.row + x * p.width / wide * 4) as usize..][..4];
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

#[cfg(not(any(windows, target_os = "macos")))]
fn cost(_: Area) -> Result<()> {
    Err("nothing is drawn on this system".into())
}

/// The real loop of the helper needs its own process; here its parts run in the same order, with the real keys and pads of this session.
#[cfg(any(windows, target_os = "macos"))]
fn cost(screen: Area) -> Result<()> {
    use hex_platform::padread::PadReader;
    use hex_platform::surface::{Key, Keys, OverlaySurface, Seen, Surface};
    use hex_play::wire::Tell;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    type Pressed = Arc<Mutex<Vec<Key>>>;
    /// Keys that are pressed by this program: nobody sits before it.
    struct Desk<D>(D, Pressed);
    struct Hands(Box<dyn Keys>, Pressed);
    impl<D: OverlaySurface> OverlaySurface for Desk<D> {
        fn support(&self) -> hex_platform::Support {
            self.0.support()
        }
        fn front(&self, of: &[u32]) -> Option<Seen> {
            self.0.front(of)
        }
        fn artist(&self) -> hex_platform::Result<Box<dyn hex_platform::surface::Artist>> {
            self.0.artist()
        }
        fn open(&self, a: Area, f: bool) -> hex_platform::Result<Box<dyn Surface>> {
            self.0.open(a, f)
        }
        fn keys(&self, call: bool) -> hex_platform::Result<Box<dyn Keys>> {
            Ok(Box::new(Hands(self.0.keys(call)?, self.1.clone())))
        }
    }
    impl Keys for Hands {
        // the keys of this PC are left alone
        fn steer(&mut self, _: bool) {}
        fn take(&mut self) -> Vec<Key> {
            self.0.take();
            std::mem::take(&mut self.1.lock().unwrap())
        }
        fn wait(&mut self, t: Option<Duration>) {
            self.0.wait(t);
        }
        fn bell(&self) -> hex_platform::surface::Bell {
            self.0.bell()
        }
    }

    println!("{} x {}", screen.width, screen.height);
    let pressed = Pressed::default();
    let desk = Desk(hex_platform::surface::rehearsal(screen), pressed.clone());
    let pads: &dyn PadReader = Platform::shared().pads();
    let say = |what: &str| println!("  {what}: {} MB of its own", sample::memory());
    say("start");
    let mut b = hex_play::Beside::new(&desk, pads, || 1_000_000_000);
    b.tell(Tell::Setup(Box::new(sample::setup())));
    b.tell(Tell::Page(sample::page()));
    b.of(&[1]);
    b.step(Instant::now(), None, &mut |_| {});
    // a pad that is just waking up is looked for in the first seconds
    let from = Instant::now();
    while b.wait().is_some() && from.elapsed() < Duration::from_secs(8) {
        std::thread::sleep(Duration::from_millis(50));
        b.step(Instant::now(), None, &mut |_| {});
    }
    say("closed, never opened");
    println!("  closed it looks again: {}", b.wait().map_or("never, a key or the bell wakes it".into(), |w| format!("every {w:?}, there is a pad")));
    let press = |b: &mut hex_play::Beside, k: Key| {
        pressed.lock().unwrap().push(k);
        let (t, c) = (Instant::now(), sample::cpu());
        b.step(t, None, &mut |_| {});
        (t.elapsed(), sample::cpu() - c)
    };
    for round in ["first", "second"] {
        let (t, cpu) = press(&mut b, Key::Call);
        if !b.is_open() {
            return Err("it did not open".into());
        }
        println!("  the {round} opening: {t:.1?}, processor {cpu:?}");
        say("open");
        for (what, k) in
            [("next card", Key::Right), ("back to the friends", Key::Left), ("the friends behind it", Key::Yes), ("next friend", Key::Down), ("back", Key::No)]
        {
            println!("  {what}: {:.1?}", press(&mut b, k).0);
        }
        say("after some steps");
        press(&mut b, Key::Call);
        say("closed");
    }
    // like the helper's own loop, only that somebody counts
    let ring = b.bell().ok_or("no keys")?;
    let (from, mut woken) = (Instant::now(), 0);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(10));
        ring.ring();
    });
    let used = sample::cpu();
    while from.elapsed() < Duration::from_millis(9990) {
        b.sleep(None);
        if from.elapsed() < Duration::from_millis(9990) {
            woken += 1;
        }
        b.step(Instant::now(), None, &mut |_| {});
    }
    println!("  closed for 10 s: woke up {woken} times, processor {:?}", sample::cpu() - used);
    say("at the end");
    Ok(())
}

fn main() -> Result<()> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    if words.first().is_some_and(|w| w == "cost") {
        let n = |i: usize| words.get(i).and_then(|w| w.parse().ok()).ok_or("a width and a height, please");
        return cost(Area { left: 0, top: 0, width: n(1)?, height: n(2)? });
    }
    if words.first().is_some_and(|w| w == "lines") {
        let setup = Setup { stats: false, ..sample::setup() };
        for t in [hex_play::wire::Tell::Setup(Box::new(setup)), hex_play::wire::Tell::Page(sample::page())] {
            println!("{}", serde_json::to_string(&t)?);
        }
        return Ok(());
    }
    let mut args = words.into_iter().map(PathBuf::from);
    let folder = args.next().ok_or("a folder, please")?;
    let game = args.next().map(|p| read(&p)).transpose()?;
    let desk = Platform::shared().overlay();
    println!("before: {} MB", sample::memory());
    let began = Instant::now();
    let mut artist = desk.artist()?;
    let mut shot = |name: &str, scene: &Scene, size: (u32, u32), at: (u32, u32)| -> Result<()> {
        let mut on = under(game.as_ref(), size);
        let (t, c) = (Instant::now(), sample::cpu());
        for s in &scene.sheets {
            artist.draw(s, &mut |_| Ok(()))?;
        }
        let (first, cpu) = (t.elapsed(), sample::cpu() - c);
        for s in &scene.sheets {
            artist.draw(s, &mut |p| {
                lay(&mut on, p, (at.0 + s.at.left as u32, at.1 + s.at.top as u32), s.at.width);
                Ok(())
            })?;
        }
        let pixels = scene.sheets.iter().map(|s| u64::from(s.size().0) * u64::from(s.size().1) * 4).sum::<u64>() / 1024;
        println!("{name}: {first:?} (processor {cpu:?}), {} sheets of {pixels} KB, {} MB", scene.sheets.len(), sample::memory());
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
    let answered = |keys: &[Press], a: Answer| {
        let mut m = Menu::new(sample::page());
        let said = keys.iter().filter_map(|k| m.press(*k).say).last();
        if let Some(Said::Invite { who } | Said::Join { who }) = said {
            m.answer(Answer { who, ..a });
        }
        m
    };
    let invited = Answer {
        head: "Приглашение скопировано".into(),
        note: "Оно появится в строке чата. Отправьте клавишей Enter".into(),
        write: true,
        ..Answer::default()
    };
    use Press::{Down, Right, Yes};
    let xbox = Hand::Pad(PadFamily::Xbox);
    for (name, menu, hand, live, size) in [
        ("real-2-overlay", keyed(&[]), xbox, None, full),
        ("real-3-button", keyed(&[Down]), Hand::Pad(PadFamily::Sony), Some(live), full),
        ("real-4-lines", keyed(&[Right, Yes]), Hand::Keys, None, full),
        ("real-5-sound", keyed(&[Down, Right, Right, Right, Yes]), xbox, None, full),
        ("real-6-quit", keyed(&[Down, Right, Right, Right, Right, Yes]), Hand::Pad(PadFamily::Nintendo), None, full),
        ("real-7-child", Menu::new(sample::child()), xbox, None, full),
        ("real-12-friends", keyed(&[Yes, Down]), xbox, None, full),
        ("real-13-friend", keyed(&[Yes, Yes]), xbox, None, full),
        ("real-15-call", keyed(&[Right]), xbox, None, full),
        ("real-16-call-lines", keyed(&[Right, Yes]), xbox, None, full),
        ("real-18-trophies", keyed(&[Right, Right, Right, Yes]), xbox, None, full),
        ("real-17-beside", keyed(&[Right, Right, Yes]), xbox, None, full),
        ("real-14-invited", answered(&[Yes, Yes, Down, Yes], invited), xbox, None, full),
        ("real-8-deck", keyed(&[]), xbox, None, (1280, 800)),
        ("real-9-wide", keyed(&[]), xbox, None, (3440, 1440)),
        ("real-10-4k", keyed(&[]), xbox, None, (3840, 2160)),
    ] {
        let scene = look(&menu, &setup, hand, live, size, &mut measure);
        assert!(scene.sheets.iter().any(|s| s.part == Part::Hints));
        shot(name, &scene, size, (0, 0))?;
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
