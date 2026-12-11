//! Small pure helpers shared by adapters.

use std::path::{Path, PathBuf};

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
    const EDITIONS: [&str; 9] = [
        "edition", "standard", "deluxe", "definitive", "ultimate", "complete", "premium", "goty", "gold",
    ];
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

/// `C:/Riot Games/x` -> `C:\Riot Games\x` (also trims trailing separators and quotes).
pub fn win_path(s: &str) -> PathBuf {
    let t = s.trim().trim_matches('"').replace('/', "\\");
    let t = t.trim_end_matches('\\');
    // keep "C:\" root intact
    if t.len() == 2 && t.ends_with(':') {
        PathBuf::from(format!("{t}\\"))
    } else {
        PathBuf::from(t)
    }
}

/// `%ProgramData%` with a sane fallback.
pub fn program_data() -> PathBuf {
    std::env::var_os("ProgramData").map(PathBuf::from).unwrap_or_else(|| env_dir("ProgramData", "ProgramData"))
}

fn env_dir(name: &str, tail: &str) -> PathBuf {
    std::env::var_os(name).map(PathBuf::from).unwrap_or_else(|| {
        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        PathBuf::from(format!("{drive}\\")).join(tail)
    })
}

/// `%ProgramFiles%` (falls back to `<system drive>\Program Files`).
pub fn program_files() -> PathBuf {
    env_dir("ProgramFiles", "Program Files")
}

/// `%ProgramFiles(x86)%` (falls back to `<system drive>\Program Files (x86)`).
pub fn program_files_x86() -> PathBuf {
    env_dir("ProgramFiles(x86)", "Program Files (x86)")
}

/// `<system drive>\` (where launchers like Riot default to).
pub fn system_drive_root() -> PathBuf {
    PathBuf::from(format!("{}\\", std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into())))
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

/// Read a whole text file tolerating a UTF-8 BOM and invalid bytes.
pub fn read_text(path: &Path) -> std::io::Result<String> {
    let bytes = std::fs::read(path)?;
    let s = String::from_utf8_lossy(&bytes);
    Ok(s.trim_start_matches('\u{feff}').to_string())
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
        assert_eq!(win_path("D:/Games/Other/Apex/"), PathBuf::from(r"D:\Games\Other\Apex"));
        assert_eq!(slugify("Apex  Legends!"), "apex-legends");
    }
}
