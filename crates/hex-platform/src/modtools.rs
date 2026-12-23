//! Where programs that manage mods lie on this computer and where they keep their data. One pure rule per system; only looked at.
//!
//! Sources: Mod Organizer 2 `instancemanager.cpp` and `handlerstorage.cpp` (GPL-3), r2modmanPlus `PathResolver` (MIT), Prism Launcher
//! and MultiMC `Application.cpp` (GPL-3, Apache-2), Vortex `cli.ts` (GPL-3). Facts about their files only, no code of theirs.

use crate::folders::KnownFolders;
use crate::platform::Os;
use crate::qini::QtIni;
use crate::reg::{self, Uninstall};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct R2 {
    pub id: &'static str,
    pub name: &'static str,
    /// `<data>/<game>/profiles/<profile>/mods.yml`.
    pub data: PathBuf,
    /// `None`: found, but how it is opened is not known (an AppImage, an Overwolf app).
    pub exe: Option<PathBuf>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModTools {
    /// Every `ModOrganizer.exe` known here. One with a `ModOrganizer.ini` beside it is a portable instance.
    pub mo2: Vec<PathBuf>,
    /// Folder of the global instances of Mod Organizer 2.
    pub mo2_data: Option<PathBuf>,
    pub vortex: Option<PathBuf>,
    pub r2: Vec<R2>,
    /// Data folders of Prism Launcher.
    pub prism: Vec<PathBuf>,
    pub multimc: Vec<PathBuf>,
    /// The folder of the official Minecraft launcher.
    pub minecraft: Option<PathBuf>,
}

impl ModTools {
    /// What is here now. Reads the registry (Windows) and asks for a few files.
    pub fn native(os: Os, known: &KnownFolders) -> ModTools {
        let (un, nxm) = if os == Os::Windows { (reg::uninstall_entries(), reg::protocol_command("nxm")) } else { Default::default() };
        find(os, known, &un, nxm.as_deref())
    }
    pub fn any(&self) -> bool {
        !self.mo2.is_empty() || self.vortex.is_some() || !self.r2.is_empty()
    }
}

fn is_share(p: &Path) -> bool {
    let s = p.to_string_lossy().replace('/', "\\").to_ascii_uppercase();
    s.starts_with(r"\\") && !(s.starts_with(r"\\?\") && !s.starts_with(r"\\?\UNC\"))
}

/// A program of exactly this name on a disk of this computer.
fn program(p: PathBuf, name: &str) -> Option<PathBuf> {
    let ok = p.is_absolute() && !is_share(&p) && p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name)) && p.is_file();
    ok.then_some(p)
}

/// The program of `"C:\x\y.exe" "%1"`.
fn program_of(command: &str) -> Option<PathBuf> {
    let c = command.trim();
    let p = match c.strip_prefix('"') {
        Some(r) => r.split('"').next()?,
        None => c.split(" \"").next()?.trim(),
    };
    (!p.is_empty()).then(|| p.into())
}

pub fn find(os: Os, known: &KnownFolders, uninstalls: &[Uninstall], nxm: Option<&str>) -> ModTools {
    let mut out = ModTools::default();
    let below = |base: &Option<PathBuf>, tail: &str| base.as_ref().map(|b| b.join(tail));
    let folder = |p: Option<PathBuf>| p.filter(|p| !is_share(p) && p.is_dir());
    let installed = |start: &str, exe: &str| {
        uninstalls.iter().filter(|u| u.name.to_lowercase().starts_with(start)).find_map(|u| {
            let place = u.location.as_deref().map(|l| Path::new(l.trim().trim_matches('"')).join(exe));
            let beside = u.uninstall.as_deref().and_then(program_of).and_then(|p| Some(p.parent()?.join(exe)));
            [place, beside].into_iter().flatten().find_map(|p| program(p, exe))
        })
    };
    let programs = below(&known.local, "Programs");

    if os == Os::Windows {
        out.mo2_data = folder(below(&known.local, "ModOrganizer"));
        // links of nexusmods.com go to MO2's helper, which lies beside it and keeps a list of every MO2 that asked for them
        let handler = nxm.and_then(program_of);
        let mut found: Vec<PathBuf> = handler.as_deref().and_then(Path::parent).map(|d| d.join("ModOrganizer.exe")).into_iter().collect();
        let lists = [out.mo2_data.as_deref(), handler.as_deref().and_then(Path::parent)];
        for dir in lists.into_iter().flatten() {
            for name in ["downloadhandler.ini", "nxmhandler.ini"] {
                let Some(t) = small(&dir.join(name)) else { continue };
                found.extend(QtIni::parse(&t).array("handlers").iter().take(50).filter_map(|r| r.get("executable")).map(PathBuf::from));
            }
        }
        found.extend(installed("mod organizer", "ModOrganizer.exe"));
        for p in found.into_iter().filter_map(|p| program(p, "ModOrganizer.exe")) {
            let key = crate::drives::path_key(os, &p);
            if !out.mo2.iter().any(|o| crate::drives::path_key(os, o) == key) {
                out.mo2.push(p);
            }
        }
        let usual = known.programs.iter().map(|p| p.join("Black Tree Gaming Ltd").join("Vortex").join("Vortex.exe"));
        out.vortex = installed("vortex", "Vortex.exe").or_else(|| usual.into_iter().find_map(|p| program(p, "Vortex.exe")));
    }

    if let Some(data) = folder(below(&known.config, "r2modmanPlus-local")) {
        let exe = match os {
            Os::Windows => installed("r2modman", "r2modman.exe").or_else(|| below(&programs, "r2modman/r2modman.exe").and_then(|p| program(p, "r2modman.exe"))),
            Os::Linux => program("/opt/r2modman/r2modman".into(), "r2modman"),
            Os::Macos => None,
        };
        out.r2.push(R2 { id: "r2modman", name: "r2modman", data, exe });
    }
    if let Some(data) = folder(below(&known.config, "Thunderstore Mod Manager/DataFolder")) {
        out.r2.push(R2 { id: "tmm", name: "Thunderstore Mod Manager", data, exe: None });
    }

    let flatpak = known.home.as_ref().filter(|_| os == Os::Linux).map(|h| h.join(".var/app/org.prismlauncher.PrismLauncher/data"));
    out.prism = [if os == Os::Linux { known.local.clone() } else { known.config.clone() }, flatpak]
        .into_iter()
        .filter_map(|b| folder(below(&b, "PrismLauncher")))
        .collect();
    out.multimc = folder(below(&known.local, "multimc")).filter(|_| os != Os::Windows).into_iter().collect();
    out.minecraft = folder(match os {
        Os::Windows => below(&known.config, ".minecraft"),
        Os::Linux => below(&known.home, ".minecraft"),
        Os::Macos => below(&known.config, "minecraft"),
    });
    out
}

fn small(p: &Path) -> Option<String> {
    std::fs::symlink_metadata(p).ok().filter(|m| m.is_file() && m.len() < 1 << 20)?;
    Some(String::from_utf8_lossy(&std::fs::read(p).ok()?).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(p: &Path, text: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    #[test]
    fn each_system_has_its_own_places() {
        let h = std::env::temp_dir().join(format!("hexplat-modtools-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&h);
        let known =
            KnownFolders { home: Some(h.clone()), config: Some(h.join("cfg")), local: Some(h.join("loc")), programs: vec![h.join("pf")], ..Default::default() };
        for d in ["cfg/PrismLauncher", "loc/PrismLauncher", "cfg/r2modmanPlus-local", "loc/multimc", ".minecraft", "cfg/.minecraft", "cfg/minecraft"] {
            std::fs::create_dir_all(h.join(d)).unwrap();
        }
        for f in ["Tools/MO2/ModOrganizer.exe", "Port/ModOrganizer.exe", "pf/Black Tree Gaming Ltd/Vortex/Vortex.exe", "r2/r2modman.exe"] {
            put(&h.join(f), "x");
        }
        let port = h.join("Port/ModOrganizer.exe").to_string_lossy().replace('\\', "/");
        let list = format!(
            "[handlers]\nsize=3\n1\\executable={port}\n2\\executable=//nas/x/ModOrganizer.exe\n3\\executable={}\n",
            h.join("cmd.exe").to_string_lossy()
        );
        put(&h.join("loc/ModOrganizer/downloadhandler.ini"), &list);
        let nxm = format!("\"{}\" \"%1\"", h.join("Tools").join("MO2").join("nxmhandler.exe").display());
        let r2 = Uninstall { name: "r2modman 3.2.1".into(), location: Some(h.join("r2").display().to_string()), ..Default::default() };
        let w = find(Os::Windows, &known, std::slice::from_ref(&r2), Some(&nxm));
        assert_eq!(w.mo2.len(), 2, "{:?}", w.mo2);
        assert!(w.vortex.is_some() && w.any() && w.r2[0].exe.is_some());
        assert_eq!((w.prism, w.multimc.len(), w.minecraft), (vec![h.join("cfg/PrismLauncher")], 0, Some(h.join("cfg/.minecraft"))));
        let l = find(Os::Linux, &known, &[], None);
        assert_eq!((l.mo2.len(), l.vortex, l.r2.len()), (0, None, 1));
        assert_eq!((l.prism, l.multimc.len(), l.minecraft), (vec![h.join("loc/PrismLauncher")], 1, Some(h.join(".minecraft"))));
        let m = find(Os::Macos, &known, &[], None);
        assert_eq!((m.prism, m.minecraft), (vec![h.join("cfg/PrismLauncher")], Some(h.join("cfg/minecraft"))));
        let _ = std::fs::remove_dir_all(&h);
    }

    #[test]
    fn commands_and_shares() {
        assert_eq!(program_of(r#""C:\a b\x.exe" "%1""#), Some(r"C:\a b\x.exe".into()));
        assert_eq!(program_of(r#"C:\a b\x.exe "%1""#), Some(r"C:\a b\x.exe".into()));
        assert_eq!(program_of(""), None);
        assert!(is_share(Path::new(r"\\nas\x")) && is_share(Path::new("//nas/x")) && is_share(Path::new(r"\\?\UNC\nas\x")));
        assert!(!is_share(Path::new(r"\\?\C:\x")) && !is_share(Path::new("/home/a")));
    }
}
