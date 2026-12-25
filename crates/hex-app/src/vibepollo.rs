//! Vibepollo (Sunshine / Apollo fork) integration and big-screen start.
//!
//! * `--big-screen` starts the window fullscreen in controller mode on Home; `--close` asks the running instance to quit
//!   (used as the "undo" command of the Vibepollo app entry, so the stream end closes Hex Launcher gracefully).
//! * The settings page can add one "Hex Launcher" entry to `<Vibepollo>\config\apps.json` (version 2 format) and remove it
//!   again. Only this entry is ever touched, a `.bak` copy is kept, and the entry is updated in place, never duplicated.
//!   If the file is not writable, only that step is re-run elevated (UAC) through `hex-launcher.exe --vibepollo add|remove`.
//! * With the option on, a pad that is switched on or plugged in (`GamepadIo::present`) brings the window up fullscreen even from the tray.
//!
//! The file logic takes a config folder, so the tests use a temp copy and never the real file.

use crate::state::AppState;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;
use tauri::{AppHandle, Emitter, Manager, State};

type CmdResult<T> = Result<T, String>;

pub const APP_NAME: &str = "Hex Launcher";
/// Stable id of our entry: Vibepollo keeps per-app state (client permissions, covers) by it.
pub const APP_UUID: &str = "7E3D9A52-0C4B-4F61-9A8E-5B2C1D6F4A70";
pub const FLAG_BIG: &str = "--big-screen";
pub const FLAG_CLOSE: &str = "--close";
pub const FLAG_HELPER: &str = "--vibepollo";
const COVER_FILE: &str = "hex-launcher.png";
const ICON: &[u8] = include_bytes!("../icons/icon.png");

/// Started with `--big-screen` (or a second start with it brought the running window up).
pub static LAUNCH_BIG: AtomicBool = AtomicBool::new(false);

pub fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().skip(1).any(|a| a.eq_ignore_ascii_case(flag))
}

// ---- finding Vibepollo -------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Host {
    /// "Vibepollo", "Apollo" or "Sunshine"
    pub name: String,
    pub dir: PathBuf,
    /// Linux / macOS: Sunshine keeps `apps.json` in its own config folder (no `config` subfolder next to a program folder).
    pub config: Option<PathBuf>,
}

impl Host {
    pub fn config_dir(&self) -> PathBuf {
        self.config.clone().unwrap_or_else(|| self.dir.join("config"))
    }
}

/// Linux / macOS: the Sunshine the platform finds (the same `apps.json` format as Vibepollo, written by the same code).
#[cfg(not(windows))]
fn platform_host() -> Option<Host> {
    let i = crate::platform::get().streaming().find().ok().flatten()?;
    let name = match i.product {
        hex_platform::streaming::StreamingProduct::Vibepollo => "Vibepollo",
        hex_platform::streaming::StreamingProduct::Apollo => "Apollo",
        hex_platform::streaming::StreamingProduct::Sunshine => "Sunshine",
    };
    Some(Host { name: name.into(), dir: i.config_dir.clone(), config: Some(i.config_dir) })
}

fn find_host_with(elevated: bool) -> Option<Host> {
    #[cfg(not(windows))]
    {
        let _ = elevated;
        platform_host()
    }
    #[cfg(windows)]
    {
        hex_platform::windows::streaming::find_with(elevated).map(|h| Host { name: h.name.to_string(), dir: h.dir, config: None })
    }
}

pub fn find_host() -> Option<Host> {
    find_host_with(false)
}

/// Host lookup for the status page: the registry walk is cached for a minute.
fn find_host_cached() -> Option<Host> {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static CACHE: Mutex<Option<(Instant, Option<Host>)>> = Mutex::new(None);
    if let Ok(c) = CACHE.lock() {
        if let Some((t, h)) = c.as_ref() {
            if t.elapsed() < Duration::from_secs(60) {
                return h.clone();
            }
        }
    }
    let h = find_host();
    if let Ok(mut c) = CACHE.lock() {
        *c = Some((Instant::now(), h.clone()));
    }
    h
}

// ---- apps.json ----------------------------------------------------------------------------------------------------------------

fn quote(p: &Path) -> String {
    format!("\"{}\"", p.display())
}

/// The one entry we own. `cmd` starts the exe in big-screen mode, a second start only wakes the running window and exits
/// (Vibepollo's auto-detach treats that as "already running"), and the undo command closes Hex Launcher when the stream ends.
///
/// Security: the entry points at our exe, which sits in a user-writable folder, while apps.json belongs to an admin-installed
/// host. So nothing here asks for elevation (`elevated: false` on the app and on its prep command), and whatever replaces the
/// exe can only run with the rights of the streaming user. See docs/ARCHITECTURE.md ("Vibepollo entry and elevation").
pub fn build_entry(exe: &Path, cover: &Path) -> Value {
    json!({
        "name": APP_NAME,
        "cmd": format!("{} {FLAG_BIG}", quote(exe)),
        "working-dir": exe.parent().map(|p| p.display().to_string()).unwrap_or_default(),
        "image-path": cover.display().to_string(),
        "auto-detach": true,
        "wait-all": true,
        "exclude-global-prep-cmd": false,
        "elevated": false,
        "prep-cmd": [{ "do": "", "elevated": false, "undo": format!("{} {FLAG_CLOSE}", quote(exe)) }],
        "uuid": APP_UUID,
    })
}

fn is_ours(e: &Value) -> bool {
    let uuid = e.get("uuid").and_then(|v| v.as_str()).unwrap_or("");
    if uuid.eq_ignore_ascii_case(APP_UUID) {
        return true;
    }
    e.get("name").and_then(|v| v.as_str()) == Some(APP_NAME)
        && e.get("cmd").and_then(|v| v.as_str()).is_some_and(|c| c.contains(FLAG_BIG) && c.to_lowercase().contains("hex-launcher"))
}

pub(crate) fn read_apps(file: &Path) -> Result<Value, String> {
    match std::fs::read(file) {
        Ok(b) => {
            let b = b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b);
            let v: Value = serde_json::from_slice(b).map_err(|e| format!("apps.json is not valid JSON: {e}"))?;
            if !v.is_object() || v.get("apps").is_some_and(|a| !a.is_array()) {
                return Err("apps.json has an unexpected shape".into());
            }
            Ok(v)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({ "apps": [], "env": {}, "version": 2 })),
        Err(e) => Err(e.to_string()),
    }
}

fn to_text(v: &Value) -> String {
    let mut buf = Vec::new();
    let fmt = serde_json::ser::PrettyFormatter::with_indent(b"    ");
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, fmt);
    let _ = v.serialize(&mut ser);
    String::from_utf8(buf).unwrap_or_default()
}

/// Drops the read-only attribute (the elevated helper does this; elevation alone does not lift it).
fn clear_readonly(file: &Path) {
    if let Ok(m) = std::fs::metadata(file) {
        let mut p = m.permissions();
        if p.readonly() {
            #[allow(clippy::permissions_set_readonly_false)]
            p.set_readonly(false);
            let _ = std::fs::set_permissions(file, p);
        }
    }
}

/// Keeps a `.bak` of the user's original file (once, never overwritten by our own later edits), then writes a temp file
/// and renames it, so a crash never leaves a half-written apps.json.
pub(crate) fn write_apps(file: &Path, v: &Value) -> Result<(), String> {
    if file.is_file() {
        let bak = file.with_file_name("apps.json.bak");
        if !bak.exists() {
            std::fs::copy(file, &bak).map_err(|e| format!("cannot keep a backup: {e}"))?;
        }
    }
    hex_platform::files::replace(file, to_text(v).as_bytes()).map_err(|e| e.to_string())
}

/// True when we can create files next to apps.json and change it.
pub fn can_write(config_dir: &Path) -> bool {
    let probe = config_dir.join(".hex-write-test");
    let ok = std::fs::write(&probe, b"x").is_ok();
    let _ = std::fs::remove_file(&probe);
    if !ok {
        return false;
    }
    match std::fs::metadata(config_dir.join("apps.json")) {
        Ok(m) => !m.permissions().readonly(),
        Err(_) => true,
    }
}

pub fn is_installed(config_dir: &Path) -> bool {
    read_apps(&config_dir.join("apps.json")).ok().is_some_and(|v| v.get("apps").and_then(|a| a.as_array()).is_some_and(|a| a.iter().any(is_ours)))
}

/// Adds or updates our entry (and writes the cover). Everything else in the file is kept as it is.
pub fn install_into(config_dir: &Path, exe: &Path, cover_png: &[u8]) -> Result<(), String> {
    let file = config_dir.join("apps.json");
    let mut v = read_apps(&file)?; // an unreadable or foreign file is never overwritten
    std::fs::create_dir_all(config_dir).map_err(|e| e.to_string())?;
    let cover = config_dir.join(COVER_FILE);
    let cover_existed = cover.exists();
    std::fs::write(&cover, cover_png).map_err(|e| format!("cannot write the cover: {e}"))?;
    let r = merge_entry(&mut v, &file, build_entry(exe, &cover));
    if r.is_err() && !cover_existed {
        let _ = std::fs::remove_file(&cover); // no stray cover when the file could not be written
    }
    r
}

fn merge_entry(v: &mut Value, file: &Path, entry: Value) -> Result<(), String> {
    let obj = v.as_object_mut().ok_or("apps.json has an unexpected shape")?;
    obj.entry("version").or_insert(json!(2));
    obj.entry("env").or_insert(json!({}));
    let apps = obj.entry("apps").or_insert(json!([])).as_array_mut().ok_or("apps.json has an unexpected shape")?;
    match apps.iter().position(is_ours) {
        Some(i) => {
            // Our keys win, keys the user added in the Vibepollo UI stay.
            if let (true, Value::Object(new)) = (apps[i].is_object(), &entry) {
                if let Some(old) = apps[i].as_object_mut() {
                    old.extend(new.clone());
                }
            } else {
                apps[i] = entry;
            }
            // A duplicate of ours from an older run is dropped, nothing else.
            let mut seen = false;
            apps.retain(|e| if is_ours(e) { !std::mem::replace(&mut seen, true) } else { true });
        }
        None => apps.push(entry),
    }
    write_apps(file, v)
}

/// Removes our entry and cover. Returns false when there was nothing to remove (the file is not touched then).
pub fn remove_from(config_dir: &Path) -> Result<bool, String> {
    let file = config_dir.join("apps.json");
    if !file.is_file() {
        return Ok(false);
    }
    let mut v = read_apps(&file)?;
    let Some(apps) = v.get_mut("apps").and_then(|a| a.as_array_mut()) else { return Ok(false) };
    let before = apps.len();
    apps.retain(|e| !is_ours(e) && crate::stream::host::id_of(e).is_none()); // the single games go with it
    if apps.len() == before {
        return Ok(false);
    }
    write_apps(&file, &v)?;
    let _ = std::fs::remove_file(config_dir.join(COVER_FILE));
    Ok(true)
}

// ---- cover --------------------------------------------------------------------------------------------------------------------

pub const COVER_W: usize = 600;
pub const COVER_H: usize = 800;

fn decode_icon() -> Result<(usize, usize, Vec<u8>), String> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(ICON));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = dec.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; r.output_buffer_size().ok_or("icon too large")?];
    let info = r.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let (w, h) = (info.width as usize, info.height as usize);
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf[..w * h * 4].to_vec(),
        png::ColorType::Rgb => buf[..w * h * 3].chunks(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        _ => return Err("unsupported icon format".into()),
    };
    Ok((w, h, rgba))
}

// 5x7 glyphs of the letters of the wordmark
fn glyph(c: char) -> [u8; 7] {
    match c {
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'N' => [0b10001, 0b11001, 0b10101, 0b10101, 0b10011, 0b10001, 0b10001],
        'C' => [0b01111, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b01111],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        _ => [0; 7],
    }
}

fn blend(px: &mut [u8], rgb: [u8; 3], a: f32) {
    for i in 0..3 {
        px[i] = (px[i] as f32 * (1.0 - a) + rgb[i] as f32 * a).round() as u8;
    }
}

/// 600x800 portrait cover (what Vibepollo and Moonlight show for an app): the app icon on the dark launcher background,
/// with the name.
pub fn make_cover() -> Result<Vec<u8>, String> {
    let (iw, ih, icon) = decode_icon()?;
    let mut img = vec![255u8; COVER_W * COVER_H * 4];
    for y in 0..COVER_H {
        let t = y as f32 / COVER_H as f32;
        let v = (30.0 - 22.0 * t) as u8; // soft vertical fade, near black at the bottom
        for x in 0..COVER_W {
            let o = (y * COVER_W + x) * 4;
            // faint centre glow behind the icon
            let dx = x as f32 - COVER_W as f32 / 2.0;
            let dy = y as f32 - 330.0;
            let glow = (1.0 - ((dx * dx + dy * dy).sqrt() / 330.0)).max(0.0);
            let g = (v as f32 + glow * glow * 16.0) as u8;
            img[o..o + 3].copy_from_slice(&[g, g, g.saturating_add(2)]);
        }
    }
    // icon, bilinear, 400x400 centred
    let size = 400usize;
    let (ox, oy) = ((COVER_W - size) / 2, 130usize);
    let sample = |fx: f32, fy: f32| -> [f32; 4] {
        let x0 = (fx.floor() as isize).clamp(0, iw as isize - 1) as usize;
        let y0 = (fy.floor() as isize).clamp(0, ih as isize - 1) as usize;
        let (x1, y1) = ((x0 + 1).min(iw - 1), (y0 + 1).min(ih - 1));
        let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
        let mut out = [0f32; 4];
        for (c, o) in out.iter_mut().enumerate() {
            let p = |x: usize, y: usize| icon[(y * iw + x) * 4 + c] as f32;
            *o = (p(x0, y0) * (1.0 - tx) + p(x1, y0) * tx) * (1.0 - ty) + (p(x0, y1) * (1.0 - tx) + p(x1, y1) * tx) * ty;
        }
        out
    };
    for y in 0..size {
        for x in 0..size {
            let s = sample((x as f32 + 0.5) * iw as f32 / size as f32 - 0.5, (y as f32 + 0.5) * ih as f32 / size as f32 - 0.5);
            let o = ((oy + y) * COVER_W + ox + x) * 4;
            blend(&mut img[o..o + 4], [s[0] as u8, s[1] as u8, s[2] as u8], s[3] / 255.0);
        }
    }
    // wordmark
    let text: Vec<char> = APP_NAME.to_uppercase().chars().collect();
    let (scale, gap) = (6usize, 6usize);
    let width = text.len() * (5 * scale + gap) - gap;
    let x0 = (COVER_W - width) / 2;
    let y0 = 600usize;
    for (i, c) in text.iter().enumerate() {
        let g = glyph(*c);
        for (row, bits) in g.iter().enumerate() {
            for col in 0..5 {
                if bits & (1 << (4 - col)) != 0 {
                    for dy in 0..scale {
                        for dx in 0..scale {
                            let (px, py) = (x0 + i * (5 * scale + gap) + col * scale + dx, y0 + row * scale + dy);
                            let o = (py * COVER_W + px) * 4;
                            blend(&mut img[o..o + 4], [236, 236, 238], 1.0);
                        }
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, COVER_W as u32, COVER_H as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().map_err(|e| e.to_string())?;
        w.write_image_data(&img).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// Whether Hex Launcher is already running, also in the tray or hidden, so `--close` never starts a new instance.
/// Probes the named mutex of the single-instance plugin (`<identifier>-sim`). A window title match would be fooled by an
/// Explorer window of a folder with that name, while the mutex only exists while the real instance runs.
#[cfg(windows)]
#[allow(unsafe_code, reason = "Win32 named mutex probe")]
pub fn instance_running(identifier: &str) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::OpenMutexW;
    const SYNCHRONIZE: u32 = 0x0010_0000;
    let name: Vec<u16> = format!("{identifier}-sim").encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: `name` is NUL-terminated and outlives the call; the handle is checked for null and closed.
    unsafe {
        let h = OpenMutexW(SYNCHRONIZE, 0, name.as_ptr());
        if h.is_null() {
            return false;
        }
        CloseHandle(h);
        true
    }
}

#[cfg(not(windows))]
pub fn instance_running(identifier: &str) -> bool {
    crate::platform::get().system().instance_running(identifier)
}

// ---- elevated helper ----------------------------------------------------------------------------------------------------------

pub const EXIT_OK: i32 = 0;
pub const EXIT_NO_HOST: i32 = 3;
pub const EXIT_FAILED: i32 = 4;

/// Only System32 (and the application folder is dropped) is searched for DLLs from here on.
#[cfg(windows)]
#[allow(unsafe_code, reason = "Win32 DLL search path")]
fn lock_dll_search() {
    use windows_sys::Win32::System::LibraryLoader::{SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32};
    // SAFETY: a plain call with a constant flag.
    unsafe {
        SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
    }
}
#[cfg(not(windows))]
fn lock_dll_search() {}

/// The elevated helper runs only from an install folder: `Program Files` (admin-only) or the per-user install
/// `%LOCALAPPDATA%\Hex Launcher`. A copy in Downloads, Temp, the Desktop or a game folder is refused. The per-user install
/// is still writable by the user; the residual risk and the advice to use Program Files are in docs/ARCHITECTURE.md.
pub(crate) fn helper_location_ok(exe: &Path, env: &dyn Fn(&str) -> Option<String>) -> bool {
    let under = |root: Option<String>, sub: Option<&str>| -> bool {
        let Some(r) = root.filter(|r| !r.is_empty()) else { return false };
        let base = match sub {
            Some(s) => Path::new(&r).join(s),
            None => PathBuf::from(r),
        };
        let (a, b) = (exe.to_string_lossy().to_ascii_lowercase().replace('/', "\\"), base.to_string_lossy().to_ascii_lowercase().replace('/', "\\"));
        a.starts_with(&format!("{}\\", b.trim_end_matches('\\')))
    };
    under(env("ProgramFiles"), None)
        || under(env("ProgramW6432"), None)
        || under(env("ProgramFiles(x86)"), None)
        || under(env("LOCALAPPDATA"), Some("Hex Launcher"))
}

/// First step of every elevated run of this program: nothing may be loaded from the exe's own folder (a planted DLL), and the exe must
/// sit where only the installer puts it (audit H2).
pub(crate) fn helper_may_run() -> bool {
    lock_dll_search();
    if cfg!(debug_assertions) || crate::devenv::on() {
        return true;
    }
    let ok = std::env::current_exe().is_ok_and(|e| helper_location_ok(&e, &|k| std::env::var(k).ok()));
    if !ok {
        crate::diag::step("elevated helper refused: the program is not in an install folder");
    }
    ok
}

/// `hex-launcher.exe --vibepollo add|remove|games <list>` (the elevated re-run). Works on the real host, no window.
pub fn run_helper(action: &str, list: &str) -> i32 {
    if !helper_may_run() {
        return EXIT_FAILED;
    }
    let Some(host) = find_host_with(true) else { return EXIT_NO_HOST };
    clear_readonly(&host.config_dir().join("apps.json"));
    let r = match action {
        "add" => hex_platform::app_exe().map_err(|e| e.to_string()).and_then(|exe| make_cover().and_then(|c| install_into(&host.config_dir(), &exe, &c))),
        "remove" => remove_from(&host.config_dir()).map(|_| ()),
        "games" => crate::stream::host::unpack(list)
            .and_then(|l| crate::stream::host::set_games(&host.config_dir(), &hex_platform::app_exe().map_err(|e| e.to_string())?, &l)),
        _ => Err("unknown action".into()),
    };
    match r {
        Ok(()) => EXIT_OK,
        Err(e) => {
            crate::diag::step(&format!("vibepollo helper {action}: {e}"));
            EXIT_FAILED
        }
    }
}

/// The UAC helper run: this exe again, elevated, with `args` (the platform's `Elevation`).
pub(crate) fn elevate(args: &str) -> hex_platform::Result<i32> {
    crate::platform::get().elevation().run_elevated(&hex_platform::app_exe()?, &[args.to_string()])
}

/// `Err("declined")`: Windows got no yes, whatever the reason.
fn run_elevated(args: &str) -> Result<i32, String> {
    elevate(args).map_err(|e| {
        crate::diag::step(&format!("no elevated run: {e}"));
        "declined".into()
    })
}

// ---- commands -----------------------------------------------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct VpStatus {
    pub found: bool,
    pub name: String,
    pub installed: bool,
    /// Single games Hex put on the list.
    pub games: Vec<String>,
    /// The program keeps its list in a file of the user's choice, which Hex leaves alone.
    pub own_list: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct VpResult {
    pub status: VpStatus,
    /// The UAC step was needed (and accepted).
    pub elevated: bool,
}

fn status_of(host: Option<&Host>) -> VpStatus {
    match host {
        Some(h) => {
            let dir = h.config_dir();
            let (games, own_list) = (crate::stream::host::games_on(&dir), crate::stream::host::own_list(&dir));
            VpStatus { found: true, name: h.name.clone(), installed: is_installed(&dir), games, own_list }
        }
        None => VpStatus { found: false, name: String::new(), installed: false, games: Vec::new(), own_list: false },
    }
}

#[tauri::command]
pub async fn vibepollo_status() -> VpStatus {
    tauri::async_runtime::spawn_blocking(|| status_of(find_host_cached().as_ref())).await.unwrap_or_else(|_| status_of(None))
}

fn apply(action: &str) -> CmdResult<VpResult> {
    let host = find_host_with(false).ok_or("not found")?;
    let dir = host.config_dir();
    let mut elevated = false;
    if can_write(&dir) {
        match action {
            "add" => {
                let exe = hex_platform::app_exe().map_err(|e| e.to_string())?;
                install_into(&dir, &exe, &make_cover()?)?;
            }
            _ => {
                remove_from(&dir)?;
            }
        }
    } else {
        // Only this step runs as administrator.
        elevated = true;
        if run_elevated(&format!("{FLAG_HELPER} {action}"))? != EXIT_OK {
            return Err("failed".into());
        }
    }
    Ok(VpResult { status: status_of(Some(&host)), elevated })
}

/// Puts exactly these games on the list (`stream::host`), with the administrator step when the file needs it.
pub(crate) fn apply_games(want: &[crate::stream::host::Entry]) -> CmdResult<VpResult> {
    let host = find_host_with(false).ok_or("not found")?;
    let dir = host.config_dir();
    let elevated = !can_write(&dir);
    if !elevated {
        crate::stream::host::set_games(&dir, &hex_platform::app_exe().map_err(|e| e.to_string())?, want)?;
    } else if run_elevated(&format!("{FLAG_HELPER} games {}", crate::stream::host::pack(want)?))? != EXIT_OK {
        return Err("failed".into());
    }
    Ok(VpResult { status: status_of(Some(&host)), elevated })
}

#[tauri::command]
pub async fn vibepollo_add() -> CmdResult<VpResult> {
    tauri::async_runtime::spawn_blocking(|| apply("add")).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn vibepollo_remove() -> CmdResult<VpResult> {
    tauri::async_runtime::spawn_blocking(|| apply("remove")).await.map_err(|e| e.to_string())?
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LaunchMode {
    pub big_screen: bool,
    /// The setup program was told to make no sound: the very first start keeps to that.
    pub no_sound: bool,
    /// A game to start at once: this start came from a game's entry on another PC's screen (`stream::host`).
    pub play: Option<String>,
}

#[tauri::command(async)]
pub fn get_launch_mode() -> LaunchMode {
    LaunchMode { big_screen: LAUNCH_BIG.load(Ordering::SeqCst), no_sound: std::env::args().any(|a| a == "--no-sound"), play: crate::stream::host::take() }
}

/// Brings the window up fullscreen and focused, and the UI goes to Home. Not remembered as the "start fullscreen" choice.
pub fn enter_big_screen(app: &AppHandle, launch: bool) {
    if launch {
        LAUNCH_BIG.store(true, Ordering::SeqCst);
    }
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        crate::sysmod::set_webview_visible(&w, true);
        let _ = w.show();
        let on = app.state::<AppState>().store.lock().ok().and_then(|s| s.settings().full_screen_on);
        let _ = crate::fullscreen::enter(&w, on.as_ref());
        let _ = w.set_focus();
    }
    let _ = app.emit("big-screen", json!({ "launch": launch, "play": if launch { crate::stream::host::take() } else { None } }));
}

#[tauri::command(async)]
pub fn enter_big_screen_cmd(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    // The UI asks when a pad shows up in the page. Only acts with the option on.
    let on = state.store.lock().map(|s| s.settings().big_screen_on_pad).unwrap_or(false);
    if on {
        enter_big_screen(&app, false);
    }
    Ok(())
}

// ---- pad watcher ----------------------------------------------------------------------------------------------------------------

fn connected_pads() -> Option<HashSet<String>> {
    crate::platform::get().gamepad().present().map(HashSet::from_iter)
}

/// What the watcher knows of the pads from look to look.
#[derive(Default)]
struct PadsSeen {
    /// `None`: not watched, so the pads of the next look are no news
    known: Option<HashSet<String>>,
    settling: Option<Instant>,
}

impl PadsSeen {
    /// Is there a pad that was not there before? For [`PAD_SETTLES`] after one, others only join what is known.
    fn news(&mut self, now: HashSet<String>, at: Instant) -> bool {
        let Some(known) = &mut self.known else {
            self.known = Some(now);
            return false;
        };
        if self.settling.is_some_and(|t| at < t) {
            known.extend(now);
            return false;
        }
        self.settling = None;
        let news = !now.is_subset(known);
        *known = now;
        if news {
            self.settling = Some(at + PAD_SETTLES);
        }
        news
    }
}

/// Whether another app (a game, a stream) is fullscreen in the foreground, so a new pad must not pull Hex Launcher over it.
#[cfg(windows)]
#[allow(unsafe_code, reason = "Win32 foreground window query")]
pub(crate) fn foreign_fullscreen() -> bool {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId};
    // SAFETY: only reads foreground-window facts into local buffers sized for the calls.
    unsafe {
        let w = GetForegroundWindow();
        if w.is_null() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(w, &mut pid);
        if pid == GetCurrentProcessId() {
            return false;
        }
        let mut cls = [0u16; 64];
        let n = GetClassNameW(w, cls.as_mut_ptr(), 64).max(0) as usize;
        let cls = String::from_utf16_lossy(&cls[..n]);
        if matches!(cls.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd") {
            return false; // the desktop itself
        }
        let mut r: RECT = std::mem::zeroed();
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetWindowRect(w, &mut r) == 0 || GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
            return false;
        }
        let m = mi.rcMonitor;
        r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }
}

/// No window system here says what is in front, but a game that Steam runs is known.
#[cfg(not(windows))]
pub(crate) fn foreign_fullscreen() -> bool {
    crate::platform::get().steam().running_app().is_some()
}

const PAD_POLL: std::time::Duration = std::time::Duration::from_millis(1500);
/// While the option is off, which it is from the start.
const OFF_POLL: std::time::Duration = std::time::Duration::from_secs(600);
/// Steam and DS4Windows show a Sony pad a second time, as an Xbox one: the same pad must not count twice.
const PAD_SETTLES: std::time::Duration = std::time::Duration::from_secs(5);
/// After a resume from sleep new pads are ignored for this long.
const PAD_QUIET_AFTER_RESUME: std::time::Duration = std::time::Duration::from_secs(30);

/// A poll that took over 10 s longer than `PAD_POLL` means the machine slept.
fn slept_through_suspend(elapsed: std::time::Duration) -> bool {
    elapsed > PAD_POLL + std::time::Duration::from_secs(10)
}

/// A new pad opens big-screen mode only with the option on, while no game started from here is running (a pad that wakes
/// up or reconnects mid-game must not pull the launcher over a windowed game) and not right after a resume.
fn pad_opens_big_screen(option_on: bool, game_active: bool, just_resumed: bool) -> bool {
    option_on && !game_active && !just_resumed
}

/// A pad that appears after start (asked of the system, so it works while the window is in the tray) opens big-screen mode if the
/// option is on, but not over a fullscreen app.
pub fn start_pad_watch(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        if connected_pads().is_none() {
            return;
        }
        let mut seen = PadsSeen::default();
        let mut last = std::time::SystemTime::now();
        let mut quiet_until = last;
        loop {
            let on = app.state::<AppState>().store.lock().map(|s| s.settings().big_screen_on_pad).unwrap_or(false);
            if !on {
                seen = PadsSeen::default();
                crate::pulse::rest(OFF_POLL); // the switch rings
                last = std::time::SystemTime::now();
                continue;
            }
            std::thread::sleep(PAD_POLL);
            let now_t = std::time::SystemTime::now();
            // The loop slept far longer than asked, so the PC was suspended. Pads re-appear on wake-up, which is not a new pad.
            if slept_through_suspend(now_t.duration_since(last).unwrap_or_default()) {
                quiet_until = now_t + PAD_QUIET_AFTER_RESUME;
            }
            last = now_t;
            let Some(now) = connected_pads() else { continue };
            if !seen.news(now, Instant::now()) {
                continue;
            }
            let game_active = app.state::<AppState>().launch.any_active();
            if pad_opens_big_screen(on, game_active, now_t < quiet_until) && !foreign_fullscreen() {
                crate::diag::step("pad connected: big-screen mode");
                enter_big_screen(&app, false);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_elevated_helper_runs_only_from_an_install_folder() {
        let env = |k: &str| match k {
            "ProgramFiles" => Some("C:\\Program Files".to_string()),
            "LOCALAPPDATA" => Some("C:\\Users\\Bob\\AppData\\Local".to_string()),
            _ => None,
        };
        let ok = |p: &str| helper_location_ok(Path::new(p), &env);
        assert!(ok("C:\\Program Files\\Hex Launcher\\hex-launcher.exe"));
        assert!(ok("c:\\users\\bob\\appdata\\local\\Hex Launcher\\hex-launcher.exe"));
        assert!(!ok("C:\\Users\\Bob\\Downloads\\hex-launcher.exe"));
        assert!(!ok("C:\\Users\\Bob\\AppData\\Local\\Temp\\hex-launcher.exe"));
        assert!(!ok("C:\\Program Files Evil\\hex-launcher.exe"));
        assert!(!ok("D:\\Games\\hex-launcher.exe"));
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-test-vp-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    const SAMPLE: &str = r#"{
    "apps": [
        { "allow-client-commands": false, "image-path": "desktop.png", "name": "Desktop", "uuid": "40B1898E-1367-7D0D-021C-A75FE2D0BF4E" },
        { "detached": ["steam://open/bigpicture"], "image-path": "steam.png", "name": "Steam Big Picture",
          "prep-cmd": [{ "do": "", "elevated": false, "undo": "steam://close/bigpicture" }], "uuid": "49B1AD87-4BD5-2926-C61A-A93853DA39A1" }
    ],
    "env": {},
    "version": 2
}"#;

    fn setup(name: &str) -> PathBuf {
        let d = tmp(name);
        std::fs::write(d.join("apps.json"), SAMPLE).unwrap();
        d
    }

    fn apps(d: &Path) -> Vec<Value> {
        let v: Value = serde_json::from_slice(&std::fs::read(d.join("apps.json")).unwrap()).unwrap();
        v["apps"].as_array().unwrap().clone()
    }

    const EXE: &str = r"C:\Users\x\AppData\Local\Hex Launcher\hex-launcher.exe";

    #[test]
    fn pads_do_not_pull_the_launcher_over_a_game_or_after_sleep() {
        use std::time::Duration;
        assert!(pad_opens_big_screen(true, false, false));
        assert!(!pad_opens_big_screen(false, false, false));
        assert!(!pad_opens_big_screen(true, true, false), "a game is running");
        assert!(!pad_opens_big_screen(true, false, true), "just resumed");
        assert!(!slept_through_suspend(Duration::from_millis(1600)));
        assert!(slept_through_suspend(Duration::from_secs(90)));
    }

    #[test]
    fn a_pad_is_news_once_also_when_it_shows_up_twice() {
        let ids = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<HashSet<_>>();
        let (mut p, t) = (PadsSeen::default(), Instant::now());
        let s = |n: u64| t + std::time::Duration::from_secs(n);
        assert!(!p.news(ids(&["xinput0"]), s(0)), "there before the first look");
        assert!(!p.news(ids(&["xinput0"]), s(2)));
        assert!(p.news(ids(&["xinput0", "sony"]), s(4)));
        assert!(!p.news(ids(&["xinput0", "sony", "xinput1"]), s(6)), "Steam shows the same pad again");
        assert!(!p.news(ids(&["xinput1"]), s(8)), "and hides the other");
        assert!(!p.news(ids(&["xinput0", "sony", "xinput1"]), s(9)));
        assert!(!p.news(ids(&["xinput0"]), s(20)), "switched off");
        assert!(p.news(ids(&["xinput0", "sony"]), s(22)), "and on again");
    }

    #[test]
    fn flags() {
        let a: Vec<String> = ["hex-launcher.exe", "--Big-Screen"].iter().map(|s| s.to_string()).collect();
        assert!(has_flag(&a, FLAG_BIG));
        assert!(!has_flag(&a, FLAG_CLOSE));
        // the program name itself is not a flag
        assert!(!has_flag(&["--close".to_string()], FLAG_CLOSE));
    }

    #[test]
    fn entry_shape() {
        let e = build_entry(Path::new(EXE), Path::new(r"C:\Program Files\Apollo\config\hex-launcher.png"));
        assert_eq!(e["name"], "Hex Launcher");
        assert_eq!(e["uuid"], APP_UUID);
        assert!(e["cmd"].as_str().unwrap().ends_with("hex-launcher.exe\" --big-screen"));
        assert!(e["prep-cmd"][0]["undo"].as_str().unwrap().ends_with("hex-launcher.exe\" --close"));
        assert_eq!(e["prep-cmd"][0]["do"], "");
        // never elevated: apps.json is admin-owned but the exe it names is user-writable
        assert_eq!(e["elevated"], false);
        assert!(e["prep-cmd"].as_array().unwrap().iter().all(|p| p["elevated"] == false));
    }

    #[test]
    fn add_keeps_others_and_backs_up() {
        let d = setup("add");
        install_into(&d, Path::new(EXE), b"png").unwrap();
        let a = apps(&d);
        assert_eq!(a.len(), 3);
        assert_eq!(a[0]["name"], "Desktop");
        assert_eq!(a[1]["name"], "Steam Big Picture");
        assert_eq!(a[2]["name"], "Hex Launcher");
        assert_eq!(a[1]["detached"][0], "steam://open/bigpicture");
        assert_eq!(std::fs::read_to_string(d.join("apps.json.bak")).unwrap(), SAMPLE);
        assert_eq!(std::fs::read(d.join(COVER_FILE)).unwrap(), b"png");
        assert!(is_installed(&d));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn add_twice_updates_in_place() {
        let d = setup("twice");
        install_into(&d, Path::new(EXE), b"a").unwrap();
        install_into(&d, Path::new(r"D:\Games\Hex\hex-launcher.exe"), b"b").unwrap();
        let a = apps(&d);
        assert_eq!(a.iter().filter(|e| e["name"] == "Hex Launcher").count(), 1);
        assert_eq!(a.len(), 3);
        assert!(a[2]["cmd"].as_str().unwrap().contains(r"D:\Games\Hex"));
        assert_eq!(a[2]["uuid"], APP_UUID);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn duplicates_collapse_and_foreign_same_name_is_kept() {
        let d = tmp("dups");
        let doc = json!({"apps": [
            {"name": "Hex Launcher", "cmd": "other-tool.exe", "uuid": "AAAA"},
            {"name": "Hex Launcher", "cmd": "\"x\\hex-launcher.exe\" --big-screen"},
            {"name": "Hex Launcher", "uuid": APP_UUID.to_lowercase()},
        ], "env": {}, "version": 2});
        std::fs::write(d.join("apps.json"), doc.to_string()).unwrap();
        install_into(&d, Path::new(EXE), b"x").unwrap();
        let a = apps(&d);
        assert_eq!(a.len(), 2);
        assert_eq!(a[0]["cmd"], "other-tool.exe");
        assert_eq!(a[1]["uuid"], APP_UUID);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn remove_only_ours() {
        let d = setup("remove");
        assert!(!remove_from(&d).unwrap(), "nothing to remove");
        assert!(!d.join("apps.json.bak").exists(), "no write, no backup");
        install_into(&d, Path::new(EXE), b"x").unwrap();
        assert!(remove_from(&d).unwrap());
        let a = apps(&d);
        assert_eq!(a.len(), 2);
        assert!(!d.join(COVER_FILE).exists());
        assert!(!is_installed(&d));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn missing_file_is_created_and_garbage_is_refused() {
        let d = tmp("missing");
        install_into(&d, Path::new(EXE), b"x").unwrap();
        let v: Value = serde_json::from_slice(&std::fs::read(d.join("apps.json")).unwrap()).unwrap();
        assert_eq!(v["version"], 2);
        assert_eq!(v["apps"].as_array().unwrap().len(), 1);
        assert!(!d.join("apps.json.bak").exists());

        let g = tmp("garbage");
        std::fs::write(g.join("apps.json"), "{ not json").unwrap();
        assert!(install_into(&g, Path::new(EXE), b"x").is_err());
        assert_eq!(std::fs::read_to_string(g.join("apps.json")).unwrap(), "{ not json", "a broken file is left alone");
        assert!(!g.join(COVER_FILE).exists());
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_dir_all(&g);
    }

    #[test]
    fn bom_and_four_space_indent() {
        let d = tmp("bom");
        let mut b = b"\xEF\xBB\xBF".to_vec();
        b.extend_from_slice(SAMPLE.as_bytes());
        std::fs::write(d.join("apps.json"), b).unwrap();
        install_into(&d, Path::new(EXE), b"x").unwrap();
        let t = std::fs::read_to_string(d.join("apps.json")).unwrap();
        assert!(t.contains("\n    \"apps\": ["), "{t}");
        assert_eq!(apps(&d).len(), 3);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn writability_probe() {
        let d = setup("probe");
        assert!(can_write(&d));
        let mut p = std::fs::metadata(d.join("apps.json")).unwrap().permissions();
        p.set_readonly(true);
        std::fs::set_permissions(d.join("apps.json"), p.clone()).unwrap();
        assert!(!can_write(&d));
        #[allow(clippy::permissions_set_readonly_false)]
        p.set_readonly(false);
        std::fs::set_permissions(d.join("apps.json"), p).unwrap();
        assert!(!can_write(&d.join("nope")));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn backup_is_the_original_and_user_keys_survive() {
        let d = setup("bak");
        install_into(&d, Path::new(EXE), b"a").unwrap();
        // the user tweaks our entry in the Vibepollo UI
        let mut v: Value = serde_json::from_slice(&std::fs::read(d.join("apps.json")).unwrap()).unwrap();
        v["apps"][2]["gamepad"] = json!("ds4");
        std::fs::write(d.join("apps.json"), v.to_string()).unwrap();
        install_into(&d, Path::new(EXE), b"b").unwrap();
        assert_eq!(std::fs::read_to_string(d.join("apps.json.bak")).unwrap(), SAMPLE);
        assert_eq!(apps(&d)[2]["gamepad"], "ds4");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn failed_write_leaves_no_cover() {
        let d = setup("nocover");
        std::fs::create_dir_all(d.join("apps.json.hex-tmp")).unwrap(); // the temp file cannot be created
        assert!(install_into(&d, Path::new(EXE), b"a").is_err());
        assert!(!d.join(COVER_FILE).exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn cover_is_600x800_png() {
        let png_bytes = make_cover().unwrap();
        if let Some(p) = std::env::var_os("HEX_COVER_OUT") {
            std::fs::write(p, &png_bytes).unwrap(); // design-time: look at the cover
        }
        let dec = png::Decoder::new(std::io::Cursor::new(&png_bytes));
        let mut r = dec.read_info().unwrap();
        let mut buf = vec![0; r.output_buffer_size().unwrap()];
        let info = r.next_frame(&mut buf).unwrap();
        assert_eq!((info.width, info.height), (600, 800));
        // not a flat colour: icon and wordmark are drawn
        let distinct: std::collections::HashSet<[u8; 3]> = buf.chunks(4).map(|p| [p[0], p[1], p[2]]).collect();
        assert!(distinct.len() > 20);
    }
}
