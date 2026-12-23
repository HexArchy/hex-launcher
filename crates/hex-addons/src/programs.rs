//! Programs an addon may start with `launch.exe`: a path to a program inside a folder the user picked for that addon, never one of the
//! system's own and never something that runs what it is told. The rules look at the shape of the path (`C:\...` or `/...`), so they are
//! the same code and the same tests on every system; the app then looks at the real file (links resolved, may it run at all).

/// Shells, script hosts and other things that run what they are told, wherever they sit. Names without `.exe` / `.app`, lower case.
pub const BLOCKED: [&str; 58] = [
    "cmd",
    "powershell",
    "powershell_ise",
    "pwsh",
    "wscript",
    "cscript",
    "mshta",
    "rundll32",
    "regsvr32",
    "msiexec",
    "bash",
    "wsl",
    "wslhost",
    "conhost",
    // Linux and macOS
    "sh",
    "dash",
    "zsh",
    "fish",
    "ksh",
    "csh",
    "tcsh",
    "busybox",
    "env",
    "sudo",
    "su",
    "doas",
    "pkexec",
    "nohup",
    "setsid",
    "xargs",
    "xdg-open",
    "gio",
    "open",
    "osascript",
    "launchctl",
    "systemctl",
    "systemd-run",
    "python",
    "python2",
    "python3",
    "perl",
    "ruby",
    "node",
    "php",
    "lua",
    "awk",
    "terminal",
    "iterm",
    "iterm2",
    "script editor",
    "automator",
    "shortcuts",
    "xterm",
    "konsole",
    "gnome-terminal",
    "ptyxis",
    "kitty",
    "alacritty",
];

/// `C:\Games\x`: a Windows path. Everything else is judged as a Unix path.
fn is_drive(p: &str) -> bool {
    p.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) && p[1..].starts_with(":\\")
}

fn sep(p: &str) -> char {
    if is_drive(p) {
        '\\'
    } else {
        '/'
    }
}

/// The path without separators at its end.
pub fn trimmed(p: &str) -> &str {
    p.trim_end_matches(sep(p))
}

/// Folders that belong to the system: nothing in them is started for an addon, and the user cannot pick them.
pub fn forbidden_dir(p: &str) -> bool {
    let l = p.to_ascii_lowercase();
    if is_drive(p) {
        let rest = l.get(2..).unwrap_or("");
        return rest.starts_with("\\windows\\")
            || rest == "\\windows"
            || ["\\system32", "\\syswow64", "\\windowsapps", "\\sysnative"].iter().any(|d| rest.contains(&format!("{d}\\")) || rest.ends_with(d));
    }
    let mut parts = l.split('/').skip(1);
    match (parts.next().unwrap_or(""), parts.next().unwrap_or("")) {
        // a picked SD card or second disk, and the home folders of systems whose /home is a link
        ("run", "media") | ("var", "home") => false,
        ("applications", "utilities") => true,
        (top, _) => {
            top.starts_with("lib")
                || ["bin", "sbin", "usr", "etc", "dev", "proc", "sys", "boot", "root", "run", "var", "tmp", "nix", "snap", "system", "private", "cores"]
                    .contains(&top)
        }
    }
}

/// An absolute path with nothing clever in it, outside the system's folders.
fn plain(p: &str) -> bool {
    let odd = |c: char| c.is_control() || c == '"' || crate::content::is_invisible(c);
    if forbidden_dir(p) || p.chars().any(odd) {
        return false;
    }
    if is_drive(p) {
        return !p[2..].contains(':') && !p.contains("..") && !p.contains("\\\\") && !p.chars().any(|c| matches!(c, '<' | '>' | '|' | '*' | '?' | '%' | '/'));
    }
    p.starts_with('/') && !p.contains('\\') && trimmed(p).split('/').skip(1).all(|s| !s.is_empty() && s != "." && s != "..")
}

/// A folder the user may pick for an addon's programs: not a whole disk, not a whole home folder on Linux and macOS, not a system place.
pub fn valid_root(p: &str) -> bool {
    if p.len() > 240 || !plain(p) {
        return false;
    }
    if is_drive(p) {
        return p.len() >= 4 && !trimmed(p).ends_with(':');
    }
    let parts: Vec<String> = trimmed(p).split('/').skip(1).map(str::to_ascii_lowercase).collect();
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    match parts.as_slice() {
        ["applications" | "opt"] => true,
        [] | [_] | ["home" | "users" | "volumes" | "mnt" | "media", _] | ["var", "home", _] | ["run", "media", _] => false,
        _ => true,
    }
}

/// The program's file name without `.exe` / `.app`, lower case.
fn name_of(p: &str) -> String {
    let f = trimmed(p).rsplit(sep(p)).next().unwrap_or(p).to_ascii_lowercase();
    f.strip_suffix(".exe").or_else(|| f.strip_suffix(".app")).unwrap_or(&f).to_string()
}

/// `C:\Games\x\game.exe`, `/home/me/Games/x/game`, `/Applications/Game.app`: a plain path to a program that is neither the system's nor
/// one that runs commands.
pub fn valid_program(p: &str) -> bool {
    let shape = if is_drive(p) { p.len() >= 8 && p.len() <= 260 && p.to_ascii_lowercase().ends_with(".exe") } else { p.len() <= 1024 && !p.ends_with('/') };
    let name = name_of(p);
    // python3.12, lua5.4
    let base = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    let in_app = !is_drive(p) && p.to_ascii_lowercase().split('/').any(|s| s.strip_suffix(".app").is_some_and(|n| BLOCKED.contains(&n)));
    shape && plain(p) && !in_app && !BLOCKED.contains(&name.as_str()) && (is_drive(p) || !BLOCKED.contains(&base))
}

/// Is `exe` inside `root` (a folder the user picked)? Whole parts of the path only; capitals do not matter on Windows.
pub fn within(exe: &str, root: &str) -> bool {
    let root = trimmed(root);
    if root.is_empty() || is_drive(exe) != is_drive(root) {
        return false;
    }
    let (e, r) = if is_drive(exe) { (exe.to_ascii_lowercase(), root.to_ascii_lowercase()) } else { (exe.to_string(), root.to_string()) };
    e.strip_prefix(&r).is_some_and(|rest| rest.len() > 1 && rest.starts_with(sep(exe)))
}

/// The same folder or program?
pub fn same(a: &str, b: &str) -> bool {
    let (a, b) = (trimmed(a), trimmed(b));
    a == b || (is_drive(a) && a.eq_ignore_ascii_case(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_programs() {
        for ok in ["C:\\Games\\Foo\\foo.exe", "C:\\Games\\Windows Tycoon\\game.exe", "D:\\Games\\cmdr\\cmdr.exe"] {
            assert!(valid_program(ok), "{ok}");
        }
        for bad in [
            "foo.exe",
            "C:\\Games\\..\\foo.exe",
            "C:\\Games\\foo.bat",
            "\\\\server\\share\\a.exe",
            "C:\\a\\b.exe\" /c calc",
            "C:/Games/foo.exe",
            "C:\\%TEMP%\\a.exe",
            "C:\\a:b\\c.exe",
            "C:\\a|b\\c.exe",
            "C:\\Windows\\System32\\calc.exe",
            "C:\\Windows\\notepad.exe",
            "C:\\WINDOWS\\SysWOW64\\x.exe",
            "D:\\Games\\System32\\x.exe",
            "C:\\Program Files\\WindowsApps\\a\\b.exe",
            "C:\\Games\\cmd.exe",
            "C:\\Games\\PowerShell.exe",
            "C:\\Games\\msiexec.exe",
            "C:\\Games\\CMD.EXE",
            "C:\\Games\\\u{202e}exe.gpj.exe",
            "",
        ] {
            assert!(!valid_program(bad), "{bad}");
        }
    }

    #[test]
    fn unix_programs() {
        for ok in [
            "/home/me/Games/x/game.x86_64",
            "/home/me/Games/x/start.sh",
            "/opt/game/run",
            "/run/media/me/card/Games/x",
            "/Applications/Game.app",
            "/Applications/Game.app/Contents/MacOS/Game",
            "/Users/me/Games/My Game.app",
            "/var/home/me/Games/x/game",
        ] {
            assert!(valid_program(ok), "{ok}");
        }
        for bad in [
            "game",
            "./game",
            "~/game",
            "/usr/bin/env",
            "/bin/rm",
            "/tmp/x",
            "/etc/x",
            "/proc/self/exe",
            "/usr/lib/x/y",
            "/lib64/ld-linux.so",
            "/System/Applications/Mail.app",
            "/Library/x",
            "/private/tmp/x",
            "/Applications/Utilities/Terminal.app",
            "/Applications/iTerm.app",
            "/Applications/iTerm.app/Contents/MacOS/iTerm2",
            "/home/me/Games/../../../bin/rm",
            "/home/me/./x",
            "/home//me/x",
            "/home/me/Games/",
            "/home/me/Games/bash",
            "/home/me/Games/python3.12",
            "/home/me/Games/a\nb",
            "/home/me/Games/a\"b",
        ] {
            assert!(!valid_program(bad), "{bad}");
        }
    }

    #[test]
    fn folders() {
        for ok in
            ["D:\\Games", "C:\\Users\\me\\Games\\", "/home/me/Games", "/home/me/Games/", "/Applications", "/opt", "/Volumes/Disk/Games", "/mnt/disk/games"]
        {
            assert!(valid_root(ok), "{ok}");
        }
        for bad in [
            "C:\\",
            "C:",
            "C:\\Windows",
            "C:\\Windows\\Temp",
            "C:\\x\\System32",
            "D:\\a\\..\\b",
            "\\\\srv\\share",
            "Games",
            "C:/Games",
            "/",
            "",
            "/home",
            "/home/me",
            "/Users/me/",
            "/var/home/me",
            "/Volumes/Disk",
            "/usr",
            "/usr/local/bin",
            "/tmp/x",
            "/games",
        ] {
            assert!(!valid_root(bad), "{bad}");
        }
    }

    #[test]
    fn inside_means_whole_parts() {
        assert!(within("C:\\Games\\Foo\\foo.exe", "C:\\Games"));
        assert!(within("c:\\games\\foo\\foo.exe", "C:\\Games\\"));
        assert!(!within("C:\\GamesEvil\\foo.exe", "C:\\Games"));
        assert!(!within("C:\\Games", "C:\\Games"));
        assert!(!within("D:\\Games\\foo.exe", "C:\\Games"));
        assert!(!within("C:\\a.exe", ""));
        assert!(within("/home/me/Games/x/run", "/home/me/Games/"));
        assert!(!within("/home/me/games/x", "/home/me/Games"), "capitals matter on Linux");
        assert!(!within("/home/me/GamesEvil/x", "/home/me/Games"));
        assert!(!within("/home/me/Games/x", "C:\\Games"));
        assert!(same("C:\\Games\\", "c:\\games") && same("/a/b/", "/a/b") && !same("/a/B", "/a/b"));
    }
}
