//! Addons: the Tauri side. The rules (manifest, permissions, the call gate, storage, signatures) live in the `hex-addons`
//! crate. This file connects them to the app: the `hexaddon://` protocol that serves the sandbox frame and package images,
//! the commands the UI uses, and what only the app can do (HTTPS fetch, opening a launch target, the library list).
//!
//! The addon's JavaScript never runs in the launcher's page. The UI puts it in an `<iframe sandbox="allow-scripts">` served by
//! the protocol below with a CSP that forbids the network, and the code itself runs in a Worker inside. See docs/addons.md.

use crate::state::AppState;
use hex_addons::content::Launch;
use hex_addons::net::http_get;
use hex_addons::registry::{self, Update};
use hex_addons::{AddonInfo, ApiError, InstallOutcome, Outcome};
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::OnceLock;
use std::time::Instant;
use tauri::{http::Response, Manager, State, UriSchemeContext, UriSchemeResponder, Wry};

const FRAME_JS: &str = include_str!("../ui/addon-runtime/frame.js");
const FRAME_HTML: &str = "<!doctype html><html><head><meta charset=\"utf-8\"></head><body><script src=\"/__rt/frame.js\"></script></body></html>";
/// The sandbox frame: scripts only from its own protocol and from blob: (the worker), and no network, images, styles or frames.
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
/// Only the launcher's own window may use it (the sign-in and Xbox windows load third-party pages), and the answer is built on a
/// worker thread: package images are read from disk and must not hold up the UI thread.
pub fn handle(ctx: UriSchemeContext<'_, Wry>, request: tauri::http::Request<Vec<u8>>, responder: UriSchemeResponder) {
    if !crate::images::label_allowed(ctx.webview_label()) {
        responder.respond(plain(403, "text/plain", Vec::new()));
        return;
    }
    let path = request.uri().path().trim_start_matches('/').to_string();
    let app = ctx.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || responder.respond(serve(&app, &path)));
}

fn serve(app: &tauri::AppHandle, path: &str) -> Response<Vec<u8>> {
    if crate::family::is_shut() {
        return plain(403, "text/plain", Vec::new());
    }
    let Some((first, rest)) = path.split_once('/') else { return plain(404, "text/plain", Vec::new()) };
    if first == "__rt" {
        return if rest == "frame.js" {
            plain(200, "text/javascript; charset=utf-8", FRAME_JS.as_bytes().to_vec())
        } else {
            plain(404, "text/plain", Vec::new())
        };
    }
    let Some(state) = app.try_state::<AppState>() else { return plain(503, "text/plain", Vec::new()) };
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
        Some((bytes, mime)) => Response::builder()
            .status(200)
            .header("Content-Type", mime)
            .header("X-Content-Type-Options", "nosniff")
            .header("Cache-Control", "max-age=300")
            .body(bytes)
            .unwrap(),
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
        Outcome::Refresh => CallReply { value: json!(true), effect: Some(json!({ "kind": "refresh" })) },
        Outcome::Games { activity, id: only } => {
            let single = only.is_some();
            let list = tauri::async_runtime::spawn_blocking(move || {
                let state = app.state::<AppState>();
                let lib = state.store.lock().map(|s| s.library()).ok();
                lib.map(|l| {
                    l.games
                        .iter()
                        .filter(|g| !g.hidden && only.as_ref().is_none_or(|id| g.id == *id))
                        .take(2000)
                        .map(|g| {
                            let mut v = json!({ "id": g.id, "title": g.title, "source": g.source.as_str(), "installed": g.installed });
                            if activity {
                                v["lastPlayed"] = json!(g.last_played);
                                v["playtimeSeconds"] = json!(g.playtime_secs);
                                v["favorite"] = json!(g.favorite);
                            }
                            v
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
            })
            .await
            .unwrap_or_default();
            let value = if single { list.into_iter().next().unwrap_or(Value::Null) } else { Value::Array(list) };
            CallReply { value, effect: None }
        }
        Outcome::Fetch(req) => {
            let r = tauri::async_runtime::spawn_blocking(move || hex_addons::net::execute(&req))
                .await
                .map_err(|e| ApiError { code: "failed", message: e.to_string() })?;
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

/// Opens what a tile / library game of an addon points at after the user pressed it: a page, or a program (only with `launch.exe`). A game of
/// the library is not started here: the UI starts it like the user's own press on that game.
#[tauri::command]
pub fn addons_launch(state: State<'_, AppState>, id: String, launch: Value, confirm: Option<bool>) -> Result<(), String> {
    let l = state.addons.check_launch(&id, &launch).map_err(to_str)?;
    match l {
        Launch::Url { url } => open_url(&url),
        Launch::Exe { exe, args } => {
            let roots = state.addons.info(&id).map(|i| i.exe_roots).unwrap_or_default();
            let real = real_program(&exe, &roots)?;
            // The first start of a command shows all of it and waits for a yes: the UI asks, then calls again with confirm = true.
            if !state.addons.command_confirmed(&id, &exe, &args) {
                if confirm != Some(true) {
                    return Err(format!("needs_confirm:{}", Launch::Exe { exe, args }.command_line()));
                }
                state.addons.confirm_command(&id, &exe, &args);
            }
            // the platform's own way to start a program: no shell, the arguments one by one, a macOS .app through Launch Services
            let real = std::path::Path::new(&real);
            crate::platform::get().launcher().spawn(real, &args, real.parent()).map(|_| ()).map_err(to_str)
        }
    }
}

/// The user picks a folder for an addon's programs (`launch.exe` works only inside such folders).
#[tauri::command]
pub fn addons_add_exe_root(state: State<'_, AppState>, id: String, path: String) -> Result<(), String> {
    let p = std::path::Path::new(path.trim().trim_matches('"'));
    let canon = std::fs::canonicalize(p).map_err(|_| "folder not found".to_string())?;
    if !canon.is_dir() {
        return Err("not a folder".into());
    }
    state.addons.add_exe_root(&id, &plain_path(&canon))
}

#[tauri::command]
pub fn addons_remove_exe_root(state: State<'_, AppState>, id: String, path: String) -> Result<(), String> {
    state.addons.remove_exe_root(&id, &path)
}

/// `\\?\C:\x` -> `C:\x`.
fn plain_path(p: &std::path::Path) -> String {
    let s = p.display().to_string();
    s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
}

fn open_url(url: &str) -> Result<(), String> {
    crate::platform::get().launcher().open_uri(url).map_err(to_str)
}

/// The real file behind a program of an addon (links and `..` resolved). It must sit inside a folder the user picked for the addon, must
/// not be the system's or an interpreter, and must be something this system can start.
fn real_program(exe: &str, roots: &[String]) -> Result<String, String> {
    use hex_addons::programs;
    let real = plain_path(&std::fs::canonicalize(exe).map_err(|_| "program not found".to_string())?);
    let inside = roots.iter().filter_map(|r| std::fs::canonicalize(r).ok()).any(|r| programs::within(&real, &plain_path(&r)));
    if !inside || !programs::valid_program(&real) {
        return Err("the program is outside the folders chosen for this addon".into());
    }
    if !hex_platform::gamefiles::startable(std::path::Path::new(&real)) {
        return Err("this file is not a program that can be started here".into());
    }
    Ok(real)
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

// ---- integration providers (docs/addons.md, "Replacing an integration")

#[tauri::command]
pub fn addons_providers(state: State<'_, AppState>) -> Vec<hex_addons::host::ProviderInfo> {
    state.addons.providers()
}

/// Switch an integration to an addon. `acknowledged` is the user's answer to the warning the UI shows first.
#[tauri::command]
pub fn addons_set_override(state: State<'_, AppState>, builtin: String, addon: String, acknowledged: bool) -> Result<(), String> {
    state.addons.set_override(&builtin, &addon, acknowledged)
}

/// Back to the built-in integration.
#[tauri::command]
pub fn addons_clear_override(state: State<'_, AppState>, builtin: String) -> Result<(), String> {
    state.addons.clear_override(&builtin)
}

/// Who answers `cap` of `builtin` right now (`{ source: "builtin" | "addon", addon }`).
#[tauri::command]
pub fn addons_route(state: State<'_, AppState>, builtin: String, cap: String) -> hex_addons::host::Route {
    state.addons.route(&builtin, &cap)
}

/// The overriding addon failed or timed out. The UI has already used the built-in code for that call; true = switched back for good.
#[tauri::command]
pub fn addons_provider_failed(state: State<'_, AppState>, builtin: String, reason: String) -> bool {
    state.addons.provider_failed(&builtin, &reason, clock_ms())
}

#[tauri::command]
pub fn addons_provider_ok(state: State<'_, AppState>, builtin: String) {
    state.addons.provider_ok(&builtin);
}

/// What the overriding addon answered, reduced to plain data (games, a launch target, art, store items).
#[tauri::command]
pub fn addons_provider_sanitize(state: State<'_, AppState>, addon: String, builtin: String, cap: String, value: Value) -> Result<Value, ApiError> {
    state.addons.sanitize_provider(&addon, &builtin, &cap, &value)
}

/// Answers of panels, store sources, metadata providers, hooks and commands, reduced to plain data.
#[tauri::command]
pub fn addons_sanitize_rich(state: State<'_, AppState>, id: String, kind: String, value: Value) -> Result<Value, ApiError> {
    state.addons.sanitize_rich(&id, &kind, &value)
}

/// Scheduled tasks that are due now (rate-limited by the host). The UI runs each one in its sandbox.
#[tauri::command]
pub fn addons_tasks_due(state: State<'_, AppState>) -> Vec<Value> {
    state.addons.due_tasks(clock_ms()).into_iter().map(|(addon, task)| json!({ "addon": addon, "task": task })).collect()
}

/// Copies an addon wallpaper into this profile's wallpapers folder (where the normal wallpaper rules apply) and returns the file path.
#[tauri::command]
pub fn addons_wallpaper_apply(state: State<'_, AppState>, addon: String, id: String) -> Result<String, String> {
    let (bytes, ext) = state.addons.wallpaper_file(&addon, &id).map_err(to_str)?;
    let dir = state.store.lock().map_err(to_str)?.paths().wallpapers();
    std::fs::create_dir_all(&dir).map_err(to_str)?;
    let file = dir.join(format!("{addon}-{id}.{ext}"));
    std::fs::write(&file, bytes).map_err(to_str)?;
    Ok(file.display().to_string())
}

/// What happened to the addon state file: restored, lost, or not saved.
#[tauri::command]
pub fn addons_warnings(state: State<'_, AppState>) -> Vec<hex_addons::host::Warning> {
    state.addons.warnings()
}

#[tauri::command]
pub fn addons_open_folder(state: State<'_, AppState>) -> Result<(), String> {
    let dir = state.addons.root().to_path_buf();
    let _ = std::fs::create_dir_all(&dir);
    crate::platform::get().launcher().open_path(&dir).map_err(to_str)
}

// ---- registry (hidden: HEX_ADDONS_REGISTRY=<https url of an index.json>)

fn registry_url() -> Option<String> {
    crate::devenv::var("HEX_ADDONS_REGISTRY").filter(|u| u.starts_with("https://"))
}

fn fetch_index(url: &str) -> Result<registry::Index, String> {
    let text = String::from_utf8(http_get(url, registry::MAX_INDEX as u64)?).map_err(to_str)?;
    registry::parse_index(&text).map_err(to_str)
}

/// Newer versions of the installed addons in the registry index. Off (an error) unless the hidden flag is set.
#[tauri::command]
pub async fn addons_check_updates(app: tauri::AppHandle) -> Result<Vec<Update>, String> {
    let url = registry_url().ok_or("registry is not enabled")?;
    tauri::async_runtime::spawn_blocking(move || {
        let index = fetch_index(&url)?;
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
        let index = fetch_index(&url)?;
        let entry = index.addons.iter().find(|a| a.id == id).ok_or("not in the registry")?;
        let rel = registry::latest_compatible(entry).ok_or("no compatible version")?;
        let bytes = http_get(&rel.url, registry::MAX_ARCHIVE)?;
        let keys: Vec<String> = index.publishers.get(&entry.publisher).map(|p| p.keys.clone()).unwrap_or_default();
        let trusted: Vec<String> = registry::BUILTIN_TRUSTED_KEYS.iter().map(ToString::to_string).collect();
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
        for needle in ["default-src 'none'", "connect-src 'none'", "worker-src blob:", "frame-src 'none'", "form-action 'none'"] {
            assert!(FRAME_CSP.contains(needle), "{needle}");
        }
        assert!(!FRAME_CSP.contains("unsafe"));
        // The relay must never mention the launcher's IPC.
        assert!(!FRAME_JS.contains("__TAURI__") && !FRAME_JS.contains("invoke("));
    }

    /// The launcher's own page may frame nothing but the addon protocol and the privacy-enhanced YouTube player (no other web pages, no `*`).
    #[test]
    fn launcher_csp_frames_only_hexaddon() {
        let conf = include_str!("../tauri.conf.json");
        let csp = conf.split("\"csp\"").nth(1).expect("csp in tauri.conf.json").split('"').nth(1).unwrap();
        let frame = csp.split(';').map(str::trim).find(|d| d.starts_with("frame-src")).expect("an explicit frame-src");
        let srcs: Vec<&str> = frame.split_whitespace().skip(1).collect();
        assert!(
            !srcs.is_empty() && srcs.iter().all(|s| matches!(*s, "http://hexaddon.localhost" | "hexaddon:" | "https://www.youtube-nocookie.com")),
            "{frame}"
        );
    }

    #[test]
    fn only_a_program_inside_a_picked_folder_is_started() {
        // a program that surely exists and may run: this test itself
        let me = plain_path(&std::fs::canonicalize(std::env::current_exe().unwrap()).unwrap());
        let dir = std::path::Path::new(&me).parent().unwrap().display().to_string();
        assert!(real_program(&me, &[]).is_err());
        assert!(real_program(&me, &["C:\\Games".into(), "/home/me/Games".into()]).unwrap_err().contains("outside"));
        assert!(real_program(&format!("{me}-gone"), std::slice::from_ref(&dir)).unwrap_err().contains("not found"));
        // the build folder may sit in a place no addon may use (a temporary folder): then the answer is no as well
        assert_eq!(real_program(&me, &[dir]).is_ok(), hex_addons::programs::valid_program(&me));
    }
}
