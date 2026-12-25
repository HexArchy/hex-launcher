//! What the command line asks for. Everything that starts with a slash belongs to the NSIS installer inside: scripts, winget and
//! administrators get exactly its behaviour and its exit code, without a window of ours.

use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub enum Mode {
    Show,
    /// Shows everything, does nothing. `sounds`: a folder with other files to listen to.
    Preview {
        sounds: Option<PathBuf>,
    },
    /// The picture of an update, started by the NSIS installer (installer/hooks.nsh).
    Update(Update),
    /// Stands by for that picture, without a window (crate::follow::Keep).
    Keep(Update),
    /// Is the installer inside whole? Unpacks it, compares, removes it and starts nothing (release workflow).
    Check,
    /// Hand the rest of the command line to the NSIS installer.
    Pass,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Update {
    pub dir: PathBuf,
    /// Size of the installed files in KB, as the installer knows it.
    pub kb: u64,
    pub version: String,
    /// Marks the values in the registry that belong to this run.
    pub token: String,
    /// Hex starts again when the installer is done.
    pub restart: bool,
    /// Where Hex's own window was: x, y, width, height in pixels.
    pub at: Option<[i32; 4]>,
    /// The file in which Hex wrote that when it closed.
    pub at_file: Option<PathBuf>,
    /// The installer's own window, invisible meanwhile.
    pub parent: isize,
}

impl Update {
    /// Where the picture belongs: what Hex wrote last, just before it closed.
    pub fn place(&self) -> Option<[i32; 4]> {
        use std::io::Read;
        let read = |p: &PathBuf| {
            let mut s = String::new();
            std::fs::File::open(p).ok()?.take(64).read_to_string(&mut s).ok()?;
            rect(&s)
        };
        self.at.or_else(|| self.at_file.as_ref().and_then(read))
    }
}

pub fn parse(args: &[String]) -> Mode {
    let value = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let keep = args.iter().any(|a| a == "--update-keep");
    if keep || args.iter().any(|a| a == "--update-view") {
        let u = Update {
            dir: value("--dir").unwrap_or_default().into(),
            kb: value("--kb").and_then(|v| v.parse().ok()).unwrap_or(0),
            version: value("--version").unwrap_or_default(),
            token: value("--token").unwrap_or_default(),
            restart: args.iter().any(|a| a == "--restart"),
            at: value("--at").and_then(|v| rect(&v)),
            at_file: value("--at").and_then(|v| place_file(&v)),
            parent: value("--parent").and_then(|v| v.parse().ok()).unwrap_or(0),
        };
        return if keep { Mode::Keep(u) } else { Mode::Update(u) };
    }
    if args.iter().any(|a| a == "--preview") {
        return Mode::Preview { sounds: value("--sounds").map(PathBuf::from) };
    }
    if args.iter().any(|a| a == "--check") {
        return Mode::Check;
    }
    if args.iter().any(|a| a.starts_with('/')) {
        return Mode::Pass;
    }
    Mode::Show
}

/// `@C:\Users\A%20B\.hex-launcher\update.at` (src/updater.rs of Hex). Only a file of that name on a drive of this computer is opened.
fn place_file(s: &str) -> Option<PathBuf> {
    let p = PathBuf::from(decode(s.strip_prefix('@')?)?);
    let drive = p.to_str()?.as_bytes().get(..3).is_some_and(|b| b[0].is_ascii_alphabetic() && b[1..] == *b":\\");
    (drive && p.to_str()?.ends_with("\\update.at")).then_some(p)
}

fn decode(s: &str) -> Option<String> {
    let mut out = Vec::new();
    let mut b = s.bytes();
    while let Some(c) = b.next() {
        out.push(if c == b'%' { u8::from_str_radix(std::str::from_utf8(&[b.next()?, b.next()?]).ok()?, 16).ok()? } else { c });
    }
    String::from_utf8(out).ok()
}

fn rect(s: &str) -> Option<[i32; 4]> {
    let v: Vec<i32> = s.split(',').map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
    let r: [i32; 4] = v.try_into().ok()?;
    (r[2] >= 480 && r[3] >= 270 && r[2] <= 20_000 && r[3] <= 20_000).then_some(r)
}

/// The command line after the program's own name, untouched: `/D=` is read by NSIS to the end of the line, without quotes.
pub fn tail(line: &str) -> &str {
    let line = line.trim_start();
    let rest =
        if let Some(q) = line.strip_prefix('"') { q.split_once('"').map_or("", |(_, r)| r) } else { line.split_once([' ', '\t']).map_or("", |(_, r)| r) };
    rest.trim_start()
}

/// Arguments for the installer inside.
pub fn order(o: &crate::host::Order, token: &str) -> String {
    let mut s = format!("/S /HEXUI={token}");
    if !o.desktop {
        s.push_str(" /HEXNODESKTOP");
    }
    if let Some(d) = &o.dir {
        // last and without quotes: NSIS reads it that way
        s.push_str(&format!(" /D={}", d.display()));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| (*x).to_string()).collect()
    }

    #[test]
    fn switches_of_the_installer_pass_through() {
        for a in [&["/S"][..], &["/P", "/UPDATE", "/R", "/ARGS", "--autostart"], &["/S", "/D=D:\\My", "Games\\Hex"], &["/s"], &["/NS"]] {
            assert_eq!(parse(&v(a)), Mode::Pass, "{a:?}");
        }
        assert_eq!(parse(&[]), Mode::Show);
        assert_eq!(parse(&v(&["--preview"])), Mode::Preview { sounds: None });
        assert_eq!(parse(&v(&["--preview", "--sounds", "D:\\s"])), Mode::Preview { sounds: Some("D:\\s".into()) });
    }

    #[test]
    fn the_tail_is_kept_as_it_was_typed() {
        assert_eq!(tail(r#""C:\Down loads\Setup.exe"  /S /D=D:\My Games\Hex"#), r"/S /D=D:\My Games\Hex");
        assert_eq!(tail(r"setup.exe /S"), "/S");
        assert_eq!(tail(r#""C:\a b.exe""#), "");
        assert_eq!(tail("setup"), "");
    }

    #[test]
    fn the_picture_of_an_update_reads_its_values() {
        let m = parse(&v(&[
            "--update-view",
            "--dir",
            r"C:\Program Files\Hex Launcher",
            "--kb",
            "24000",
            "--version",
            "0.5.1",
            "--token",
            "77",
            "--restart",
            "--at",
            "-1920,0,1920,1080",
        ]));
        let Mode::Update(u) = m else { panic!() };
        assert_eq!((u.kb, u.version.as_str(), u.token.as_str(), u.restart, u.at), (24000, "0.5.1", "77", true, Some([-1920, 0, 1920, 1080])));
        let Mode::Keep(k) = parse(&v(&["--update-keep", "--token", "u77", "--parent", "4242"])) else { panic!() };
        assert_eq!((k.token.as_str(), k.parent), ("u77", 4242));
        // nonsense is ignored, not obeyed
        assert_eq!(rect("0,0,10,10"), None);
        assert_eq!(rect("a,b"), None);
    }

    #[test]
    fn the_place_is_read_when_the_picture_opens() {
        let d = std::env::temp_dir().join(format!("hex place {}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("update.at");
        let arg = format!("@{}", f.display()).replace(' ', "%20");
        let Mode::Update(u) = parse(&v(&["--update-view", "--parent", "1234", "--at", &arg])) else { panic!() };
        assert_eq!((u.at, u.parent), (None, 1234));
        if cfg!(windows) {
            assert_eq!(u.place(), None);
            std::fs::write(&f, "100,50,1600,900").unwrap();
            assert_eq!(u.place(), Some([100, 50, 1600, 900]));
            // the window was moved since
            std::fs::write(&f, "-1900,50,1600,900").unwrap();
            assert_eq!(u.place(), Some([-1900, 50, 1600, 900]));
            std::fs::write(&f, "").unwrap();
            assert_eq!(u.place(), None);
        }
        std::fs::remove_dir_all(d).unwrap();
        for bad in [r"@\\server\x\update.at", r"@C:\x\secret.txt", r"C:\x\update.at", "@C:\\%zz\\update.at", "@"] {
            assert_eq!(place_file(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_folder_comes_last() {
        let o = crate::host::Order { dir: Some(r"D:\My Games\Hex Launcher".into()), desktop: false, autostart: false };
        assert_eq!(order(&o, "5-9"), r"/S /HEXUI=5-9 /HEXNODESKTOP /D=D:\My Games\Hex Launcher");
        assert_eq!(order(&crate::host::Order { desktop: true, ..Default::default() }, "1"), "/S /HEXUI=1");
    }
}
