//! `heximg://` protocol (on Windows: `http://heximg.localhost/<encodeURIComponent(absolute path)>`).
//! Only files the store whitelists (`Store::is_image_allowed`) are served.

use crate::state::AppState;
use std::path::PathBuf;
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

fn mime(path: &std::path::Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("ico") => "image/x-icon",
        Some("bmp") => "image/bmp",
        _ => "application/octet-stream",
    }
}

/// The only webview allowed to use `heximg:`.
pub(crate) fn label_allowed(label: &str) -> bool {
    label == "main"
}

/// The launcher page's own origins (WebView2 serves it as http://tauri.localhost, other platforms as tauri://localhost). Images are fetched with
/// `crossorigin` (colour sampling, canvas), so the answer names exactly that origin; any other origin gets no CORS header.
pub(crate) fn cors_origin(origin: &str) -> Option<&str> {
    matches!(origin, "http://tauri.localhost" | "https://tauri.localhost" | "tauri://localhost").then_some(origin)
}

fn status(code: u16) -> Response<Vec<u8>> {
    Response::builder().status(code).body(Vec::new()).unwrap()
}

/// Asynchronous: the request is answered from a worker thread (file read, allow-list check), never on the UI thread, and the
/// allow-list is read from its own snapshot, so serving images never waits for the store mutex.
pub fn handle(ctx: UriSchemeContext<'_, Wry>, request: tauri::http::Request<Vec<u8>>, responder: UriSchemeResponder) {
    // only the launcher's own window reads local files: the sign-in and Xbox windows load third-party pages and scripts (audit M1)
    if !label_allowed(ctx.webview_label()) {
        responder.respond(status(403));
        return;
    }
    let raw = request.uri().path().trim_start_matches('/').to_string();
    let origin = request.headers().get("origin").and_then(|v| v.to_str().ok()).and_then(cors_origin).map(str::to_string);
    let app = ctx.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || responder.respond(serve(&app, &raw, origin.as_deref())));
}

fn serve(app: &tauri::AppHandle, raw: &str, origin: Option<&str>) -> Response<Vec<u8>> {
    let path = PathBuf::from(percent_decode(raw));
    let Some(state) = app.try_state::<AppState>() else { return status(503) };
    if hex_store::is_unc(&path) {
        return status(403);
    }
    if !(state.images.allowed(&path) || crate::extras::screenshot_allowed(&path)) {
        return status(403);
    }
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
    use super::{cors_origin, label_allowed, percent_decode};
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
    fn decode() {
        assert_eq!(percent_decode("C%3A%5Cx%5Ca.jpg"), "C:\\x\\a.jpg");
        assert_eq!(percent_decode("a%2"), "a%2");
        assert_eq!(percent_decode("%D0%98"), "И");
    }
}
