//! "Start with the system" on Linux (XDG autostart `.desktop` file) and macOS (a LaunchAgent plist).
//! Both are plain files in the user's home, so the logic is OS-neutral and tested everywhere.
//! The Windows adapter keeps the `HKCU\...\Run` value that hex-app/src/setup.rs writes today.

use crate::caps::Autostart;
use crate::error::Result;
use std::path::{Path, PathBuf};

/// Same flag hex-app passes today (`setup::run_command`).
pub const AUTOSTART_ARG: &str = "--autostart";
/// macOS LaunchAgent label = the Tauri identifier.
pub const MAC_LABEL: &str = "local.hex.launcher";

/// With it System Settings shows the entry under the name and the picture of Hex.
const BUNDLES_KEY: &str = "AssociatedBundleIdentifiers";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flavor {
    XdgDesktop,
    LaunchAgent,
}

/// Where the file goes for a home folder (`config_home` = `$XDG_CONFIG_HOME` when set and absolute).
pub fn file_for(flavor: Flavor, home: &Path, config_home: Option<&Path>) -> PathBuf {
    match flavor {
        Flavor::XdgDesktop => config_home.map(Path::to_path_buf).unwrap_or_else(|| home.join(".config")).join("autostart").join("hex-launcher.desktop"),
        Flavor::LaunchAgent => home.join("Library").join("LaunchAgents").join(format!("{MAC_LABEL}.plist")),
    }
}

/// One argument of a desktop-entry `Exec` key: quoted when needed, with both escape layers of the spec applied.
pub fn desktop_exec_arg(arg: &str) -> String {
    const RESERVED: &[char] = &[' ', '\t', '\n', '"', '\'', '\\', '>', '<', '~', '|', '&', ';', '$', '*', '?', '#', '(', ')', '`'];
    let arg = arg.replace('%', "%%");
    if !arg.contains(RESERVED) && !arg.is_empty() {
        return arg;
    }
    let mut q = String::from("\"");
    for c in arg.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            q.push('\\');
        }
        q.push(c);
    }
    q.push('"');
    // string-value escaping of the key file format comes on top: every backslash doubles
    q.replace('\\', "\\\\")
}

pub fn desktop_file(exe: &Path) -> String {
    let exec = format!("{} {}", desktop_exec_arg(&exe.to_string_lossy()), AUTOSTART_ARG);
    format!(
        "[Desktop Entry]\nType=Application\nName=Hex Launcher\nComment=One calm home screen for the games of all your launchers\nExec={exec}\nIcon=hex-launcher\nTerminal=false\nX-GNOME-Autostart-enabled=true\nX-Hex-Managed=true\n"
    )
}

pub(crate) fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

pub fn launch_agent_plist(exe: &Path) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n  <key>Label</key>\n  <string>{MAC_LABEL}</string>\n  <key>ProgramArguments</key>\n  <array>\n    <string>{}</string>\n    <string>{AUTOSTART_ARG}</string>\n  </array>\n  <key>RunAtLoad</key>\n  <true/>\n  <key>ProcessType</key>\n  <string>Interactive</string>\n  <key>{BUNDLES_KEY}</key>\n  <string>{MAC_LABEL}</string>\n</dict>\n</plist>\n",
        xml_escape(&exe.to_string_lossy())
    )
}

/// File-based autostart. Only a file Hex wrote (has its marker) is ever removed.
pub struct FileAutostart {
    pub flavor: Flavor,
    pub file: PathBuf,
}

impl FileAutostart {
    fn marker(&self) -> &'static str {
        match self.flavor {
            Flavor::XdgDesktop => "X-Hex-Managed=true",
            Flavor::LaunchAgent => MAC_LABEL,
        }
    }
}

/// The program inside a `Run` value / command line written by us: `"C:\Apps\hex-launcher.exe" --autostart` or a bare path.
pub fn exe_in_command(value: &str) -> Option<PathBuf> {
    let v = value.trim();
    let path = if let Some(rest) = v.strip_prefix('"') { rest.split('"').next()? } else { v.split(" --").next()?.trim() };
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// The program of the `Exec=` line of a [`desktop_file`] (undoes [`desktop_exec_arg`]).
pub fn exe_in_desktop_file(text: &str) -> Option<PathBuf> {
    let exec = text.lines().find_map(|l| l.strip_prefix("Exec="))?.trim();
    let unescaped = exec.replace("\\\\", "\\");
    let prog = if let Some(rest) = unescaped.strip_prefix('"') {
        // inside quotes a backslash escapes the next character
        let mut out = String::new();
        let mut it = rest.chars();
        while let Some(c) = it.next() {
            match c {
                '\\' => out.push(it.next()?),
                '"' => break,
                c => out.push(c),
            }
        }
        out
    } else {
        unescaped.split(' ').next()?.to_string()
    };
    let prog = prog.replace("%%", "%");
    (!prog.is_empty()).then(|| PathBuf::from(prog))
}

/// The program of the first `<string>` after `ProgramArguments` in a [`launch_agent_plist`].
pub fn exe_in_plist(text: &str) -> Option<PathBuf> {
    let after = &text[text.find("<key>ProgramArguments</key>")?..];
    let start = after.find("<string>")? + "<string>".len();
    let end = start + after[start..].find("</string>")?;
    let s = after[start..end].replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&");
    (!s.is_empty()).then(|| PathBuf::from(s))
}

impl Autostart for FileAutostart {
    fn is_enabled(&self) -> Result<bool> {
        match std::fs::read_to_string(&self.file) {
            Ok(t) => Ok(t.contains(self.marker()) && !t.lines().any(|l| matches!(l.trim(), "Hidden=true" | "X-GNOME-Autostart-enabled=false"))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e.into()),
        }
    }

    fn stored_exe(&self) -> Result<Option<PathBuf>> {
        match std::fs::read_to_string(&self.file) {
            Ok(t) if t.contains(self.marker()) => Ok(match self.flavor {
                Flavor::XdgDesktop => exe_in_desktop_file(&t),
                Flavor::LaunchAgent => exe_in_plist(&t),
            }),
            Ok(_) => Ok(None),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn outdated(&self) -> bool {
        self.flavor == Flavor::LaunchAgent && std::fs::read_to_string(&self.file).is_ok_and(|t| t.contains(self.marker()) && !t.contains(BUNDLES_KEY))
    }

    fn set_enabled(&self, on: bool, exe: &Path) -> Result<()> {
        if on {
            let text = match self.flavor {
                Flavor::XdgDesktop => desktop_file(exe),
                Flavor::LaunchAgent => launch_agent_plist(exe),
            };
            if let Some(d) = self.file.parent() {
                std::fs::create_dir_all(d)?;
            }
            return Ok(crate::files::replace(&self.file, text.as_bytes())?);
        }
        match std::fs::read_to_string(&self.file) {
            Ok(t) if t.contains(self.marker()) => Ok(std::fs::remove_file(&self.file)?),
            Ok(_) => Ok(()), // the user's own file: leave it
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hexplat-autostart-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn exec_quoting_follows_the_desktop_spec() {
        assert_eq!(desktop_exec_arg("/usr/bin/hex-launcher"), "/usr/bin/hex-launcher");
        assert_eq!(desktop_exec_arg("/opt/Hex Launcher/hex"), "\"/opt/Hex Launcher/hex\"");
        assert_eq!(desktop_exec_arg("/a/$x"), "\"/a/\\\\$x\"");
        assert_eq!(desktop_exec_arg("/a/100%"), "/a/100%%");
        let f = desktop_file(Path::new("/home/u/Apps/Hex Launcher.AppImage"));
        assert!(f.contains("Exec=\"/home/u/Apps/Hex Launcher.AppImage\" --autostart\n"));
    }

    #[test]
    fn the_stored_program_can_be_read_back() {
        for exe in ["/opt/hex/hex-launcher", "/home/u/Apps/Hex Launcher.AppImage", "/home/u/100%/a\"b"] {
            assert_eq!(exe_in_desktop_file(&desktop_file(Path::new(exe))).unwrap(), Path::new(exe), "{exe}");
        }
        let mac = "/Applications/Hex & Co.app/Contents/MacOS/hex-launcher";
        assert_eq!(exe_in_plist(&launch_agent_plist(Path::new(mac))).unwrap(), Path::new(mac));
        assert_eq!(exe_in_command(r#""C:\Apps\h.exe" --autostart"#).unwrap(), Path::new(r"C:\Apps\h.exe"));
        assert_eq!(exe_in_command(r"C:\a\b.exe --autostart").unwrap(), Path::new(r"C:\a\b.exe"));
        assert!(exe_in_desktop_file("[Desktop Entry]\nName=x\n").is_none());
    }

    #[test]
    fn plist_is_escaped_and_runs_at_load() {
        let p = launch_agent_plist(Path::new("/Applications/Hex & Co.app/Contents/MacOS/hex-launcher"));
        assert!(p.contains("<string>/Applications/Hex &amp; Co.app/Contents/MacOS/hex-launcher</string>"));
        assert!(p.contains("<string>--autostart</string>"));
        assert!(p.contains("<key>RunAtLoad</key>\n  <true/>"));
        assert!(p.contains("<key>AssociatedBundleIdentifiers</key>\n  <string>local.hex.launcher</string>\n</dict>"));
    }

    #[test]
    fn an_entry_without_the_name_of_the_app_is_outdated() {
        let d = tmp("outdated");
        let a = FileAutostart { flavor: Flavor::LaunchAgent, file: file_for(Flavor::LaunchAgent, &d, None) };
        assert!(!a.outdated(), "no entry");
        a.set_enabled(true, Path::new("/x")).unwrap();
        assert!(!a.outdated());
        let old = std::fs::read_to_string(&a.file).unwrap().replace("  <key>AssociatedBundleIdentifiers</key>\n  <string>local.hex.launcher</string>\n", "");
        std::fs::write(&a.file, old).unwrap();
        assert!(a.outdated() && a.is_enabled().unwrap());
        assert_eq!(a.stored_exe().unwrap().unwrap(), Path::new("/x"));
        std::fs::write(&a.file, "<plist>somebody else's</plist>").unwrap();
        assert!(!a.outdated());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn file_locations() {
        let h = Path::new("/home/u");
        assert_eq!(file_for(Flavor::XdgDesktop, h, None), Path::new("/home/u/.config/autostart/hex-launcher.desktop"));
        assert_eq!(file_for(Flavor::XdgDesktop, h, Some(Path::new("/cfg"))), Path::new("/cfg/autostart/hex-launcher.desktop"));
        assert_eq!(file_for(Flavor::LaunchAgent, Path::new("/Users/u"), None), Path::new("/Users/u/Library/LaunchAgents/local.hex.launcher.plist"));
    }

    #[test]
    fn enable_disable_roundtrip_and_foreign_files_survive() {
        for flavor in [Flavor::XdgDesktop, Flavor::LaunchAgent] {
            let d = tmp(&format!("{flavor:?}"));
            let a = FileAutostart { flavor, file: file_for(flavor, &d, None) };
            assert!(!a.is_enabled().unwrap());
            a.set_enabled(true, Path::new("/opt/hex/hex-launcher")).unwrap();
            assert!(a.is_enabled().unwrap());
            a.set_enabled(false, Path::new("/opt/hex/hex-launcher")).unwrap();
            assert!(!a.is_enabled().unwrap());
            assert!(!a.file.exists());
            std::fs::write(&a.file, "[Desktop Entry]\nExec=something-else\n").unwrap();
            a.set_enabled(false, Path::new("/x")).unwrap();
            assert!(a.file.exists(), "a file Hex did not write is never deleted");
            let _ = std::fs::remove_dir_all(&d);
        }
    }

    #[test]
    fn hidden_entry_counts_as_off() {
        let d = tmp("hidden");
        let a = FileAutostart { flavor: Flavor::XdgDesktop, file: d.join("x.desktop") };
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(&a.file, desktop_file(Path::new("/x")) + "Hidden=true\n").unwrap();
        assert!(!a.is_enabled().unwrap());
        let _ = std::fs::remove_dir_all(&d);
    }
}
