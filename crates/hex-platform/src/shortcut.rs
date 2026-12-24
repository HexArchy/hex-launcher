//! A shortcut on the desktop that starts one game through Hex: a `.lnk`, a `.desktop` file, or a small `.app`.
//! What it runs is always Hex itself with one argument. The caller has checked that argument; a name can hold anything.

use crate::caps::Support;
use crate::error::{PlatformError, Result};
use std::path::{Path, PathBuf};

pub struct Shortcut<'a> {
    /// The game's title, as shown.
    pub name: &'a str,
    /// Hex.
    pub exe: &'a Path,
    /// `--play=steam:570`: no spaces, quotes or other characters a shell would read.
    pub arg: &'a str,
    /// A square PNG.
    pub icon: &'a [u8],
    /// Where the picture stays when the shortcut only points to it.
    pub icons: &'a Path,
}

pub trait Shortcuts: Send + Sync {
    fn support(&self) -> Support;
    /// Puts the shortcut into `desktop`. One for the same game is written again, a file of anybody else is never touched.
    fn place(&self, desktop: &Path, s: &Shortcut) -> Result<PathBuf>;
}

impl Shortcuts for crate::unsupported::Unsupported {
    fn support(&self) -> Support {
        Support::Unsupported(self.0)
    }
    fn place(&self, _: &Path, _: &Shortcut) -> Result<PathBuf> {
        Err(PlatformError::unsupported(crate::Capability::Shortcuts, self.0))
    }
}

const LONGEST: usize = 80;

/// A title as a file name every system takes.
pub fn file_name(title: &str) -> String {
    let clean: String = title.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { ' ' } else { c }).collect();
    let words = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = words.chars().take(LONGEST).collect();
    let name = short.trim_matches(|c| c == '.' || c == ' ').to_string();
    if name.is_empty() {
        "Game".into()
    } else if crate::files::safe_name(crate::Os::Windows, &name) {
        name
    } else {
        format!("Game {name}")
    }
}

/// `Hades.lnk`; when that belongs to somebody else `Hades (Hex).lnk` and so on. `ours`: the file there is a shortcut to the same game.
fn free_place(dir: &Path, name: &str, ending: &str, ours: &dyn Fn(&Path) -> bool) -> Result<PathBuf> {
    let names = [name.to_string(), format!("{name} (Hex)")].into_iter().chain((2..20).map(|n| format!("{name} (Hex {n})")));
    names
        .map(|n| dir.join(format!("{n}.{ending}")))
        .find(|p| std::fs::symlink_metadata(p).is_err() || ours(p))
        .ok_or_else(|| PlatformError::Invalid("too many files of this name".into()))
}

fn checked(desktop: &Path, s: &Shortcut) -> Result<()> {
    let plain = s.arg.starts_with("--") && s.arg.chars().all(|c| c.is_ascii_alphanumeric() || "-=:._!+{}".contains(c));
    if !plain || !s.exe.is_absolute() {
        return Err(PlatformError::Invalid("shortcut".into()));
    }
    if !desktop.is_dir() {
        return Err(PlatformError::NotFound("desktop folder".into()));
    }
    Ok(())
}

/// A stable file name for the picture of one game.
fn icon_file(s: &Shortcut, ending: &str) -> PathBuf {
    let h = s.arg.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    s.icons.join(format!("{h:016x}.{ending}"))
}

fn png_size(png: &[u8]) -> Option<(u32, u32)> {
    let n = |i: usize| Some(u32::from_be_bytes(png.get(i..i + 4)?.try_into().ok()?));
    png.starts_with(b"\x89PNG\r\n\x1a\n").then_some(())?;
    Some((n(16)?, n(20)?))
}

// ---- Windows -------------------------------------------------------------------------------------------------------------------------

/// An `.ico` with one PNG in it, which Windows reads since Vista. At most 256 x 256.
pub fn ico(png: &[u8]) -> Option<Vec<u8>> {
    let (w, h) = png_size(png).filter(|(w, h)| (1..=256).contains(w) && (1..=256).contains(h))?;
    let mut out = vec![0, 0, 1, 0, 1, 0, w as u8, h as u8, 0, 0, 1, 0, 32, 0]; // 256 is written as 0
    out.extend((png.len() as u32).to_le_bytes());
    out.extend(22u32.to_le_bytes());
    out.extend(png);
    Some(out)
}

/// What [`Shortcuts::place`] of Windows needs before the shell writes the link: the link's place and its picture.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn lnk_parts(desktop: &Path, s: &Shortcut) -> Result<(PathBuf, PathBuf)> {
    checked(desktop, s)?;
    let ours = |p: &Path| std::fs::read(p).ok().and_then(|b| crate::lnk::parse_lnk(&b)).is_some_and(|l| l.arguments.as_deref() == Some(s.arg));
    let place = free_place(desktop, &file_name(s.name), "lnk", &ours)?;
    let icon = icon_file(s, "ico");
    std::fs::create_dir_all(s.icons)?;
    std::fs::write(&icon, ico(s.icon).ok_or_else(|| PlatformError::Invalid("icon".into()))?)?;
    Ok((place, icon))
}

// ---- Linux ---------------------------------------------------------------------------------------------------------------------------

const GAME_KEY: &str = "X-Hex-Start=";

/// A string value of a desktop entry.
fn entry_text(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect::<String>().replace('\\', "\\\\")
}

pub fn desktop_entry(s: &Shortcut, icon: &Path) -> String {
    let arg = crate::autostart::desktop_exec_arg;
    format!(
        "[Desktop Entry]\nType=Application\nName={}\nExec={} {}\nIcon={}\nTerminal=false\nCategories=Game;\n{GAME_KEY}{}\n",
        entry_text(s.name),
        arg(&s.exe.to_string_lossy()),
        arg(s.arg),
        entry_text(&icon.to_string_lossy()),
        s.arg
    )
}

/// `.desktop` files (KDE, Xfce, Cinnamon, SteamOS in Desktop Mode).
pub struct DesktopFiles;

impl Shortcuts for DesktopFiles {
    fn support(&self) -> Support {
        if crate::host::game_mode() {
            Support::Unsupported(crate::Reason::NotOnThisOs)
        } else {
            Support::Partial("GNOME shows files on the desktop only with an extension")
        }
    }

    fn place(&self, desktop: &Path, s: &Shortcut) -> Result<PathBuf> {
        checked(desktop, s)?;
        let line = format!("{GAME_KEY}{}", s.arg);
        let ours = |p: &Path| std::fs::read_to_string(p).is_ok_and(|t| t.lines().any(|l| l == line));
        let place = free_place(desktop, &file_name(s.name), "desktop", &ours)?;
        let icon = icon_file(s, "png");
        std::fs::create_dir_all(s.icons)?;
        std::fs::write(&icon, s.icon)?;
        std::fs::write(&place, desktop_entry(s, &icon))?;
        executable(&place)?;
        #[cfg(target_os = "linux")]
        if let Some(gio) = crate::linux::which("gio") {
            // GNOME's "Allow Launching": the user has just asked for this file
            let _ = std::process::Command::new(gio).arg("set").arg(&place).args(["metadata::trusted", "true"]).status();
        }
        Ok(place)
    }
}

#[cfg(unix)]
fn executable(p: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    Ok(std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755))?)
}
#[cfg(not(unix))]
fn executable(_: &Path) -> Result<()> {
    Ok(())
}

// ---- macOS ---------------------------------------------------------------------------------------------------------------------------

/// An `.icns` with one PNG in it (`ic08`: 256 x 256).
pub fn icns(png: &[u8]) -> Option<Vec<u8>> {
    png_size(png).filter(|s| *s == (256, 256))?;
    let mut out = b"icns".to_vec();
    out.extend((16 + png.len() as u32).to_be_bytes());
    out.extend(b"ic08");
    out.extend((8 + png.len() as u32).to_be_bytes());
    out.extend(png);
    Some(out)
}

fn sh_quoted(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// `/Applications/Hex Launcher.app` for the program inside it.
fn bundle_of(exe: &Path) -> Option<&Path> {
    exe.ancestors().find(|a| a.extension().is_some_and(|e| e.eq_ignore_ascii_case("app")))
}

/// Launch Services starts Hex, so the Dock shows Hex and not this file. `-n`: a Hex that runs is told by the second one, as everywhere.
pub fn start_script(s: &Shortcut) -> String {
    let run = match bundle_of(s.exe) {
        Some(b) => format!("/usr/bin/open -n -a {} --args", sh_quoted(&b.to_string_lossy())),
        None => sh_quoted(&s.exe.to_string_lossy()),
    };
    format!("#!/bin/sh\n# {GAME_KEY}{}\nexec {run} {}\n", s.arg, sh_quoted(s.arg))
}

pub fn bundle_plist(s: &Shortcut) -> String {
    let x = crate::autostart::xml_escape;
    let name = x(&s.name.chars().filter(|c| !c.is_control()).collect::<String>());
    let id: String = s.arg.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let pair = |k: &str, v: &str| format!("  <key>{k}</key>\n  <string>{v}</string>\n");
    let pairs = [
        ("CFBundleName", name.as_str()),
        ("CFBundleDisplayName", name.as_str()),
        ("CFBundleIdentifier", &format!("local.hex.launcher.start{id}")),
        ("CFBundleExecutable", "start"),
        ("CFBundleIconFile", "icon"),
        ("CFBundlePackageType", "APPL"),
        ("CFBundleShortVersionString", "1.0"),
    ];
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n{}  <key>LSUIElement</key>\n  <true/>\n</dict>\n</plist>\n",
        pairs.iter().map(|(k, v)| pair(k, v)).collect::<String>()
    )
}

/// A small `.app` that opens Hex.
pub struct AppBundles;

impl Shortcuts for AppBundles {
    fn support(&self) -> Support {
        Support::Full
    }

    fn place(&self, desktop: &Path, s: &Shortcut) -> Result<PathBuf> {
        checked(desktop, s)?;
        let line = format!("# {GAME_KEY}{}", s.arg);
        let ours = |p: &Path| std::fs::read_to_string(p.join("Contents/MacOS/start")).is_ok_and(|t| t.lines().any(|l| l == line));
        let place = free_place(desktop, &file_name(s.name), "app", &ours)?;
        let icon = icns(s.icon).ok_or_else(|| PlatformError::Invalid("icon".into()))?;
        let inside = place.join("Contents");
        std::fs::create_dir_all(inside.join("MacOS"))?;
        std::fs::create_dir_all(inside.join("Resources"))?;
        std::fs::write(inside.join("Resources/icon.icns"), icon)?;
        std::fs::write(inside.join("Info.plist"), bundle_plist(s))?;
        let start = inside.join("MacOS/start");
        std::fs::write(&start, start_script(s))?;
        executable(&start)?;
        Ok(place)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(side: u32) -> Vec<u8> {
        let mut p = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        p.extend(side.to_be_bytes());
        p.extend(side.to_be_bytes());
        p.extend([8, 6, 0, 0, 0]);
        p
    }
    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-test-cut-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("desk")).unwrap();
        d
    }
    const HEX: &str =
        if cfg!(windows) { r"C:\Program Files\Hex Launcher\hex-launcher.exe" } else { "/Applications/Hex Launcher.app/Contents/MacOS/hex-launcher" };

    #[test]
    fn a_title_becomes_a_file_name() {
        for (title, name) in [
            ("Halo: Reach", "Halo Reach"),
            ("../../etc/passwd", "etc passwd"),
            ("What?\n", "What"),
            ("Ведьмак 3", "Ведьмак 3"),
            ("...", "Game"),
            ("CON", "Game CON"),
        ] {
            assert_eq!(file_name(title), name);
        }
        assert_eq!(file_name(&"x".repeat(300)).len(), LONGEST);
    }

    #[test]
    fn pictures_in_their_containers() {
        let p = png(256);
        let i = ico(&p).unwrap();
        assert_eq!((&i[..8], &i[22..]), (&[0u8, 0, 1, 0, 1, 0, 0, 0][..], &p[..]));
        let n = icns(&p).unwrap();
        assert_eq!((n.len() as u32).to_be_bytes(), n[4..8]);
        assert!(ico(&png(300)).is_none() && ico(b"GIF").is_none() && icns(&png(128)).is_none());
    }

    /// Both file formats on every system; files of others stay as they are.
    #[test]
    fn a_shortcut_is_renewed_and_nobody_elses_is_touched() {
        let d = tmp("place");
        let (desk, icons, icon) = (d.join("desk"), d.join("icons"), png(256));
        let cut = |arg| Shortcut { name: "Hades", exe: Path::new(HEX), arg, icon: &icon, icons: &icons };
        let kinds: [(&dyn Shortcuts, &str); 2] = [(&DesktopFiles, "desktop"), (&AppBundles, "app")];
        for (kind, ending) in kinds {
            let first = kind.place(&desk, &cut("--play=steam:1")).unwrap();
            assert_eq!(first, desk.join(format!("Hades.{ending}")));
            assert_eq!(kind.place(&desk, &cut("--play=steam:1")).unwrap(), first, "the same game again");
            assert_eq!(kind.place(&desk, &cut("--play=epic:h")).unwrap(), desk.join(format!("Hades (Hex).{ending}")), "another game of that name");
            for bad in ["--play=a b", "play=1", "--play=$(x)", "--play='x'"] {
                assert!(kind.place(&desk, &cut(bad)).is_err(), "{bad}");
            }
            assert!(kind.place(&d.join("none"), &cut("--play=steam:1")).is_err());
        }
        std::fs::write(desk.join("Doom.desktop"), "[Desktop Entry]\nName=mine\n").unwrap();
        let p = DesktopFiles.place(&desk, &Shortcut { name: "Doom", ..cut("--play=steam:2") }).unwrap();
        assert_eq!(p.file_name().unwrap(), "Doom (Hex).desktop");
        assert!(std::fs::read_to_string(desk.join("Doom.desktop")).unwrap().contains("mine"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn what_the_files_say() {
        let icon = png(256);
        let s = Shortcut {
            name: "Tom & Jerry\nExec=rm \\",
            exe: Path::new("/opt/it's/Hex Launcher.app/Contents/MacOS/hex-launcher"),
            arg: "--play=steam:1",
            icon: &icon,
            icons: Path::new("/i"),
        };
        let e = desktop_entry(&s, Path::new("/i/a.png"));
        assert_eq!(e.lines().filter(|l| l.starts_with("Exec=")).count(), 1);
        assert!(e.contains("Name=Tom & JerryExec=rm \\\\\n") && e.contains("hex-launcher\" --play=steam:1\n"), "{e}");
        assert!(start_script(&s).ends_with("exec /usr/bin/open -n -a '/opt/it'\\''s/Hex Launcher.app' --args '--play=steam:1'\n"), "{}", start_script(&s));
        let p: plist::Dictionary = plist::from_bytes(bundle_plist(&s).as_bytes()).unwrap();
        assert_eq!(p["CFBundleName"].as_string(), Some("Tom & JerryExec=rm \\"));
        assert_eq!(p["LSUIElement"].as_boolean(), Some(true));
    }

    /// Written by the shell, read back by our own reader.
    #[cfg(windows)]
    #[test]
    fn a_link_of_windows() {
        let d = tmp("lnk");
        let (desk, icons, icon) = (d.join("desk"), d.join("icons"), png(256));
        let p = crate::Platform::native();
        let cut = |arg| Shortcut { name: "Ведьмак: 3", exe: Path::new(HEX), arg, icon: &icon, icons: &icons };
        let a = p.shortcuts().place(&desk, &cut("--play=steam:1")).unwrap();
        assert_eq!(a, desk.join("Ведьмак 3.lnk"));
        let l = crate::lnk::parse_lnk(&std::fs::read(&a).unwrap()).unwrap();
        assert_eq!(l.arguments.as_deref(), Some("--play=steam:1"));
        assert_eq!(p.shortcuts().place(&desk, &cut("--play=steam:1")).unwrap(), a);
        assert_ne!(p.shortcuts().place(&desk, &cut("--play=steam:2")).unwrap(), a);
        assert_eq!(std::fs::read_dir(&icons).unwrap().count(), 2);
        let _ = std::fs::remove_dir_all(&d);
    }
}
