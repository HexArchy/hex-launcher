//! Process starts without the "app starting" cursor: `CreateProcessW` with `STARTF_FORCEOFFFEEDBACK` (std's `Command` and
//! `ShellExecute` both turn the busy cursor on for up to 5 s, which flickers over the launch screen). A launcher URI goes
//! straight to its registered handler's command line (`HKCR\<scheme>\shell\open\command`, `%1` replaced by the URI), the
//! same program `ShellExecute` would start; anything unusual about the handler falls back to the shell.

use std::path::Path;

/// Quote one argument the way the MSVC runtime (and `CommandLineToArgvW`) reads it back.
pub fn quote_arg(a: &str) -> String {
    if !a.is_empty() && !a.chars().any(|c| matches!(c, ' ' | '\t' | '\n' | '\x0b' | '"')) {
        return a.to_string();
    }
    let mut out = String::from("\"");
    let mut slashes = 0usize;
    for c in a.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', slashes * 2 + 1));
                out.push('"');
                slashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', slashes));
                out.push(c);
                slashes = 0;
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', slashes * 2));
    out.push('"');
    out
}

/// The handler's command line for `uri`, from its registered `shell\open\command` template. `None` (use the shell) when the
/// template is missing or uses anything but `%1` / `%L` / `%*`, or the URI could break out of its quotes. Never for a web link:
/// the browser the user chose stands in `UserChoice`, which only the shell reads; `HKCR\https` names Edge whatever they chose.
pub fn handler_command(template: &str, uri: &str) -> Option<String> {
    let scheme = uri.split(':').next().unwrap_or_default();
    if ["http", "https", "mailto"].iter().any(|s| scheme.eq_ignore_ascii_case(s)) {
        return None;
    }
    if uri.contains('"') || uri.chars().any(char::is_control) || template.trim().is_empty() {
        return None;
    }
    let mut out = String::new();
    let mut it = template.chars();
    let mut used = false;
    while let Some(c) = it.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('1' | 'l' | 'L') => {
                out.push_str(uri);
                used = true;
            }
            Some('*') => {}
            _ => return None, // environment variables and other verbs: the shell knows them
        }
    }
    used.then_some(out)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Starts `cmdline` (program first, already quoted) without launch feedback; the handles are closed at once. Returns the pid.
pub fn spawn(cmdline: &str, cwd: Option<&Path>) -> std::io::Result<u32> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        CreateProcessW, CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, PROCESS_INFORMATION, STARTF_FORCEOFFFEEDBACK, STARTUPINFOW,
    };
    let mut cmd = wide(cmdline);
    let dir: Option<Vec<u16>> = cwd.map(|d| d.as_os_str().encode_wide().chain(std::iter::once(0)).collect());
    let si = STARTUPINFOW { cb: std::mem::size_of::<STARTUPINFOW>() as u32, dwFlags: STARTF_FORCEOFFFEEDBACK, ..Default::default() };
    let mut pi = PROCESS_INFORMATION { hProcess: std::ptr::null_mut(), hThread: std::ptr::null_mut(), dwProcessId: 0, dwThreadId: 0 };
    // SAFETY: every pointer is to a live, NUL-terminated buffer owned here for the whole call; the returned handles of our
    // own child are closed right away (tracking never uses them).
    let ok = unsafe {
        CreateProcessW(
            std::ptr::null(),
            cmd.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT,
            std::ptr::null(),
            dir.as_ref().map_or(std::ptr::null(), |d| d.as_ptr()),
            &si,
            &mut pi,
        )
    };
    if ok == 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: handles CreateProcessW just returned to us.
    unsafe {
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
    }
    Ok(pi.dwProcessId)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting_round_trips_the_msvc_rules() {
        assert_eq!(quote_arg("plain"), "plain");
        assert_eq!(quote_arg("with space"), "\"with space\"");
        assert_eq!(quote_arg(""), "\"\"");
        assert_eq!(quote_arg(r#"a"b"#), r#""a\"b""#);
        assert_eq!(quote_arg(r"C:\dir with space\"), r#""C:\dir with space\\""#);
    }

    #[test]
    fn handler_templates() {
        let steam = r#""C:\Program Files (x86)\Steam\steam.exe" -- "%1""#;
        assert_eq!(
            handler_command(steam, "steam://rungameid/1282100").as_deref(),
            Some(r#""C:\Program Files (x86)\Steam\steam.exe" -- "steam://rungameid/1282100""#)
        );
        let edge = r#""C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe" "%1""#;
        for web in ["https://www.gog.com/redeem", "HTTP://example.org/"] {
            assert!(handler_command(edge, web).is_none(), "{web}: the shell knows the user's own browser");
        }
        assert!(handler_command(steam, "x:\"injected").is_none());
        assert!(handler_command(r#""%ProgramFiles%\x.exe" "%1""#, "x:y").is_none(), "env vars: the shell expands them");
        assert!(handler_command(r#""C:\x.exe""#, "x:y").is_none(), "no place for the URI");
        assert_eq!(handler_command(r#""C:\x.exe" "%L" %*"#, "x:y").as_deref(), Some(r#""C:\x.exe" "x:y" "#));
    }
}
