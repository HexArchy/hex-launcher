//! Where the emulators found here keep the screenshots the user takes in them. Only folders are named; nothing is opened but the
//! settings file that says where they are.

use super::env::{text, Env};
use super::find::{self, Emu, Install};
use super::formats::Ini;
use std::path::{Path, PathBuf};

fn portable(i: &Install, marks: &[&str], sub: &str) -> Option<PathBuf> {
    let d = i.dir()?;
    marks.iter().any(|m| d.join(m).exists()).then(|| d.join(sub))
}

fn of(env: &Env, i: &Install) -> Vec<PathBuf> {
    let flat = |r: &str| i.flatpak_data(env, r);
    let some = |v: Vec<Option<PathBuf>>| v.into_iter().flatten().collect::<Vec<_>>();
    match i.emu {
        Emu::RetroArch => {
            let dirs = some(vec![flat("config/retroarch"), i.dir().map(Path::to_path_buf), env.config("RetroArch"), env.config("retroarch")]);
            let Some(root) = dirs.into_iter().find(|d| d.join("retroarch.cfg").is_file()) else { return Vec::new() };
            let ini = Ini::parse(&text(&root.join("retroarch.cfg"), "retroarch.cfg", 4 << 20).unwrap_or_default());
            let set = ini.get("", "screenshot_directory").filter(|v| *v != "default").map(str::to_string);
            let at = match set {
                // `:` stands for the folder of the program
                Some(v) => match v.strip_prefix(':') {
                    Some(rest) => i.dir().map(|d| d.join(rest.trim_start_matches(['/', '\\']))),
                    None => env.path(&v, Some(&root)),
                },
                None => Some(root.join("screenshots")),
            };
            some(vec![at])
        }
        Emu::Dolphin => {
            let own = portable(i, &["portable.txt"], "User").or_else(|| flat("data/dolphin-emu"));
            let usual = vec![
                env.dolphin_user.clone(),
                env.documents("Dolphin Emulator"),
                env.config("Dolphin Emulator"),
                env.local("dolphin-emu"),
                env.config("Dolphin"),
            ];
            own.map_or_else(|| some(usual), |p| vec![p]).into_iter().map(|d| d.join("ScreenShots")).collect()
        }
        Emu::Pcsx2 => {
            let own = portable(i, &["portable.ini", "portable.txt"], "").or_else(|| flat("config/PCSX2"));
            own.map_or_else(|| some(vec![env.documents("PCSX2"), env.config("PCSX2")]), |p| vec![p]).into_iter().map(|d| d.join("snaps")).collect()
        }
        Emu::DuckStation => {
            let own = portable(i, &["portable.txt"], "").or_else(|| flat("config/duckstation"));
            let usual = vec![env.documents("DuckStation"), env.local("DuckStation"), env.config("duckstation"), env.local("duckstation")];
            own.map_or_else(|| some(usual), |p| vec![p]).into_iter().map(|d| d.join("screenshots")).collect()
        }
        Emu::Ppsspp => {
            let own = i.dir().map(|d| d.join("memstick")).filter(|d| d.is_dir()).or_else(|| flat("config/ppsspp"));
            let usual = vec![env.documents("PPSSPP"), env.home(".config/ppsspp"), env.config("PPSSPP")];
            own.map_or_else(|| some(usual), |p| vec![p]).into_iter().map(|d| d.join("PSP").join("SCREENSHOT")).collect()
        }
        Emu::Rpcs3 => some(vec![
            i.dir().map(|d| d.join("portable").join("screenshots")),
            i.dir().filter(|_| env.os == hex_platform::Os::Windows).map(|d| d.join("screenshots")),
            flat("config/rpcs3").or_else(|| env.config("rpcs3")).map(|d| d.join("screenshots")),
        ]),
        Emu::Cemu => some(vec![
            i.dir().map(|d| d.join("portable").join("screenshots")),
            i.dir().filter(|_| env.os == hex_platform::Os::Windows).map(|d| d.join("screenshots")),
            flat("data/Cemu").or_else(|| env.config("Cemu")).map(|d| d.join("screenshots")),
        ]),
        Emu::Ryujinx => some(vec![i.dir().map(|d| d.join("portable").join("screenshots")), env.config("Ryujinx").map(|d| d.join("screenshots"))]),
    }
}

fn folders(env: &Env) -> Vec<PathBuf> {
    // a folder of macOS that is guarded by a question of the system is left alone: a gallery must not cause one
    let guarded = |p: &PathBuf| env.os == hex_platform::Os::Macos && env.folders.documents.as_ref().is_some_and(|d| p.starts_with(d));
    let mut v: Vec<PathBuf> = find::installs(env).iter().flat_map(|i| of(env, i)).filter(|p| !guarded(p) && p.is_dir()).collect();
    v.sort();
    v.dedup();
    v
}

/// The screenshot folders that exist, of every emulator on this computer.
pub fn screenshot_folders() -> Vec<PathBuf> {
    folders(&Env::real())
}

#[cfg(test)]
mod tests {
    use super::super::tests::Pc;
    use super::*;

    #[test]
    fn every_emulator_with_its_own_folder() {
        use hex_platform::Os;
        let pc = Pc::new(Os::Linux);
        pc.put("usr/bin/retroarch", "").put("usr/bin/pcsx2-qt", "").put("usr/bin/dolphin-emu", "");
        pc.put("home/.config/retroarch/retroarch.cfg", "screenshot_directory = \"~/Shots\"\n");
        pc.dir("home/Shots").dir("home/.config/PCSX2/snaps").dir("home/.local/share/dolphin-emu/ScreenShots");
        let mut want = vec![pc.at("home/Shots"), pc.at("home/.config/PCSX2/snaps"), pc.at("home/.local/share/dolphin-emu/ScreenShots")];
        want.sort();
        assert_eq!(folders(&pc.env), want);
        // beside a portable copy, and never on a network share
        let pc = Pc::new(Os::Windows);
        let app = pc.at("drive/RetroArch");
        pc.put("drive/RetroArch/retroarch.cfg", "screenshot_directory = \":\\shots\"\n");
        let i = Install { emu: Emu::RetroArch, start: find::Start::File(app.join("retroarch.exe")), names: String::new() };
        assert_eq!(of(&pc.env, &i), [app.join("shots")]);
        pc.put("drive/RetroArch/retroarch.cfg", "screenshot_directory = \"\\\\nas\\s\"\n");
        assert!(of(&pc.env, &i).is_empty());
    }
}
