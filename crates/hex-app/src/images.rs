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

fn status(code: u16) -> Response<Vec<u8>> {
    Response::builder().status(code).body(Vec::new()).unwrap()
}

/// Asynchronous: the request is answered from a worker thread (file read, allow-list check), never on the UI thread, and the
/// allow-list is read from its own snapshot, so serving images never waits for the store mutex.
pub fn handle(ctx: UriSchemeContext<'_, Wry>, request: tauri::http::Request<Vec<u8>>, responder: UriSchemeResponder) {
    let raw = request.uri().path().trim_start_matches('/').to_string();
    let app = ctx.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || responder.respond(serve(&app, &raw)));
}

fn serve(app: &tauri::AppHandle, raw: &str) -> Response<Vec<u8>> {
    let path = PathBuf::from(percent_decode(raw));
    let Some(state) = app.try_state::<AppState>() else { return status(503) };
    if !(state.images.allowed(&path) || crate::extras::screenshot_allowed(&path)) {
        return status(403);
    }
    match std::fs::read(&path) {
        Ok(bytes) => Response::builder()
            .header("Content-Type", mime(&path))
            .header("Cache-Control", "max-age=86400")
            .header("Access-Control-Allow-Origin", "*")
            .body(bytes)
            .unwrap(),
        Err(_) => status(404),
    }
}

#[cfg(test)]
mod tests {
    use super::percent_decode;
    #[test]
    fn decode() {
        assert_eq!(percent_decode("C%3A%5Cx%5Ca.jpg"), "C:\\x\\a.jpg");
        assert_eq!(percent_decode("a%2"), "a%2");
        assert_eq!(percent_decode("%D0%98"), "И");
    }
}
