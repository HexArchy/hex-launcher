//! Detection on realistic folder layouts made of empty files, in the test's own temp folder.

use super::*;

struct Tmp(PathBuf);
impl Tmp {
    fn new(name: &str) -> Tmp {
        let d = std::env::temp_dir().join(format!("hex-folderscan-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Tmp(d)
    }
    fn file(&self, rel: &str) -> PathBuf {
        let p = rel.split('/').fold(self.0.clone(), |a, b| a.join(b));
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, b"").unwrap();
        p
    }
    fn files(&self, list: &str) {
        for f in list.split('|') {
            self.file(f.trim());
        }
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(root: &Path, known: &Known) -> Report {
    scan(root, known, &Limits::default(), &|_| (None, None), &AtomicBool::new(false), &mut |_, _| {})
}

fn slash(s: &str) -> String {
    s.replace('\\', "/")
}

/// folder with its files | title | program | how sure
const LAYOUTS: &[(&str, &str, &str, &str, Sure)] = &[
    ("Hollow Knight", "Hollow Knight.exe|UnityPlayer.dll|UnityCrashHandler64.exe|Hollow Knight_Data/app.info", "Hollow Knight", "Hollow Knight.exe", Sure::High),
    ("HollowKnight.v1.5.78", "hollow_knight.exe|UnityPlayer.dll|hollow_knight_Data/a", "Hollow Knight", "hollow_knight.exe", Sure::High),
    (
        "Hades II (v1.0) [GOG]",
        "Hades2.exe|x64Vk/Hades2.exe|Content/a.pkg|unins000.exe|_CommonRedist/vcredist/VC_redist.x64.exe|CrashReporter.exe",
        "Hades II",
        "Hades2.exe",
        Sure::High,
    ),
    (
        "Stray",
        "Stray.exe|Hk_project/Binaries/Win64/Stray-Win64-Shipping.exe|Engine/Binaries/Win64/CrashReportClient.exe|Engine/Extras/Redist/en-us/UE4PrereqSetup_x64.exe",
        "Stray",
        "Stray.exe",
        Sure::High,
    ),
    ("Sifu", "Sifu/Binaries/Win64/Sifu-Win64-Shipping.exe|Sifu/Content/Paks/pakchunk0.pak", "Sifu", "Sifu/Binaries/Win64/Sifu-Win64-Shipping.exe", Sure::High),
    (
        "The Witcher 3 Wild Hunt",
        "bin/x64/witcher3.exe|bin/x64_dx12/witcher3.exe|REDprelauncher.exe|bin/x64/crashreporter/CrashReporter.exe|content/a.bundle",
        "The Witcher 3 Wild Hunt",
        "bin/x64/witcher3.exe",
        Sure::High,
    ),
    ("Skyrim Special Edition", "SkyrimSE.exe|SkyrimSELauncher.exe|Data/Skyrim.bsa|bink2w64.dll", "Skyrim Special Edition", "SkyrimSE.exe", Sure::High),
    ("Devil May Cry 5", "dmc5.exe|steam_api64.dll|InstallerMessage.exe", "Devil May Cry 5", "dmc5.exe", Sure::High),
    ("Disco_Elysium_v1.2.3", "disco.exe|disco_Data/a|UnityCrashHandler32.exe", "Disco Elysium", "disco.exe", Sure::High),
    ("Crash Bandicoot", "CrashBandicoot.exe|CrashHandler.exe", "Crash Bandicoot", "CrashBandicoot.exe", Sure::High),
    ("Observer", "Observer.exe|ObserverServer.exe|config.exe", "Observer", "Observer.exe", Sure::High),
    ("S.T.A.L.K.E.R. Shadow of Chernobyl", "bin/XR_3DA.exe|bin/dedicated/XR_3DA.exe|fmod.dll|setup.exe", "S.T.A.L.K.E.R. Shadow of Chernobyl", "bin/XR_3DA.exe", Sure::Medium),
    ("Космические рейнджеры", "Rangers.exe|bink2w32.dll|unins000.exe", "Космические рейнджеры", "Rangers.exe", Sure::Medium),
    ("Катана ЗЕРО", "Катана ЗЕРО.exe|data.win", "Катана ЗЕРО", "Катана ЗЕРО.exe", Sure::High),
    ("ゲーム物語", "Game.exe|www/a|package.nw", "ゲーム物語", "Game.exe", Sure::Medium),
    ("Gothic wrapper", "Gothic/system/Gothic.exe|Gothic/system/Spacer_tool.exe", "Gothic", "Gothic/system/Gothic.exe", Sure::High),
    ("Two Doors", "alpha.exe|omega.exe", "Two Doors", "alpha.exe", Sure::Low),
    ("Only Start", "OnlyStart_launcher.exe|a.pak", "Only Start", "OnlyStart_launcher.exe", Sure::Low),
    ("Notes", "abc.exe", "Notes", "abc.exe", Sure::Low),
    ("bin", "Celeste.exe|Celeste_Data/a", "Celeste", "Celeste.exe", Sure::High),
];

#[test]
fn realistic_layouts() {
    let mut bad = Vec::new();
    for (i, (dir, files, title, program, sure)) in LAYOUTS.iter().enumerate() {
        let t = Tmp::new(&format!("lay{i}"));
        for f in files.split('|') {
            t.file(&format!("{dir}/{f}"));
        }
        // a neighbour, so that the folder is one of several
        t.files("Zzz Other/Zzz Other.exe|Zzz Third/readme.txt|Zzz Fourth/readme.txt");
        let r = run(&t.0, &Known::default());
        let got = r.found.iter().find(|f| f.dir == t.0.join(dir)).map(|f| (f.title.clone(), slash(&f.programs[0].rel), f.sure));
        let want = Some((title.to_string(), program.to_string(), *sure));
        if got != want {
            bad.push(format!("{dir}: {got:?}, wanted {want:?}"));
        }
        for f in &r.found {
            for p in &f.programs {
                let n = p.rel.to_lowercase();
                assert!(!["unins", "crashhandler", "redist", "setup", "crashreport"].iter().any(|w| n.contains(w)), "offered: {n}");
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn folders_that_are_not_offered() {
    let t = Tmp::new("skip");
    t.files(
        "Setups/setup_hades_1.38.exe|Setups/setup_hades_1.38-1.bin|Pictures/a.png|SteamLibrary/steamapps/common/Portal/portal.exe|\
         Fortnite/.egstore/a|Fortnite/Fortnite.exe|FC 25/__installer/installerdata.xml|FC 25/FC25.exe|Known/bin/known.exe|Mine/mine.exe|Fine/Fine.exe",
    );
    let known = Known { store_dirs: vec![path_key(&t.0.join("Known"))], custom: vec![path_key(&t.0.join("Mine").join("mine.exe"))], ..Known::default() };
    let r = run(&t.0, &known);
    assert_eq!(r.found.iter().map(|f| f.title.as_str()).collect::<Vec<_>>(), ["Fine"]);
    assert_eq!(r.skipped, Skipped { launcher: 4, added: 1, installer: 1, empty: 1, links: 0, unreadable: 0 });

    // the background check leaves out what was offered before
    let seen = Known { ignore: HashSet::from([path_key(&t.0.join("Fine"))]), ..known };
    assert!(run(&t.0, &seen).found.is_empty());
}

#[test]
fn a_group_folder_a_single_game_and_loose_programs() {
    let t = Tmp::new("group");
    t.files("RPG/Gothic/Gothic.exe|RPG/Risen/bin/Risen.exe|RPG/readme.txt|Hades/Hades.exe|tetris.exe|setup_x.exe");
    let mut got: Vec<(String, Sure)> = run(&t.0, &Known::default()).found.into_iter().map(|f| (f.title, f.sure)).collect();
    got.sort_by(|a, b| a.0.cmp(&b.0));
    let want = [("Gothic", Sure::High), ("Hades", Sure::High), ("Risen", Sure::High), ("tetris", Sure::Low)];
    assert_eq!(got, want.map(|(a, b)| (a.to_string(), b)));

    // the user picked the game's own folder
    let one = Tmp::new("single");
    one.files("Hades/Hades.exe|Hades/steam_api64.dll|Hades/Content/a|Hades/Mods/tool/thing.exe");
    let r = run(&one.0.join("Hades"), &Known::default());
    assert_eq!(r.found.len(), 1);
    assert_eq!((r.found[0].title.as_str(), r.found[0].dir.clone()), ("Hades", one.0.join("Hades")));
}

#[test]
fn gog_description_names_the_game_and_the_program() {
    let t = Tmp::new("gog");
    t.files("a/x.exe|a/b.exe|dos/DOSBOX/dosbox.exe|evil/e.exe|zz/readme");
    let info = |dir: &str, name: &str, path: &str, args: &str| {
        let j = serde_json::json!({"gameId":"1","rootGameId":"1","name":name,"playTasks":[{"isPrimary":true,"type":"FileTask","path":path,"arguments":args}]});
        std::fs::write(t.0.join(dir).join("goggame-1.info"), j.to_string()).unwrap();
    };
    info("a", "Tyrian 2000", "x.exe", "");
    info("dos", "Old Game", "DOSBOX\\dosbox.exe", "-conf \"a b.conf\"");
    info("evil", "Evil", "..\\..\\Windows\\notepad.exe", "");
    let r = run(&t.0, &Known::default());
    let by = |title: &str| r.found.iter().find(|f| f.title == title).unwrap();
    assert_eq!((by("Tyrian 2000").programs[0].rel.as_str(), by("Tyrian 2000").sure), ("x.exe", Sure::High));
    let dos = by("Old Game");
    assert_eq!((dos.sure, dos.why, dos.programs[0].args.clone()), (Sure::Low, Some(Why::Args), vec!["-conf".to_string(), "a b.conf".to_string()]));
    assert_eq!(by("Evil").programs[0].rel, "e.exe", "a path out of the folder is not taken");
}

#[test]
fn limits_cancel_and_a_missing_drive() {
    let t = Tmp::new("limits");
    for i in 0..12 {
        t.file(&format!("Game {i:02}/Game {i:02}.exe"));
    }
    let k = Known::default();
    let v: Versions = &|_| (None, None);
    let r = scan(&t.0, &k, &Limits { folders: 5, ..Limits::default() }, v, &AtomicBool::new(false), &mut |_, _| {});
    assert_eq!((r.found.len(), r.capped), (5, Some(Cap::Folders)));
    let r = scan(&t.0, &k, &Limits { rows: 3, ..Limits::default() }, v, &AtomicBool::new(false), &mut |_, _| {});
    assert_eq!((r.found.len(), r.capped), (3, Some(Cap::Rows)));
    let r = scan(&t.0, &k, &Limits { time: Duration::ZERO, ..Limits::default() }, v, &AtomicBool::new(false), &mut |_, _| {});
    assert_eq!(r.capped, Some(Cap::Time));

    let stop = AtomicBool::new(false);
    let r = scan(&t.0, &k, &Limits::default(), v, &stop, &mut |done, _| {
        if done == 4 {
            stop.store(true, Ordering::Relaxed);
        }
    });
    assert!(r.cancelled && r.found.len() == 4);

    let r = run(&t.0.join("not there"), &k);
    assert!(r.gone && r.found.is_empty());
}

#[test]
fn long_paths_are_read() {
    let t = Tmp::new("long");
    let dir = t.0.join("Long Game").join("a".repeat(120)).join("b".repeat(120));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Long Game.exe"), b"").unwrap();
    t.files("Other/Other.exe|Third/Third.exe");
    let r = run(&t.0, &Known::default());
    let f = r.found.iter().find(|f| f.title == "Long Game").unwrap();
    assert!(f.programs[0].path.to_string_lossy().len() > 260 && f.programs[0].path.is_file());
}

/// A junction back to the parent must be neither followed nor offered.
#[cfg(windows)]
#[test]
fn junctions_are_not_followed() {
    let t = Tmp::new("junction");
    t.files("Real/Real.exe|Other/Other.exe");
    let elsewhere = Tmp::new("junction-target");
    elsewhere.files("Secret/Secret.exe");
    let link = |at: &Path, to: &Path| {
        let ok = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(at).arg(to).output().unwrap().status.success();
        assert!(ok);
    };
    link(&t.0.join("Real").join("loop"), &t.0);
    link(&t.0.join("Linked"), &elsewhere.0.join("Secret"));
    let r = run(&t.0, &Known::default());
    let mut names: Vec<&str> = r.found.iter().map(|f| f.title.as_str()).collect();
    names.sort_unstable();
    assert_eq!((names, r.skipped.links), (vec!["Other", "Real"], 1));
    assert!(r.found.iter().all(|f| f.programs.len() == 1));
    // removed as links, so the clean-up never walks through them
    std::fs::remove_dir(t.0.join("Real").join("loop")).unwrap();
    std::fs::remove_dir(t.0.join("Linked")).unwrap();
}

#[test]
fn titles_are_cleaned() {
    for (from, to) in [
        ("Hades.v1.38290", "Hades"),
        ("Half-Life 2", "Half-Life 2"),
        ("Cyberpunk 2077", "Cyberpunk 2077"),
        ("Stardew_Valley_1.6.15", "Stardew Valley"),
        ("Factorio Build 12345", "Factorio"),
        ("F.E.A.R.", "F.E.A.R."),
        ("Terraria v1.4.4 Windows x64", "Terraria"),
        ("Papers, Please", "Papers, Please"),
        ("[GOG] Fallout 2", "Fallout 2"),
        ("Portal 2 DRM-Free", "Portal 2"),
        ("2048", "2048"),
        ("(Untitled)", "(Untitled)"),
    ] {
        assert_eq!(clean_title(from), to, "{from}");
    }
}

/// Mac games are app bundles: each is one program, nothing inside it is looked at, and only what calls itself a game is ticked.
#[cfg(target_os = "macos")]
#[test]
fn mac_apps_are_programs() {
    let t = Tmp::new("apps");
    t.files("Hades/Hades.app/Contents/MacOS/Hades|Hades/Hades.app/Contents/Resources/tool.exe|Hades/Uninstall Hades.app/Contents/Info.plist");
    t.files("Notes.app/Contents/Info.plist|Celeste.app/Contents/Info.plist");
    std::fs::write(t.0.join("Celeste.app/Contents/Info.plist"), "<string>public.app-category.adventure-games</string>").unwrap();
    std::fs::write(t.0.join("Notes.app/Contents/Info.plist"), "<string>public.app-category.productivity</string>").unwrap();
    let r = run(&t.0, &Known::default());
    let mut got: Vec<_> = r.found.iter().map(|f| (f.title.as_str(), f.programs[0].rel.as_str(), f.programs.len(), f.sure)).collect();
    got.sort_by_key(|g| g.0);
    assert_eq!(got, [("Celeste", "Celeste.app", 1, Sure::Medium), ("Hades", "Hades.app", 1, Sure::High), ("Notes", "Notes.app", 1, Sure::Low)]);
}
