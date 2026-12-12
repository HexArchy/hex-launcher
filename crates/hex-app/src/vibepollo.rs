//! Vibepollo (Sunshine / Apollo fork) integration and big-screen start.
//!
//! * `--big-screen` starts the window fullscreen in controller mode on Home; `--close` asks the running instance to quit
//!   (used as the "undo" command of the Vibepollo app entry, so the stream end closes Hex Launcher gracefully).
//! * The settings page can add one "Hex Launcher" entry to `<Vibepollo>\config\apps.json` (version 2 format) and remove it again.
//!   Only this one entry is ever touched; a `.bak` copy is kept; the entry is updated in place, never duplicated.
//!   If the file is not writable, only that step is re-run elevated (UAC) through `hex-launcher.exe --vibepollo add|remove`.
//! * With the option on, a pad that is plugged in (XInput) brings the window up fullscreen even from the tray.
//!
//! The file logic works on a given config folder, so the tests use a temp copy and never the real file.

use crate::state::AppState;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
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
    #[cfg(test)]
    pub fn apps_file(&self) -> PathBuf {
        self.config_dir().join("apps.json")
    }
}

/// Product by name: the text must START with the product word and the word must end there ("MySunshine" is out).
/// "Apollo Twin" still passes here; the real guard is `looks_installed` (server binary / apps.json), then the system-folder check.
fn product_of(text: &str) -> Option<&'static str> {
    let l = text.trim().to_lowercase();
    for (word, name) in [("vibepollo", "Vibepollo"), ("apollo", "Apollo"), ("sunshine", "Sunshine")] {
        if let Some(rest) = l.strip_prefix(word) {
            if rest.chars().next().map(|c| !c.is_alphanumeric()).unwrap_or(true) {
                return Some(name);
            }
        }
    }
    None
}

fn rank(name: &str) -> u8 {
    match name {
        "Vibepollo" => 0,
        "Apollo" => 1,
        _ => 2,
    }
}

/// An install folder counts only with a real server binary or an existing config\apps.json (a bare `config` folder is not enough).
fn looks_installed(dir: &Path) -> bool {
    ["sunshine.exe", "apollo.exe", "vibepollo.exe"].iter().any(|b| dir.join(b).is_file()) || dir.join("config").join("apps.json").is_file()
}

/// Windows / System32 and the like: never a place we write into.
fn is_system_dir(dir: &Path) -> bool {
    let d = dir.to_string_lossy().to_lowercase().replace('/', "\\");
    ["SystemRoot", "windir"].iter().filter_map(std::env::var_os).any(|w| {
        let w = w.to_string_lossy().to_lowercase().replace('/', "\\");
        let w = w.trim_end_matches('\\');
        !w.is_empty() && (d == w || d.starts_with(&format!("{w}\\")))
    })
}

/// Picks the best host out of (display name / folder name, install dir) candidates: Vibepollo, then Apollo, then Sunshine.
pub fn pick_host(cands: Vec<(String, PathBuf)>) -> Option<Host> {
    let mut hosts: Vec<Host> = cands
        .into_iter()
        .filter_map(|(label, dir)| {
            let name = product_of(&label).or_else(|| dir.file_name().and_then(|n| n.to_str()).and_then(product_of))?;
            (!is_system_dir(&dir) && looks_installed(&dir)).then(|| Host { name: name.to_string(), dir, config: None })
        })
        .collect();
    hosts.sort_by_key(|h| rank(&h.name));
    hosts.into_iter().next()
}

/// `elevated`: only machine-wide (HKLM) installs count, the user-writable HKCU keys are not trusted for an admin write.
#[cfg(windows)]
fn registry_candidates(elevated: bool) -> Vec<(String, PathBuf)> {
    use winreg::enums::*;
    use winreg::RegKey;
    let mut out = Vec::new();
    let mut roots = vec![(HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY), (HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY)];
    if !elevated {
        roots.push((HKEY_CURRENT_USER, KEY_WOW64_64KEY));
    }
    for (root, view) in roots {
        let Ok(un) = RegKey::predef(root).open_subkey_with_flags(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall", KEY_READ | view) else { continue };
        for k in un.enum_keys().flatten() {
            let Ok(sub) = un.open_subkey_with_flags(&k, KEY_READ) else { continue };
            let name: String = sub.get_value("DisplayName").unwrap_or_default();
            if product_of(&name).is_none() && product_of(&k).is_none() {
                continue;
            }
            let label = if name.is_empty() { k.clone() } else { name };
            let loc: String = sub.get_value("InstallLocation").unwrap_or_default();
            let mut dir = PathBuf::from(loc.trim().trim_matches('"'));
            if dir.as_os_str().is_empty() {
                // fall back to the folder of the uninstaller / icon (MsiExec.exe /X{..} would give System32: filtered by is_system_dir)
                let u: String = sub.get_value("UninstallString").or_else(|_| sub.get_value("DisplayIcon")).unwrap_or_default();
                let u = u.trim().trim_start_matches('"');
                let u = u.split('"').next().unwrap_or(u);
                let u = u.split(",").next().unwrap_or(u);
                dir = Path::new(u).parent().map(|p| p.to_path_buf()).unwrap_or_default();
            }
            if !dir.as_os_str().is_empty() {
                out.push((label, dir));
            }
        }
    }
    out
}

#[cfg(not(windows))]
fn registry_candidates(_elevated: bool) -> Vec<(String, PathBuf)> {
    Vec::new()
}

fn default_folders() -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    for var in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
        if let Some(pf) = std::env::var_os(var) {
            for n in ["Vibepollo", "Apollo", "Sunshine"] {
                out.push((n.to_string(), PathBuf::from(&pf).join(n)));
            }
        }
    }
    out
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
    if let Some(h) = platform_host() {
        return Some(h);
    }
    let mut c = registry_candidates(elevated);
    c.extend(default_folders());
    pick_host(c)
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

/// The one entry we own. `cmd` starts the exe in big-screen mode; a second start only wakes the running window and exits
/// (Vibepollo's auto-detach treats that as "already running"); the undo command closes Hex Launcher when the stream ends.
/// Security: the entry points at our exe, which sits in a user-writable folder, while apps.json belongs to an admin-installed host.
/// So nothing here asks for elevation (`elevated: false` on the app and on its prep command): whatever replaces the exe can then
/// only run with the rights of the streaming user. See docs/ARCHITECTURE.md ("Vibepollo entry and elevation").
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
        && e.get("cmd").and_then(|v| v.as_str()).map(|c| c.contains(FLAG_BIG) && c.to_lowercase().contains("hex-launcher")).unwrap_or(false)
}

fn read_apps(file: &Path) -> Result<Value, String> {
    match std::fs::read(file) {
        Ok(b) => {
            let b = b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b);
            let v: Value = serde_json::from_slice(b).map_err(|e| format!("apps.json is not valid JSON: {e}"))?;
            if !v.is_object() || v.get("apps").map(|a| !a.is_array()).unwrap_or(false) {
                return Err("apps.json has an unexpected shape".into());
            }
            Ok(v)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({ "apps": [], "env": {}, "version": 2 })),
        Err(e) => Err(e.to_string()),
    }
}

fn to_text(v: &Value) -> String {
    use serde::Serialize;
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

/// `.bak` of the user's original file (kept once, never overwritten by our own later edits), then temp file + rename:
/// a crash never leaves a half-written apps.json.
fn write_apps(file: &Path, v: &Value) -> Result<(), String> {
    if file.is_file() {
        let bak = file.with_file_name("apps.json.bak");
        if !bak.exists() {
            std::fs::copy(file, &bak).map_err(|e| format!("cannot keep a backup: {e}"))?;
        }
    }
    let tmp = file.with_file_name("apps.json.hex-tmp");
    std::fs::write(&tmp, to_text(v)).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, file).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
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
    read_apps(&config_dir.join("apps.json")).ok().and_then(|v| v.get("apps").and_then(|a| a.as_array()).map(|a| a.iter().any(is_ours))).unwrap_or(false)
}

/// Adds or updates our entry (and writes the cover). Everything else in the file is kept as it is.
pub fn install_into(config_dir: &Path, exe: &Path, cover_png: &[u8]) -> Result<(), String> {
    let file = config_dir.join("apps.json");
    let mut v = read_apps(&file)?; // an unreadable / foreign file is never overwritten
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
            // merge: our keys win, keys the user added in the Vibepollo UI stay
            if let (true, Value::Object(new)) = (apps[i].is_object(), &entry) {
                if let Some(old) = apps[i].as_object_mut() {
                    old.extend(new.clone());
                }
            } else {
                apps[i] = entry;
            }
            // a duplicate of ours from an older run is dropped, nothing else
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
    apps.retain(|e| !is_ours(e));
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

/// 600x800 portrait cover (what Vibepollo/Moonlight show for an app): the app's own icon on the dark launcher background, with the name.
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

/// Is Hex Launcher already running (in the tray or hidden too)? `--close` must not start a new instance.
/// Asks for the named mutex of the single-instance plugin (`<identifier>-sim`): a window title such as "Hex Launcher" is
/// also carried by an Explorer window of a folder with that name, the mutex only exists while the real instance runs.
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
pub fn instance_running(_identifier: &str) -> bool {
    false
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

/// The elevated helper runs only from an install folder: `Program Files` (admin-only) or the per-user install `%LOCALAPPDATA%\Hex Launcher`.
/// A copy in Downloads, Temp, the Desktop or a game folder is refused. (The per-user install is still writable by the user: the
/// residual risk and the advice to install to Program Files are in docs/ARCHITECTURE.md.)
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

/// `hex-launcher.exe --vibepollo add|remove` (the elevated re-run). Works on the real host, no window.
pub fn run_helper(action: &str) -> i32 {
    // elevated: nothing may be loaded from the exe's own folder (a planted DLL), and the exe must sit where only the installer puts it (audit H2)
    lock_dll_search();
    if !cfg!(debug_assertions) && !crate::devenv::on() {
        let ok = std::env::current_exe().is_ok_and(|e| helper_location_ok(&e, &|k| std::env::var(k).ok()));
        if !ok {
            crate::diag::step("vibepollo helper refused: the program is not in an install folder");
            return EXIT_FAILED;
        }
    }
    let Some(host) = find_host_with(true) else { return EXIT_NO_HOST };
    clear_readonly(&host.config_dir().join("apps.json"));
    let r = match action {
        "add" => std::env::current_exe().map_err(|e| e.to_string()).and_then(|exe| make_cover().and_then(|c| install_into(&host.config_dir(), &exe, &c))),
        "remove" => remove_from(&host.config_dir()).map(|_| ()),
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

#[cfg(windows)]
#[allow(unsafe_code, reason = "Win32 elevated ShellExecute")]
fn run_elevated(args: &str) -> Result<i32, String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
    use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (verb, file, par) = (wide("runas"), wide(&exe.display().to_string()), wide(args));
    // SAFETY: SHELLEXECUTEINFOW is plain data; all-zero is a valid initial value.
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.lpParameters = par.as_ptr();
    info.nShow = 0;
    // SAFETY: `info` points at NUL-terminated strings that outlive the call; the process handle is waited on and closed.
    unsafe {
        if ShellExecuteExW(&mut info) == 0 || info.hProcess.is_null() {
            return Err("declined".into()); // UAC refused
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 1u32;
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
        Ok(code as i32)
    }
}

#[cfg(not(windows))]
fn run_elevated(_: &str) -> Result<i32, String> {
    Err("not supported".into())
}

// ---- commands -----------------------------------------------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct VpStatus {
    pub found: bool,
    pub name: String,
    pub installed: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct VpResult {
    pub status: VpStatus,
    /// The UAC step was needed (and accepted).
    pub elevated: bool,
}

fn status_of(host: &Option<Host>) -> VpStatus {
    match host {
        Some(h) => VpStatus { found: true, name: h.name.clone(), installed: is_installed(&h.config_dir()) },
        None => VpStatus { found: false, name: String::new(), installed: false },
    }
}

#[tauri::command]
pub async fn vibepollo_status() -> VpStatus {
    tauri::async_runtime::spawn_blocking(|| status_of(&find_host_cached())).await.unwrap_or_else(|_| status_of(&None))
}

fn apply(action: &str) -> CmdResult<VpResult> {
    let host = find_host_with(false).ok_or("not found")?;
    let dir = host.config_dir();
    let mut elevated = false;
    if can_write(&dir) {
        match action {
            "add" => {
                let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                install_into(&dir, &exe, &make_cover()?)?;
            }
            _ => {
                remove_from(&dir)?;
            }
        }
    } else {
        // only this step runs as administrator
        elevated = true;
        match run_elevated(&format!("{FLAG_HELPER} {action}")) {
            Ok(EXIT_OK) => {}
            Ok(_) => return Err("failed".into()),
            Err(e) => return Err(e),
        }
    }
    Ok(VpResult { status: status_of(&Some(host)), elevated })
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
}

#[tauri::command(async)]
pub fn get_launch_mode() -> LaunchMode {
    LaunchMode { big_screen: LAUNCH_BIG.load(Ordering::SeqCst) }
}

/// Window up, fullscreen, focused; the UI goes to Home. Not remembered as the "start fullscreen" choice.
pub fn enter_big_screen(app: &AppHandle, launch: bool) {
    if launch {
        LAUNCH_BIG.store(true, Ordering::SeqCst);
    }
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        crate::sysmod::set_webview_visible(&w, true);
        let _ = w.show();
        let _ = w.set_fullscreen(true);
        let _ = w.set_focus();
    }
    let _ = app.emit("big-screen", json!({ "launch": launch }));
}

#[tauri::command(async)]
pub fn enter_big_screen_cmd(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    // the UI asks when a pad shows up in the page; only with the option on
    let on = state.store.lock().map(|s| s.settings().big_screen_on_pad).unwrap_or(false);
    if on {
        enter_big_screen(&app, false);
    }
    Ok(())
}

// ---- pad watcher ----------------------------------------------------------------------------------------------------------------

#[cfg(windows)]
#[allow(unsafe_code, reason = "Win32 XInput probe")]
fn connected_pads() -> u32 {
    use windows_sys::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
    let mut mask = 0u32;
    for i in 0..4u32 {
        // SAFETY: XINPUT_STATE is plain data; all-zero is a valid initial value.
        let mut st: XINPUT_STATE = unsafe { std::mem::zeroed() };
        // SAFETY: `st` is a valid out-pointer for the call.
        if unsafe { XInputGetState(i, &mut st) } == 0 {
            mask |= 1 << i;
        }
    }
    mask
}

#[cfg(not(windows))]
fn connected_pads() -> u32 {
    0
}

/// Another app (a running game, a stream) is fullscreen in the foreground: a new pad must not pull Hex Launcher over it.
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

#[cfg(not(windows))]
pub(crate) fn foreign_fullscreen() -> bool {
    false
}

const PAD_POLL: std::time::Duration = std::time::Duration::from_millis(1500);
/// After a resume from sleep new pads are ignored for this long.
const PAD_QUIET_AFTER_RESUME: std::time::Duration = std::time::Duration::from_secs(30);

/// A poll that took more than 10 s instead of 1.5 s: the machine slept.
fn slept_through_suspend(elapsed: std::time::Duration) -> bool {
    elapsed > PAD_POLL + std::time::Duration::from_secs(10)
}

/// A new pad opens big-screen mode only with the option on, while no game started from here is running (a pad that wakes up or
/// reconnects mid-game must not pull the launcher over a windowed game) and not right after a resume.
fn pad_opens_big_screen(option_on: bool, game_active: bool, just_resumed: bool) -> bool {
    option_on && !game_active && !just_resumed
}

/// A pad that appears after start (XInput, so it works while the window is in the tray) opens big-screen mode, if the option is on. Not over a fullscreen app.
pub fn start_pad_watch(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let mut known = connected_pads();
        let mut last = std::time::SystemTime::now();
        let mut quiet_until = last;
        loop {
            std::thread::sleep(PAD_POLL);
            let now_t = std::time::SystemTime::now();
            // the loop slept far longer than asked: the PC was suspended. Pads re-appear on wake-up; that is not a new pad.
            if slept_through_suspend(now_t.duration_since(last).unwrap_or_default()) {
                quiet_until = now_t + PAD_QUIET_AFTER_RESUME;
            }
            last = now_t;
            let now = connected_pads();
            let added = now & !known;
            known = now;
            if added == 0 {
                continue;
            }
            let on = app.state::<AppState>().store.lock().map(|s| s.settings().big_screen_on_pad).unwrap_or(false);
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

    use super::*;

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
    fn host_picking() {
        let a = tmp("hostA");
        let b = tmp("hostB");
        std::fs::create_dir_all(a.join("config")).unwrap();
        std::fs::write(a.join("sunshine.exe"), b"x").unwrap();
        std::fs::create_dir_all(b.join("config")).unwrap();
        std::fs::write(b.join("config").join("apps.json"), "{}").unwrap();
        let h = pick_host(vec![("Sunshine".into(), b.clone()), ("Apollo".into(), a.clone())]).unwrap();
        assert_eq!(h.name, "Apollo");
        assert_eq!(h.apps_file(), a.join("config").join("apps.json"));
        let h = pick_host(vec![("Sunshine".into(), b.clone()), ("Vibepollo 1.2".into(), a.clone())]).unwrap();
        assert_eq!(h.name, "Vibepollo");
        // not an install folder / not a product
        assert!(pick_host(vec![("Apollo".into(), a.join("missing"))]).is_none());
        assert!(pick_host(vec![("Something".into(), PathBuf::from("."))]).is_none());
        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
    }

    #[test]
    fn host_guards() {
        // bare config folder, no server binary: not a host
        let c = tmp("hostC");
        std::fs::create_dir_all(c.join("config")).unwrap();
        assert!(pick_host(vec![("Apollo Twin".into(), c.clone())]).is_none());
        assert_eq!(product_of("MySunshine"), None);
        assert_eq!(product_of("Sunshine"), Some("Sunshine"));
        assert_eq!(product_of("Vibepollo 1.2"), Some("Vibepollo"));
        #[cfg(windows)]
        if let Some(w) = std::env::var_os("SystemRoot") {
            let sys = PathBuf::from(w).join("System32");
            assert!(is_system_dir(&sys));
            assert!(pick_host(vec![("Apollo".into(), sys)]).is_none());
        }
        let _ = std::fs::remove_dir_all(&c);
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
