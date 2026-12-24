//! Timings of the library core on synthetic data: a fake Steam folder and a library in a throw-away folder (no real data, no network).
//!
//! `cargo run --release -p hex-store --example bench_core -- <scratch dir> [games] [reps]`, or
//! `-- <scratch dir> squares` for the first composition of the square tiles, or
//! `-- <scratch dir> emulated [games] [emulated] [reps]` for a library with a large collection of old games.
//! `-- <scratch dir> arrive [games] [steam games]` for the first art pass over an empty folder, at the pace of the real one: what it writes and sends.
//! Prints the median (min-max) of each step in ms, and checksums of the results: two builds must print the same ones.

use hex_core::{HeroArt, LauncherInfo, LibrarySource, ScannedGame, Session, Source};
use hex_sources::{ScanReport, SteamSource};
use hex_store::steamart::{FetchError, Fetcher};
use hex_store::{ArtSet, Paths, Store};
use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const STORES: [Source; 4] = [Source::Epic, Source::Gog, Source::Ea, Source::Ubisoft];

struct NoNet;
impl Fetcher for NoNet {
    fn get(&self, _: &str, _: u32, _: &str) -> Result<Vec<u8>, FetchError> {
        Err(FetchError::NotFound)
    }
}

fn fnv(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3))
}

fn title(i: usize) -> String {
    const W: [&str; 12] = ["Shadow", "Empire", "Dragon's", "Neon", "Lost", "Kingdom", "Outer", "Ведьмак", "Final", "Star", "Dead", "Iron"];
    format!("{} {} {}: Chapter {}\u{2122} Deluxe Edition", W[i % 12], W[(i / 12) % 12], W[(i / 5) % 12], i)
}

fn jpeg(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let img = image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x % 251) as u8, (y % 241) as u8, 90]));
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 40).encode_image(&img).unwrap();
    out
}

/// `appinfo.vdf` v41 with the depot / config ballast real entries carry around the two fields the scan needs.
fn appinfo(n: usize) -> Vec<u8> {
    let mut strings: Vec<String> = ["appinfo", "common", "name", "type", "depots", "config"].map(String::from).to_vec();
    strings.extend((0..400).map(|i| format!("some_key_name_{i}")));
    let mut f = Vec::new();
    f.extend(0x0756_4429u32.to_le_bytes());
    f.extend(1u32.to_le_bytes());
    f.extend(0u64.to_le_bytes());
    for i in 0..n * 2 {
        let mut e = vec![0u8; 60];
        let key = |e: &mut Vec<u8>, t: u8, k: u32| {
            e.push(t);
            e.extend(k.to_le_bytes());
        };
        key(&mut e, 0, 0);
        key(&mut e, 0, 1);
        key(&mut e, 1, 2);
        e.extend(title(i).as_bytes());
        e.push(0);
        key(&mut e, 1, 3);
        e.extend(if i % 9 == 8 { &b"Tool\0"[..] } else { &b"Game\0"[..] });
        e.push(8);
        for sect in [4u32, 5] {
            key(&mut e, 0, sect);
            for d in 0..12u32 {
                key(&mut e, 0, 6 + d);
                for k in 0..10u32 {
                    key(&mut e, 1, 20 + d * 10 + k);
                    e.extend(format!("value {i} {d} {k} 7384619283746512345\0").as_bytes());
                }
                key(&mut e, 2, 200);
                e.extend(d.to_le_bytes());
                e.push(8);
            }
            e.push(8);
        }
        e.extend([8, 8]);
        f.extend((10_000 + i as u32).to_le_bytes());
        f.extend((e.len() as u32).to_le_bytes());
        f.extend(e);
    }
    f.extend(0u32.to_le_bytes());
    let off = f.len() as u64;
    f[8..16].copy_from_slice(&off.to_le_bytes());
    f.extend((strings.len() as u32).to_le_bytes());
    for s in strings {
        f.extend(s.as_bytes());
        f.push(0);
    }
    f
}

fn write(p: &Path, b: &[u8]) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, b).unwrap();
}

/// Half of the Steam games installed, all played, art in Steam's cache (hash sub folders for every other game).
fn make_steam(root: &Path, n: usize) {
    write(&root.join("steam.exe"), b"");
    write(&root.join("appcache/appinfo.vdf"), &appinfo(n));
    let (cover, hero, header) = (jpeg(300, 450), jpeg(960, 310), jpeg(460, 215));
    let mut apps = String::new();
    for i in 0..n {
        let id = 10_000 + i;
        apps.push_str(&format!(
            "\"{id}\" {{ \"LastPlayed\" \"{}\" \"Playtime\" \"{}\" \"cloud\" {{ \"last_sync_state\" \"synchronized\" }} }}\n",
            1_700_000_000 + i,
            i % 900 + 1
        ));
        if i % 2 == 0 {
            let m = format!("\"AppState\" {{ \"appid\" \"{id}\" \"name\" \"{}\" \"StateFlags\" \"4\" \"installdir\" \"g{i}\" \"SizeOnDisk\" \"{}\" \"InstalledDepots\" {{ \"1\" {{ \"manifest\" \"123\" \"size\" \"5\" }} }} }}", title(i), 1000 + i);
            write(&root.join(format!("steamapps/appmanifest_{id}.acf")), m.as_bytes());
            std::fs::create_dir_all(root.join(format!("steamapps/common/g{i}"))).unwrap();
        }
        let c = root.join(format!("appcache/librarycache/{id}"));
        let sub = |h: &str| if i % 2 == 0 { c.join(h) } else { c.clone() };
        write(&sub("aa11").join("library_600x900.jpg"), &cover);
        write(&sub("bb22").join("library_hero.jpg"), &hero);
        write(&sub("cc33").join("header.jpg"), &header);
    }
    let cfg = format!("\"UserLocalConfigStore\" {{ \"Software\" {{ \"Valve\" {{ \"Steam\" {{ \"apps\" {{ {apps} }} }} }} }} }}");
    write(&root.join("userdata/1/config/localconfig.vdf"), cfg.as_bytes());
}

/// 70 % Steam, the rest over four stores; every tenth of those has the title of a Steam game. All art already on disk.
fn make_library(data: &Path, steam: &[ScannedGame], n: usize) {
    let mut st = Store::open(Paths::new(data)).unwrap();
    let (hero, cover, logo, sq) = (jpeg(3000, 100), jpeg(1200, 60), jpeg(1000, 20), jpeg(64, 64));
    let ok = |source, games| ScanReport { source, info: LauncherInfo { installed: true, exe: None }, result: Ok(games) };
    let mut reports = vec![ok(Source::Steam, steam.to_vec())];
    let others = n * 3 / 10;
    for (k, s) in STORES.into_iter().enumerate() {
        let games = (0..others).filter(|i| i % 4 == k).map(|i| {
            let mut g = ScannedGame::new(s, format!("native-{i:05}"), if i % 10 == 0 { title(i) } else { title(i + 100_000) }, i % 3 == 0);
            g.playtime_secs = i as u64;
            g
        });
        reports.push(ok(s, games.collect()));
    }
    st.apply_scan(reports).unwrap();
    for id in st.copy_ids() {
        let dir = data.join("covers").join(hex_store::images::dir_name(&id));
        let f = |name: &str, b: &[u8]| {
            let p = dir.join(name);
            write(&p, b);
            p
        };
        let h = f("art-hero.jpg", &hero);
        let art = ArtSet {
            cover: Some(f("art-cover.jpg", &cover)),
            square: Some(f("art-sq-xbox.jpg", &sq)),
            logo: Some(f("art-logo.jpg", &logo)),
            heroes: vec![HeroArt { path: h.clone(), width: 3000, height: 100, kind: "hero".into() }],
            hero: Some(h),
        };
        st.set_art(&id, art);
        if fnv(id.as_bytes()).is_multiple_of(3) {
            st.record_session_quiet_for_bench(&id);
        }
    }
    st.save().unwrap();
}

trait Quiet {
    fn record_session_quiet_for_bench(&mut self, id: &str);
}
impl Quiet for Store {
    /// Without the save per session of `record_session`.
    fn record_session_quiet_for_bench(&mut self, id: &str) {
        let u = self.user_state_mut(id).unwrap();
        u.sessions.extend((0..5).map(|k| Session { start: 1_750_000_000 + k * 9000, secs: 3000 }));
        u.playtime_secs = 15_000;
    }
}

/// The first square pass of 48 games with 4K heroes: decode, crop, compose, encode.
fn first_squares(base: &Path) {
    let data = base.join("squares");
    let hero = jpeg(3840, 1240);
    let mut logo = std::io::Cursor::new(Vec::new());
    let letters = image::RgbaImage::from_fn(1000, 300, |x, _| image::Rgba([240, 240, 240, if x % 50 < 25 { 255 } else { 0 }]));
    letters.write_to(&mut logo, image::ImageFormat::Png).unwrap();
    let times: Vec<f64> = (0..3)
        .map(|_| {
            let _ = std::fs::remove_dir_all(&data);
            let mut st = Store::open(Paths::new(&data)).unwrap();
            let games = (0..48).map(|i| {
                let mut g = ScannedGame::new(Source::Gog, format!("{i}"), title(i), true);
                let dir = data.join("in").join(i.to_string());
                write(&dir.join("hero.jpg"), &hero);
                write(&dir.join("logo.png"), logo.get_ref());
                (g.hero, g.logo) = (Some(dir.join("hero.jpg")), Some(dir.join("logo.png")));
                g
            });
            let r = ScanReport { source: Source::Gog, info: LauncherInfo::default(), result: Ok(games.collect()) };
            st.apply_scan(vec![r]).unwrap();
            let store = Arc::new(Mutex::new(st));
            let opts = hex_store::squareart::Options { network: false, ..Default::default() };
            let t = Instant::now();
            assert_eq!(hex_store::squareart::run_pass(&store, None, &opts, &|| {}).composed, 48);
            t.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    let mut sum = 0u64;
    for id in store_ids(&data) {
        sum = sum.wrapping_add(fnv(&std::fs::read(data.join("covers").join(id).join("art-sq-c3.jpg")).unwrap()));
    }
    println!("first squares, 48 games   {times:.0?}  sum {sum:016x}");
}

fn store_ids(data: &Path) -> Vec<String> {
    (0..48).filter(|i| data.join(format!("covers/gog_{i}/art-sq-c3.jpg")).is_file()).map(|i| format!("gog_{i}")).collect()
}

fn bench<T>(name: &str, reps: usize, mut f: impl FnMut() -> T) {
    let mut t: Vec<f64> = (0..reps)
        .map(|_| {
            let s = Instant::now();
            black_box(f());
            s.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    t.sort_by(f64::total_cmp);
    println!("{name:<26}{:>10.2}  ({:.2}-{:.2})", t[t.len() / 2], t[0], t[t.len() - 1]);
}

/// `n` games of the usual stores and `emu` of emulators, no art: what each scan costs after the reading, and what the page is sent.
fn emulated(base: &Path, n: usize, emu: usize, reps: usize) {
    let data = base.join("emulated");
    let _ = std::fs::remove_dir_all(&data);
    let game = |s: Source, i: usize| {
        let mut g = ScannedGame::new(s, format!("native-{i:05}"), title(i), true);
        g.exe_hint = Some(format!("D:/Games/{i}/game.exe"));
        g
    };
    let reports = || -> Vec<ScanReport> {
        let ok = |source, games| ScanReport { source, info: LauncherInfo { installed: true, exe: None }, result: Ok(games) };
        let mut all: Vec<_> = Source::ALL.iter().filter(|s| !STORES.contains(s) && **s != Source::Emulators).map(|s| ok(*s, vec![])).collect();
        all.extend(STORES.iter().enumerate().map(|(k, s)| ok(*s, (0..n).filter(|i| i % 4 == k).map(|i| game(*s, i)).collect())));
        all.push(ok(Source::Emulators, (0..emu).map(|i| game(Source::Emulators, 200_000 + i)).collect()));
        all
    };
    let mut st = Store::open(Paths::new(&data)).unwrap();
    st.apply_scan(reports()).unwrap();
    let mut t = Vec::new();
    for _ in 0..reps {
        let r = reports();
        let s = Instant::now();
        st.apply_scan(r).unwrap();
        t.push(s.elapsed().as_secs_f64() * 1000.0);
    }
    t.sort_by(f64::total_cmp);
    println!("games {n} + {emu} emulated, library.json {} KB", std::fs::metadata(data.join("library.json")).unwrap().len() / 1024);
    println!("{:<26}{:>10.2}  ({:.2}-{:.2})", "apply_scan with save", t[t.len() / 2], t[0], t[t.len() - 1]);
    let lib = st.library();
    let json = serde_json::to_string(&lib).unwrap();
    println!("payload {} KB, sum {:016x}", json.len() / 1024, fnv(json.as_bytes()));
    bench("library()", reps, || st.library());
    bench("payload to json", reps, || serde_json::to_string(&lib).unwrap());
    bench("save", reps, || st.save().unwrap());
    // what others wait for when the disk is left out of the lock
    let mut waiting = Vec::new();
    bench("save, under the lock", reps, || waiting.push(st.save_later(|s| s.save())));
    drop(waiting);
    bench("copy_ids()", reps, || st.copy_ids());
}

/// Every picture of every app, 50 ms after it was asked for.
struct AllThere(Vec<u8>, Vec<u8>);
impl Fetcher for AllThere {
    fn get(&self, _: &str, _: u32, file: &str) -> Result<Vec<u8>, FetchError> {
        std::thread::sleep(Duration::from_millis(50));
        Ok(if file.contains("hero") { self.0.clone() } else { self.1.clone() })
    }
}

/// The first art pass: how often `library.json` is written and the page told, and how much that is.
fn arrive(base: &Path, n: usize, steam: usize) {
    let data = base.join("arrive");
    let _ = std::fs::remove_dir_all(&data);
    let ok = |source, games| ScanReport { source, info: LauncherInfo { installed: true, exe: None }, result: Ok(games) };
    let games = |s: Source, r: std::ops::Range<usize>| r.map(|i| ScannedGame::new(s, format!("{}", 1000 + i), title(i), true)).collect();
    let mut st = Store::open(Paths::new(&data)).unwrap();
    st.apply_scan(vec![ok(Source::Steam, games(Source::Steam, 0..steam)), ok(Source::Epic, games(Source::Epic, steam..n))]).unwrap();
    let store = Arc::new(Mutex::new(st));
    let (sends, sent, first) = (AtomicU32::new(0), Mutex::new(0usize), Mutex::new(None));
    let t = Instant::now();
    let on_change = || {
        sends.fetch_add(1, Ordering::Relaxed);
        *sent.lock().unwrap() += serde_json::to_vec(&store.lock().unwrap().library()).unwrap().len();
        first.lock().unwrap().get_or_insert(t.elapsed());
    };
    let (writes, over) = (Mutex::new((0u32, 0u64)), std::sync::atomic::AtomicBool::new(false));
    let file = data.join("library.json");
    let look = || std::fs::metadata(&file).ok().map(|m| (m.modified().unwrap(), m.len()));
    std::thread::scope(|s| {
        s.spawn(|| {
            let mut seen = look();
            while !over.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(10));
                if let Some(now) = look().filter(|n| Some(*n) != seen) {
                    let mut w = writes.lock().unwrap();
                    *w = (w.0 + 1, w.1 + now.1);
                    seen = Some(now);
                }
            }
        });
        let f = AllThere(jpeg(3840, 1240), jpeg(1200, 1800));
        hex_store::steamart::run_pass(&store, None, Arc::new(f), &Default::default(), &on_change);
        std::thread::sleep(Duration::from_millis(50));
        over.store(true, Ordering::Relaxed);
    });
    let (w, mb) = (*writes.lock().unwrap(), |b: u64| b as f64 / 1e6);
    let (first, sent) = (first.lock().unwrap().unwrap(), *sent.lock().unwrap() as u64);
    println!(
        "{n} games, {steam} of Steam, {:.0} s: {} writes, {:.1} MB; {} sends, {:.1} MB; the first after {:.1} s",
        t.elapsed().as_secs_f64(),
        w.0,
        mb(w.1),
        sends.load(Ordering::Relaxed),
        mb(sent),
        first.as_secs_f64()
    );
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let base = PathBuf::from(a.get(1).expect("scratch dir"));
    if a.get(2).is_some_and(|v| v == "emulated") {
        let num = |i: usize, or| a.get(i).and_then(|v| v.parse().ok()).unwrap_or(or);
        return emulated(&base, num(3, 3000), num(4, 10_000), num(5, 7));
    }
    if a.get(2).is_some_and(|v| v == "arrive") {
        let num = |i: usize, or| a.get(i).and_then(|v| v.parse().ok()).unwrap_or(or);
        return arrive(&base, num(3, 250), num(4, 175));
    }
    if a.get(2).is_some_and(|v| v == "squares") {
        return first_squares(&base);
    }
    let n: usize = a.get(2).and_then(|v| v.parse().ok()).unwrap_or(250);
    let reps: usize = a.get(3).and_then(|v| v.parse().ok()).unwrap_or(5);
    let (steam, data) = (base.join(format!("steam-{n}")), base.join(format!("data-{n}")));
    let src = SteamSource::with_root(&steam);
    if !steam.join("done").is_file() {
        make_steam(&steam, n * 7 / 10);
        write(&steam.join("done"), b"");
    }
    let games = src.scan().unwrap();
    if !data.join("library.json").is_file() {
        make_library(&data, &games, n);
    }
    println!("games {n}, steam {}, library.json {} KB", games.len(), std::fs::metadata(data.join("library.json")).unwrap().len() / 1024);
    println!("sum scan    {:016x}", fnv(format!("{games:?}").as_bytes()));

    let r = reps;
    bench("steam scan", r, || src.scan().unwrap());
    bench("store open", r, || Store::open(Paths::new(&data)).unwrap());
    let store = Arc::new(Mutex::new(Store::open(Paths::new(&data)).unwrap()));
    {
        let st = store.lock().unwrap();
        let json = serde_json::to_vec(&st.library()).unwrap();
        println!("sum library {:016x}  payload {} KB", fnv(&json), json.len() / 1024);
        let ids = st.copy_ids();
        println!("sum ids     {:016x}", fnv(ids.join("\n").as_bytes()));
        let groups: Vec<_> = ids.iter().step_by(ids.len() / 40).map(|i| (st.tile(i), st.copies(i), st.title_of(i), st.is_installed(i))).collect();
        println!("sum groups  {:016x}", fnv(format!("{groups:?}").as_bytes()));
        bench("library()", r, || st.library());
        let lib = st.library();
        bench("payload to json", r, || serde_json::to_string(&lib).unwrap());
        bench("copy_ids()", r, || st.copy_ids());
        bench("tile(id)", r, || st.tile(&ids[ids.len() / 2]));
        bench("save", r, || st.save().unwrap());
        bench("has_pending_checks", r, || st.has_pending_checks());
    }
    {
        // the state right after the first cover check: every verdict known
        let t = Instant::now();
        hex_store::run_pending_cover_checks(&store);
        println!("first cover check         {:>10.0}", t.elapsed().as_secs_f64() * 1000.0);
        let st = store.lock().unwrap();
        bench("has_pending_checks (2)", r, || st.has_pending_checks());
    }
    let passes = AtomicU32::new(0);
    let on_change = || {
        passes.fetch_add(1, Ordering::Relaxed);
    };
    let opts = hex_store::steamart::Options { workers: 4, delay: Duration::ZERO, ..Default::default() };
    bench("steam art pass, all cached", r.min(3), || hex_store::steamart::run_pass(&store, Some(steam.clone()), Arc::new(NoNet), &opts, &on_change));
    println!("  library sends per pass  {}", passes.swap(0, Ordering::Relaxed) / r.min(3) as u32);
    let sq = hex_store::squareart::Options { network: false, ..Default::default() };
    bench("square pass, all cached", r.min(3), || hex_store::squareart::run_pass(&store, None, &sq, &on_change));
    let json = serde_json::to_vec(&store.lock().unwrap().library()).unwrap();
    println!("sum after   {:016x}", fnv(&json));
    // the same library after the user joined two games: tiles no longer follow from the titles alone
    let joined = base.join(format!("joined-{n}"));
    let _ = std::fs::remove_dir_all(&joined);
    std::fs::create_dir_all(&joined).unwrap();
    std::fs::copy(data.join("library.json"), joined.join("library.json")).unwrap();
    let mut st = Store::open(Paths::new(&joined)).unwrap();
    let ids = st.copy_ids();
    st.join_games(&ids[1], &ids[ids.len() / 2]).unwrap();
    bench("tile(id), games joined", r, || st.tile(&ids[1]));
    println!("sum joined  {:016x}", fnv(&serde_json::to_vec(&(st.library(), st.copies(&ids[1]))).unwrap()));
}
