//! `heximg://` protocol (on Windows: `http://heximg.localhost/<encodeURIComponent(absolute path)>`).
//! Only files the store whitelists (`Store::is_image_allowed`) are served.

use crate::state::AppState;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread::Thread;
use tauri::{http::Response, Manager, UriSchemeContext, UriSchemeResponder, Wry};

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            // not a piece of `s`: that would end in the middle of a letter
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(crate) fn mime(path: &std::path::Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("ico") => "image/x-icon",
        Some("bmp") => "image/bmp",
        Some("avif") => "image/avif",
        _ => "application/octet-stream",
    }
}

/// The only webview allowed to use `heximg:`.
pub(crate) fn label_allowed(label: &str) -> bool {
    label == "main"
}

/// The launcher page's own origins (WebView2 serves it as http://tauri.localhost, other platforms as tauri://localhost).
/// Images are fetched with `crossorigin` (colour sampling, canvas), so the answer names exactly that origin. Any other
/// origin gets no CORS header.
pub(crate) fn cors_origin(origin: &str) -> Option<&str> {
    matches!(origin, "http://tauri.localhost" | "https://tauri.localhost" | "tauri://localhost").then_some(origin)
}

fn status(code: u16) -> Response<Vec<u8>> {
    Response::builder().status(code).body(Vec::new()).unwrap()
}

/// Answered from a worker thread (file read, allow-list check), never on the UI thread. The allow-list is read from its own
/// snapshot, so serving images never waits for the store mutex.
pub fn handle(ctx: UriSchemeContext<'_, Wry>, request: tauri::http::Request<Vec<u8>>, responder: UriSchemeResponder) {
    // only the launcher's own window reads local files: the sign-in and Xbox windows load third-party pages and scripts (audit M1)
    if !label_allowed(ctx.webview_label()) {
        responder.respond(status(403));
        return;
    }
    let raw = request.uri().path().trim_start_matches('/').to_string();
    let origin = request.headers().get("origin").and_then(|v| v.to_str().ok()).and_then(cors_origin).map(str::to_string);
    let (w, h) = wanted_size(request.uri().query());
    let range = request.headers().get("range").and_then(|v| v.to_str().ok()).map(str::to_string);
    let app = ctx.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || responder.respond(serve(&app, &raw, (w, h), range.as_deref(), origin.as_deref())));
}

/// `?w=<px>&h=<px>` of the request: the width the picture is shown at (device pixels), and the height of the box when it has to fill one.
/// Anything else is ignored, a height without a width too.
fn wanted_size(query: Option<&str>) -> (Option<u32>, Option<u32>) {
    let px = |name: &str| {
        let v = query?.split('&').find_map(|kv| kv.strip_prefix(name)?.strip_prefix('='))?;
        v.parse::<u32>().ok().filter(|n| (16..=16_384).contains(n))
    };
    let w = px("w");
    (w, w.and_then(|_| px("h")))
}

/// At most this many pictures are decoded and shrunk at once: a library with hundreds of big covers must not run every
/// core, or hold hundreds of megabytes of decoded pixels, while the user scrolls.
fn max_resizes() -> usize {
    // leave two cores for the UI and the system; one while the launcher is in the background (a game may be running)
    if crate::background::is_background() {
        return 1;
    }
    std::thread::available_parallelism().map(|n| n.get().saturating_sub(2)).unwrap_or(2).clamp(1, 6)
}

/// From this width on a picture fills the window: the user looks at nothing else, so it goes before the tiles.
const WINDOW_WIDTH: u32 = 1200;
/// Every place of this number goes to the one who waits longest, so nobody waits for ever.
const TURN_OF_THE_OLDEST: u64 = 8;

struct Ticket {
    nr: u64,
    /// What is made. Two of one name never run together: the second finds the copy the first one made.
    name: String,
    window: bool,
    thread: Thread,
}

/// The waiting line for picture work: window-sized pictures first, then the newest request. Who scrolls through a library with an empty
/// cache looks at the tiles asked for last; those scrolled past can wait.
struct Line {
    waiting: Vec<Ticket>,
    running: Vec<(u64, String)>,
    last: u64,
    given: u64,
}
static LINE: Mutex<Line> = Mutex::new(Line::new());

impl Line {
    const fn new() -> Line {
        Line { waiting: Vec::new(), running: Vec::new(), last: 0, given: 0 }
    }
    fn join(&mut self, name: String, w: u32, thread: Thread) -> u64 {
        self.last += 1;
        self.waiting.push(Ticket { nr: self.last, name, window: w >= WINDOW_WIDTH, thread });
        self.last
    }
    /// Gives the next place away, unless nobody waits for one or all are taken.
    fn next(&mut self, places: usize) -> Option<Ticket> {
        if self.running.len() >= places {
            return None;
        }
        let may = self.waiting.iter().enumerate().filter(|(_, t)| !self.running.iter().any(|(_, n)| *n == t.name));
        let of_the_oldest = self.given % TURN_OF_THE_OLDEST == TURN_OF_THE_OLDEST - 1;
        let (at, _) = if of_the_oldest { may.min_by_key(|(_, t)| t.nr) } else { may.max_by_key(|(_, t)| (t.window, t.nr)) }?;
        let t = self.waiting.swap_remove(at);
        self.given += 1;
        self.running.push((t.nr, t.name.clone()));
        Some(t)
    }
    fn hand_out(&mut self) {
        while let Some(t) = self.next(max_resizes()) {
            t.thread.unpark();
        }
    }
}

/// A place for picture work, given back when dropped.
pub(crate) struct Slot(u64);
impl Slot {
    /// Waits for a place to make `name`, a picture `w` wide.
    pub(crate) fn take(name: String, w: u32) -> Slot {
        let line = || LINE.lock().unwrap_or_else(PoisonError::into_inner);
        let nr = {
            let mut l = line();
            let nr = l.join(name, w, std::thread::current());
            l.hand_out();
            nr
        };
        while !line().running.iter().any(|(n, _)| *n == nr) {
            std::thread::park();
        }
        // decoding runs on the lowest thread priority: it must not take a core from a game or from the page
        crate::background::thread_priority(true);
        Slot(nr)
    }
}
impl Drop for Slot {
    fn drop(&mut self) {
        crate::background::thread_priority(false);
        let mut l = LINE.lock().unwrap_or_else(PoisonError::into_inner);
        l.running.retain(|(n, _)| *n != self.0);
        l.hand_out();
    }
}

/// The display-size copy of `path` in `dir`, made now if there is none; `None`: the original does. `made` is called after a new one.
pub(crate) fn copy_of(path: &Path, w: u32, h: Option<u32>, dir: &Path, made: impl FnOnce()) -> Option<PathBuf> {
    use hex_store::images::{thumb_lookup, thumbnail, Thumb};
    // a copy that exists (almost every request) must not queue behind the ones being made, nor drop its thread's priority
    let name = match thumb_lookup(path, w, h, dir) {
        Ok(Thumb::Ready(p)) => return Some(p),
        Ok(Thumb::Make { key, .. }) => key,
        _ => return None,
    };
    let _slot = Slot::take(name, w);
    let copy = thumbnail(path, w, h, dir).ok()??;
    made();
    Some(copy)
}

/// The file to send: a cached display-size copy when `w` asks for one and the original is clearly bigger, else the original.
pub(crate) fn pick_file(state: &AppState, path: PathBuf, w: Option<u32>) -> PathBuf {
    pick_sized(state, path, w, None)
}

fn pick_sized(state: &AppState, path: PathBuf, w: Option<u32>, h: Option<u32>) -> PathBuf {
    static MADE: AtomicUsize = AtomicUsize::new(0);
    let Some(w) = w else { return path };
    let dir = state.images.thumbs_dir();
    let made = || {
        if MADE.fetch_add(1, Ordering::Relaxed).is_multiple_of(64) {
            hex_store::images::prune_thumbs(&dir, 400 * 1024 * 1024);
        }
    };
    copy_of(&path, w, h, &dir, made).unwrap_or(path)
}

fn serve(app: &tauri::AppHandle, raw: &str, (w, h): (Option<u32>, Option<u32>), range: Option<&str>, origin: Option<&str>) -> Response<Vec<u8>> {
    let path = PathBuf::from(percent_decode(raw));
    let Some(state) = app.try_state::<AppState>() else { return status(503) };
    if hex_store::is_unc(&path) {
        return status(403);
    }
    // the user's screenshots and clips: its own index is the allow-list (media/mod.rs)
    if let Some(r) = crate::media::serve(app, &path, (w, h), range, origin) {
        return r;
    }
    if !state.images.allowed(&path) && !crate::emutrophies::picture_allowed(&path) {
        return status(403);
    }
    let path = pick_sized(&state, path, w, h);
    match std::fs::read(&path) {
        Ok(bytes) => {
            let mut r = Response::builder()
                .header("Content-Type", mime(&path))
                .header("Cache-Control", "max-age=86400")
                .header("X-Content-Type-Options", "nosniff")
                .header("Vary", "Origin");
            if let Some(o) = origin {
                r = r.header("Access-Control-Allow-Origin", o);
            }
            r.body(bytes).unwrap()
        }
        Err(_) => status(404),
    }
}

#[cfg(test)]
mod tests {
    use super::{cors_origin, label_allowed, percent_decode, wanted_size, Line, Slot};
    #[test]
    fn only_the_main_window_may_read_images() {
        assert!(label_allowed("main"));
        for l in ["", "signin", "xbox", "main2", "Main"] {
            assert!(!label_allowed(l), "{l}");
        }
    }

    #[test]
    fn cors_names_only_the_launchers_own_origin() {
        assert_eq!(cors_origin("http://tauri.localhost"), Some("http://tauri.localhost"));
        assert_eq!(cors_origin("tauri://localhost"), Some("tauri://localhost"));
        for o in ["", "null", "*", "http://evil.example", "http://tauri.localhost.evil.example", "http://heximg.localhost"] {
            assert_eq!(cors_origin(o), None, "{o}");
        }
    }

    #[test]
    fn size_query() {
        assert_eq!(wanted_size(Some("w=640")), (Some(640), None));
        assert_eq!(wanted_size(Some("a=1&w=1920")), (Some(1920), None));
        assert_eq!(wanted_size(Some("w=1920&h=1080")), (Some(1920), Some(1080)));
        assert_eq!(wanted_size(Some("w=1920&h=0")), (Some(1920), None), "a bad height is no height");
        for q in [None, Some(""), Some("w="), Some("w=abc"), Some("w=0"), Some("w=999999"), Some("x=5"), Some("h=1080"), Some("ww=5")] {
            assert_eq!(wanted_size(q), (None, None), "{q:?}");
        }
    }

    /// The names in the order they get the only place.
    fn order(l: &mut Line, mut each: impl FnMut(&mut Line)) -> Vec<String> {
        let mut out = Vec::new();
        while let Some(t) = l.next(1) {
            assert!(l.next(1).is_none(), "one place, one job");
            l.running.clear();
            out.push(t.name);
            each(l);
        }
        out
    }

    #[test]
    fn a_window_sized_picture_goes_first_then_the_newest_tile() {
        let mut l = Line::new();
        for (n, w) in [("t1", 384), ("hero1", 1920), ("t2", 384), ("hero2", 2560), ("t3", 384)] {
            l.join(n.into(), w, std::thread::current());
        }
        assert_eq!(order(&mut l, |_| {}), ["hero2", "hero1", "t3", "t2", "t1"]);
    }

    #[test]
    fn nobody_waits_for_ever() {
        let mut l = Line::new();
        l.join("first".into(), 384, std::thread::current());
        let mut n = 0;
        // somebody newer and bigger is always there
        let got = order(&mut l, |l| {
            n += 1;
            if n < 40 {
                l.join(format!("hero{n}"), 1920, std::thread::current());
            }
        });
        assert!(got.iter().position(|x| x == "first").unwrap() < 8, "{got:?}");
        assert_eq!(got.len(), 40);
    }

    #[test]
    fn one_copy_has_one_maker() {
        let mut l = Line::new();
        for n in ["a", "a", "b"] {
            l.join(n.into(), 384, std::thread::current());
        }
        let first = (l.next(3).unwrap().name, l.next(3).unwrap().name);
        assert_eq!(first, ("b".to_string(), "a".to_string()));
        assert!(l.next(3).is_none(), "the second maker of a waits");
        l.running.retain(|(_, n)| n != "a");
        assert_eq!(l.next(3).unwrap().name, "a");
    }

    #[test]
    fn every_place_comes_back() {
        let done = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|s| {
            for i in 0..60 {
                let done = &done;
                s.spawn(move || {
                    let _slot = Slot::take(format!("test{}", i % 20), if i % 7 == 0 { 1920 } else { 384 });
                    done.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                });
            }
        });
        assert_eq!(done.into_inner(), 60);
    }

    #[test]
    fn decode() {
        assert_eq!(percent_decode("C%3A%5Cx%5Ca.jpg"), "C:\\x\\a.jpg");
        assert_eq!(percent_decode("a%2"), "a%2");
        assert_eq!(percent_decode("%D0%98"), "И");
        assert_eq!(percent_decode("%aИ.jpg"), "%aИ.jpg", "half a letter after the sign");
    }
}
