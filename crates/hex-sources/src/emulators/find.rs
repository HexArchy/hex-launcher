//! Where the emulators are, and how each one starts a game. A program is only looked for, never run.

use super::env::Env;
use hex_core::LaunchCmd;
use hex_platform::Os;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Emu {
    RetroArch,
    Dolphin,
    Pcsx2,
    DuckStation,
    Ppsspp,
    Rpcs3,
    Cemu,
    Ryujinx,
}

struct Def {
    emu: Emu,
    name: &'static str,
    /// What its folder starts with on Windows, and its AppImage on Linux (lowercase).
    word: &'static str,
    /// `*` stands for anything.
    windows: &'static [&'static str],
    linux: &'static [&'static str],
    flatpak: &'static [&'static str],
    mac: &'static [&'static str],
}

const DEFS: &[Def] = &[
    Def {
        emu: Emu::RetroArch,
        name: "RetroArch",
        word: "retroarch",
        windows: &["retroarch.exe"],
        linux: &["retroarch"],
        flatpak: &["org.libretro.RetroArch"],
        mac: &["RetroArch.app"],
    },
    Def {
        emu: Emu::Dolphin,
        name: "Dolphin",
        word: "dolphin",
        windows: &["Dolphin.exe"],
        linux: &["dolphin-emu"],
        flatpak: &["org.DolphinEmu.dolphin-emu"],
        mac: &["Dolphin.app"],
    },
    Def {
        emu: Emu::Pcsx2,
        name: "PCSX2",
        word: "pcsx2",
        windows: &["pcsx2-qt.exe", "pcsx2-qt*.exe"],
        linux: &["pcsx2-qt", "pcsx2"],
        flatpak: &["net.pcsx2.PCSX2"],
        mac: &["PCSX2.app", "PCSX2*.app"],
    },
    Def {
        emu: Emu::DuckStation,
        name: "DuckStation",
        word: "duckstation",
        windows: &["duckstation-qt*.exe"],
        linux: &["duckstation-qt"],
        flatpak: &["org.duckstation.DuckStation"],
        mac: &["DuckStation.app"],
    },
    Def {
        emu: Emu::Ppsspp,
        name: "PPSSPP",
        word: "ppsspp",
        windows: &["PPSSPPWindows64.exe", "PPSSPPWindowsARM64.exe", "PPSSPPWindows.exe"],
        linux: &["PPSSPPQt", "PPSSPPSDL", "ppsspp-qt", "ppsspp-sdl", "ppsspp"],
        flatpak: &["org.ppsspp.PPSSPP"],
        mac: &["PPSSPPSDL.app", "PPSSPP.app", "PPSSPPQt.app"],
    },
    Def { emu: Emu::Rpcs3, name: "RPCS3", word: "rpcs3", windows: &["rpcs3.exe"], linux: &["rpcs3"], flatpak: &["net.rpcs3.RPCS3"], mac: &["RPCS3.app"] },
    Def { emu: Emu::Cemu, name: "Cemu", word: "cemu", windows: &["Cemu.exe"], linux: &["Cemu", "cemu"], flatpak: &["info.cemu.Cemu"], mac: &["Cemu.app"] },
    Def {
        emu: Emu::Ryujinx,
        name: "Ryujinx",
        word: "ryujinx",
        windows: &["Ryujinx.exe", "Ryujinx.Ava.exe"],
        linux: &["ryujinx", "Ryujinx"],
        flatpak: &["io.github.ryubing.Ryujinx", "org.ryujinx.Ryujinx"],
        mac: &["Ryujinx.app"],
    },
];

fn def(e: Emu) -> &'static Def {
    DEFS.iter().find(|d| d.emu == e).unwrap_or(&DEFS[0])
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Start {
    File(PathBuf),
    Flatpak(&'static str),
    App(PathBuf),
}

#[derive(Debug, Clone)]
pub struct Install {
    pub emu: Emu,
    pub start: Start,
    /// Files whose process is this emulator, joined with `|` (`ScannedGame::exe_hint`).
    pub names: String,
}

impl Install {
    /// The folder of the program, where a portable copy keeps its data.
    pub fn dir(&self) -> Option<&Path> {
        match &self.start {
            Start::File(p) | Start::App(p) => p.parent(),
            Start::Flatpak(_) => None,
        }
    }
    /// The program itself; a Flatpak has none of its own.
    pub fn program(&self) -> Option<&Path> {
        match &self.start {
            Start::File(p) | Start::App(p) => Some(p),
            Start::Flatpak(_) => None,
        }
    }
    /// The config or data folder inside the sandbox: `under("config/PCSX2")`.
    pub fn flatpak_data(&self, env: &Env, rest: &str) -> Option<PathBuf> {
        match &self.start {
            Start::Flatpak(id) => env.home(&format!(".var/app/{id}/{rest}")),
            _ => None,
        }
    }
    pub fn command(&self, args: Vec<String>) -> LaunchCmd {
        match &self.start {
            Start::File(p) => LaunchCmd::Exe { exe: p.to_string_lossy().into_owned(), args, cwd: p.parent().map(|d| d.to_string_lossy().into_owned()) },
            Start::Flatpak(id) => LaunchCmd::exe("flatpak", ["run".to_string(), (*id).to_string()].into_iter().chain(args).collect()),
            // `-n`: a running copy would ignore the arguments
            Start::App(p) => LaunchCmd::exe(
                "/usr/bin/open",
                ["-n".to_string(), "-a".to_string(), p.to_string_lossy().into_owned(), "--args".to_string()].into_iter().chain(args).collect(),
            ),
        }
    }
    /// Starts `game` full screen, closing the emulator with it where the emulator can. The path is one argument of its own and absolute, so
    /// no name can turn into an option.
    pub fn play(&self, game: &Path) -> LaunchCmd {
        let g = super::env::tidy(game).to_string_lossy().into_owned();
        let v = |a: &[&str]| a.iter().map(|s| (*s).to_string()).chain([g.clone()]).collect::<Vec<_>>();
        self.command(match self.emu {
            Emu::RetroArch => v(&["-f"]),
            Emu::Dolphin => v(&["-b", "-C", "Dolphin.Display.Fullscreen=True", "-e"]),
            Emu::Pcsx2 | Emu::DuckStation => v(&["-batch", "-fullscreen", "--"]),
            Emu::Ppsspp | Emu::Ryujinx => v(&["--fullscreen"]),
            Emu::Rpcs3 => v(&["--no-gui", "--fullscreen"]),
            Emu::Cemu => v(&["-f", "-g"]),
        })
    }
    pub fn play_core(&self, core: &Path, game: &str) -> LaunchCmd {
        self.command(vec!["-f".into(), "-L".into(), core.to_string_lossy().into_owned(), game.to_string()])
    }
}

/// `*` in the middle of a file name, without regard to case.
fn fits(pattern: &str, name: &str) -> bool {
    let (p, n) = (pattern.to_lowercase(), name.to_lowercase());
    match p.split_once('*') {
        Some((a, b)) => n.len() >= a.len() + b.len() && n.starts_with(a) && n.ends_with(b),
        None => p == n,
    }
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> =
        std::fs::read_dir(dir).map(|rd| rd.flatten().take(5000).map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    v.sort();
    v
}

/// The first file of `dir` that fits one of `patterns`, in the order of the patterns.
fn pick(dir: &Path, patterns: &[&str]) -> Option<PathBuf> {
    let list = names(dir);
    patterns.iter().find_map(|p| list.iter().find(|n| fits(p, n))).map(|n| dir.join(n))
}

fn windows(env: &Env) -> Vec<(Emu, PathBuf)> {
    let mut out = Vec::new();
    let mut take = |p: PathBuf| {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if let Some(d) = DEFS.iter().find(|d| d.windows.iter().any(|w| fits(w, &name))) {
            out.push((d.emu, p));
        }
    };
    for p in env.linked.iter().filter(|p| p.is_file()) {
        take(p.clone());
    }
    let in_dir = |d: &Path| DEFS.iter().filter_map(|x| pick(d, x.windows)).collect::<Vec<_>>();
    for d in &env.installed {
        in_dir(d).into_iter().for_each(&mut take);
    }
    let f = &env.folders;
    let mut parents: Vec<PathBuf> = f.programs.clone();
    parents.extend([&f.config, &f.local, &f.home, &f.documents, &f.desktop, &f.downloads].into_iter().flatten().cloned());
    parents.extend([env.local("Programs"), env.config("EmuDeck/Emulators"), env.home("EmuDeck/Emulators"), env.home("Emulators")].into_iter().flatten());
    for d in &env.drives {
        parents.push(d.clone());
        parents.extend(["Emulators", "Emulation", "Emulation/Emulators", "Games", "Emu", "Program Files"].map(|n| d.join(n)));
    }
    if let Some(s) = env.home("scoop/apps") {
        parents.extend(names(&s).iter().filter(|n| known(n)).map(|n| s.join(n).join("current")));
    }
    for parent in parents {
        // a scoop app is itself the program's folder
        if parent.ends_with("current") {
            in_dir(&parent).into_iter().for_each(&mut take);
            continue;
        }
        for n in names(&parent) {
            if !known(&n) {
                continue;
            }
            let dir = parent.join(&n);
            let here = in_dir(&dir);
            if here.is_empty() {
                // an archive unpacked into a folder of its own name: `cemu_2.0\Cemu_2.0\Cemu.exe`
                for sub in names(&dir).iter().filter(|s| known(s)) {
                    in_dir(&dir.join(sub)).into_iter().for_each(&mut take);
                }
            }
            here.into_iter().for_each(&mut take);
        }
    }
    out
}

/// The programs inside a bundle, joined with `|`.
fn app_names(app: &Path, word: &str) -> String {
    let bins = names(&app.join("Contents/MacOS")).join("|").to_lowercase();
    if bins.is_empty() {
        word.to_string()
    } else {
        bins
    }
}

fn known(name: &str) -> bool {
    let l = name.to_lowercase();
    DEFS.iter().any(|d| l.starts_with(d.word))
}

/// Which emulator a program is, by its name.
pub fn kind(os: Os, p: &Path) -> Option<Emu> {
    let name = p.file_name()?.to_string_lossy();
    let low = name.to_lowercase();
    let fit = |list: &[&str]| list.iter().any(|w| fits(w, &name));
    DEFS.iter()
        .find(|d| match os {
            Os::Windows => fit(d.windows),
            Os::Macos => fit(d.mac),
            Os::Linux => d.linux.contains(&&*name) || low.ends_with(".appimage") && low.starts_with(d.word),
        })
        .map(|d| d.emu)
}

/// Every emulator of this computer, at most three copies of one.
pub fn installs(env: &Env) -> Vec<Install> {
    let mut out: Vec<Install> = Vec::new();
    let mut add = |emu: Emu, start: Start, names: String| {
        let start = match start {
            Start::File(p) => Start::File(super::env::tidy(&p)),
            Start::App(p) => Start::App(super::env::tidy(&p)),
            s => s,
        };
        let same = |a: &Start| match (a, &start) {
            (Start::File(a), Start::File(b)) => a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy()),
            (a, b) => a == b,
        };
        if !out.iter().any(|i| same(&i.start)) && out.iter().filter(|i| i.emu == emu).count() < 3 {
            out.push(Install { emu, start, names });
        }
    };
    // what the user pointed at comes first
    for p in &env.added {
        let Some(emu) = kind(env.os, p) else { continue };
        let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        match env.os {
            Os::Macos if p.is_dir() => add(emu, Start::App(p.clone()), app_names(p, def(emu).word)),
            Os::Windows if p.is_file() => add(emu, Start::File(p.clone()), name),
            Os::Linux if p.is_file() => add(emu, Start::File(p.clone()), format!("{}|{name}", def(emu).linux.join("|").to_lowercase())),
            _ => {}
        }
    }
    match env.os {
        Os::Windows => {
            for (emu, p) in windows(env) {
                let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                add(emu, Start::File(p), n);
            }
        }
        Os::Linux => {
            for d in DEFS {
                let own = d.linux.join("|").to_lowercase();
                if let Some(p) = d.linux.iter().flat_map(|n| env.bins.iter().map(move |b| b.join(n))).find(|p| p.is_file()) {
                    add(d.emu, Start::File(p), own.clone());
                }
                for id in d.flatpak.iter().filter(|id| env.flatpaks.iter().any(|f| f.join(id).is_dir())) {
                    add(d.emu, Start::Flatpak(id), own.clone());
                }
            }
            for dir in ["Applications", "AppImages", ".local/share/applications", ".local/bin", "bin", "Downloads"].iter().filter_map(|d| env.home(d)) {
                for n in names(&dir) {
                    let low = n.to_lowercase();
                    if let Some(d) = DEFS.iter().find(|d| low.ends_with(".appimage") && low.starts_with(d.word)) {
                        add(d.emu, Start::File(dir.join(&n)), format!("{}|{low}", d.linux.join("|").to_lowercase()));
                    }
                }
            }
        }
        Os::Macos => {
            for dir in &env.folders.programs {
                for d in DEFS {
                    if let Some(app) = pick(dir, d.mac).filter(|p| p.is_dir()) {
                        let bins = app_names(&app, d.word);
                        add(d.emu, Start::App(app), bins);
                    }
                }
            }
        }
    }
    out
}

impl Emu {
    pub fn name(self) -> &'static str {
        def(self).name
    }
}
