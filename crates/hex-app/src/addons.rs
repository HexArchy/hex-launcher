//! Addons: the Tauri side. The rules live in the `hex-addons` crate (manifest, permissions, the call gate, storage, signatures); this file
//! connects them to the app: the `hexaddon://` protocol that serves the sandbox frame and package images, the commands the UI uses,
//! and the few things only the app can do (HTTPS fetch, opening a launch target, the library list).
//!
//! The addon's JavaScript never runs in the launcher's page. The UI puts it in an `<iframe sandbox="allow-scripts">` served by the
//! protocol below with a CSP that forbids the network; the code itself runs in a Worker inside. See docs/addons.md.

use crate::state::AppState;
use hex_addons::content::Launch;
use hex_addons::registry::{self, Update};
use hex_addons::{AddonInfo, ApiError, InstallOutcome, Outcome};
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::OnceLock;
use std::time::Instant;
use tauri::{http::Response, Manager, State, UriSchemeContext, Wry};

const FRAME_JS: &str = include_str!("../ui/addon-runtime/frame.js");
const FRAME_HTML: &str = "<!doctype html><html><head><meta charset=\"utf-8\"></head><body><script src=\"/__rt/frame.js\"></script></body></html>";
/// The sandbox frame: scripts only from its own protocol and from blob: (the worker); no network, no images, no styles, no frames.
const FRAME_CSP: &str = "default-src 'none'; script-src 'self' http://hexaddon.localhost hexaddon: blob:; worker-src blob:; connect-src 'none'; img-src 'none'; style-src 'none'; frame-src 'none'; form-action 'none'; base-uri 'none'";

fn clock_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

fn plain(code: u16, ctype: &str, body: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .status(code)
        .header("Content-Type", ctype)
        .header("X-Content-Type-Options", "nosniff")
        .header("Cache-Control", "no-store")
        .body(body)
        .unwrap()
}

/// `hexaddon://` (on Windows: `http://hexaddon.localhost/<addon id>/<path>`): the frame page, its script, and the images of a package.
pub fn handle(ctx: UriSchemeContext<'_, Wry>, request: tauri::http::Request<Vec<u8>>) -> Response<Vec<u8>> {
    let path = request.uri().path().trim_start_matches('/').to_string();
    let Some((first, rest)) = path.split_once('/') else { return plain(404, "text/plain", Vec::new()) };
    if first == "__rt" {
        return if rest == "frame.js" { plain(200, "text/javascript; charset=utf-8", FRAME_JS.as_bytes().to_vec()) } else { plain(404, "text/plain", Vec::new()) };
    }
    let state = ctx.app_handle().state::<AppState>();
    if rest == "frame.html" {
        if state.addons.info(first).is_none() {
            return plain(404, "text/plain", Vec::new());
        }
        return Response::builder()
            .status(200)
            .header("Content-Type", "text/html; charset=utf-8")
            .header("Content-Security-Policy", FRAME_CSP)
            .header("X-Content-Type-Options", "nosniff")
            .header("Cache-Control", "no-store")
            .body(FRAME_HTML.as_bytes().to_vec())
            .unwrap();
    }
    match state.addons.asset(first, &percent_decode(rest)) {
        Some((bytes, mime)) => Response::builder().status(200).header("Content-Type", mime).header("X-Content-Type-Options", "nosniff").header("Cache-Control", "max-age=300").body(bytes).unwrap(),
        None => plain(404, "text/plain", Vec::new()),
    }
}

fn hex_val(c: u8) -> Option<u8> {
    (c as char).to_digit(16).map(|d| d as u8)
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex_val(b[i + 1]), hex_val(b[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CallReply {
    pub value: Value,
    /// A message the UI shows (toast / notify); the addon only gets `value`.
    pub effect: Option<Value>,
}

fn to_str<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

#[tauri::command]
pub async fn addons_list(app: tauri::AppHandle) -> Result<Vec<AddonInfo>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        state.addons.rescan();
        state.addons.list()
    })
    .await
    .map_err(to_str)
}

#[tauri::command]
pub async fn addons_install(app: tauri::AppHandle, path: String) -> Result<InstallOutcome, String> {
    let p = std::path::PathBuf::from(path.trim().trim_matches('"'));
    tauri::async_runtime::spawn_blocking(move || app.state::<AppState>().addons.install_path(&p)).await.map_err(to_str)?
}

#[tauri::command]
pub fn addons_remove(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.addons.remove(&id)
}

#[tauri::command]
pub fn addons_set_enabled(state: State<'_, AppState>, id: String, enabled: bool) -> Result<(), String> {
    state.addons.set_enabled(&id, enabled)
}

#[tauri::command]
pub fn addons_set_permission(state: State<'_, AppState>, id: String, perm: String, on: bool) -> Result<(), String> {
    state.addons.set_permission(&id, &perm, on)
}

#[tauri::command]
pub fn addons_grant_all(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.addons.grant_all(&id)
}

/// The script of an enabled addon, for the sandbox frame.
#[tauri::command]
pub fn addons_entry(state: State<'_, AppState>, id: String) -> Result<String, ApiError> {
    state.addons.entry_source(&id)
}

/// Every `hex.*` call of an addon. The UI forwards it untouched; the answer (or error code) goes back to the addon.
#[tauri::command]
pub async fn addons_call(app: tauri::AppHandle, id: String, method: String, params: Value) -> Result<CallReply, ApiError> {
    let out = {
        let state = app.state::<AppState>();
        state.addons.call(&id, &method, &params, clock_ms())?
    };
    Ok(match out {
        Outcome::Value(v) => CallReply { value: v, effect: None },
        Outcome::Toast(t) => CallReply { value: json!(true), effect: Some(json!({ "kind": "toast", "text": t })) },
        Outcome::Notify { title, body } => CallReply { value: json!(true), effect: Some(json!({ "kind": "notify", "title": title, "body": body })) },
        Outcome::Games => {
            let app2 = app.clone();
            let list = tauri::async_runtime::spawn_blocking(move || {
                let state = app2.state::<AppState>();
                let lib = state.store.lock().map(|s| s.library()).ok();
                lib.map(|l| l.games.iter().filter(|g| !g.hidden).take(2000).map(|g| json!({ "id": g.id, "title": g.title, "source": g.source.as_str(), "installed": g.installed })).collect::<Vec<_>>()).unwrap_or_default()
            })
            .await
            .unwrap_or_default();
            CallReply { value: Value::Array(list), effect: None }
        }
        Outcome::Fetch(req) => {
            let r = tauri::async_runtime::spawn_blocking(move || hex_addons::net::execute(&req)).await.map_err(|e| ApiError { code: "failed", message: e.to_string() })?;
            let r = r.map_err(|e| ApiError { code: "failed", message: e })?;
            CallReply { value: serde_json::to_value(r).unwrap_or(Value::Null), effect: None }
        }
    })
}

/// Tiles / games an addon returned, reduced to plain data (see `hex_addons::content`).
#[tauri::command]
pub fn addons_sanitize(state: State<'_, AppState>, id: String, kind: String, value: Value) -> Result<Value, ApiError> {
    let items = state.addons.sanitize(&id, &kind, &value)?;
    Ok(serde_json::to_value(items).unwrap_or(Value::Null))
}

/// Starts what a tile / library game of an addon points at (a web page or launcher link; a program only with `launch.exe`).
#[tauri::command]
pub fn addons_launch(state: State<'_, AppState>, id: String, launch: Value) -> Result<(), String> {
    let l = state.addons.check_launch(&id, &launch).map_err(to_str)?;
    match l {
        Launch::Url { url } => open_url(&url),
        Launch::Exe { exe, args } => start_exe(&exe, &args),
    }
}

#[cfg(windows)]
fn open_url(url: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("rundll32.exe").arg("url.dll,FileProtocolHandler").arg(url).creation_flags(0x0800_0000).spawn().map(|_| ()).map_err(to_str)
}

#[cfg(not(windows))]
fn open_url(_: &str) -> Result<(), String> {
    Err("unsupported".into())
}

fn start_exe(exe: &str, args: &str) -> Result<(), String> {
    let p = std::path::Path::new(exe);
    if !p.is_file() {
        return Err("program not found".into());
    }
    let mut c = std::process::Command::new(p);
    c.args(args.split_whitespace());
    if let Some(d) = p.parent() {
        c.current_dir(d);
    }
    c.spawn().map(|_| ()).map_err(to_str)
}

#[tauri::command]
pub fn addons_set_setting(state: State<'_, AppState>, id: String, key: String, value: Value) -> Result<Value, String> {
    state.addons.set_setting(&id, &key, &value).map(Value::Object)
}

#[tauri::command]
pub fn addons_themes(state: State<'_, AppState>) -> Vec<hex_addons::host::ThemeInfo> {
    state.addons.themes()
}

#[tauri::command]
pub fn addons_active_theme(state: State<'_, AppState>) -> Option<hex_addons::host::ThemeInfo> {
    state.addons.active_theme()
}

#[tauri::command]
pub fn addons_set_theme(state: State<'_, AppState>, addon: Option<String>, theme: Option<String>) -> Result<Option<hex_addons::host::ThemeInfo>, String> {
    match (addon, theme) {
        (Some(a), Some(t)) => state.addons.set_active_theme(Some((&a, &t))),
        _ => state.addons.set_active_theme(None),
    }
}

/// A timeout / crash / broken answer seen by the UI. True when this switched the addon off.
#[tauri::command]
pub fn addons_strike(state: State<'_, AppState>, id: String, reason: String) -> bool {
    state.addons.strike(&id, &reason, clock_ms())
}

#[tauri::command]
pub fn addons_open_folder(state: State<'_, AppState>) -> Result<(), String> {
    let dir = state.addons.root().to_path_buf();
    let _ = std::fs::create_dir_all(&dir);
    #[cfg(windows)]
    {
        return std::process::Command::new("explorer.exe").arg(&dir).spawn().map(|_| ()).map_err(to_str);
    }
    #[cfg(not(windows))]
    Err("unsupported".into())
}

// ---- registry (hidden: HEX_ADDONS_REGISTRY=<https url of an index.json>). A marketplace plugs in here later.

fn registry_url() -> Option<String> {
    std::env::var("HEX_ADDONS_REGISTRY").ok().filter(|u| u.starts_with("https://"))
}

use hex_addons::net::http_get;

/// Newer versions of the installed addons in the registry index. Off (an error) unless the hidden flag is set.
#[tauri::command]
pub async fn addons_check_updates(app: tauri::AppHandle) -> Result<Vec<Update>, String> {
    let url = registry_url().ok_or("registry is not enabled")?;
    tauri::async_runtime::spawn_blocking(move || {
        let text = String::from_utf8(http_get(&url, registry::MAX_INDEX as u64)?).map_err(to_str)?;
        let index = registry::parse_index(&text).map_err(to_str)?;
        let installed = app.state::<AppState>().addons.versions();
        Ok(registry::check_updates(&index, &installed))
    })
    .await
    .map_err(to_str)?
}

/// Downloads, verifies (sha-256, publisher signature) and installs one update from the registry. Hidden like the check.
#[tauri::command]
pub async fn addons_update(app: tauri::AppHandle, id: String) -> Result<InstallOutcome, String> {
    let url = registry_url().ok_or("registry is not enabled")?;
    tauri::async_runtime::spawn_blocking(move || {
        let text = String::from_utf8(http_get(&url, registry::MAX_INDEX as u64)?).map_err(to_str)?;
        let index = registry::parse_index(&text).map_err(to_str)?;
        let entry = index.addons.iter().find(|a| a.id == id).ok_or("not in the registry")?;
        let rel = registry::latest_compatible(entry).ok_or("no compatible version")?;
        let bytes = http_get(&rel.url, registry::MAX_ARCHIVE)?;
        let keys: Vec<String> = index.publishers.get(&entry.publisher).map(|p| p.keys.clone()).unwrap_or_default();
        let trusted: Vec<String> = registry::BUILTIN_TRUSTED_KEYS.iter().map(|s| s.to_string()).collect();
        registry::verify_archive(&bytes, &id, rel, &keys, &trusted, true).map_err(to_str)?;
        app.state::<AppState>().addons.install_registry(&bytes, &id, &rel.version)
    })
    .await
    .map_err(to_str)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode() {
        assert_eq!(percent_decode("img%2Fa.png"), "img/a.png");
        assert_eq!(percent_decode("a%2"), "a%2");
        assert_eq!(percent_decode("a%\u{e9}xy"), "a%\u{e9}xy");
    }

    #[test]
    fn frame_is_locked_down() {
        for needle in ["default-src 'none'", "connect-src 'none'", "worker-src blob:"] {
            assert!(FRAME_CSP.contains(needle), "{needle}");
        }
        assert!(!FRAME_CSP.contains("unsafe"));
        // the relay must never mention the launcher's IPC
        assert!(!FRAME_JS.contains("__TAURI__") && !FRAME_JS.contains("invoke("));
    }
}
