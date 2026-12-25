//! Whole computers built inside a temporary folder: Windows, Linux and macOS layouts, on whatever system the tests run.

use super::env::Env;
use super::formats::make;
use super::*;
use hex_platform::{KnownFolders, Os};
use std::sync::atomic::{AtomicU32, Ordering};

pub(super) struct Pc {
    root: PathBuf,
    pub(super) env: Env,
}

impl Drop for Pc {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Pc {
    pub(super) fn new(os: Os) -> Pc {
        static N: AtomicU32 = AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!("hex-emu-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let _ = std::fs::remove_dir_all(&root);
        let home = root.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let h = |s: &str| Some(home.join(s));
        let mut f =
            KnownFolders { home: Some(home.clone()), documents: h("Documents"), desktop: h("Desktop"), downloads: h("Downloads"), ..Default::default() };
        match os {
            Os::Windows => (f.config, f.local, f.programs) = (h("AppData/Roaming"), h("AppData/Local"), vec![root.join("Program Files")]),
            Os::Linux => (f.config, f.local) = (h(".config"), h(".local/share")),
            Os::Macos => {
                (f.config, f.local) = (h("Library/Application Support"), h("Library/Application Support"));
                f.programs = vec![root.join("Applications"), home.join("Applications")];
            }
        }
        let env = Env {
            os,
            folders: f,
            drives: if os == Os::Windows { vec![root.join("drive")] } else { vec![] },
            bins: vec![root.join("usr/bin")],
            flatpaks: vec![root.join("flatpak/app")],
            installed: vec![],
            linked: vec![],
            dolphin_user: None,
            added: vec![],
            esde_data: None,
        };
        Pc { root, env }
    }
    pub(super) fn at(&self, p: &str) -> PathBuf {
        super::env::tidy(&self.root.join(p))
    }
    fn s(&self, p: &str) -> String {
        self.at(p).to_string_lossy().into_owned()
    }
    pub(super) fn put(&self, p: &str, b: impl AsRef<[u8]>) -> &Self {
        let f = self.at(p);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, b).unwrap();
        self
    }
    pub(super) fn dir(&self, p: &str) -> &Self {
        std::fs::create_dir_all(self.at(p)).unwrap();
        self
    }
    fn read(&self) -> Read {
        super::read(&self.env)
    }
    fn games(&self) -> Vec<(ScannedGame, LaunchCmd)> {
        self.read().games
    }
}

fn titles(g: &[(ScannedGame, LaunchCmd)]) -> Vec<(&str, &str)> {
    g.iter().map(|(g, _)| (g.system.as_deref().unwrap(), g.title.as_str())).collect()
}

fn exe(c: &LaunchCmd) -> (&str, Vec<&str>) {
    match c {
        LaunchCmd::Exe { exe, args, .. } => (exe, args.iter().map(String::as_str).collect()),
        LaunchCmd::Uri { .. } => panic!("no links"),
    }
}

fn json(s: &str) -> String {
    serde_json::to_string(s).unwrap()
}

fn lpl(items: &[(String, &str, String)]) -> String {
    let i: Vec<String> = items
        .iter()
        .map(|(p, l, c)| {
            format!(r#"{{"path":{},"label":{},"core_path":{},"core_name":"DETECT","crc32":"DETECT","db_name":"x.lpl"}}"#, json(p), json(l), json(c))
        })
        .collect();
    format!(r#"{{"version":"1.5","default_core_path":"","items":[{}]}}"#, i.join(","))
}

/// A copy in a folder nobody installed: found when the user points at the folder, and read like any other.
#[test]
fn portable_emulators_in_a_folder_of_the_user() {
    use std::sync::atomic::AtomicBool;
    for (os, program) in [
        (Os::Windows, "usb/Emu/PCSX2/pcsx2-qt.exe"),
        (Os::Linux, "usb/Emu/PCSX2/pcsx2-v2.0-linux-appimage-x64-Qt.AppImage"),
        (Os::Macos, "usb/Emu/PCSX2/PCSX2.app/Contents/MacOS/PCSX2"),
    ] {
        let mut pc = Pc::new(os);
        pc.put(program, "").put("usb/Emu/Some Game/game.exe", "").put("usb/a/b/c/d/e/pcsx2-qt.exe", "");
        let found = super::added::look(os, &pc.at("usb"), &AtomicBool::new(false));
        assert_eq!(found.iter().map(|f| f.name).collect::<Vec<_>>(), ["PCSX2"], "{os:?}: {found:?}");
        assert!(super::added::look(os, &pc.at("usb"), &AtomicBool::new(true)).is_empty());
        assert!(pc.games().is_empty(), "{os:?}: not before the user adds it");
        // the paths of a simulated Windows are only absolute on a real one
        if os == Os::Windows && cfg!(windows) {
            pc.put("usb/Emu/PCSX2/portable.txt", "").put("usb/ps2/Game (USA).iso", "x");
            pc.put("usb/Emu/PCSX2/inis/PCSX2.ini", format!("[GameList]\nRecursivePaths = {}\n", pc.s("usb/ps2")));
            pc.env.added = vec![found[0].program.clone(), pc.at("usb/gone/pcsx2-qt.exe")];
            let g = pc.games();
            assert_eq!(titles(&g), [("PlayStation 2", "Game")]);
            assert_eq!((g[0].0.files.clone(), g[0].0.runner.clone()), (vec![pc.at("usb/ps2/Game (USA).iso")], Some(found[0].program.clone())));
        }
    }
}

/// The picture of another region will do, for a game of another emulator too; a test version's or another game's will not.
#[test]
#[cfg(windows)]
fn covers_of_retroarch_for_the_same_game_under_another_name() {
    let pc = Pc::new(Os::Windows);
    let art = "drive/RetroArch-Win64/thumbnails/Sony - PlayStation 2/Named_Boxarts";
    pc.put("drive/RetroArch-Win64/retroarch.exe", "").put("drive/RetroArch-Win64/retroarch.cfg", "");
    pc.put("programs/PCSX2/pcsx2-qt.exe", "").put("ps2/Ratchet & Clank - Going Commando (USA).iso", "x").put("ps2/Ico (USA).iso", "x");
    pc.put("programs/PCSX2/portable.txt", "").put("programs/PCSX2/inis/PCSX2.ini", format!("[GameList]\nRecursivePaths = {}\n", pc.s("ps2")));
    for n in [
        "Ratchet _ Clank - Going Commando (Europe) (En,Fr)",
        "Ratchet _ Clank - Going Commando (Japan)",
        "Ratchet _ Clank - Going Commando (USA) (Beta)",
        "Ico 2 (USA)",
    ] {
        pc.put(&format!("{art}/{n}.png"), "");
    }
    let mut pc = pc;
    pc.env.added = vec![pc.at("programs/PCSX2/pcsx2-qt.exe"), pc.at("drive/RetroArch-Win64/retroarch.exe")];
    let g = pc.games();
    let cover = |t: &str| g.iter().find(|x| x.0.title.starts_with(t)).unwrap().0.cover.clone();
    assert_eq!(cover("Ratchet"), Some(pc.at(&format!("{art}/Ratchet _ Clank - Going Commando (Europe) (En,Fr).png"))));
    assert_eq!(cover("Ico"), None);
}

/// Names as the common dump sets write them, one or two per habit.
#[test]
fn names_of_a_typical_folder() {
    for (file, want) in [
        ("Donkey Kong Country 2 - Diddy's Kong Quest (USA) (En,Fr)", "Donkey Kong Country 2: Diddy's Kong Quest"),
        ("Legend of Zelda, The - Majora's Mask (USA) (GameCube Edition)", "The Legend of Zelda: Majora's Mask"),
        ("World Ends with You, The (USA)", "The World Ends with You"),
        ("Star Fox 64 (USA) (Rev 1) (Lodgenet)", "Star Fox 64"),
        ("Resident Evil 2 (USA) (Disc 1) (Leon)", "Resident Evil 2"),
        ("Silent Hill 2 (USA) (Greatest Hits) (v2.01)", "Silent Hill 2"),
        ("Chrono Trigger (USA) (En,Fr) (NDSi Enhanced)", "Chrono Trigger"),
        ("Devil May Cry 3 - Dante's Awakening - Special Edition (USA)", "Devil May Cry 3: Dante's Awakening - Special Edition"),
        ("0723 - Final Fantasy Tactics Advance (U)", "Final Fantasy Tactics Advance"),
        ("SLUS-00594 - Metal Gear Solid", "Metal Gear Solid"),
        ("The Legend of Zelda Breath of the Wild [01007EF00011E000][v0]", "The Legend of Zelda Breath of the Wild"),
    ] {
        assert_eq!(super::title::read(file, true).title, want);
    }
}

#[test]
fn the_folders_file_is_read_with_care() {
    let pc = Pc::new(Os::current());
    let p = pc.at("emu/x");
    let v = serde_json::json!({"folders": [{"path": "a", "emulators": [p, "relative/x", r"\\\\srv\\x", 5]}, {"path": "b"}, 7]});
    pc.put("f.json", v.to_string()).put("bad.json", "{");
    assert_eq!(super::added::read(&pc.at("f.json")), [p]);
    assert!(super::added::read(&pc.at("bad.json")).is_empty() && super::added::read(&pc.at("none.json")).is_empty());
}

#[test]
fn nothing_without_an_emulator() {
    let pc = Pc::new(Os::Windows);
    pc.put("home/ROMs/snes/Game.sfc", "x").put("home/ES-DE/gamelists/snes/gamelist.xml", "<gameList><game><path>./Game.sfc</path></game></gameList>");
    let r = pc.read();
    assert!(r.games.is_empty() && r.names.is_empty() && r.waiting == 0);
}

#[cfg(windows)] // its files hold Windows paths
#[test]
fn retroarch_playlists() {
    let pc = Pc::new(Os::Windows);
    let ra = "drive/RetroArch-Win64";
    pc.put(&format!("{ra}/retroarch.exe"), "")
        .put(&format!("{ra}/retroarch.cfg"), "playlist_directory = \":\\playlists\"\nthumbnails_directory = \"default\"\n")
        .put(&format!("{ra}/cores/s_libretro.dll"), "")
        .put("roms/Legend of Zelda, The - A Link to the Past (USA).sfc", "")
        .put("roms/Legend of Zelda, The - A Link to the Past (Japan).sfc", "")
        .put("roms/set.zip", "")
        .put("roms/-L evil & calc.sfc", "")
        .put("roms/Lonely.gba", "")
        .put(&format!("{ra}/thumbnails/Nintendo - Super Nintendo Entertainment System/Named_Boxarts/Legend of Zelda, The - A Link to the Past (USA).png"), "")
        .put(
            &format!("{ra}/playlists/logs/S/Legend of Zelda, The - A Link to the Past (USA).lrtl"),
            r#"{"runtime":"1:02:03","last_played":"2020-01-01 00:00:00"}"#,
        );
    let core = pc.s(&format!("{ra}/cores/s_libretro.dll"));
    let list = lpl(&[
        (pc.s("roms/Legend of Zelda, The - A Link to the Past (Japan).sfc"), "Legend of Zelda, The - A Link to the Past (Japan)", core.clone()),
        (pc.s("roms/Legend of Zelda, The - A Link to the Past (USA).sfc"), "Legend of Zelda, The - A Link to the Past (USA)", "DETECT".into()),
        (format!("{}#Inner Game (Europe).sfc", pc.s("roms/set.zip")), "Inner Game (Europe)", "DETECT".into()),
        (pc.s("roms/-L evil & calc.sfc"), "", "DETECT".into()),
        (pc.s("roms/Gone.sfc"), "Gone", core.clone()),
        (r"\\server\share\x.sfc".into(), "Share", core.clone()),
    ]);
    pc.put(&format!("{ra}/playlists/Nintendo - Super Nintendo Entertainment System.lpl"), list);
    pc.put(&format!("{ra}/playlists/Nintendo - Game Boy Advance.lpl"), lpl(&[(pc.s("roms/Lonely.gba"), "Lonely", "DETECT".into())]));
    pc.put(&format!("{ra}/playlists/broken.lpl"), "{\"items\": [").put(&format!("{ra}/playlists/packed.lpl"), "#RZIPv\u{1}#xx");
    let r = pc.read();
    let snes = "Super Nintendo";
    assert_eq!(titles(&r.games), [(snes, "Inner Game"), (snes, "L evil & calc"), (snes, "The Legend of Zelda: A Link to the Past")]);
    assert_eq!((r.waiting, r.names.as_slice()), (1, &["RetroArch"][..]), "a game without a core waits, it is not guessed");
    let (g, c) = &r.games[2];
    assert_eq!(g.native_id, "snes.legend-of-zelda-a-link-to-the-past");
    let usa = pc.s("roms/Legend of Zelda, The - A Link to the Past (USA).sfc");
    assert_eq!(exe(c), (pc.s(&format!("{ra}/retroarch.exe")).as_str(), vec!["-f", "-L", &core, &usa]), "the played and western file starts");
    assert_eq!((g.playtime_secs, g.last_played), (3723, None), "a time that does not fit its file is not shown");
    assert!(g.cover.as_ref().is_some_and(|c| c.is_file()));
    assert_eq!(g.exe_hint.as_deref(), Some("retroarch.exe"));
    assert_eq!(exe(&r.games[0].1).1[3], format!("{}#Inner Game (Europe).sfc", pc.s("roms/set.zip")));
    assert_eq!(exe(&r.games[1].1).1[3], pc.s("roms/-L evil & calc.sfc"), "one argument, whatever is in the name");
}

#[test]
fn retroarch_old_playlist_flatpak_and_own_emulator() {
    let pc = Pc::new(Os::Linux);
    let ra = "home/.var/app/org.libretro.RetroArch/config/retroarch";
    pc.dir("flatpak/app/org.libretro.RetroArch")
        .put("usr/bin/duckstation-qt", "")
        .put(&format!("{ra}/retroarch.cfg"), format!("libretro_directory = \"{}\"", pc.s(&format!("{ra}/cores"))))
        .put(&format!("{ra}/cores/n_libretro.so"), "")
        .put("roms/a.nes", "")
        .put("roms/B (Disc 1).chd", "")
        .put("roms/B (Disc 2).chd", "");
    let six = |p: &str, l: &str, c: &str, db: &str| format!("{}\n{l}\n{c}\nDETECT\n0|crc\n{db}.lpl\n", pc.s(p));
    pc.put(
        &format!("{ra}/playlists/mine.lpl"),
        six("roms/a.nes", "A Game (USA)", &pc.s(&format!("{ra}/cores/n_libretro.so")), "Nintendo - Nintendo Entertainment System"),
    );
    let ps = "Sony - PlayStation";
    pc.put(
        &format!("{ra}/playlists/{ps}.lpl"),
        six("roms/B (Disc 2).chd", "B (USA) (Disc 2)", "DETECT", ps) + &six("roms/B (Disc 1).chd", "B (USA) (Disc 1)", "DETECT", ps),
    );
    let g = pc.games();
    assert_eq!(titles(&g), [("NES", "A Game"), ("PlayStation", "B")]);
    let (e, a) = exe(&g[0].1);
    assert_eq!((e, &a[..5]), ("flatpak", &["run", "org.libretro.RetroArch", "-f", "-L", &pc.s(&format!("{ra}/cores/n_libretro.so"))][..]));
    assert_eq!(exe(&g[1].1), (pc.s("usr/bin/duckstation-qt").as_str(), vec!["-batch", "-fullscreen", "--", &pc.s("roms/B (Disc 1).chd")]));
}

#[cfg(windows)] // its files hold Windows paths
#[test]
fn pcsx2_and_duckstation() {
    let pc = Pc::new(Os::Windows);
    pc.put("Program Files/PCSX2/pcsx2-qt.exe", "")
        .put("home/Documents/PCSX2/inis/PCSX2.ini", format!("[GameList]\nRecursivePaths = {}\nPaths = {}\n", pc.s("ps2"), pc.s("ps2")))
        .put("home/Documents/PCSX2/inis/playtime.dat", "SLUS-20312                       7200       1700000000\n")
        .put("home/Documents/PCSX2/covers/SLUS-20312.jpg", "")
        .put("ps2/deep/Okami (USA) [SLUS-21115].chd", "")
        .put("ps2/readme.txt", "")
        .put("ps2/._ghost.iso", "");
    make::disc(&pc.at("ps2/ffx.iso"), "SYSTEM.CNF", b"BOOT2 = cdrom0:\\SLUS_203.12;1\r\n", false);
    // a portable DuckStation keeps its settings beside itself, and needs no other sign
    pc.put("drive/Emulators/duckstation/duckstation-qt-x64-ReleaseLTCG.exe", "")
        .put("drive/Emulators/duckstation/settings.ini", format!("[GameList]\nPaths = {}\nExcludedPaths = {}", pc.s("ps1"), pc.s("ps1/no")))
        .put("home/Documents/DuckStation/settings.ini", format!("[GameList]\nPaths = {}", pc.s("other")))
        .put("other/Wrong.chd", "")
        .put("ps1/Game (Europe) (Disc 1).cue", "FILE \"x.bin\" BINARY")
        .put("ps1/Game (Europe) (Disc 1).bin", "")
        .put("ps1/Game (Europe) (Disc 2).cue", "")
        .put("ps1/Game (Europe).m3u", "");
    let g = pc.games();
    assert_eq!(titles(&g), [("PlayStation 2", "ffx"), ("PlayStation 2", "Okami"), ("PlayStation", "Game")]);
    assert_eq!(
        (g[0].0.playtime_secs, g[0].0.last_played, g[0].0.cover.clone()),
        (7200, Some(1_700_000_000), Some(pc.at("home/Documents/PCSX2/covers/SLUS-20312.jpg")))
    );
    assert_eq!(exe(&g[2].1).1, ["-batch", "-fullscreen", "--", &pc.s("ps1/Game (Europe).m3u")]);
    assert!(g.iter().all(|g| g.0.install_dir.is_none() && g.0.installed));
}

fn gc_disc(id: &str, name: &str, wii: bool, at: usize) -> Vec<u8> {
    let mut b = vec![0u8; at + 0x100];
    b[at..at + 6].copy_from_slice(id.as_bytes());
    if wii {
        b[at + 0x18..at + 0x1c].copy_from_slice(&[0x5D, 0x1C, 0x9E, 0xA3]);
    } else {
        b[at + 0x1c..at + 0x20].copy_from_slice(&[0xC2, 0x33, 0x9F, 0x3D]);
    }
    b[at + 0x20..at + 0x20 + name.len()].copy_from_slice(name.as_bytes());
    b
}

#[test]
fn dolphin_on_three_systems() {
    for (os, program, config, cache) in [
        (Os::Windows, "drive/Dolphin-x64/Dolphin.exe", "home/AppData/Roaming/Dolphin Emulator/Config", "home/AppData/Roaming/Dolphin Emulator/Cache"),
        (Os::Linux, "home/Applications/Dolphin_Emulator-2412.AppImage", "home/.config/dolphin-emu", "home/.cache/dolphin-emu"),
        (
            Os::Macos,
            "Applications/Dolphin.app/Contents/MacOS/Dolphin",
            "home/Library/Application Support/Dolphin/Config",
            "home/Library/Application Support/Dolphin/Cache",
        ),
    ] {
        if os == Os::Windows && !cfg!(windows) {
            continue; // its files hold Windows paths
        }
        let pc = Pc::new(os);
        pc.put(program, "")
            .put(
                &format!("{config}/Dolphin.ini"),
                format!("[General]\nISOPaths = 2\nISOPath0 = {}\nISOPath1 = {}\nRecursiveISOPaths = True\n", pc.s("games"), pc.s("missing")),
            )
            .put(&format!("{config}/TimePlayed.ini"), "[TimePlayed]\nGALE01 = 90500\n")
            .put(&format!("{cache}/GameCovers/GALE01.png"), "")
            .put("games/GALE01.iso", gc_disc("GALE01", "Super Smash Bros. Melee", false, 0))
            .put("games/Some Game [RSBE01]/RSBE01.wbfs", gc_disc("RSBE01", "SMASH", true, 0x200))
            .put("games/Third (USA).rvz", gc_disc("RXXE01", "T", true, 0x58))
            .put("games/a ps2 game.iso", vec![0; 4096])
            .put("games/boot.dol", "");
        let g = pc.games();
        assert_eq!(titles(&g), [("GameCube", "Super Smash Bros. Melee"), ("Wii", "Some Game"), ("Wii", "Third")], "{os:?}");
        assert_eq!((g[0].0.playtime_secs, g[0].0.cover.is_some()), (90, true), "{os:?}");
        let (e, a) = exe(&g[0].1);
        let tail = ["-b", "-C", "Dolphin.Display.Fullscreen=True", "-e", &pc.s("games/GALE01.iso")];
        if os == Os::Macos {
            assert_eq!((e, &a[..4], &a[4..]), ("/usr/bin/open", &["-n", "-a", &pc.s("Applications/Dolphin.app"), "--args"][..], &tail[..]));
            assert_eq!(g[0].0.exe_hint.as_deref(), Some("dolphin"));
        } else {
            assert_eq!((e, a.as_slice()), (pc.s(program).as_str(), &tail[..]));
        }
    }
}

#[test]
fn ppsspp_recent_games_and_memory_stick() {
    let pc = Pc::new(Os::Linux);
    let m = "home/.config/ppsspp";
    pc.put("usr/bin/PPSSPPQt", "").put("psp/Lumines (USA).cso", "").put("psp/other.iso", vec![0; 40000]).put("psp/Gone.txt", "");
    make::disc(&pc.at("psp/Real (Europe).iso"), "UMD_DATA.BIN", b"ULES-00151|0000000000000001|0001|G", false);
    let sfo = make::sfo(&[("CATEGORY", "EG"), ("DISC_ID", "NPUG80000"), ("TITLE", "Store Game")]);
    let mut pbp = b"\0PBP\0\0\x01\0".to_vec();
    pbp.extend(40u32.to_le_bytes());
    pbp.extend(u32::try_from(40 + sfo.len()).unwrap().to_le_bytes());
    pbp.resize(40, 0);
    pbp.extend(sfo);
    pc.put(&format!("{m}/PSP/GAME/NPUG80000/EBOOT.PBP"), pbp).put(&format!("{m}/PSP/GAME/BROKEN/EBOOT.PBP"), "\0PBP").put(
        &format!("{m}/PSP/SYSTEM/ppsspp.ini"),
        format!(
            "[Recent]\nFileName0 = {}\nFileName1 = {}\nFileName2 = {}\n[General]\nCurrentDirectory = {}\n[PlayTime]\nULES00151 = 600,1700000001\n",
            pc.s("psp/Lumines (USA).cso"),
            pc.s("psp/deleted.iso"),
            pc.s("psp/Gone.txt"),
            pc.s("psp")
        ),
    );
    let g = pc.games();
    assert_eq!(titles(&g), [("PSP", "BROKEN"), ("PSP", "Lumines"), ("PSP", "Real"), ("PSP", "Store Game")]);
    assert_eq!((g[2].0.playtime_secs, g[2].0.last_played), (600, Some(1_700_000_001)));
    assert_eq!(exe(&g[1].1).1, ["--fullscreen", &pc.s("psp/Lumines (USA).cso")]);
}

#[cfg(windows)] // its files hold Windows paths
#[test]
fn rpcs3_discs_and_installed_games() {
    let pc = Pc::new(Os::Windows);
    let r = "drive/Emulation/rpcs3";
    let sfo = |c: &str, id: &str, t: &str| make::sfo(&[("CATEGORY", c), ("TITLE", t), ("TITLE_ID", id)]);
    pc.put(&format!("{r}/rpcs3.exe"), "")
        .put(&format!("{r}/config/games.yml"), format!("BLUS30443: {}\nBLES00001: \"{}\"\nbroken\n", pc.s("ps3/Demon"), pc.s("ps3/none").replace('\\', "\\\\")))
        .put("ps3/Demon/PS3_GAME/PARAM.SFO", sfo("DG", "BLUS30443", "Demon's Souls"))
        .put("ps3/Demon/PS3_GAME/USRDIR/EBOOT.BIN", "")
        .put("ps3/Demon/PS3_GAME/PIC1.PNG", "")
        .put(&format!("{r}/dev_hdd0/game/NPUB30001/PARAM.SFO"), sfo("HG", "NPUB30001", "Flower\nTwo"))
        .put(&format!("{r}/dev_hdd0/game/NPUB30001/USRDIR/EBOOT.BIN"), "")
        .put(&format!("{r}/dev_hdd0/game/BLUS30443/PARAM.SFO"), sfo("GD", "BLUS30443", "Demon's Souls patch"))
        .put(&format!("{r}/dev_hdd0/game/BLUS30443/USRDIR/EBOOT.BIN"), "")
        .put(&format!("{r}/GuiConfigs/persistent_settings.dat"), "[Playtime]\nBLUS30443=120000\n[LastPlayed]\nBLUS30443=2024-05-06\n");
    let g = pc.games();
    assert_eq!(titles(&g), [("PlayStation 3", "Demon's Souls"), ("PlayStation 3", "Flower Two")]);
    assert_eq!((g[0].0.native_id.as_str(), g[0].0.playtime_secs, g[0].0.hero.is_some()), ("ps3.blus30443", 120, true));
    assert!(g[0].0.last_played.is_some_and(|t| (1_714_953_600..1_715_040_000).contains(&t)));
    assert_eq!(exe(&g[0].1).1, ["--no-gui", "--fullscreen", &pc.s("ps3/Demon/PS3_GAME/USRDIR/EBOOT.BIN")]);
}

#[cfg(windows)] // its files hold Windows paths
#[test]
fn portable_pcsx2_with_its_data_in_another_folder() {
    let pc = Pc::new(Os::Windows);
    pc.put("drive/PCSX2/pcsx2-qt.exe", "")
        .put("drive/PCSX2/portable.txt", "../ps2data\r\n")
        .put("drive/ps2data/inis/PCSX2.ini", format!("[GameList]\nRecursivePaths = {}\n", pc.s("ps2")))
        .put("ps2/Okami.iso", "");
    assert_eq!(titles(&pc.games()), [("PlayStation 2", "Okami")]);
}

/// Cemu 2: the time is on the console's drive, not in `settings.xml`.
#[test]
fn cemu_counts_on_the_drive_of_the_console() {
    // 90 minutes, started twice, first on day 8000, last on day 9000 (2024-08-22)
    let stat =
        |id: u64| [id.to_be_bytes().as_slice(), &90u32.to_be_bytes(), &2u16.to_be_bytes(), &8000u16.to_be_bytes(), &9000u16.to_be_bytes(), &[0; 2]].concat();
    let (zelda, splatoon) = (0x0005_0000_1010_1d00, 0x0005_0000_1017_6a00);
    let stats = |n: u32| [n.to_be_bytes().to_vec(), stat(zelda), stat(splatoon), vec![0; 254 * 20]].concat();
    for (os, program, config, data, mlc) in [
        (Os::Linux, "usr/bin/cemu", "home/.config/Cemu", "home/.local/share/Cemu", None),
        (Os::Linux, "flatpak/app/info.cemu.Cemu/x", "home/.var/app/info.cemu.Cemu/config/Cemu", "home/.var/app/info.cemu.Cemu/data/Cemu", None),
        (Os::Macos, "Applications/Cemu.app/Contents/MacOS/Cemu", "home/Library/Application Support/Cemu", "home/Library/Application Support/Cemu", None),
        (Os::Windows, "drive/Cemu/Cemu.exe", "drive/Cemu/portable", "drive/Cemu/portable", None),
        (Os::Windows, "drive/Cemu/Cemu.exe", "home/AppData/Roaming/Cemu", "home/AppData/Roaming/Cemu", Some("wiiu/drive")),
    ] {
        if os == Os::Windows && !cfg!(windows) {
            continue; // its files hold Windows paths
        }
        let pc = Pc::new(os);
        let set = mlc.map(|m| pc.s(m)).unwrap_or_default();
        pc.put(program, "")
            .put(
                &format!("{config}/settings.xml"),
                format!("<content><mlc_path>{set}</mlc_path><GamePaths><Entry>{}</Entry></GamePaths><GameCache></GameCache></content>", pc.s("games")),
            )
            .put(
                &format!("{data}/title_list_cache.xml"),
                format!(
                    "<title_list><title titleId=\"0005000e10176a00\" version=\"1\"><name>Update</name><path>{0}</path></title>\
                     <title titleId=\"0005000010176a00\" version=\"0\"><name>Splatoon</name><path>{0}</path></title></title_list>",
                    pc.s("games/Splatoon.wua")
                ),
            )
            .put(&format!("{}/usr/save/system/pdm/80000001/PlayStats.dat", mlc.map_or(format!("{data}/mlc01"), String::from)), stats(2))
            .put("games/Splatoon.wua", "")
            .put("games/zelda/code/U-King.rpx", "")
            .put(
                "games/zelda/meta/meta.xml",
                "<menu><title_id type=\"hexBinary\">0005000010101D00</title_id><longname_en type=\"string\">Zelda</longname_en></menu>",
            );
        let g = pc.games();
        let got: Vec<_> = g.iter().map(|(g, _)| (g.title.as_str(), g.playtime_secs, g.last_played)).collect();
        assert_eq!(got, [("Splatoon", 5400, Some(1_724_328_000)), ("Zelda", 5400, Some(1_724_328_000))], "{os:?} {config}");
    }
}

#[test]
fn cemu_and_ryujinx() {
    let pc = Pc::new(Os::Linux);
    let (cemu, ryu) = ("home/.config/Cemu", "home/.config/Ryujinx");
    pc.put("home/Applications/Cemu-2.6-x86_64.AppImage", "").put("usr/bin/ryujinx", "");
    let entry = |id: i64, name: &str, p: &str| {
        format!(
            "<Entry><title_id>{id}</title_id><name>{name}</name><path>{}</path><time_played>300</time_played><last_played>1700000002</last_played></Entry>",
            pc.s(p)
        )
    };
    let base = 0x0005_0000_1010_1c00;
    pc.put(
        &format!("{cemu}/settings.xml"),
        format!(
            "<?xml version=\"1.0\"?><content><GamePaths><Entry>{}</Entry></GamePaths><GameCache>{}{}</GameCache></content>",
            pc.s("wiiu"),
            entry(base, "Mario Kart &amp; 8", "wiiu/mk/code/Turbo.rpx"),
            entry(0x0005_000e_1010_1c00, "Update", "wiiu/upd/code/Turbo.rpx")
        ),
    )
    .put("wiiu/mk/code/Turbo.rpx", "")
    .put("wiiu/upd/code/Turbo.rpx", "")
    .put("wiiu/zelda/code/U-King.rpx", "")
    .put(
        "wiiu/zelda/meta/meta.xml",
        "<menu type=\"complex\"><title_id type=\"hexBinary\">0005000010101D00</title_id><longname_en type=\"string\">The Legend\nof Zelda</longname_en></menu>",
    )
    .put("wiiu/Splatoon (EU).wua", "");
    pc.put(&format!("{ryu}/Config.json"), format!(r#"{{"game_dirs":[{}]}}"#, json(&pc.s("switch"))))
        .put("switch/Game One [0100000000010000][v0].nsp", "")
        .put("switch/Game One [0100000000010800][v65536].nsp", "")
        .put("switch/Two.xci", "")
        .put(
            &format!("{ryu}/games/0100000000010000/gui/metadata.json"),
            r#"{"title":"Game One!","timespan_played":"01:00:01","last_played_utc":"2024-01-02T03:04:05Z"}"#,
        );
    let g = pc.games();
    assert_eq!(
        titles(&g),
        [("Nintendo Switch", "Game One!"), ("Nintendo Switch", "Two"), ("Wii U", "The Legend of Zelda"), ("Wii U", "Mario Kart & 8"), ("Wii U", "Splatoon")]
    );
    assert_eq!((g[0].0.playtime_secs, g[0].0.last_played), (3601, Some(1_704_164_645)));
    assert_eq!((g[3].0.playtime_secs, g[3].0.native_id.as_str()), (300, "wiiu.0005000010101c00"));
    assert_eq!(exe(&g[3].1).1, ["-f", "-g", &pc.s("wiiu/mk/code/Turbo.rpx")]);
}

#[test]
fn es_de_with_and_without_its_systems_file() {
    let pc = Pc::new(Os::Linux);
    pc.put("usr/bin/retroarch", "")
        .put("usr/bin/pcsx2-qt", "")
        .put("home/.config/retroarch/retroarch.cfg", "")
        .put("home/.config/retroarch/cores/a_libretro.so", "")
        .put("home/.config/retroarch/cores/b_libretro.so", "")
        .put("home/ES-DE/settings/es_settings.xml", "<?xml version=\"1.0\"?><string name=\"ROMDirectory\" value=\"~/Games/roms\" /><string name=\"MediaDirectory\" value=\"\" />")
        .put(
            "home/ES-DE/custom_systems/es_systems.xml",
            r#"<systemList><system><name>snes</name><command label="First">%EMULATOR_RETROARCH% -L %CORE_RETROARCH%/a_libretro.so %ROM%</command>
               <command label="Second">%EMULATOR_RETROARCH% -L %CORE_RETROARCH%/b_libretro.so %ROM%</command></system></systemList>"#,
        )
        .put("home/Games/roms/snes/One (USA).sfc", "")
        .put("home/Games/roms/snes/sub/Two (USA).sfc", "")
        .put("home/Games/roms/snes/Hidden.sfc", "")
        .put("home/Games/roms/snes/systeminfo.txt", "")
        .put("home/Games/roms/gba/Three.gba", "")
        .put("home/Games/roms/ps2/Set.m3u/Set.m3u", "Set (Disc 1).iso\nSet (Disc 2).iso")
        .put("home/Games/roms/ps2/Set.m3u/Set (Disc 1).iso", "")
        .put("home/Games/roms/arcade/sf2.zip", "")
        .put("home/Games/roms/what/x.sfc", "")
        .put(
            "home/ES-DE/gamelists/snes/gamelist.xml",
            "<?xml version=\"1.0\"?>\n<alternativeEmulator><label>Second</label></alternativeEmulator>\n<gameList><game><path>./One (USA).sfc</path><name>One: The &quot;Game&quot;</name></game>\
             <game><path>./sub/Two (USA).sfc</path><altemulator>First</altemulator></game><game><path>./Hidden.sfc</path><hidden>true</hidden></game><game><path>../../../../etc/none</path></game></gameList>",
        )
        .put("home/ES-DE/downloaded_media/snes/covers/sub/Two (USA).png", "")
        .put("home/ES-DE/downloaded_media/snes/fanart/One (USA).jpg", "");
    let r = pc.read();
    assert_eq!(titles(&r.games), [("PlayStation 2", "Set"), ("Super Nintendo", "One: The \"Game\""), ("Super Nintendo", "Two")]);
    assert_eq!(r.waiting, 1, "no core is known for the Game Boy Advance");
    let core = |i: usize| exe(&r.games[i].1).1[2].to_string();
    assert_eq!((core(1), core(2)), (pc.s("home/.config/retroarch/cores/b_libretro.so"), pc.s("home/.config/retroarch/cores/a_libretro.so")));
    assert!(r.games[2].0.cover.is_some() && r.games[1].0.hero.is_some());
    assert_eq!(exe(&r.games[0].1).1.last().copied(), Some(pc.s("home/Games/roms/ps2/Set.m3u/Set.m3u").as_str()));
}

#[test]
fn emudeck_folders_on_the_steam_deck() {
    let pc = Pc::new(Os::Linux);
    pc.dir("flatpak/app/net.pcsx2.PCSX2")
        .put("home/.config/EmuDeck/settings.sh", format!("#!/bin/bash\nromsPath=\"{}\"\nrm -rf nothing\n", pc.s("sd/Emulation/roms")))
        .put("sd/Emulation/roms/ps2/Ico (Europe).chd", "");
    let g = pc.games();
    assert_eq!(titles(&g), [("PlayStation 2", "Ico")]);
    assert_eq!(exe(&g[0].1).1[..2], ["run", "net.pcsx2.PCSX2"]);
}

#[test]
fn one_file_known_to_two_programs_is_one_game_with_the_best_of_both() {
    let pc = Pc::new(Os::Linux);
    pc.put("usr/bin/pcsx2-qt", "")
        .put("home/.config/PCSX2/inis/PCSX2.ini", format!("[GameList]\nRecursivePaths = {}", pc.s("home/ROMs/ps2")))
        .put("home/ROMs/ps2/SLUS_203.12.Final Fantasy X.iso", "")
        .put(
            "home/.emulationstation/gamelists/ps2/gamelist.xml",
            "<gameList><game><path>./SLUS_203.12.Final Fantasy X.iso</path><name>Final Fantasy Ten</name></game></gameList>",
        );
    let g = pc.games();
    assert_eq!(titles(&g), [("PlayStation 2", "Final Fantasy Ten")]);
    assert_eq!(g[0].0.native_id, "ps2.final-fantasy-x", "the id follows the file, not the wording of a list");
}

#[test]
fn odd_names_keep_apart_and_ids_hold() {
    let pc = Pc::new(Os::Linux);
    let roms = "home/ROMs/ps2";
    pc.put("usr/bin/pcsx2-qt", "").put("home/.config/PCSX2/inis/PCSX2.ini", format!("[GameList]\nPaths = {}", pc.s(roms))).dir("home/ES-DE");
    for n in [
        "ポケモン (Japan)",
        "ドラクエ (Japan)",
        "Ведьмак & Лютик",
        "a'b; $(calc) `x`",
        "日本 (Disc 1)",
        "日本 (Disc 2)",
        "[BIOS] PS2 (USA)",
        "🎮",
        "...",
        "x (Beta)",
        "x (USA)",
    ] {
        pc.put(&format!("{roms}/{n}.iso"), "");
    }
    let g = pc.games();
    let t: Vec<_> = g.iter().map(|g| g.0.title.as_str()).collect();
    assert_eq!(g.len(), 7, "{t:?}");
    let ids: HashSet<_> = g.iter().map(|g| g.0.native_id.clone()).collect();
    assert_eq!(ids.len(), g.len());
    assert!(ids.iter().all(|i| i.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'-'))), "{ids:?}");
    assert_eq!(ids, pc.games().iter().map(|g| g.0.native_id.clone()).collect(), "the same after every scan");
    let x = g.iter().find(|g| g.0.title == "x").unwrap();
    assert!(exe(&x.1).1[3].ends_with("x (USA).iso"), "a finished version before a test one");
}

#[test]
fn ten_thousand_games() {
    let pc = Pc::new(Os::Linux);
    pc.put("usr/bin/retroarch", "").put("home/.config/retroarch/retroarch.cfg", "").put("home/.config/retroarch/cores/a_libretro.so", "").dir("roms");
    let core = pc.s("home/.config/retroarch/cores/a_libretro.so");
    let items: Vec<(String, String)> = (0..10_000).map(|i| (pc.s(&format!("roms/Game {i} (USA).sfc")), format!("Game {i} (USA)"))).collect();
    items.iter().for_each(|i| std::fs::write(&i.0, "").unwrap());
    let list: Vec<_> = items.iter().map(|i| (i.0.clone(), i.1.as_str(), core.clone())).collect();
    pc.put("home/.config/retroarch/playlists/Nintendo - Super Nintendo Entertainment System.lpl", lpl(&list));
    let mut xml = String::from("<gameList>");
    (0..10_000).for_each(|i| xml.push_str(&format!("<game><path>./Game {i} (USA).sfc</path><name>Name {i}</name></game>")));
    pc.put("home/ES-DE/gamelists/snes/gamelist.xml", xml + "</gameList>")
        .put("home/ES-DE/settings/es_settings.xml", format!("<string name=\"ROMDirectory\" value=\"{}\"/>", pc.s("es")));
    pc.dir("es");
    std::fs::rename(pc.at("roms"), pc.at("es/snes")).unwrap();
    std::fs::create_dir_all(pc.at("roms")).unwrap();
    items.iter().for_each(|i| std::fs::write(&i.0, "").unwrap());
    let t = std::time::Instant::now();
    let g = pc.games();
    let took = t.elapsed();
    println!("20 000 files, two lists of 10 000: {} games in {took:?}", g.len());
    assert_eq!(g.len(), 20_000);
    assert!(took.as_secs() < 60, "{took:?}");
}

#[test]
fn a_start_before_the_first_scan_looks_again_and_a_lost_game_says_so() {
    let pc = Pc::new(Os::Linux);
    pc.put("usr/bin/pcsx2-qt", "").put("home/.config/PCSX2/inis/PCSX2.ini", format!("[GameList]\nPaths = {}", pc.s("p"))).put("p/A.iso", "");
    let s = EmulatorSource::new();
    let r = s.scan_env(&pc.env);
    let g = Game::merge(r.games[0].0.clone(), &hex_core::UserState::default());
    assert_eq!((g.id.as_str(), g.system.as_deref()), ("emulators:ps2.a", Some("PlayStation 2")));
    assert_eq!(exe(&s.launch_cmd(&g).unwrap()).0, pc.s("usr/bin/pcsx2-qt"));
    assert!(!s.detect().installed && s.install_cmd(&g).is_err());
}

/// `cargo test --release -p hex-sources -- --ignored --nocapture ten_thousand`: what each scan costs with a very large collection.
#[cfg(windows)]
#[test]
#[ignore = "a measurement, writes 10 000 files"]
fn ten_thousand_games_cost() {
    let pc = Pc::new(Os::Windows);
    let ra = "drive/RetroArch-Win64";
    pc.put(&format!("{ra}/retroarch.exe"), "").put(&format!("{ra}/retroarch.cfg"), "").put(&format!("{ra}/cores/s_libretro.dll"), "");
    let core = pc.s(&format!("{ra}/cores/s_libretro.dll"));
    for (k, sys) in [
        "Nintendo - Super Nintendo Entertainment System",
        "Nintendo - Game Boy Advance",
        "Sega - Mega Drive - Genesis",
        "Sony - PlayStation",
        "Nintendo - Nintendo 64",
    ]
    .iter()
    .enumerate()
    {
        let names: Vec<String> = (0..2000).map(|i| format!("Made Up Quest {k} {i} (USA)")).collect();
        let items: Vec<_> = names
            .iter()
            .map(|n| {
                pc.put(&format!("roms/{k}/{n}.bin"), "").put(&format!("{ra}/thumbnails/{sys}/Named_Boxarts/{n}.png"), "");
                (pc.s(&format!("roms/{k}/{n}.bin")), n.as_str(), core.clone())
            })
            .collect();
        pc.put(&format!("{ra}/playlists/{sys}.lpl"), lpl(&items));
    }
    let mut t: Vec<f64> = (0..5)
        .map(|_| {
            let s = std::time::Instant::now();
            assert_eq!(pc.read().games.len(), 10_000);
            s.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    t.sort_by(f64::total_cmp);
    println!("10 000 emulated games: {:.0} ms ({:.0}-{:.0})", t[2], t[0], t[4]);
}
