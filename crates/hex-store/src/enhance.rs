//! Background-art enhancer: enlarges low-resolution key art so it holds up on a 4K screen.
//!
//! For every game whose best original key art is under 2560 px wide and under 1240 px tall (Steam's 1920x620 library
//! hero, a 1438x810 Playnite background) it writes one derived file:
//! * with the optional Real-ESRGAN component (`Settings::ai_upscale`): `art-hero-ai.jpg`, x4, at most 5120 px wide;
//! * without it: `art-hero-lz.jpg`, Lanczos3 x2, at most 3840 px wide, with a mild unsharp mask.
//!
//! A game whose original already fills every connected screen well enough gets none: the page would not show it (`heroes::fills`).
//! Originals are never touched. One job runs at a time on one background thread; the engine runs at below-normal priority
//! and is stopped (the job retried later) while any game is running. Installed games go first. A failed job is remembered
//! for 30 days (`art_failed`).

use crate::components::Components;
use crate::heroes;
use crate::images::{dir_name, Limited};
use crate::steamart::{appid_for, art_dir, steam_titles};
use crate::store::{now_unix, ArtSet, SharedStore};
use image::{imageops::FilterType, DynamicImage, RgbImage};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const MAX_AI_WIDTH: u32 = 5120;
const MAX_LANCZOS_WIDTH: u32 = 3840;
const SHARPEN_AMOUNT: f32 = 0.6;
const RETRY_AFTER_SECS: i64 = 30 * 24 * 3600;
pub(crate) const AI_FILE: &str = "art-hero-ai.jpg";
pub(crate) const LZ_FILE: &str = "art-hero-lz.jpg";

#[derive(Debug)]
pub enum EngineError {
    /// Stopped on request (pause or shutdown); not a failure.
    Interrupted,
    /// The engine could not even start.
    Unavailable(String),
    /// It ran and produced nothing usable.
    Failed(String),
    /// A picture could not be opened or saved: the disk's trouble, not to be remembered.
    Disk(String),
}

/// An external x4 upscaler: `src` image in, PNG out.
pub trait Engine: Send + Sync {
    /// Must return `Interrupted` promptly when `interrupt()` becomes true.
    fn upscale_x4(&self, src: &Path, dst_png: &Path, interrupt: &dyn Fn() -> bool) -> Result<(), EngineError>;
}

pub struct RealEsrgan {
    pub exe: PathBuf,
    pub models: PathBuf,
}

impl Engine for RealEsrgan {
    fn upscale_x4(&self, src: &Path, dst: &Path, interrupt: &dyn Fn() -> bool) -> Result<(), EngineError> {
        let mut cmd = hex_platform::host_command(&self.exe);
        cmd.arg("-i").arg(src).arg("-o").arg(dst).args(["-n", "realesrgan-x4plus", "-s", "4", "-f", "png"]).arg("-m").arg(&self.models);
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        if let Some(d) = self.exe.parent() {
            cmd.current_dir(d);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // BELOW_NORMAL_PRIORITY_CLASS | CREATE_NO_WINDOW
            cmd.creation_flags(0x0000_4000 | 0x0800_0000);
        }
        let mut child = cmd.spawn().map_err(|e| EngineError::Unavailable(e.to_string()))?;
        loop {
            match child.try_wait() {
                Ok(Some(st)) => {
                    return if st.success() && dst.is_file() {
                        Ok(())
                    } else {
                        let _ = std::fs::remove_file(dst);
                        Err(EngineError::Failed(format!("engine exited with {st}")))
                    };
                }
                Ok(None) => {}
                Err(e) => {
                    let _ = child.kill();
                    return Err(EngineError::Failed(e.to_string()));
                }
            }
            if interrupt() {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_file(dst);
                return Err(EngineError::Interrupted);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Report {
    pub groups: u32,
    pub ai: u32,
    pub lanczos: u32,
    pub failed: u32,
    pub already: u32,
    /// The original is enough on the screens there are.
    pub enough: u32,
    pub interrupted: bool,
}

pub struct Ctx {
    pub store: SharedStore,
    pub components: Arc<Components>,
    /// True while a game is running (jobs wait, a running engine is stopped).
    pub paused: Arc<dyn Fn() -> bool + Send + Sync>,
    pub stop: Arc<AtomicBool>,
    pub pause_poll: Duration,
    /// Sizes of the connected screens in pixels; empty when they are not known.
    pub screens: Arc<dyn Fn() -> Vec<(u32, u32)> + Send + Sync>,
}

struct Group {
    dir: PathBuf,
    key: String,
    ids: Vec<String>,
    installed: bool,
    extra: Option<PathBuf>,
}

fn plan(store: &SharedStore) -> Vec<Group> {
    let Ok(st) = store.lock() else { return Vec::new() };
    let covers = st.paths().covers();
    let mut by: BTreeMap<String, Group> = BTreeMap::new();
    let titles = steam_titles(&st);
    for id in st.copy_ids() {
        let title = st.title_of(&id).unwrap_or_default();
        let dir = match appid_for(&id, &title, &titles) {
            Some(a) => art_dir(&covers, a),
            None => covers.join(dir_name(&id)),
        };
        let key = dir.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let g = by.entry(key.clone()).or_insert_with(|| Group { dir, key, ids: Vec::new(), installed: false, extra: None });
        g.installed |= st.is_installed(&id);
        if g.extra.is_none() {
            g.extra = st.base_hero(&id);
        }
        g.ids.push(id);
    }
    let mut v: Vec<Group> = by.into_values().collect();
    v.sort_by(|a, b| b.installed.cmp(&a.installed).then(a.key.cmp(&b.key)));
    v
}

/// Recomputes the heroes list of every copy in the group; true when one changed. The files are looked at without the store lock.
fn refresh(store: &SharedStore, g: &Group) -> bool {
    let before: Vec<(ArtSet, Option<PathBuf>)> = {
        let Ok(st) = store.lock() else { return false };
        g.ids.iter().map(|id| (st.art(id).cloned().unwrap_or_default(), st.base_hero(id).or_else(|| g.extra.clone()))).collect()
    };
    let mut changed = false;
    for (id, (old, extra)) in g.ids.iter().zip(before) {
        let mut new = old.clone();
        heroes::apply(&mut new, &g.dir, extra.as_deref());
        if new == old {
            continue;
        }
        let Ok(mut st) = store.lock() else { return changed };
        // only what this pass decides: a square may have arrived meanwhile
        let mut art = st.art(id).cloned().unwrap_or_default();
        (art.hero, art.heroes) = (new.hero, new.heroes);
        st.set_art(id, art);
        changed = true;
    }
    changed
}

fn save(img: &RgbImage, dest: &Path) -> Result<(), EngineError> {
    crate::images::save_jpeg(img, dest, 90).map_err(|e| EngineError::Disk(e.to_string()))
}

/// Smooth fallback: Lanczos3 x2 (never wider than 3840 px) with a mild unsharp mask. `None` when enlarging would not help.
fn lanczos_enlarge(img: &DynamicImage) -> Option<RgbImage> {
    let (w, h) = (img.width(), img.height());
    let scale = (MAX_LANCZOS_WIDTH as f32 / w as f32).min(2.0);
    if scale < 1.05 {
        return None;
    }
    let (nw, nh) = ((w as f32 * scale).round() as u32, (h as f32 * scale).round() as u32);
    let big = img.resize_exact(nw, nh, FilterType::Lanczos3).to_rgb8();
    let blur = image::imageops::blur(&big, 1.2);
    let mut out = big.clone();
    for (o, (b, s)) in out.pixels_mut().zip(big.pixels().zip(blur.pixels())) {
        for c in 0..3 {
            let v = b[c] as f32 + SHARPEN_AMOUNT * (b[c] as f32 - s[c] as f32);
            o[c] = v.clamp(0.0, 255.0) as u8;
        }
    }
    Some(out)
}

fn decode(path: &Path) -> Result<DynamicImage, EngineError> {
    let disk = |e: std::io::Error| EngineError::Disk(e.to_string());
    let img = image::ImageReader::open(path).map_err(disk)?.with_guessed_format().map_err(disk)?;
    img.lim().decode().map_err(|e| EngineError::Failed(e.to_string()))
}

fn do_lanczos(src: &Path, dest: &Path) -> Result<(), EngineError> {
    let out = lanczos_enlarge(&decode(src)?).ok_or_else(|| EngineError::Failed("nothing to enlarge".into()))?;
    save(&out, dest)
}

fn do_ai(engine: &dyn Engine, src: &Path, dest: &Path, interrupt: &dyn Fn() -> bool) -> Result<(), EngineError> {
    if let Some(p) = dest.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let png = dest.with_extension("x4.png");
    let _ = std::fs::remove_file(&png);
    let result = engine.upscale_x4(src, &png, interrupt).and_then(|()| {
        let img = decode(&png)?;
        let mut rgb = img.to_rgb8();
        drop(img);
        if rgb.width() > MAX_AI_WIDTH {
            let nh = (rgb.height() as f64 * MAX_AI_WIDTH as f64 / rgb.width() as f64).round().max(1.0) as u32;
            rgb = image::imageops::resize(&rgb, MAX_AI_WIDTH, nh, FilterType::Lanczos3);
        }
        save(&rgb, dest)
    });
    let _ = std::fs::remove_file(&png);
    result
}

/// Run one enhancement pass (blocks). `engine()` is asked before every job so that enabling, disabling, installing or removing
/// the component takes effect mid-pass.
pub fn run(cx: &Ctx, engine: &dyn Fn() -> Option<Box<dyn Engine>>, on_change: &(dyn Fn() + Sync)) -> Report {
    let mut rep = Report::default();
    let groups = plan(&cx.store);
    rep.groups = groups.len() as u32;
    let flush = || {
        crate::steamart::save_unlocked(&cx.store);
        on_change();
    };
    let mut changed = false;
    for g in &groups {
        changed |= refresh(&cx.store, g);
    }
    if changed {
        flush();
    }

    let screens = (cx.screens)();
    let mut since_save = 0u32;
    // the engine works for minutes: not again and again for a disk that takes nothing
    let mut disk = true;
    for g in &groups {
        if cx.stop.load(Ordering::Relaxed) {
            rep.interrupted = true;
            break;
        }
        let list = heroes::inventory(&g.dir, g.extra.as_deref());
        let Some(key) = heroes::best_key_art(&list) else { continue };
        if !heroes::needs_enhance(key.width, key.height) {
            continue;
        }
        if heroes::fills(&list, &screens) {
            rep.enough += 1;
            continue;
        }
        let src = key.path.clone();
        let ai_dest = g.dir.join(AI_FILE);
        let lz_dest = g.dir.join(LZ_FILE);
        // with no engine available a present smooth version is final
        if ai_dest.is_file() || (lz_dest.is_file() && engine().is_none()) {
            rep.already += 1;
            continue;
        }
        wait_while_paused(cx);
        if cx.stop.load(Ordering::Relaxed) {
            rep.interrupted = true;
            break;
        }
        let ai_key = format!("ai:{}", g.key);
        let lz_key = format!("lz:{}", g.key);
        let failed_recently =
            |k: &str| cx.store.lock().ok().and_then(|s| s.art_failed_at(k)).is_some_and(|t| hex_core::age_secs(now_unix(), t) < RETRY_AFTER_SECS);
        let mut produced = false;
        if let Some(eng) = engine().filter(|_| disk) {
            if !failed_recently(&ai_key) {
                let interrupt = || cx.stop.load(Ordering::Relaxed) || (cx.paused)();
                match do_ai(eng.as_ref(), &src, &ai_dest, &interrupt) {
                    Ok(()) => produced = true,
                    Err(EngineError::Interrupted) => {
                        // a game started or we are stopping: wait it out and try once more
                        if cx.stop.load(Ordering::Relaxed) {
                            rep.interrupted = true;
                            break;
                        }
                        wait_while_paused(cx);
                        produced = do_ai(eng.as_ref(), &src, &ai_dest, &|| cx.stop.load(Ordering::Relaxed)).is_ok();
                    }
                    // fall back to the smooth version below
                    Err(EngineError::Unavailable(_)) => {}
                    Err(EngineError::Disk(_)) => disk = false,
                    Err(EngineError::Failed(_)) => {
                        rep.failed += 1;
                        if let Ok(mut st) = cx.store.lock() {
                            st.mark_art_failed(&ai_key);
                        }
                    }
                }
                if produced {
                    rep.ai += 1;
                    let _ = std::fs::remove_file(&lz_dest);
                }
            }
        }
        if !produced && !lz_dest.is_file() && !failed_recently(&lz_key) {
            match do_lanczos(&src, &lz_dest) {
                Ok(()) => {
                    rep.lanczos += 1;
                    produced = true;
                }
                Err(EngineError::Disk(_)) => {}
                Err(_) => {
                    rep.failed += 1;
                    if let Ok(mut st) = cx.store.lock() {
                        st.mark_art_failed(&lz_key);
                    }
                }
            }
        }
        if produced {
            refresh(&cx.store, g);
            since_save += 1;
            if since_save >= 4 {
                since_save = 0;
                flush();
            }
        }
    }
    if since_save > 0 || rep.failed > 0 {
        flush();
    }
    rep
}

fn wait_while_paused(cx: &Ctx) {
    while (cx.paused)() && !cx.stop.load(Ordering::Relaxed) {
        std::thread::sleep(cx.pause_poll);
    }
}

/// Owns the background thread: `kick()` starts a pass (or asks the running one to go around again).
pub struct ArtService {
    cx: Ctx,
    state: Mutex<(bool, bool)>, // (running, rerun)
    /// Set by `stop_and_wait`, cleared by `resume`. While set, `kick()` does nothing, so nothing clears the stop flag or starts an engine.
    held: AtomicBool,
    on_change: Arc<dyn Fn() + Send + Sync>,
}

impl ArtService {
    pub fn new(
        store: SharedStore,
        components: Arc<Components>,
        paused: Arc<dyn Fn() -> bool + Send + Sync>,
        screens: Arc<dyn Fn() -> Vec<(u32, u32)> + Send + Sync>,
        on_change: Arc<dyn Fn() + Send + Sync>,
    ) -> Arc<ArtService> {
        Arc::new(ArtService {
            cx: Ctx { store, components, paused, stop: Arc::new(AtomicBool::new(false)), pause_poll: Duration::from_secs(3), screens },
            state: Mutex::new((false, false)),
            held: AtomicBool::new(false),
            on_change,
        })
    }

    fn make_engine(&self) -> Option<Box<dyn Engine>> {
        let on = self.cx.store.lock().ok()?.settings().ai_upscale;
        if !on {
            return None;
        }
        let (exe, models) = self.cx.components.engine()?;
        Some(Box::new(RealEsrgan { exe, models }))
    }

    pub fn is_running(&self) -> bool {
        self.state.lock().is_ok_and(|s| s.0)
    }

    /// Start a pass in the background, or make the running one repeat once it ends.
    pub fn kick(self: &Arc<Self>) {
        if self.held.load(Ordering::SeqCst) {
            return;
        }
        self.cx.stop.store(false, Ordering::Relaxed);
        {
            let Ok(mut s) = self.state.lock() else { return };
            if s.0 {
                s.1 = true;
                return;
            }
            s.0 = true;
            s.1 = false;
        }
        let me = self.clone();
        std::thread::spawn(move || loop {
            // a picture that brings a decoder down must not leave "running" behind, or no pass would ever start again
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&me.cx, &|| me.make_engine(), &*me.on_change)));
            let Ok(mut s) = me.state.lock() else { return };
            if s.1 && !me.cx.stop.load(Ordering::Relaxed) {
                s.1 = false;
                continue;
            }
            s.0 = false;
            s.1 = false;
            return;
        });
    }

    /// Stop the running pass (killing a running engine) and wait for it, e.g. before the component folder is deleted.
    pub fn stop_and_wait(&self, timeout: Duration) {
        self.held.store(true, Ordering::SeqCst);
        self.cx.stop.store(true, Ordering::Relaxed);
        let t0 = std::time::Instant::now();
        while self.is_running() && t0.elapsed() < timeout {
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Undo [`ArtService::stop_and_wait`] and start a pass again.
    pub fn resume(self: &Arc<Self>) {
        self.held.store(false, Ordering::SeqCst);
        self.kick();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::{Components, Downloader, Spec};
    use crate::{Paths, Store};
    use hex_core::{ScannedGame, Source};

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-test-enh-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn jpg(p: &Path, w: u32, h: u32) {
        image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x % 251) as u8, (y % 241) as u8, 90])).save(p).unwrap();
    }

    /// Nearest-neighbour x4: a stand-in for the real engine.
    struct Nearest {
        calls: Mutex<u32>,
        fail: bool,
    }
    impl Engine for Nearest {
        fn upscale_x4(&self, src: &Path, dst: &Path, _: &dyn Fn() -> bool) -> Result<(), EngineError> {
            *self.calls.lock().unwrap() += 1;
            if self.fail {
                return Err(EngineError::Failed("boom".into()));
            }
            let i = image::open(src).map_err(|e| EngineError::Failed(e.to_string()))?;
            i.resize_exact(i.width() * 4, i.height() * 4, FilterType::Nearest).save(dst).map_err(|e| EngineError::Failed(e.to_string()))
        }
    }
    struct Arc2(Arc<Nearest>);
    impl Engine for Arc2 {
        fn upscale_x4(&self, s: &Path, d: &Path, i: &dyn Fn() -> bool) -> Result<(), EngineError> {
            self.0.upscale_x4(s, d, i)
        }
    }

    struct NoDl;
    impl Downloader for NoDl {
        fn download(&self, _: &str, _: &Path, _: u64, _: &mut dyn FnMut(u64, Option<u64>) -> bool) -> Result<(), String> {
            Err("no".into())
        }
    }

    fn setup(name: &str) -> (PathBuf, SharedStore, Arc<Components>, Ctx) {
        let d = tmp(name);
        let mut st = Store::open(Paths::new(d.join("data"))).unwrap();
        let mut a = ScannedGame::new(Source::Steam, "10", "Ten", true);
        a.install_dir = Some(d.join("inst"));
        let mut b = ScannedGame::new(Source::Epic, "e", "Epic One", false);
        let pn = d.join("pn");
        std::fs::create_dir_all(&pn).unwrap();
        jpg(&pn.join("e.jpg"), 640, 360);
        b.hero = Some(pn.join("e.jpg"));
        let mut c = ScannedGame::new(Source::Epic, "big", "Big One", false);
        jpg(&pn.join("big.jpg"), 2600, 400);
        c.hero = Some(pn.join("big.jpg"));
        st.set_imported(vec![a, b, c]);
        let art = d.join("data").join("covers").join("steam_10");
        std::fs::create_dir_all(&art).unwrap();
        jpg(&art.join("art-hero.jpg"), 960, 310);
        let store: SharedStore = Arc::new(Mutex::new(st));
        let spec = Spec { id: "x", version: "1", url: "", sha256: "", exe: "x.exe", required: &["x.exe"], max_download: 1, max_unpacked: 1 };
        let comps = Components::with(d.join("data").join("tools"), spec, Arc::new(NoDl));
        let cx = Ctx {
            store: store.clone(),
            components: comps.clone(),
            paused: Arc::new(|| false),
            stop: Arc::new(AtomicBool::new(false)),
            pause_poll: Duration::from_millis(5),
            screens: Arc::new(|| vec![(3840, 2160)]),
        };
        (d, store, comps, cx)
    }

    #[test]
    fn lanczos_without_engine_then_ai_replaces_it_and_failures_are_remembered() {
        let (d, store, _c, cx) = setup("flow");
        let rep = run(&cx, &|| None, &|| {});
        assert_eq!(rep.groups, 3);
        assert_eq!(rep.lanczos, 2, "steam:10 and the 640x360 epic hero; the 2600 px one needs nothing: {rep:?}");
        let g = store.lock().unwrap().game("steam:10").unwrap();
        assert_eq!(g.heroes[0].kind, "lanczos");
        assert_eq!((g.heroes[0].width, g.heroes[0].height), (1920, 620));
        assert_eq!(g.hero.as_deref(), Some(g.heroes[0].path.as_path()));
        assert!(g.heroes.iter().any(|h| h.kind == "hero" && h.width == 960), "original kept in the list");
        assert!(store.lock().unwrap().is_image_allowed(&g.heroes[0].path));
        let e = store.lock().unwrap().game("epic:e").unwrap();
        assert_eq!(e.heroes[0].kind, "lanczos");
        assert_eq!(e.heroes[0].width, 1280);
        let big = store.lock().unwrap().game("epic:big").unwrap();
        assert_eq!(big.heroes.len(), 1, "wide enough: no derived file");

        // second pass without engine does nothing new
        assert_eq!(run(&cx, &|| None, &|| {}).lanczos, 0);

        // AI engine: results at 4x, lanczos copy is removed, originals stay
        let eng = Arc::new(Nearest { calls: Mutex::new(0), fail: false });
        let e2 = eng.clone();
        let rep = run(&cx, &move || Some(Box::new(Arc2(e2.clone())) as Box<dyn Engine>), &|| {});
        assert_eq!(rep.ai, 2, "{rep:?}");
        let g = store.lock().unwrap().game("steam:10").unwrap();
        assert_eq!(g.heroes[0].kind, "upscaled");
        assert_eq!(g.heroes[0].width, 3840);
        assert!(!g.heroes.iter().any(|h| h.kind == "lanczos"));
        assert!(d.join("data/covers/steam_10/art-hero.jpg").is_file());
        assert!(!d.join("data/covers/steam_10/art-hero-lz.jpg").exists());
        assert_eq!(*eng.calls.lock().unwrap(), 2);
        // again: nothing to do
        let e3 = eng.clone();
        run(&cx, &move || Some(Box::new(Arc2(e3.clone())) as Box<dyn Engine>), &|| {});
        assert_eq!(*eng.calls.lock().unwrap(), 2);

        // a failing engine is remembered and not retried; lanczos is the fallback
        let (d2, store2, _c2, cx2) = setup("fail");
        let bad = Arc::new(Nearest { calls: Mutex::new(0), fail: true });
        let b2 = bad.clone();
        let eng_f = move || Some(Box::new(Arc2(b2.clone())) as Box<dyn Engine>);
        let r = run(&cx2, &eng_f, &|| {});
        assert_eq!(r.failed, 2);
        assert_eq!(r.lanczos, 2);
        run(&cx2, &eng_f, &|| {});
        assert_eq!(*bad.calls.lock().unwrap(), 2, "failure remembered");
        assert!(store2.lock().unwrap().art_failed_at("ai:steam_10").is_some());
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_dir_all(&d2);
    }

    /// The disk refuses the file (here a folder stands in its place).
    #[test]
    fn a_picture_that_cannot_be_saved_is_tried_again_next_time() {
        let (d, store, _c, cx) = setup("nodisk");
        let dir = d.join("data/covers/steam_10");
        for f in [AI_FILE, LZ_FILE] {
            std::fs::create_dir_all(dir.join(f).join("x")).unwrap();
        }
        let eng = Arc::new(Nearest { calls: Mutex::new(0), fail: false });
        let e2 = eng.clone();
        run(&cx, &move || Some(Box::new(Arc2(e2.clone())) as Box<dyn Engine>), &|| {});
        assert_eq!(*eng.calls.lock().unwrap(), 1, "the engine does not go on for a disk that takes nothing");
        for k in ["ai:steam_10", "lz:steam_10"] {
            assert!(store.lock().unwrap().art_failed_at(k).is_none(), "{k}");
        }
        std::fs::remove_dir_all(dir.join(LZ_FILE)).unwrap();
        run(&cx, &|| None, &|| {});
        assert!(dir.join(LZ_FILE).is_file());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_pass_that_panics_does_not_stand_in_the_way_of_the_next() {
        let (d, store, comps, _) = setup("panic");
        let asked = Arc::new(AtomicBool::new(false));
        let a = asked.clone();
        let screens = move || {
            assert!(a.swap(true, Ordering::SeqCst), "the first pass breaks");
            vec![(3840, 2160)]
        };
        let art = ArtService::new(store, comps, Arc::new(|| false), Arc::new(screens), Arc::new(|| {}));
        let settled = || {
            let t0 = std::time::Instant::now();
            while art.is_running() && t0.elapsed() < Duration::from_secs(20) {
                std::thread::sleep(Duration::from_millis(5));
            }
            !art.is_running()
        };
        art.kick();
        assert!(settled(), "running for ever");
        art.kick();
        assert!(settled() && d.join("data/covers/steam_10").join(LZ_FILE).is_file());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn nothing_is_enlarged_for_a_screen_the_original_fills_until_a_larger_one_comes() {
        let (d, store, _c, mut cx) = setup("screens");
        let art = d.join("data/covers/steam_10");
        jpg(&art.join("art-hero.jpg"), 1920, 620);
        cx.screens = Arc::new(|| vec![(2560, 1440)]);
        let rep = run(&cx, &|| None, &|| {});
        assert_eq!((rep.enough, rep.lanczos), (1, 1), "the 640x360 one is still too small: {rep:?}");
        assert!(!art.join("art-hero-lz.jpg").exists());
        assert_eq!(store.lock().unwrap().game("steam:10").unwrap().hero.as_deref(), Some(art.join("art-hero.jpg").as_path()));
        cx.screens = Arc::new(|| vec![(2560, 1440), (3840, 2160)]);
        assert_eq!(run(&cx, &|| None, &|| {}).lanczos, 1);
        assert!(art.join("art-hero-lz.jpg").is_file());
        // back on the small screen the copy stays
        cx.screens = Arc::new(|| vec![(2560, 1440)]);
        run(&cx, &|| None, &|| {});
        assert!(art.join("art-hero-lz.jpg").is_file());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn installed_games_go_first_and_stop_is_honoured() {
        let (d, store, _c, cx) = setup("order");
        let groups = plan(&store);
        assert_eq!(groups[0].key, "steam_10");
        cx.stop.store(true, Ordering::Relaxed);
        let rep = run(&cx, &|| None, &|| {});
        assert!(rep.interrupted && rep.lanczos == 0);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn paused_while_a_game_runs() {
        let (d, _store, _c, mut cx) = setup("pause");
        let flag = Arc::new(AtomicBool::new(true));
        let f2 = flag.clone();
        cx.paused = Arc::new(move || f2.load(Ordering::Relaxed));
        let t = std::thread::spawn(move || run(&cx, &|| None, &|| {}));
        std::thread::sleep(Duration::from_millis(150));
        assert!(!d.join("data/covers/steam_10/art-hero-lz.jpg").exists(), "waits while a game runs");
        flag.store(false, Ordering::Relaxed);
        let rep = t.join().unwrap();
        assert_eq!(rep.lanczos, 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn lanczos_sizes() {
        let i = DynamicImage::ImageRgb8(RgbImage::new(1920, 620));
        let o = lanczos_enlarge(&i).unwrap();
        assert_eq!((o.width(), o.height()), (3840, 1240));
        let i = DynamicImage::ImageRgb8(RgbImage::new(1438, 810));
        assert_eq!(lanczos_enlarge(&i).unwrap().width(), 2876);
        assert!(lanczos_enlarge(&DynamicImage::ImageRgb8(RgbImage::new(3800, 100))).is_none());
    }
}
