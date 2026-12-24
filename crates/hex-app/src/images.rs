//! `heximg://` protocol (on Windows: `http://heximg.localhost/<encodeURIComponent(absolute path)>`).
//! Only files the store whitelists (`Store::is_image_allowed`) are served.

use crate::state::AppState;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};
use tauri::{http::Response, Manager, UriSchemeContext, UriSchemeResponder, Wry};

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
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
    let w = wanted_width(request.uri().query());
    let range = request.headers().get("range").and_then(|v| v.to_str().ok()).map(str::to_string);
    let app = ctx.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || responder.respond(serve(&app, &raw, w, range.as_deref(), origin.as_deref())));
}

/// `?w=<px>` of the request: the width the picture is shown at (device pixels). Anything else is ignored.
fn wanted_width(query: Option<&str>) -> Option<u32> {
    query?.split('&').find_map(|kv| kv.strip_prefix("w=")).and_then(|v| v.parse::<u32>().ok()).filter(|w| (16..=16_384).contains(w))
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
static RESIZING: (Mutex<usize>, Condvar) = (Mutex::new(0), Condvar::new());

pub(crate) struct Slot;
impl Slot {
    pub(crate) fn take() -> Slot {
        let mut n = RESIZING.0.lock().unwrap_or_else(|e| e.into_inner());
        while *n >= max_resizes() {
            n = RESIZING.1.wait(n).unwrap_or_else(|e| e.into_inner());
        }
        *n += 1;
        // decoding runs on the lowest thread priority: it must not take a core from a game or from the page
        crate::background::thread_priority(true);
        Slot
    }
}
impl Drop for Slot {
    fn drop(&mut self) {
        crate::background::thread_priority(false);
        *RESIZING.0.lock().unwrap_or_else(|e| e.into_inner()) -= 1;
        RESIZING.1.notify_one();
    }
}
static MADE: AtomicUsize = AtomicUsize::new(0);

/// The file to send: a cached display-size copy when `w` asks for one and the original is clearly bigger, else the original.
pub(crate) fn pick_file(state: &AppState, path: PathBuf, w: Option<u32>) -> PathBuf {
    let Some(w) = w else { return path };
    let dir = state.images.thumbs_dir();
    // a copy that exists (almost every request) must not queue behind the ones being made, nor drop its thread's priority
    match hex_store::images::thumb_lookup(&path, w, &dir) {
        Ok(hex_store::images::Thumb::Ready(p)) => return p,
        Ok(hex_store::images::Thumb::Make { .. }) => {}
        _ => return path,
    }
    let _slot = Slot::take();
    match hex_store::images::thumbnail(&path, w, &dir) {
        Ok(Some(t)) => {
            if MADE.fetch_add(1, Ordering::Relaxed) % 64 == 63 {
                hex_store::images::prune_thumbs(&dir, 400 * 1024 * 1024);
            }
            t
        }
        _ => path,
    }
}

fn serve(app: &tauri::AppHandle, raw: &str, w: Option<u32>, range: Option<&str>, origin: Option<&str>) -> Response<Vec<u8>> {
    let path = PathBuf::from(percent_decode(raw));
    let Some(state) = app.try_state::<AppState>() else { return status(503) };
    if hex_store::is_unc(&path) {
        return status(403);
    }
    // the user's screenshots and clips: its own index is the allow-list (media/mod.rs)
    if let Some(r) = crate::media::serve(app, &path, w, range, origin) {
        return r;
    }
    if !state.images.allowed(&path) && !crate::emutrophies::picture_allowed(&path) {
        return status(403);
    }
    let path = pick_file(&state, path, w);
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
    use super::{cors_origin, label_allowed, percent_decode, wanted_width};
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
    fn width_query() {
        assert_eq!(wanted_width(Some("w=640")), Some(640));
        assert_eq!(wanted_width(Some("a=1&w=1920")), Some(1920));
        for q in [None, Some(""), Some("w="), Some("w=abc"), Some("w=0"), Some("w=999999"), Some("x=5")] {
            assert_eq!(wanted_width(q), None, "{q:?}");
        }
    }

    #[test]
    fn decode() {
        assert_eq!(percent_decode("C%3A%5Cx%5Ca.jpg"), "C:\\x\\a.jpg");
        assert_eq!(percent_decode("a%2"), "a%2");
        assert_eq!(percent_decode("%D0%98"), "И");
    }
}
