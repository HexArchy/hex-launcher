use super::*;

/// Three seconds, 64x36, a key frame every second, frames out of order, with sound (ffmpeg: testsrc and a sine, x264, AAC).
const CLIP: &[u8] = include_bytes!("../tests/data/clip.mp4");

struct Tmp(std::path::PathBuf);
impl Tmp {
    fn new(name: &str, bytes: &[u8]) -> Tmp {
        let p = std::env::temp_dir().join(format!("hex-mp4cut-{name}-{}.mp4", std::process::id()));
        std::fs::write(&p, bytes).unwrap();
        Tmp(p)
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn cut(c: &mut Clip, from: f64, to: f64) -> Vec<u8> {
    let mut out = Vec::new();
    c.save(from, to, &mut out).unwrap();
    out
}
fn bytes(c: &mut Clip, video: bool) -> Vec<Vec<u8>> {
    let list = c.tracks.iter().find(|t| t.video == video).unwrap().samples.clone();
    list.iter()
        .map(|s| {
            let mut b = vec![0; s.size as usize];
            c.file.seek(SeekFrom::Start(s.at)).unwrap();
            c.file.read_exact(&mut b).unwrap();
            b
        })
        .collect()
}

#[test]
fn a_piece_holds_the_same_frames_and_the_original_stays() {
    let t = Tmp::new("whole", CLIP);
    let mut c = Clip::open(&t.0).unwrap();
    assert!((c.secs() - 3.0).abs() < 0.05, "{}", c.secs());
    let s = c.starts();
    assert_eq!(s.len(), 3);
    assert!(s.iter().zip([0.0, 1.0, 2.0]).all(|(a, b)| (a - b).abs() < 0.02), "{s:?}");
    let (pictures, sound) = (bytes(&mut c, true), bytes(&mut c, false));

    // asked for 1.4: the key frame before it
    let t2 = Tmp::new("piece", &cut(&mut c, 1.4, 2.5));
    let mut p = Clip::open(&t2.0).unwrap();
    assert!((p.secs() - 1.5).abs() < 0.02, "{}", p.secs());
    assert!((p.starts()[0]).abs() < 0.001 && (p.starts()[1] - 1.0).abs() < 0.02, "{:?}", p.starts());
    let (a, b) = (bytes(&mut p, true), bytes(&mut p, false));
    let i = pictures.iter().position(|x| *x == a[0]).unwrap();
    assert_eq!(i, 25, "25 frames a second");
    assert_eq!(a, pictures[i..i + a.len()]);
    assert!((37..=41).contains(&a.len()), "{}", a.len());
    let j = sound.iter().position(|x| *x == b[0]).unwrap();
    assert_eq!(b, sound[j..j + b.len()]);
    // sound and picture still begin together
    let v = p.tracks.iter().find(|t| !t.video).unwrap();
    assert!(v.wait == 0.0 && v.from > 0 && v.from < 3 * 1024, "{}", v.from);

    // a piece of a piece, and the whole again
    let t3 = Tmp::new("again", &cut(&mut p, 1.0, 9.0));
    let mut q = Clip::open(&t3.0).unwrap();
    assert!((q.secs() - 0.5).abs() < 0.02, "{}", q.secs());
    assert_eq!(bytes(&mut q, true)[0], pictures[50]);
    let t4 = Tmp::new("all", &cut(&mut c, 0.0, 3.0));
    let mut all = Clip::open(&t4.0).unwrap();
    assert_eq!(bytes(&mut all, true), pictures);
    assert_eq!(std::fs::read(&t.0).unwrap(), CLIP);

    assert!(c.save(2.9, 3.0, &mut Vec::new()).is_ok(), "goes back to the key frame at 2");
    assert!(c.save(1.0, 1.2, &mut Vec::new()).is_err() && c.save(f64::NAN, 2.0, &mut Vec::new()).is_err() && c.save(0.0, f64::NAN, &mut Vec::new()).is_err());
}

fn with(name: &[u8; 4], change: impl Fn(&mut [u8])) -> Vec<u8> {
    let mut b = CLIP.to_vec();
    let moov = b.windows(4).position(|w| w == b"moov").unwrap();
    let i = moov + b[moov..].windows(4).position(|w| w == name).unwrap();
    change(&mut b[i..]);
    b
}

#[test]
fn what_is_not_understood_is_refused() {
    let no = |n: &str, b: Vec<u8>| {
        let t = Tmp::new(n, &b);
        assert!(matches!(Clip::open(&t.0), Err(CutError::Kind(_))), "{n}");
    };
    no("empty", vec![]);
    no("webm", b"\x1aE\xdf\xa3 not a box at all".to_vec());
    no("short", CLIP[..CLIP.len() / 2].to_vec());
    no("encrypted", with(b"avc1", |b| b[..4].copy_from_slice(b"encv")));
    no("elsewhere", with(b"url ", |b| b[7] = 0));
    no("fragments", with(b"udta", |b| b[..4].copy_from_slice(b"mvex")));
    no("speed", with(b"elst", |b| b[4 + 8 + 9] = 2));
    no("samples", with(b"stsz", |b| b[12..16].copy_from_slice(&[0xff; 4])));
    no("places", with(b"stco", |b| b[12..16].copy_from_slice(&[0xff; 4])));
    no("clock", with(b"mdhd", |b| b[16..20].copy_from_slice(&[0; 4])));
}

#[test]
fn numbers_at_the_edge_and_boxes_without_end() {
    // a list of contents of nothing but empty boxes takes many times its size in memory
    let mut many = CLIP[..CLIP.windows(4).position(|w| w == b"moov").unwrap() - 4].to_vec();
    many.extend(boxed(b"moov", &b"\0\0\0\x08free".repeat(20_000)));
    let t = Tmp::new("many", &many);
    assert!(matches!(Clip::open(&t.0), Err(CutError::Kind("too many boxes"))));
    // a start that no clock reaches
    for wait in [u64::MAX, 1 << 62] {
        let b = [&[1, 0, 0, 0, 0, 0, 0, 2][..], &wait.to_be_bytes(), &[0xff; 8], &[0, 1, 0, 0], &1000u64.to_be_bytes(), &[0; 8], &[0, 1, 0, 0]].concat();
        assert!(matches!(edit(Some(&b), 1), Err(CutError::Kind(_))), "{wait}");
    }
}

/// Broken files end in an error or in a piece no bigger than the file. Small data, a fixed number of rounds.
#[test]
fn hostile_files_are_harmless() {
    struct Sink(u64);
    impl Write for Sink {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            self.0 += b.len() as u64;
            Ok(b.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let moov = CLIP.windows(4).position(|w| w == b"moov").unwrap();
    let mut seed = 0x9e37_79b9_u64;
    let mut roll = |n: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % n
    };
    let end = std::time::Instant::now() + std::time::Duration::from_secs(2);
    let mut opened = 0;
    for _ in 0..1500 {
        let mut b = CLIP.to_vec();
        for _ in 0..=roll(3) {
            let i = moov + roll(b.len() - moov - 4);
            let v: [u8; 4] = [[0; 4], [0xff; 4], [0, 0, 0, 1], [0x7f, 0xff, 0xff, 0xff], [roll(256) as u8; 4]][roll(5)];
            let n = 1 + roll(4);
            b[i..i + n].copy_from_slice(&v[4 - n..]);
        }
        let t = Tmp::new("hostile", &b);
        if let Ok(mut c) = Clip::open(&t.0) {
            opened += 1;
            let (n, _) = (c.starts().len(), c.secs());
            assert!(n <= 200);
            let mut s = Sink(0);
            let _ = c.save(1.0, 2.0, &mut s);
            assert!(s.0 < CLIP.len() as u64 * 2, "{}", s.0);
        }
        // a slow PC tries fewer, but enough of them
        if opened > 20 && std::time::Instant::now() > end {
            break;
        }
    }
    assert!(opened > 20, "{opened}");
}

/// By hand, with real encoders: `HEX_CUT="in.mp4;1.5;4;out.mp4" cargo test -p hex-store by_hand -- --ignored --nocapture`.
#[test]
#[ignore = "needs a clip"]
fn by_hand() {
    for job in std::env::var("HEX_CUT").unwrap().split('|') {
        let v: Vec<&str> = job.split(';').collect();
        let at = std::time::Instant::now();
        match Clip::open(Path::new(v[0])) {
            Err(e) => println!("{}: {e}", v[0]),
            Ok(mut c) => {
                println!("{}: {:.3} s, {} starts, {:?}", v[0], c.secs(), c.starts().len(), at.elapsed());
                let secs = c.save(v[1].parse().unwrap(), v[2].parse().unwrap(), &mut File::create(v[3]).unwrap());
                println!("  {secs:?} {:?}", at.elapsed());
            }
        }
    }
}
