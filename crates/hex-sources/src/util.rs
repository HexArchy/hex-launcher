//! Small pure helpers shared by adapters.

use hex_core::{ScannedGame, Source};
pub use hex_platform::drives::{is_away, there};
use std::path::{Path, PathBuf};

/// `f` over `items` on up to `threads` threads; results come back in the order of the items. For many small disk reads.
pub fn par_map<T: Sync, R: Send>(items: &[T], threads: usize, f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    /// Items taken at a time.
    const CHUNK: usize = 16;
    /// One more thread per this many items: on a busy PC a new thread waits longer for a core than a short list takes.
    const PER_THREAD: usize = 128;
    let threads = threads.min(items.len() / PER_THREAD).min(std::thread::available_parallelism().map_or(1, usize::from));
    if threads < 2 {
        return items.iter().map(f).collect();
    }
    let next = AtomicUsize::new(0);
    let work = || {
        let mut out = Vec::new();
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            let Some(chunk) = items.chunks(CHUNK).nth(i) else { return out };
            out.push((i, chunk.iter().map(&f).collect::<Vec<R>>()));
        }
    };
    let mut parts: Vec<(usize, Vec<R>)> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..threads).map(|_| s.spawn(work)).collect();
        // a panic in `f` goes on in the caller, as it would without threads
        hs.into_iter().flat_map(|h| h.join().unwrap_or_else(|p| std::panic::resume_unwind(p))).collect()
    });
    parts.sort_by_key(|p| p.0);
    parts.into_iter().flat_map(|p| p.1).collect()
}

/// `path.is_dir()` for a directory entry without another trip to the disk (links are followed, as `is_dir` does).
pub fn entry_is_dir(e: &std::fs::DirEntry) -> bool {
    match e.file_type() {
        Ok(t) if !t.is_symlink() => t.is_dir(),
        _ => e.path().is_dir(),
    }
}

/// [`entry_is_dir`] for `is_file`.
pub fn entry_is_file(e: &std::fs::DirEntry) -> bool {
    match e.file_type() {
        Ok(t) if !t.is_symlink() => t.is_file(),
        _ => e.path().is_file(),
    }
}

/// Stable, launcher-independent key for a game title, so the store can merge the same game coming from
/// different launchers (`Apex Legends` from Steam and EA) into one tile.
///
/// Lowercase; trademark signs removed; `&` becomes `and`; every run of non-alphanumeric characters
/// becomes one space; a leading `the` and trailing edition words (`standard edition`, `deluxe edition`,
/// `game of the year edition`, ...) are dropped. Unicode letters (Cyrillic) are kept.
pub fn normalize_title(title: &str) -> String {
    let mut s = String::with_capacity(title.len());
    for ch in title.chars() {
        match ch {
            '\u{2122}' | '\u{00AE}' | '\u{00A9}' => {}
            '&' => s.push_str(" and "),
            c if c.is_alphanumeric() => s.extend(c.to_lowercase()),
            _ => s.push(' '),
        }
    }
    let mut words: Vec<&str> = s.split_whitespace().collect();
    if words.len() > 1 && words[0] == "the" {
        words.remove(0);
    }
    const EDITIONS: [&str; 9] = ["edition", "standard", "deluxe", "definitive", "ultimate", "complete", "premium", "goty", "gold"];
    // Strip a trailing "<...> edition" group only when something meaningful remains.
    if words.len() > 2 && words.last() == Some(&"edition") {
        let mut cut = words.len() - 1;
        while cut > 1 && (EDITIONS.contains(&words[cut - 1]) || ["game", "of", "the", "year"].contains(&words[cut - 1])) {
            cut -= 1;
        }
        words.truncate(cut);
    }
    words.join(" ")
}

/// Extract the executable path from a shell command such as `"C:\x\a.exe" "%1"` or `C:\x\a.exe --uri="%1"`.
pub fn exe_from_command(cmd: &str) -> Option<PathBuf> {
    let cmd = cmd.trim();
    if let Some(rest) = cmd.strip_prefix('"') {
        let end = rest.find('"')?;
        let p = &rest[..end];
        return if p.is_empty() { None } else { Some(PathBuf::from(p)) };
    }
    let lower = cmd.to_ascii_lowercase();
    let end = lower.find(".exe")? + 4;
    Some(PathBuf::from(&cmd[..end]))
}

/// Split a command-line parameter string into arguments (double quotes group, no escapes).
pub fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut any = false;
    for ch in s.chars() {
        match ch {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            c => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// A path string from a registry value, a launcher manifest or a config file.
///
/// Windows: `C:/Riot Games/x` -> `C:\Riot Games\x` (also trims trailing separators and quotes). Elsewhere the string is already a
/// Unix path and is only trimmed: turning `/` into `\` there would break every path.
pub fn win_path(s: &str) -> PathBuf {
    #[cfg(windows)]
    {
        let t = s.trim().trim_matches('"').replace('/', "\\");
        let t = t.trim_end_matches('\\');
        // Keep the "C:\" root.
        if t.len() == 2 && t.ends_with(':') {
            PathBuf::from(format!("{t}\\"))
        } else {
            PathBuf::from(t)
        }
    }
    #[cfg(not(windows))]
    {
        let t = s.trim().trim_matches('"');
        let t = if t.len() > 1 { t.trim_end_matches('/') } else { t };
        PathBuf::from(if t.is_empty() { "/" } else { t })
    }
}

/// For a folder or program that a store's own record names: it is there, or its drive is not connected and the record is all there
/// is to go by. The second kind of game stays installed, and [`crate::scan_one`] marks it.
pub fn kept(p: &Path) -> bool {
    // the marker of another store says something only when it is seen
    if is_away(p) {
        !p.ends_with(".egstore")
    } else {
        p.exists()
    }
}

/// Stands for all games in `dir`, on a drive that is not connected: nothing outside of the folder tells which they are. The library
/// keeps those it knew there (`hex_store::Store::apply_scan`).
pub fn unseen(source: Source, dir: &Path) -> ScannedGame {
    let mut g = ScannedGame::new(source, "", "", true);
    g.install_dir = Some(dir.to_path_buf());
    g
}

/// Installed, and its folder can be seen now.
pub fn in_reach(g: &ScannedGame) -> bool {
    g.installed && g.install_dir.as_deref().is_some_and(|d| !is_away(d))
}

/// The store whose copy lies in this folder. A game bought on Steam or Epic that starts through its publisher's client (EA app,
/// Ubisoft Connect, Rockstar) is registered by that client too, but it belongs to the store it came from.
/// `exists` answers for files and folders alike.
pub fn copy_of_other_store(dir: &Path, exists: impl Fn(&Path) -> bool) -> Option<&'static str> {
    let low = format!("{}\\", dir.to_string_lossy().to_ascii_lowercase().replace('/', "\\"));
    if low.contains("\\steamapps\\") {
        return Some("Steam");
    }
    exists(&dir.join(".egstore")).then_some("Epic")
}

/// `%ProgramData%` (falls back to `<system drive>\ProgramData`). `None` off Windows.
pub fn program_data() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        Some(env_dir("ProgramData", "ProgramData"))
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(windows)]
fn env_dir(name: &str, tail: &str) -> PathBuf {
    std::env::var_os(name).map(PathBuf::from).unwrap_or_else(|| {
        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        PathBuf::from(format!("{drive}\\")).join(tail)
    })
}

/// `%ProgramFiles%` (falls back to `<system drive>\Program Files`). `None` off Windows.
pub fn program_files() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        Some(env_dir("ProgramFiles", "Program Files"))
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// `%ProgramFiles(x86)%` (falls back to `<system drive>\Program Files (x86)`). `None` off Windows.
pub fn program_files_x86() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        Some(env_dir("ProgramFiles(x86)", "Program Files (x86)"))
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// The user's home folder on Linux and macOS (`None` on Windows, where no source needs it).
pub fn unix_home() -> Option<PathBuf> {
    if cfg!(windows) {
        return None;
    }
    std::env::var_os("HOME").filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// The per-user config folder on Linux (`$XDG_CONFIG_HOME`, else `~/.config`) and macOS (`~/Library/Application Support`); `None` on Windows.
pub fn unix_config_dir() -> Option<PathBuf> {
    let home = unix_home()?;
    if cfg!(target_os = "macos") {
        return Some(home.join("Library").join("Application Support"));
    }
    Some(std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(".config")))
}

/// Data folder of a store client on Linux / macOS: the first of hex-platform's candidates that holds one of the store's marker
/// entries (so an empty leftover folder does not count). Always `None` on Windows, where the registry is the source of truth.
pub fn unix_store_root(store: hex_platform::StoreId) -> Option<PathBuf> {
    let home = unix_home()?;
    let xdg = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    let (root, _) = hex_platform::stores::data_root(store, hex_platform::Os::current(), &home, xdg.as_deref(), Path::exists)?;
    // `~/.steam/steam` is a link: the kernel reports a game's processes under the real folder, and Steam lists that one too
    Some(if cfg!(target_os = "linux") { std::fs::canonicalize(&root).unwrap_or(root) } else { root })
}

/// The store's own client where it is an application bundle (macOS). Such a store has no exe to find, and without this it counted
/// as not installed.
pub fn client_app(store: hex_platform::StoreId) -> Option<PathBuf> {
    let clients = hex_platform::stores::clients(store, hex_platform::Os::current(), &unix_home()?);
    clients.into_iter().find(|(p, v)| *v == hex_platform::stores::InstallVariant::AppBundle && p.is_dir()).map(|(p, _)| p)
}

/// Brings an application bundle up. Not started directly: that would open a second copy next to the running one.
pub fn open_app(app: &Path) -> hex_core::LaunchCmd {
    hex_core::LaunchCmd::exe("/usr/bin/open", vec!["-a".into(), app.to_string_lossy().into_owned()])
}

/// Read at most the last `max` bytes of a file as lossy UTF-8.
pub fn read_tail_lossy(path: &Path, max: u64) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    if len > max {
        f.seek(SeekFrom::Start(len - max)).ok()?;
    }
    let mut buf = Vec::new();
    f.take(max).read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

/// Read at most the first `max` bytes of a file as lossy UTF-8.
pub fn read_head_lossy(path: &Path, max: u64) -> Option<String> {
    use std::io::Read;
    let mut buf = Vec::new();
    std::fs::File::open(path).ok()?.take(max).read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

/// Read a whole text file tolerating a UTF-8 BOM, UTF-16 (with or without a BOM) and invalid bytes.
pub fn read_text(path: &Path) -> std::io::Result<String> {
    Ok(decode_text(&std::fs::read(path)?))
}

/// Bytes of a text file -> text: UTF-8 (BOM optional, invalid bytes replaced) or UTF-16 LE/BE (BOM, or the zero bytes of
/// mostly-ASCII UTF-16 text without one).
pub fn decode_text(bytes: &[u8]) -> String {
    let utf16 = |b: &[u8], le: bool| -> String {
        let units: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| if le { u16::from_le_bytes(*c) } else { u16::from_be_bytes(*c) }).collect();
        String::from_utf16_lossy(&units)
    };
    let s = match bytes {
        [0xFF, 0xFE, rest @ ..] => utf16(rest, true),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, false),
        _ if bytes.len() >= 4 && bytes.len().is_multiple_of(2) => {
            let sample = &bytes[..bytes.len().min(512)];
            let odd_zero = sample.iter().skip(1).step_by(2).filter(|b| **b == 0).count();
            let even_zero = sample.iter().step_by(2).filter(|b| **b == 0).count();
            let half = sample.len() / 2;
            if odd_zero * 10 >= half * 7 && even_zero * 10 < half {
                utf16(bytes, true)
            } else if even_zero * 10 >= half * 7 && odd_zero * 10 < half {
                utf16(bytes, false)
            } else {
                String::from_utf8_lossy(bytes).into_owned()
            }
        }
        _ => String::from_utf8_lossy(bytes).into_owned(),
    };
    s.trim_start_matches('\u{feff}').to_string()
}

/// `2026-12-01T12:00:00.5Z` or with an offset (`+03:00`), date and time split by `T` or a space -> Unix seconds.
pub fn unix_seconds(s: &str) -> Option<i64> {
    let s = s.trim();
    let n = |a: usize, b: usize| s.get(a..b).filter(|x| x.bytes().all(|c| c.is_ascii_digit())).and_then(|x| x.parse::<i64>().ok());
    let (y, m, d, h, mi, sec) = (n(0, 4)?, n(5, 7)?, n(8, 10)?, n(11, 13)?, n(14, 16)?, n(17, 19)?);
    if !(1970..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // days since 1970-01-01 in the Gregorian calendar, years counted from March
    let (yy, mm) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    let days = yy * 365 + yy / 4 - yy / 100 + yy / 400 + (mm * 153 + 2) / 5 + d - 1 - 719_468;
    let tail = s.get(19..)?.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let offset = match (tail.as_bytes().first(), tail.get(1..3), tail.get(4..6)) {
        (Some(sign @ (b'+' | b'-')), Some(oh), Some(om)) => {
            let o = oh.parse::<i64>().ok()? * 3600 + om.parse::<i64>().ok()? * 60;
            if *sign == b'+' {
                o
            } else {
                -o
            }
        }
        _ => 0,
    };
    Some(days * 86400 + h * 3600 + mi * 60 + sec - offset)
}

/// Lowercase ASCII slug: non-alphanumerics become `-`, runs collapse, ends trimmed.
pub fn slugify(s: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    out.trim_end_matches('-').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize() {
        assert_eq!(normalize_title("Apex Legends"), "apex legends");
        assert_eq!(normalize_title("APEX Legends\u{2122}"), "apex legends");
        assert_eq!(normalize_title("The Outlast Trials"), "outlast trials");
        assert_eq!(normalize_title("Tom Clancy's Rainbow Six\u{ae} Siege"), "tom clancy s rainbow six siege");
        assert_eq!(normalize_title("Witcher 3: Wild Hunt - Game of the Year Edition"), "witcher 3 wild hunt");
        assert_eq!(normalize_title("Back 4 Blood: Deluxe Edition"), "back 4 blood");
        assert_eq!(normalize_title("Battlefield 2042"), "battlefield 2042");
        assert_eq!(normalize_title("Cyberpunk 2077 & More"), "cyberpunk 2077 and more");
        assert_eq!(normalize_title("Ведьмак 3"), "ведьмак 3");
        assert_eq!(normalize_title("Edition"), "edition");
        assert_eq!(normalize_title("The"), "the");
    }

    #[test]
    fn par_map_keeps_the_order() {
        let v: Vec<usize> = (0..1003).collect();
        assert_eq!(par_map(&v, 8, |x| x * 2), v.iter().map(|x| x * 2).collect::<Vec<_>>());
        assert!(par_map(&[] as &[u8], 4, |x| *x).is_empty());
    }

    #[test]
    fn commands() {
        assert_eq!(
            exe_from_command(r#""C:\Riot Games\Riot Client\RiotClientServices.exe" --app-command="%1""#),
            Some(PathBuf::from(r"C:\Riot Games\Riot Client\RiotClientServices.exe"))
        );
        assert_eq!(
            exe_from_command(r#"C:\Program Files (x86)\Battle.net\Battle.net.exe --uri="%1""#),
            Some(PathBuf::from(r"C:\Program Files (x86)\Battle.net\Battle.net.exe"))
        );
        assert_eq!(exe_from_command(""), None);
        assert_eq!(exe_from_command("notepad"), None);
    }

    #[test]
    fn args_and_paths() {
        assert_eq!(split_args(r#"-a "b c" d"#), vec!["-a", "b c", "d"]);
        assert!(split_args("  ").is_empty());
        if cfg!(windows) {
            assert_eq!(win_path("D:/Games/Other/Apex/"), PathBuf::from(r"D:\Games\Other\Apex"));
        } else {
            assert_eq!(win_path(" \"/games/Apex/\" "), PathBuf::from("/games/Apex"));
            assert_eq!(win_path("/"), PathBuf::from("/"));
        }
        assert_eq!(slugify("Apex  Legends!"), "apex-legends");
    }

    #[test]
    fn text_encodings() {
        let s = "{\"title\":\"Apex Legends\",\"x\":\"Ведьмак\"}";
        let le: Vec<u8> = s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        let be: Vec<u8> = s.encode_utf16().flat_map(|u| u.to_be_bytes()).collect();
        assert_eq!(decode_text(&[&[0xFF, 0xFE][..], &le].concat()), s);
        assert_eq!(decode_text(&[&[0xFE, 0xFF][..], &be].concat()), s);
        assert_eq!(decode_text(&le), s);
        assert_eq!(decode_text(&be), s);
        assert_eq!(decode_text(&[&[0xEF, 0xBB, 0xBF][..], s.as_bytes()].concat()), s);
        assert_eq!(decode_text(s.as_bytes()), s);
        assert_eq!(decode_text(b"ab"), "ab");
    }
}
