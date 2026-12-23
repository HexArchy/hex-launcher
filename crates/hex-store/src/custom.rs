//! Custom games: a game the user adds by hand from an `.exe`, a `.lnk` shortcut or a `.url` Internet shortcut; on Linux from a
//! program, a start script, an AppImage or a `.desktop` entry.
//! Nothing is executed here: a `.lnk` is only parsed, and a `.url` must hold a known game protocol link, never a web page
//! or a file path. The store keeps the result (`Store::add_custom`).

use hex_core::LaunchCmd;
use hex_platform::gamefiles::{find_program, parse_desktop, runnable};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// How a custom game starts. Persisted with the game (`library.json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CustomDef {
    /// `exe` (spawn the file) or `uri` (hand a protocol link to the shell).
    pub kind: String,
    /// The `.exe` path, or the protocol link.
    pub target: String,
    /// Working folder; None = the exe's folder.
    pub cwd: Option<String>,
    /// Arguments that came with a `.lnk` (the user's own live in the launch options).
    pub args: Vec<String>,
    /// The file the user picked, for the edit screen.
    pub source_file: String,
}

impl CustomDef {
    pub fn is_exe(&self) -> bool {
        self.kind == "exe"
    }
    pub fn launch_cmd(&self) -> LaunchCmd {
        if self.is_exe() {
            LaunchCmd::Exe { exe: self.target.clone(), args: self.args.clone(), cwd: self.cwd.clone() }
        } else {
            LaunchCmd::Uri { uri: self.target.clone() }
        }
    }
}

/// What a picked file turned out to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub def: CustomDef,
    /// Title fallback when the file has no version info: the file or shortcut name.
    pub name_hint: String,
}

/// Stands for the folder of a game that was added on another PC: no such folder can exist on Windows, so the game shows as not
/// installed until the user picks its file here.
pub const AWAY: &str = "<other-pc>";

/// Whether a definition from a file (backup, sync) follows the rules of [`resolve_file`]. The game's file need not exist: it may be
/// on another drive or another PC.
pub fn is_valid_def(def: &serde_json::Value) -> bool {
    let Ok(d) = serde_json::from_value::<CustomDef>(def.clone()) else { return false };
    let text = |s: &str| s.len() <= 4096 && !s.chars().any(char::is_control);
    if !text(&d.target) || !d.cwd.as_deref().is_none_or(text) || !d.args.iter().all(|a| text(a)) || d.args.len() > 200 {
        return false;
    }
    match d.kind.as_str() {
        "exe" => {
            let low = d.target.to_ascii_lowercase();
            let away = d.target.strip_prefix(AWAY).is_some_and(|f| f.len() > 1 && f.starts_with('/') && !f[1..].contains(['\\', '/']));
            let rooted = away || d.target.starts_with('/') || d.target.get(1..3).is_some_and(|s| s == ":\\" || s == ":/");
            let net = |s: &str| crate::is_unc(Path::new(s));
            rooted
                && !net(&d.target)
                && !d.cwd.as_deref().is_some_and(net)
                // what starts a game on another system may have any name; here it is only shown until the user picks the own file
                && (away || low.ends_with(".exe") || low.ends_with(".app"))
                && !is_interpreter(Path::new(&d.target))
                && (d.args.is_empty() || !is_system_program(&d.target))
        }
        "uri" => parse_url_file(&format!("URL={}", d.target)).is_some_and(|u| u == d.target),
        _ => false,
    }
}

/// A program of the system itself. Many of them can run other programs, so one with arguments nobody has seen is refused. A path
/// that is not written plainly counts as one: it could lead there.
pub fn is_system_program(target: &str) -> bool {
    let low = target.to_lowercase().replace('\\', "/");
    let mut dirs = low.split('/').skip(1).filter(|s| !s.is_empty());
    let short = |s: &str| s.split('~').skip(1).any(|t| t.starts_with(|c: char| c.is_ascii_digit()));
    let odd = low.split('/').any(|s| s.ends_with([' ', '.']) || short(s));
    odd || matches!(dirs.next(), Some("windows" | "system" | "usr" | "bin" | "sbin"))
}

fn stem(p: &Path) -> String {
    p.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned())
}

/// Programs that run other programs (shells, script hosts, installers): a game never points at one.
pub fn is_interpreter(path: &Path) -> bool {
    const BAD: &[&str] = &[
        "cmd.exe",
        "powershell.exe",
        "pwsh.exe",
        "wscript.exe",
        "cscript.exe",
        "mshta.exe",
        "rundll32.exe",
        "regsvr32.exe",
        "msiexec.exe",
        "bash.exe",
        "wsl.exe",
        "conhost.exe",
        "forfiles.exe",
        "certutil.exe",
        "bitsadmin.exe",
        "schtasks.exe",
        "reg.exe",
        "sc.exe",
        "net.exe",
        "curl.exe",
        "python.exe",
        "pythonw.exe",
        "node.exe",
        "java.exe",
        "sh",
        "bash",
        "dash",
        "zsh",
        "fish",
        "env",
        "python",
        "python3",
        "perl",
        "ruby",
        "node",
        "java",
        "sudo",
        "pkexec",
        "curl",
        "wget",
    ];
    // split by string, so a Windows path from a shortcut still works on other systems
    let name = path.to_string_lossy().rsplit(['/', '\\']).next().unwrap_or("").to_ascii_lowercase();
    BAD.contains(&name.as_str())
}

/// A start script: its process is the shell, so the game has to be known by its folder.
pub(crate) fn is_script(p: &Path) -> bool {
    use std::io::Read;
    let mut b = [0u8; 2];
    std::fs::File::open(p).and_then(|mut f| f.read_exact(&mut b)).is_ok() && &b == b"#!"
}

/// Reads the picked file. `exe_exists` is injected for tests.
pub fn resolve_file(path: &Path, exe_exists: impl Fn(&Path) -> bool) -> Result<Resolved, String> {
    if crate::is_unc(path) {
        return Err("network paths are not allowed".into());
    }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let source_file = path.to_string_lossy().into_owned();
    let folder = || path.parent().map(|p| p.to_string_lossy().into_owned());
    let kinds = hex_platform::gamefiles::game_kinds();
    let def = match ext.as_str() {
        "desktop" if kinds.contains(&"desktop") => {
            let text = std::fs::read(path).map_err(|e| e.to_string())?;
            let d = parse_desktop(&String::from_utf8_lossy(&text)).ok_or("the shortcut has no program")?;
            // Steam's own shortcuts: `steam steam://rungameid/1145360`
            let link = d.args.iter().find(|a| a.split_once("://").is_some_and(|(s, _)| GAME_SCHEMES.contains(&s.to_ascii_lowercase().as_str())));
            let def = if let Some(uri) = link {
                CustomDef { kind: "uri".into(), target: uri.clone(), source_file, ..CustomDef::default() }
            } else {
                let exe = find_program(&d.program).ok_or("the shortcut's program was not found")?;
                if is_interpreter(&exe) {
                    return Err("this shortcut starts a command interpreter, not a game".into());
                }
                CustomDef { kind: "exe".into(), target: exe.to_string_lossy().into_owned(), cwd: d.folder, args: d.args, source_file }
            };
            return Ok(Resolved { def, name_hint: d.name.unwrap_or_else(|| stem(path)) });
        }
        _ if runnable(path) => {
            if is_interpreter(path) {
                return Err("this program is not a game".into());
            }
            CustomDef { kind: "exe".into(), target: source_file.clone(), cwd: folder(), args: vec![], source_file }
        }
        "exe" | "lnk" if !kinds.contains(&ext.as_str()) => return Err("pick an executable file or a shortcut of this system".into()),
        "exe" => {
            if !exe_exists(path) {
                return Err("file not found".into());
            }
            if is_interpreter(path) {
                return Err("this program is not a game".into());
            }
            CustomDef { kind: "exe".into(), target: source_file.clone(), cwd: folder(), args: vec![], source_file }
        }
        "lnk" => {
            let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
            let l = parse_lnk(&bytes).ok_or("cannot read the shortcut")?;
            let base = path.parent().unwrap_or_else(|| Path::new(""));
            let target = match (&l.target, &l.relative) {
                (Some(t), _) if !t.is_empty() => PathBuf::from(expand_env(t)),
                (_, Some(r)) if !r.is_empty() => base.join(expand_env(r)),
                _ => return Err("the shortcut has no file target".into()),
            };
            if !target.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
                return Err("the shortcut does not point to a program".into());
            }
            if crate::is_unc(&target) {
                return Err("network paths are not allowed".into());
            }
            if is_interpreter(&target) {
                return Err("this shortcut starts a command interpreter, not a game".into());
            }
            if !exe_exists(&target) {
                return Err("the shortcut's program was not found".into());
            }
            let cwd = l.working_dir.as_deref().filter(|d| !d.is_empty()).map(expand_env).or_else(|| target.parent().map(|p| p.to_string_lossy().into_owned()));
            let args = split_args(&l.arguments.unwrap_or_default());
            CustomDef { kind: "exe".into(), target: target.to_string_lossy().into_owned(), cwd, args, source_file }
        }
        // macOS: a game is an application bundle (a folder), started through Launch Services
        "app" if cfg!(target_os = "macos") => {
            if !path.is_dir() || !path.join("Contents").is_dir() {
                return Err("not an application".into());
            }
            CustomDef { kind: "exe".into(), target: source_file.clone(), cwd: folder(), args: vec![], source_file }
        }
        "url" => {
            let text =
                std::fs::read_to_string(path).or_else(|_| std::fs::read(path).map(|b| String::from_utf8_lossy(&b).into_owned())).map_err(|e| e.to_string())?;
            let uri = parse_url_file(&text).ok_or("the link is not a game link")?;
            CustomDef { kind: "uri".into(), target: uri, source_file, ..CustomDef::default() }
        }
        _ => return Err("pick an .exe, a shortcut (.lnk) or an Internet shortcut (.url)".into()),
    };
    Ok(Resolved { def, name_hint: stem(path) })
}

pub(crate) fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let (mut cur, mut quoted, mut any) = (String::new(), false, false);
    for c in s.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            c => {
                cur.push(c);
                any = true;
            }
        }
    }
    if any {
        out.push(cur);
    }
    out
}

fn expand_env(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find('%') {
            Some(j) if j > 0 => match std::env::var(&after[..j]) {
                Ok(v) => {
                    out.push_str(&v);
                    rest = &after[j + 1..];
                }
                Err(_) => {
                    out.push('%');
                    rest = after;
                }
            },
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Game-launcher protocols a `.url` may open (anything else, e.g. `search-ms://`, is refused).
pub(crate) const GAME_SCHEMES: &[&str] = &[
    "steam",
    "com.epicgames.launcher",
    "uplay",
    "ubisoft",
    "goggalaxy",
    "origin",
    "origin2",
    "battlenet",
    "ea",
    "eadesktop",
    "xbox",
    "msxbox",
    "ms-xbl",
    "minecraft",
    "rockstar",
    "amazon-games",
    "itch",
    "vkplay",
    "mailrugames",
    "humble",
    "heroic",
    "playnite",
    "hydralauncher",
    "hydra",
];

/// The `URL=` of an Internet shortcut, if it is a link with one of the `GAME_SCHEMES`.
pub fn parse_url_file(text: &str) -> Option<String> {
    let uri = text.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim().eq_ignore_ascii_case("url")).map(|(_, v)| v.trim())?;
    let (scheme, rest) = uri.split_once("://")?;
    let ok = !scheme.is_empty() && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)) && !rest.is_empty();
    let lower = scheme.to_ascii_lowercase();
    (ok && GAME_SCHEMES.contains(&lower.as_str()) && !uri.chars().any(char::is_control)).then(|| uri.to_string())
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Lnk {
    pub target: Option<String>,
    pub relative: Option<String>,
    pub working_dir: Option<String>,
    pub arguments: Option<String>,
}

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}
fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}
fn cstr(b: &[u8], i: usize, wide: bool) -> Option<String> {
    let s = b.get(i..)?;
    if wide {
        let units: Vec<u16> = s.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|u| *u != 0).collect();
        String::from_utf16(&units).ok()
    } else {
        let end = s.iter().position(|c| *c == 0).unwrap_or(s.len());
        Some(s[..end].iter().map(|&c| c as char).collect())
    }
}

/// Reads the parts of an MS-SHLLINK file we need: header, optional ID list, LinkInfo (local base path), string data.
pub fn parse_lnk(b: &[u8]) -> Option<Lnk> {
    if u32_at(b, 0)? != 0x4C || b.len() < 0x4C {
        return None;
    }
    let flags = u32_at(b, 0x14)?;
    let unicode = flags & 0x80 != 0;
    let mut pos = 0x4C;
    if flags & 0x1 != 0 {
        pos += 2 + u16_at(b, pos)? as usize;
    }
    let mut out = Lnk::default();
    if flags & 0x2 != 0 {
        let info = pos;
        let size = u32_at(b, info)? as usize;
        let header = u32_at(b, info + 4)? as usize;
        let lflags = u32_at(b, info + 8)?;
        if lflags & 1 != 0 {
            let base_off = u32_at(b, info + 16)? as usize;
            let suffix_off = u32_at(b, info + 24)? as usize;
            let (base, suffix) = if header >= 0x24 && u32_at(b, info + 28)? != 0 {
                (cstr(b, info + u32_at(b, info + 28)? as usize, true), cstr(b, info + u32_at(b, info + 32)? as usize, true))
            } else {
                (cstr(b, info + base_off, false), cstr(b, info + suffix_off, false))
            };
            let base = base?;
            let suffix = suffix.unwrap_or_default();
            out.target = Some(if suffix.is_empty() { base } else { format!("{}\\{}", base.trim_end_matches('\\'), suffix.trim_start_matches('\\')) });
        }
        pos = info + size;
    }
    let string = |present: bool, pos: &mut usize| -> Option<Option<String>> {
        if !present {
            return Some(None);
        }
        let n = u16_at(b, *pos)? as usize;
        *pos += 2;
        let (bytes, wide) = if unicode { (n * 2, true) } else { (n, false) };
        let raw = b.get(*pos..*pos + bytes)?;
        *pos += bytes;
        Some(Some(if wide {
            String::from_utf16(&raw.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()).ok()?
        } else {
            raw.iter().map(|&c| c as char).collect()
        }))
    };
    let _name = string(flags & 0x4 != 0, &mut pos)?;
    out.relative = string(flags & 0x8 != 0, &mut pos)?;
    out.working_dir = string(flags & 0x10 != 0, &mut pos)?;
    out.arguments = string(flags & 0x20 != 0, &mut pos)?;
    Some(out)
}

const GENERIC_PRODUCTS: [&str; 14] = [
    "unity",
    "unreal",
    "unreal engine",
    "microsoft windows",
    "windows",
    "microsoft",
    "electron",
    "godot engine",
    "game",
    "application",
    "setup",
    "launcher",
    "nwjs",
    "chromium",
];
pub(crate) const GENERIC_DIRS: [&str; 22] = [
    "bin",
    "bin32",
    "bin64",
    "binaries",
    "win64",
    "win32",
    "x64",
    "x86",
    "game",
    "games",
    "release",
    "debug",
    "app",
    "build",
    "client",
    "program files",
    "program files (x86)",
    "downloads",
    "desktop",
    "common",
    "steamapps",
    "windowsnoeditor",
];

pub(crate) fn usable(s: &str) -> bool {
    let t = s.trim();
    let l = t.to_lowercase();
    t.chars().count() >= 2
        && !GENERIC_PRODUCTS.contains(&l.as_str())
        && !l.starts_with("unity ")
        && !l.starts_with("unreal ")
        && t.chars().any(char::is_alphabetic)
}

/// "ShooterGame-Win64-Shipping" -> "Shooter Game Win64 Shipping", "my_game" -> "my game".
pub(crate) fn clean_stem(s: &str) -> String {
    let mut out = String::new();
    let mut prev: Option<char> = None;
    for c in s.chars() {
        if c == '_' || c == '-' || c == '.' {
            out.push(' ');
        } else {
            if prev.is_some_and(char::is_lowercase) && c.is_uppercase() {
                out.push(' ');
            }
            out.push(c);
        }
        prev = Some(c);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Best title for a game started by `exe`: product name, description, a non-generic parent folder (not `bin`, `Win64`...),
/// then `name_hint`, then the file name.
pub fn guess_title(product: Option<&str>, description: Option<&str>, exe: &Path, name_hint: &str) -> String {
    for c in [product, description].into_iter().flatten() {
        if usable(c) {
            return c.trim().to_string();
        }
    }
    let mut dir = exe.parent();
    for _ in 0..3 {
        let Some(d) = dir else { break };
        let name = d.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        if !name.is_empty() && !GENERIC_DIRS.contains(&name.to_lowercase().as_str()) && usable(&name) {
            return name;
        }
        dir = d.parent();
    }
    let s = clean_stem(name_hint);
    if s.is_empty() {
        stem(exe)
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Windows-style fixture path as this OS writes it: `D:\Games\Hades` stays on Windows and becomes `/Games/Hades` elsewhere.
    fn p(s: &'static str) -> &'static str {
        if cfg!(windows) {
            return s;
        }
        let s = s.replace('\\', "/");
        let s = match s.as_bytes() {
            [d, b':', ..] if d.is_ascii_alphabetic() => s[2..].to_string(),
            _ => s,
        };
        Box::leak(s.into_boxed_str())
    }

    #[test]
    fn a_game_from_a_file_is_no_system_program_with_arguments() {
        let ok = |t: &str, args: &[&str]| is_valid_def(&serde_json::json!({ "kind": "exe", "target": t, "args": args, "sourceFile": "" }));
        for t in [
            r"C:\Windows\System32\pcalua.exe",
            "c:/WINDOWS/System32/wbem/WMIC.exe",
            r"C:\Games\..\Windows\System32\pcalua.exe",
            r"C:\WINDOW~1\System32\pcalua.exe",
            r"C:\Windows.\System32\pcalua.exe",
            "/System/Applications/Utilities/Terminal.app",
        ] {
            assert!(!ok(t, &["-a", r"D:\x.exe"]), "{t}");
        }
        assert!(ok(r"C:\Windows\System32\sol.exe", &[]));
        assert!(ok(r"D:\Games\Windows\S.T.A.L.K.E.R\xr.exe", &["-nointro"]));
    }

    #[test]
    fn interpreters_and_network_paths_are_refused() {
        for path in ["C:\\Windows\\System32\\cmd.exe", "d:\\x\\PowerShell.EXE", "C:\\a\\mshta.exe"] {
            assert!(is_interpreter(Path::new(path)), "{path}");
        }
        assert!(!is_interpreter(Path::new(p("D:\\Games\\Hades2.exe"))));
        assert!(resolve_file(Path::new("\\\\srv\\share\\g.exe"), |_| true).is_err());
        assert!(resolve_file(Path::new(p("C:\\Windows\\System32\\cmd.exe")), |_| true).is_err());
        assert!(resolve_file(Path::new(p("D:\\Games\\Hades2.exe")), |_| true).is_ok());
    }

    /// A shortcut built by hand: no ID list, LinkInfo with a local base path, unicode string data.
    fn lnk(target: &str, work: &str, args: &str, unicode_info: bool) -> Vec<u8> {
        let mut b = vec![0u8; 0x4C];
        b[0] = 0x4C;
        let flags: u32 = 0x2 | 0x10 | 0x20 | 0x80;
        b[0x14..0x18].copy_from_slice(&flags.to_le_bytes());
        let (dir, file) = target.rsplit_once('\\').unwrap();
        let base = format!("{dir}\0");
        let suffix = format!("{file}\0");
        let header: u32 = if unicode_info { 0x24 } else { 0x1C };
        let mut info = vec![0u8; header as usize];
        info[4..8].copy_from_slice(&header.to_le_bytes());
        info[8..12].copy_from_slice(&1u32.to_le_bytes());
        let mut body: Vec<u8> = Vec::new();
        let base_off = header as usize;
        body.extend(base.as_bytes());
        let suffix_off = header as usize + body.len();
        body.extend(suffix.as_bytes());
        info[16..20].copy_from_slice(&(base_off as u32).to_le_bytes());
        info[24..28].copy_from_slice(&(suffix_off as u32).to_le_bytes());
        if unicode_info {
            let ub_off = header as usize + body.len();
            let w = |s: &str| s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect::<Vec<u8>>();
            body.extend(w(&base));
            let us_off = header as usize + body.len();
            body.extend(w(&suffix));
            info[28..32].copy_from_slice(&(ub_off as u32).to_le_bytes());
            info[32..36].copy_from_slice(&(us_off as u32).to_le_bytes());
        }
        info.extend(body);
        let total = info.len() as u32;
        info[0..4].copy_from_slice(&total.to_le_bytes());
        b.extend(info);
        for s in [work, args] {
            let u: Vec<u16> = s.encode_utf16().collect();
            b.extend((u.len() as u16).to_le_bytes());
            b.extend(u.iter().flat_map(|c| c.to_le_bytes()));
        }
        b
    }

    #[test]
    fn shortcut_target_arguments_and_folder() {
        for unicode_info in [false, true] {
            let l = parse_lnk(&lnk(r"D:\Games\Hades\Hades.exe", r"D:\Games\Hades", r#"-windowed "my save""#, unicode_info)).unwrap();
            assert_eq!(l.target.as_deref(), Some(r"D:\Games\Hades\Hades.exe"));
            assert_eq!(l.working_dir.as_deref(), Some(r"D:\Games\Hades"));
            assert_eq!(split_args(l.arguments.as_deref().unwrap()), vec!["-windowed", "my save"]);
        }
        assert!(parse_lnk(b"short").is_none());
        let mut bad = lnk(r"D:\a.exe", "", "", false);
        bad.truncate(bad.len() - 3);
        assert!(parse_lnk(&bad).is_none(), "a cut file is refused, not guessed");
    }

    #[test]
    fn internet_shortcut_only_gives_protocol_links() {
        assert_eq!(parse_url_file("[InternetShortcut]\r\nURL=steam://rungameid/1145360\r\nIconFile=x.ico\r\n").as_deref(), Some("steam://rungameid/1145360"));
        assert_eq!(
            parse_url_file("[InternetShortcut]\nurl = com.epicgames.launcher://apps/x?action=launch").as_deref(),
            Some("com.epicgames.launcher://apps/x?action=launch")
        );
        assert_eq!(parse_url_file("[InternetShortcut]\nURL=https://example.com/game"), None);
        assert_eq!(parse_url_file("[InternetShortcut]\nURL=file:///C:/Windows/notepad.exe"), None);
        assert_eq!(parse_url_file("[InternetShortcut]\nURL=C:\\Windows\\notepad.exe"), None);
        assert_eq!(parse_url_file("[InternetShortcut]\nURL=search-ms://query=x"), None);
        assert_eq!(parse_url_file("nothing"), None);
    }

    #[test]
    fn title_guess() {
        let exe = Path::new(p(r"D:\Games\Hades II\Ship\Hades2.exe"));
        assert_eq!(guess_title(Some("Hades II"), Some("Hades II"), exe, "Hades2"), "Hades II");
        assert_eq!(guess_title(Some("Unity"), Some("Game"), exe, "Hades2"), "Ship", "generic product names are not titles");
        assert_eq!(guess_title(None, None, Path::new(p(r"D:\Games\Celeste\Win64\Celeste.exe")), "Celeste"), "Celeste", "bin-like folders are skipped");
        assert_eq!(guess_title(None, None, Path::new(p(r"C:\Downloads\ShooterGame_Win64.exe")), "ShooterGame_Win64"), "Shooter Game Win64");
        assert_eq!(guess_title(Some("  "), None, Path::new(p(r"E:\x.exe")), ""), "x");
    }

    #[test]
    fn shells_are_no_games() {
        assert!(is_interpreter(Path::new("/usr/bin/env")) && !is_interpreter(Path::new("/opt/x/env.x86_64")));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_programs_scripts_and_shortcuts() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("hex-custom-linux-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let put = |name: &str, text: &str, mode: u32| {
            let p = dir.join(name);
            std::fs::write(&p, text).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).unwrap();
            p
        };
        let sh = put("start.sh", "#!/bin/sh\n", 0o755);
        assert!(is_script(&sh) && resolve_file(&sh, Path::is_file).unwrap().def.is_exe());
        assert!(resolve_file(&put("notes", "x", 0o644), Path::is_file).is_err());
        let steam = put("Hades.desktop", "[Desktop Entry]\nName=Hades\nExec=steam steam://rungameid/1145360\n", 0o644);
        assert_eq!(resolve_file(&steam, Path::is_file).unwrap().def.target, "steam://rungameid/1145360");
        let own = put("Own.desktop", &format!("[Desktop Entry]\nName=Own\nExec={} -w\n", sh.display()), 0o644);
        let r = resolve_file(&own, Path::is_file).unwrap();
        assert_eq!((r.name_hint.as_str(), r.def.args.as_slice()), ("Own", &["-w".to_string()][..]));
        assert!(resolve_file(&put("Bad.desktop", "[Desktop Entry]\nExec=sh -c x\n", 0o644), Path::is_file).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolving_files() {
        let dir = std::env::temp_dir().join(format!("hex-custom-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("game.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        if !hex_platform::gamefiles::game_kinds().contains(&"exe") {
            assert!(resolve_file(&exe, Path::is_file).is_err());
            return;
        }
        let r = resolve_file(&exe, Path::is_file).unwrap();
        assert!(r.def.is_exe() && r.def.cwd.as_deref() == Some(dir.to_string_lossy().as_ref()));
        assert!(matches!(r.def.launch_cmd(), LaunchCmd::Exe { .. }));
        assert!(resolve_file(&dir.join("missing.exe"), Path::is_file).is_err());
        assert!(resolve_file(&dir.join("notes.txt"), |_| true).is_err());
        let url = dir.join("Hades.url");
        std::fs::write(&url, "[InternetShortcut]\r\nURL=steam://rungameid/1145360\r\n").unwrap();
        let u = resolve_file(&url, |_| false).unwrap();
        assert_eq!((u.def.kind.as_str(), u.name_hint.as_str()), ("uri", "Hades"));
        assert_eq!(u.def.launch_cmd(), LaunchCmd::Uri { uri: "steam://rungameid/1145360".into() });
        if cfg!(windows) {
            let l = dir.join("Game.lnk");
            std::fs::write(&l, lnk(&exe.to_string_lossy(), &dir.to_string_lossy(), "-a -b", false)).unwrap();
            let r = resolve_file(&l, Path::is_file).unwrap();
            assert_eq!((r.def.target.as_str(), r.def.args.clone()), (exe.to_string_lossy().as_ref(), vec!["-a".to_string(), "-b".to_string()]));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
