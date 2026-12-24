use hex_setup::host::{Outcome, Report, Why};
use hex_setup::preview::{Clock, Pretend, Script};
use hex_setup::show::{Look, Screen, Show};
use hex_setup::text::Lang;
use hex_setup::win::gfx::Gfx;
use std::path::{Path, PathBuf};

fn save(path: &Path, w: u32, h: u32, rgba: &[u8]) {
    let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path).unwrap()), w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(rgba).unwrap();
}

struct Take {
    gfx: Gfx,
    size: (u32, u32),
}

impl Take {
    fn shot(&mut self, show: &Show) -> Vec<u8> {
        self.gfx.resize(self.size).unwrap();
        self.gfx.draw(&show.scene(), true).unwrap();
        self.gfx.pixels().unwrap().2
    }
}

/// A computer whose work goes exactly as fast as the pictures are taken.
struct Paced(Pretend, f32);
impl hex_setup::host::Host for Paced {
    fn facts(&mut self, d: Option<&Path>) -> hex_setup::host::Facts {
        self.0.facts(d)
    }
    fn close_hex(&mut self) {}
    fn begin(&mut self, _: &hex_setup::host::Order) -> Box<dyn hex_setup::host::Job> {
        Box::new(Script { clock: Clock::Steps(0.0, self.1), ends: self.0.ends.clone() })
    }
    fn log(&self) -> PathBuf {
        self.0.log()
    }
}

const DT: f32 = 1.0 / 60.0;

fn show(lang: Lang, installed: Option<&str>, ends: Outcome, calm: bool, contrast: bool) -> Show {
    Show::new(Box::new(Paced(Pretend { installed: installed.map(Into::into), ends }, DT)), "0.5.0", Look { lang, calm, contrast, preview: false })
}

fn run(s: &mut Show, secs: f32) {
    for _ in 0..(secs / DT).round() as usize {
        s.step(DT);
    }
}

fn sheet(path: &Path, tiles: &[Vec<u8>], (w, h): (u32, u32), cols: usize) {
    let gap = 6;
    let rows = tiles.len().div_ceil(cols);
    let (sw, sh) = (cols * (w as usize + gap) + gap, rows * (h as usize + gap) + gap);
    let mut out = vec![40u8; sw * sh * 4];
    for (i, t) in tiles.iter().enumerate() {
        let (x, y) = (gap + (i % cols) * (w as usize + gap), gap + (i / cols) * (h as usize + gap));
        for r in 0..h as usize {
            let (d, s) = (((y + r) * sw + x) * 4, r * w as usize * 4);
            out[d..d + w as usize * 4].copy_from_slice(&t[s..s + w as usize * 4]);
        }
    }
    save(path, sw as u32, sh as u32, &out);
}

/// 16 bits with dither: the tails are long and quiet.
fn wav(path: &Path, v: &[[f32; 2]]) {
    let mut b = Vec::with_capacity(44 + v.len() * 4);
    let bytes = (v.len() * 4) as u32;
    b.extend(b"RIFF");
    b.extend((36 + bytes).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend([1u16, 2].iter().flat_map(|x| x.to_le_bytes()));
    b.extend([48_000u32, 192_000].iter().flat_map(|x| x.to_le_bytes()));
    b.extend([4u16, 16].iter().flat_map(|x| x.to_le_bytes()));
    b.extend(b"data");
    b.extend(bytes.to_le_bytes());
    let mut seed = 1u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) as f32 / 65_536.0
    };
    for x in v.iter().flatten() {
        b.extend(((x * 32_767.0 + noise() - noise()).round() as i16).to_le_bytes());
    }
    std::fs::write(path, b).unwrap();
}

fn film(take: &mut Take, lang: Lang, dir: &Path) {
    use hex_setup::show::{Effect, Id};
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let mut s = show(lang, None, Outcome::Done { webview: true }, false, false);
    let mut sounds: Vec<(f32, hex_setup::show::Sound)> = vec![];
    let mut t = 0.0f32;
    let mut roll = |s: &mut Show, secs: f32| {
        for _ in 0..(secs / DT).round() as usize {
            s.step(DT);
            sounds.extend(s.effects().into_iter().filter_map(|e| if let Effect::Sound(x) = e { Some((t, x)) } else { None }));
            out.write_all(&take.shot(s)).unwrap();
            t += DT;
        }
    };
    roll(&mut s, 4.6);
    s.key(hex_setup::show::Key::Right);
    roll(&mut s, 0.9);
    s.invoke(Id::Second);
    roll(&mut s, 2.2);
    s.key(hex_setup::show::Key::Back);
    roll(&mut s, 1.1);
    s.invoke(Id::Primary);
    while s.screen() != Screen::Finish {
        roll(&mut s, 0.1);
    }
    roll(&mut s, 5.5);
    s.invoke(Id::Primary);
    roll(&mut s, 0.9);
    let rate = hex_setup::synth::RATE as f32;
    let mut mix = vec![[0.0f32; 2]; (t * rate) as usize];
    for (at, x) in sounds {
        for (o, v) in mix[(at * rate) as usize..].iter_mut().zip(hex_setup::synth::render(x)) {
            o[0] += v[0];
            o[1] += v[1];
        }
    }
    let n = mix.len();
    for (i, f) in mix.iter_mut().enumerate() {
        let k = ((n - i) as f32 / (0.7 * rate)).min(1.0);
        *f = f.map(|x| x * k);
    }
    wav(&dir.join("film.wav"), &mix);
}

pub fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (what, dir) = (a.get(1).map_or("screens", String::as_str), PathBuf::from(a.get(2).map_or("out", String::as_str)));
    std::fs::create_dir_all(&dir).unwrap();
    let opt = |n: &str| a.iter().position(|x| x == n).and_then(|i| a.get(i + 1));
    let k: f32 = opt("--scale").map_or(1.0, |v| v.parse().unwrap());
    let lang = a.iter().find_map(|x| Lang::ALL.into_iter().find(|l| x.strip_prefix("--") == Some(l.code()))).unwrap_or(Lang::Ru);
    let (calm, contrast) = (a.iter().any(|x| x == "--calm"), a.iter().any(|x| x == "--contrast"));
    let size = ((1280.0 * k) as u32, (720.0 * k) as u32);
    let mut take = Take { gfx: Gfx::in_memory().unwrap(), size };
    let done = Outcome::Done { webview: true };
    match what {
        "opening" => {
            let mut s = show(lang, None, done, calm, contrast);
            let mut tiles = vec![];
            for _ in 0..24 {
                run(&mut s, 0.15);
                tiles.push(take.shot(&s));
            }
            sheet(&dir.join("opening.png"), &tiles, size, 6);
        }
        "finish" => {
            let mut s = show(lang, None, done, calm, contrast);
            run(&mut s, 4.0);
            s.jump(Screen::Working, None);
            run(&mut s, 9.6);
            let mut tiles = vec![];
            for _ in 0..24 {
                run(&mut s, 0.15);
                tiles.push(take.shot(&s));
            }
            sheet(&dir.join("finish.png"), &tiles, size, 6);
        }
        "screens" => {
            let only = opt("--only");
            let mut one = |name: &str, f: &mut dyn FnMut() -> Show| {
                if only.is_none_or(|o| o == name) {
                    let s = f();
                    let px = take.shot(&s);
                    save(&dir.join(format!("{name}.png")), size.0, size.1, &px);
                }
            };
            let ready = |installed: Option<&str>, ends: Outcome| {
                let mut s = show(lang, installed, ends, calm, contrast);
                run(&mut s, 5.0);
                s
            };
            one("open-09", &mut || {
                let mut s = show(lang, None, done.clone(), calm, contrast);
                run(&mut s, 0.9);
                s
            });
            one("open-13", &mut || {
                let mut s = show(lang, None, done.clone(), calm, contrast);
                run(&mut s, 1.3);
                s
            });
            one("open-17", &mut || {
                let mut s = show(lang, None, done.clone(), calm, contrast);
                run(&mut s, 1.7);
                s
            });
            one("ready", &mut || ready(None, done.clone()));
            one("ready-update", &mut || ready(Some("0.4.9"), done.clone()));
            one("ready-repair", &mut || ready(Some("0.5.0"), done.clone()));
            one("ready-newer", &mut || ready(Some("0.6.0"), done.clone()));
            one("options", &mut || {
                let mut s = ready(None, done.clone());
                s.jump(Screen::Options, None);
                s.key(hex_setup::show::Key::Down);
                run(&mut s, 2.0);
                s
            });
            for (n, t) in [("work-10", 1.6), ("work-50", 3.9), ("work-90", 8.4)] {
                one(n, &mut || {
                    let mut s = ready(None, done.clone());
                    s.jump(Screen::Working, None);
                    run(&mut s, t);
                    s
                });
            }
            one("finish", &mut || {
                let mut s = ready(None, done.clone());
                s.jump(Screen::Working, None);
                run(&mut s, 17.0);
                s
            });
            for (n, sc, why) in [
                ("running", Screen::Running, None),
                ("denied", Screen::Denied, None),
                ("space", Screen::NoSpace, None),
                ("network", Screen::NoNetwork, None),
                ("damaged", Screen::Damaged, None),
                ("failed", Screen::Failed, Some(Why::Locked)),
                ("leave", Screen::Leave, None),
            ] {
                one(n, &mut || {
                    let mut s = ready(None, done.clone());
                    s.jump(sc, why.clone());
                    run(&mut s, 2.5);
                    s
                });
            }
            one("updating", &mut || {
                let mut s = Show::update(
                    Box::new(Pretend::default()),
                    Box::new(Script { clock: Clock::Steps(2.0, DT), ends: done.clone() }),
                    "0.5.0",
                    Look { lang, calm, contrast, preview: false },
                );
                run(&mut s, 2.4);
                s
            });
        }
        // the material alone, for the pictures of the plain installer and the macOS disk image (tools/installer-art.mjs)
        "art" => {
            for (name, lit, x, r) in [("side", 1.0, 640.0, 72.0), ("room", 0.0, 640.0, 250.0)] {
                let mut s = show(lang, None, done.clone(), false, false);
                run(&mut s, 5.0);
                let mut scene = s.scene();
                scene.prims.clear();
                (scene.mark.x, scene.mark.y, scene.mark.r) = (x, 330.0, r);
                (scene.mark.lit, scene.room.energy, scene.room.dust) = ([lit; 5], if lit > 0.0 { 0.9 } else { 1.5 }, if lit > 0.0 { 0.6 } else { 0.0 });
                if lit == 0.0 {
                    scene.mark.alpha = 0.0;
                    // names stand below: no lines there
                    scene.room.words = [0.0, 1.0];
                }
                take.gfx.resize(size).unwrap();
                take.gfx.draw(&scene, true).unwrap();
                save(&dir.join(format!("{name}.png")), size.0, size.1, &take.gfx.pixels().unwrap().2);
            }
        }
        // the update as Hex itself shows it during the download: one picture for every piece that is lit (tools/installer-art.mjs)
        "update" => {
            for n in 0..=3 {
                let job = Script { clock: Clock::Steps(1.0, 0.0), ends: done.clone() };
                let mut s = Show::update(Box::new(Pretend::default()), Box::new(job), "0.5.0", Look { lang, calm, contrast, preview: false });
                s.step(0.001);
                let mut scene = s.scene();
                scene.prims.clear();
                scene.mark.lit = std::array::from_fn(|i| if i < n { 1.0 } else { 0.0 });
                let wide = ((1720.0 * k) as u32, size.1);
                take.gfx.resize(wide).unwrap();
                take.gfx.draw(&scene, true).unwrap();
                save(&dir.join(format!("update-{n}.png")), wide.0, wide.1, &take.gfx.pixels().unwrap().2);
            }
        }
        // the whole story as raw RGBA pictures on the standard output, 60 for every second, and its sounds as a WAV file
        "film" => film(&mut take, lang, &dir),
        "sounds" => {
            for s in hex_setup::synth::ALL {
                let v = hex_setup::synth::render(s);
                let n = match s {
                    hex_setup::show::Sound::Milestone(i) => format!("milestone-{}", i + 1),
                    s => hex_setup::synth::name(s).into(),
                };
                wav(&dir.join(format!("{n}.wav")), &v);
            }
            // all of them in the order of an installation, for listening: 20 seconds
            use hex_setup::show::Sound::{Error, Finish, Focus, Milestone, Opening, Press};
            let rate = hex_setup::synth::RATE as f32;
            let mut mix = vec![[0.0f32; 2]; (20.0 * rate) as usize];
            for (at, s) in [
                (0.0, Opening),
                (4.2, Focus),
                (4.7, Focus),
                (5.3, Press),
                (6.8, Milestone(0)),
                (7.9, Milestone(1)),
                (9.0, Milestone(2)),
                (10.1, Milestone(3)),
                (11.2, Milestone(4)),
                (12.4, Finish),
                (17.9, Error),
            ] {
                for (o, v) in mix[(at * rate) as usize..].iter_mut().zip(hex_setup::synth::render(s)) {
                    o[0] += v[0];
                    o[1] += v[1];
                }
            }
            wav(&dir.join("all-in-order.wav"), &mix);
        }
        _ => panic!("opening | finish | screens | sounds | art | update | film"),
    }
    let _ = Report::at(hex_setup::host::Stage::Done);
}
