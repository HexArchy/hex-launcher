use super::files::{plain_json, survey};
use super::managers::{mods_yml, nexus_name};
use super::*;
use hex_platform::modtools::R2;

struct Box_(PathBuf);

impl Box_ {
    fn new(name: &str) -> Box_ {
        let d = std::env::temp_dir().join(format!("hex-test-mods-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Box_(d)
    }
    fn p(&self, tail: &str) -> PathBuf {
        tail.split('/').fold(self.0.clone(), |p, t| p.join(t))
    }
    fn put(&self, tail: &str, text: &str) -> PathBuf {
        let p = self.p(tail);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p
    }
    fn s(&self, tail: &str) -> String {
        self.p(tail).to_string_lossy().into_owned()
    }
}

impl Drop for Box_ {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn q<'a>(os: Os, dir: &'a Path, title: &'a str, tools: &'a ModTools) -> Query<'a> {
    Query { os, dir: Some(dir), titles: vec![title], steam: None, minecraft: None, tools, takes_args: true, chosen: None, stop: &|| false }
}

fn kind<'a>(r: &'a Report, k: &str) -> &'a Group {
    r.groups.iter().find(|g| g.kind == k).unwrap_or_else(|| panic!("no {k} in {:?}", r.groups))
}
fn names(g: &Group) -> Vec<(&str, bool)> {
    g.mods.iter().map(|m| (m.name.as_str(), m.off)).collect()
}
fn ids(r: &Report) -> Vec<(&str, bool)> {
    r.ways.iter().map(|w| (w.id.as_str(), w.mods)).collect()
}
fn args(r: &Report, id: &str) -> Vec<String> {
    match r.ways.iter().find(|w| w.id == id).and_then(|w| w.start.clone()) {
        Some(Start::Args(a) | Start::LauncherArgs(a) | Start::Program { args: a, .. }) => a,
        o => panic!("{id}: {o:?}"),
    }
}

const ACF: &str = "\"AppWorkshop\"\n{\n\t\"appid\"\t\"294100\"\n\t\"SizeOnDisk\"\t\"3000\"\n\t\"WorkshopItemsInstalled\"\n\t{\n\t\t\"2009463077\"\n\t\t{\n\t\t\t\"size\"\t\t\"1000\"\n\t\t\t\"timeupdated\"\t\t\"1700000000\"\n\t\t}\n\t\t\"818773962\"\n\t\t{\n\t\t\t\"size\"\t\t\"2000\"\n\t\t}\n\t\t\"../x\"\n\t\t{\n\t\t\t\"size\"\t\t\"9\"\n\t\t}\n\t}\n}\n";

#[test]
fn workshop_items_and_their_folder() {
    let b = Box_::new("ws");
    let dir = b.p("lib/steamapps/common/RimWorld");
    std::fs::create_dir_all(&dir).unwrap();
    b.put("lib/steamapps/workshop/appworkshop_294100.acf", ACF);
    b.put("lib/steamapps/workshop/content/294100/2009463077/About.xml", "x");
    let t = ModTools::default();
    for os in [Os::Windows, Os::Linux, Os::Macos] {
        let mut q = q(os, &dir, "RimWorld", &t);
        assert_eq!(look(&q), Report::default(), "only a copy of Steam");
        q.steam = Some(294100);
        let r = look(&q);
        let g = kind(&r, "workshop");
        assert_eq!((g.total, g.bytes, g.always), (2, Some(3000), true));
        assert_eq!(g.mods[0].item.as_deref(), Some("2009463077"));
        assert!(r.ways.is_empty(), "Steam loads them, there is nothing to choose");
        assert_eq!(outside(&q), [Outside { dir: b.p("lib/steamapps/workshop/content/294100"), bytes: Some(3000) }]);
    }
    b.put("lib/steamapps/workshop/appworkshop_294100.acf", "\"AppWorkshop\" { \"Works");
    assert_eq!(look(&Query { steam: Some(294100), ..q(Os::Windows, &dir, "RimWorld", &t) }), Report::default());
}

#[test]
fn mod_organizer_profiles() {
    let b = Box_::new("mo2");
    let dir = b.p("Games/Skyrim");
    b.put("Games/Skyrim/skse64_loader.exe", "x");
    b.put("Games/Skyrim/SkyrimSE.exe", "x");
    let game = dir.to_string_lossy().replace('\\', "\\\\");
    let bin = dir.to_string_lossy().replace('\\', "/");
    let ini = |prof: &str| {
        format!("[General]\ngameName=Skyrim Special Edition\ngamePath=@ByteArray({game})\nselected_profile=@ByteArray({prof})\n[Settings]\nmod_directory=%BASE_DIR%/stuff\n[customExecutables]\nsize=4\n1\\title=Explorer++\n1\\binary=C:/MO2/explorer++.exe\n2\\title=Old\n2\\binary={bin}/gone.exe\n3\\title=SKSE\n3\\binary={bin}/skse64_loader.exe\n3\\hide=false\n4\\title=Skyrim\n4\\binary={bin}/SkyrimSE.exe\n")
    };
    b.put("data/Skyrim SE/ModOrganizer.ini", &ini("Main"));
    b.put(
        "data/Skyrim SE/profiles/Main/modlist.txt",
        "# made by MO2\r\n+SkyUI\r\n-Unofficial Patch\r\n+Look_separator\r\n*DLC: Dawnguard\r\n+\u{202e}Evil\u{7}\r\n",
    );
    b.put("data/Skyrim SE/profiles/Vanilla plus/modlist.txt", "+SkyUI\n");
    b.put("data/Skyrim SE/profiles/-x/modlist.txt", "+SkyUI\n");
    b.put("data/Skyrim SE/stuff/SkyUI/a.esp", "x");
    b.put("data/Fallout/ModOrganizer.ini", "[General]\ngamePath=@ByteArray(C:\\\\Other)\n");
    let exe = b.put("MO2/ModOrganizer.exe", "x");
    let tools = ModTools { mo2: vec![exe.clone()], mo2_data: Some(b.p("data")), ..Default::default() };
    let r = look(&q(Os::Windows, &dir, "Skyrim", &tools));
    let g = kind(&r, "mo2");
    assert_eq!(names(g), [("Evil", false), ("SkyUI", false), ("Unofficial Patch", true)]);
    assert_eq!((g.on, g.total, g.detail.as_deref(), g.folder.as_deref()), (2, 3, Some("Main"), Some(b.p("data/Skyrim SE/stuff").as_path())));
    assert_eq!(ids(&r), [("", false), ("mo2|Skyrim SE|Main", true), ("mo2|Skyrim SE|Vanilla plus", true)], "a profile that looks like an option is left out");
    assert_eq!(args(&r, "mo2|Skyrim SE|Vanilla plus"), ["-i", "Skyrim SE", "-p", "Vanilla plus", "run", "-e", "SKSE"]);
    assert_eq!(outside(&q(Os::Windows, &dir, "Skyrim", &tools)), [Outside { dir: b.p("data/Skyrim SE/stuff"), bytes: None }]);
    // the chosen profile is the one that is shown
    let c = Query { chosen: Some("mo2|Skyrim SE|Vanilla plus"), ..q(Os::Windows, &dir, "Skyrim", &tools) };
    assert_eq!(kind(&look(&c), "mo2").total, 1);

    // a portable instance; the ini names a share for its mods: never opened
    b.put("Port/ModOrganizer.exe", "x");
    b.put("Port/ModOrganizer.ini", &ini("P").replace("%BASE_DIR%/stuff", "//nas.invalid/mods"));
    b.put("Port/profiles/P/modlist.txt", "+A\n");
    let tools = ModTools { mo2: vec![b.p("Port/ModOrganizer.exe")], ..Default::default() };
    let r = look(&q(Os::Windows, &dir, "Skyrim", &tools));
    assert_eq!(args(&r, &format!("mo2|@{}|P", b.s("Port")))[..2], ["-i", ""]);
    assert!(kind(&r, "mo2").folder.is_none() && outside(&q(Os::Windows, &dir, "Skyrim", &tools)).is_empty());
}

#[test]
fn vortex_names_what_it_deployed() {
    let b = Box_::new("vortex");
    let dir = b.p("Stardew Valley");
    b.put("Stardew Valley/StardewModdingAPI.dll", "x");
    b.put("Stardew Valley/StardewModdingAPI.exe", "x");
    b.put("Stardew Valley/StardewModdingAPI.deps.json", r#"{"libraries":{"StardewModdingAPI/4.1.10":{"type":"project"}}}"#);
    b.put("Stardew Valley/Mods/ContentPatcher/manifest.json", r#"{"Name":"Content Patcher","Version":"2.5.0","UniqueID":"Pathoschild.ContentPatcher"}"#);
    b.put("Stardew Valley/Mods/ConsoleCommands/manifest.json", r#"{"Name":"Console Commands","UniqueID":"SMAPI.ConsoleCommands"}"#);
    b.put("Stardew Valley/Mods/Group/Own/manifest.json", "{ // mine\n \"Name\": \"My // mod\", \"Version\": \"1.0\", }");
    b.put("Stardew Valley/Mods/.Resting/manifest.json", "broken");
    let tools = ModTools { vortex: Some(b.p("Vortex.exe")), ..Default::default() };
    let r = look(&q(Os::Windows, &dir, "Stardew Valley", &tools));
    let g = kind(&r, "smapi");
    assert_eq!(names(g), [("Content Patcher", false), ("My // mod", false), ("Resting", true)]);
    assert_eq!((g.detail.as_deref(), g.mods[1].version.as_deref(), g.always), (Some("4.1.10"), Some("1.0"), false));
    assert_eq!(ids(&r), [("", false), ("smapi", true)]);
    assert_eq!(r.ways[1].start, Some(Start::GameExe(b.p("Stardew Valley/StardewModdingAPI.exe"))));
    // elsewhere the installer of SMAPI replaces the start script
    let m = look(&q(Os::Macos, &dir, "Stardew Valley", &tools));
    assert!(m.ways.is_empty() && kind(&m, "smapi").always);

    let staging = b.p("staging");
    b.put("staging/__vortex_staging_folder", r#"{"instance":"i","game":"stardewvalley"}"#);
    let text = serde_json::json!({ "instance": "i", "version": 1, "deploymentMethod": "hardlink_activator", "stagingPath": staging, "targetPath": dir.join("Mods"),
        "files": [{ "relPath": "ContentPatcher\\manifest.json", "source": "Content Patcher-1915-2-5-0-1735689600", "target": "", "time": 1 },
                  { "relPath": "ContentPatcher\\x.dll", "source": "Content Patcher-1915-2-5-0-1735689600", "target": "", "time": 1 }] });
    b.put("Stardew Valley/Mods/vortex.deployment.json", &text.to_string());
    let r = look(&q(Os::Windows, &dir, "Stardew Valley", &tools));
    let v = kind(&r, "vortex");
    assert_eq!((names(v), v.mods[0].version.as_deref()), (vec![("Content Patcher", false)], Some("2.5.0")));
    assert_eq!(v.manager, Some((b.p("Vortex.exe"), vec!["--game".into(), "stardewvalley".into()])));
    assert!(!v.always, "these mods need SMAPI");
    if cfg!(windows) {
        assert_eq!(names(kind(&r, "smapi")), [("My // mod", false), ("Resting", true)], "named once");
    }
    assert_eq!(outside(&q(Os::Windows, &dir, "Stardew Valley", &tools)), [Outside { dir: staging, bytes: None }]);
}

const YML: &str = "- manifestVersion: 1\n  name: denikson-BepInExPack_Valheim\n  authorName: denikson\n  displayName: BepInExPack_Valheim\n  description: >-\n    name: not this\n    enabled: false\n  dependencies: []\n  versionNumber:\n    major: 5\n    minor: 4\n    patch: 2202\n  enabled: true\n- manifestVersion: 1\n  name: 'Some-It''s'\n  versionNumber:\n    major: 1\n    minor: 0\n    patch: 0\n  enabled: false\n";

#[test]
fn r2modman_profiles_start_through_doorstop() {
    let b = Box_::new("r2");
    let dir = b.p("steamapps/common/Valheim");
    b.put("steamapps/common/Valheim/valheim.exe", "x");
    b.put("data/Valheim/profiles/Default/mods.yml", YML);
    b.put("data/Valheim/profiles/Default/BepInEx/core/BepInEx.Preloader.dll", "x");
    b.put("data/Valheim/profiles/Empty/mods.yml", "[]\n");
    b.put("data/RiskOfRain2/profiles/Default/mods.yml", YML);
    let r2 = R2 { id: "r2modman", name: "r2modman", data: b.p("data"), exe: None };
    let tools = ModTools { r2: vec![r2], ..Default::default() };
    let chosen = Some("r2|r2modman|Default");
    let ask = |os| look(&Query { chosen, ..q(os, &dir, "Valheim", &tools) });
    let r = ask(Os::Windows);
    let g = kind(&r, "r2");
    assert_eq!(names(g), [("BepInExPack Valheim", false), ("It's", true)]);
    assert_eq!((g.mods[0].version.as_deref(), g.detail.as_deref(), g.on), (Some("5.4.2202"), Some("Default"), 1));
    assert!(r.ways.is_empty(), "r2modman has not put Doorstop into the game's folder yet");
    b.put("steamapps/common/Valheim/winhttp.dll", "x");
    let dll = b.p("data/Valheim/profiles/Default/BepInEx/core/BepInEx.Preloader.dll").to_string_lossy().into_owned();
    assert_eq!(args(&ask(Os::Windows), "r2|r2modman|Default"), ["--doorstop-enable", "true", "--doorstop-target", &dll]);
    b.put("steamapps/common/Valheim/.doorstop_version", "4.3.0\n");
    assert_eq!(args(&ask(Os::Windows), "r2|r2modman|Default")[..3], ["--doorstop-enabled", "true", "--doorstop-target-assembly"]);
    assert!(ask(Os::Linux).ways.is_empty(), "Wine needs a setting that Hex cannot see");
    let no_args = Query { takes_args: false, ..q(Os::Windows, &dir, "Valheim", &tools) };
    assert!(look(&no_args).ways.is_empty());
    assert_eq!(outside(&no_args)[0].dir, b.p("data/Valheim"));
    let other = b.p("steamapps/common/Valheim 2");
    std::fs::create_dir_all(&other).unwrap();
    assert!(look(&q(Os::Windows, &other, "Valheim 2", &tools)).groups.is_empty());
}

#[test]
fn bepinex_can_be_left_out_for_one_start() {
    let b = Box_::new("bepinex");
    let dir = b.p("steamapps/common/Game");
    b.put("steamapps/common/Game/BepInEx/core/BepInEx.Preloader.dll", "x");
    b.put("steamapps/common/Game/BepInEx/plugins/Big_Mod/manifest.json", r#"{"name":"Big_Mod","version_number":"1.2.3"}"#);
    b.put("steamapps/common/Game/BepInEx/plugins/Small.dll", "x");
    b.put("steamapps/common/Game/BepInEx/plugins/readme.txt", "x");
    b.put("steamapps/common/Game/BepInEx/LogOutput.log", "[Message:   BepInEx] BepInEx 5.4.22.0 - Game (1/1/2024)\n");
    let t = ModTools::default();
    let ask = || look(&q(Os::Windows, &dir, "Game", &t));
    assert!(ask().ways.is_empty(), "without Doorstop nothing loads it");
    b.put("steamapps/common/Game/winhttp.dll", "x");
    b.put(
        "steamapps/common/Game/doorstop_config.ini",
        "[UnityDoorstop]\r\n# Specifies whether\r\nenabled=true\r\ntargetAssembly=BepInEx\\core\\BepInEx.Preloader.dll\r\n",
    );
    let r = ask();
    let g = kind(&r, "bepinex");
    assert_eq!(names(g), [("Big Mod", false), ("Small", false)]);
    assert_eq!((g.detail.as_deref(), g.always), (Some("5.4.22.0"), false));
    assert_eq!(ids(&r), [("off", false), ("", true)]);
    assert_eq!(args(&r, "off"), ["--doorstop-enable", "false"]);
    let l = look(&Query { takes_args: false, ..q(Os::Windows, &dir, "Game", &t) });
    assert!(l.ways.is_empty() && kind(&l, "bepinex").always);
    b.put("steamapps/common/Game/doorstop_config.ini", "[General]\nenabled = false\n");
    assert_eq!(ids(&ask()), [("", false), ("bepinex", true)]);
}

#[test]
fn warnings_are_facts() {
    let b = Box_::new("warn");
    let dir = b.p("steamapps/common/Game");
    b.put("steamapps/common/Game/Proj/Binaries/Win64/ue4ss/UE4SS.dll", "x");
    b.put("steamapps/common/Game/Proj/Binaries/Win64/ue4ss/UE4SS.log", "[2025-01-01 10:00:00] UE4SS - v3.0.1 Beta #0 - Git SHA #abc\n");
    b.put("steamapps/common/Game/Proj/Binaries/Win64/ue4ss/Mods/mods.txt", "Keybinds : 1\nFlyMod : 1\nSlowMod : 0 ; no\n");
    for m in ["Keybinds", "FlyMod", "SlowMod", "shared"] {
        b.put(&format!("steamapps/common/Game/Proj/Binaries/Win64/ue4ss/Mods/{m}/Scripts/main.lua"), "x");
    }
    b.put("steamapps/common/Game/Proj/Content/Paks/~mods/Sword_P.pak", "x");
    b.put("steamapps/common/Game/Proj/Content/Paks/~mods/Sword_P.utoc", "x");
    let t = ModTools::default();
    let ask = || look(&Query { steam: Some(5), ..q(Os::Linux, &dir, "Game", &t) });
    let r = ask();
    assert_eq!((names(kind(&r, "ue4ss")), names(kind(&r, "paks"))), (vec![("FlyMod", false), ("SlowMod", true)], vec![("Sword", false)]));
    assert_eq!(kind(&r, "ue4ss").detail.as_deref(), Some("3.0.1"));
    assert!(r.warnings.is_empty() && r.ways.is_empty());
    b.put("steamapps/common/Game/EasyAntiCheat/EasyAntiCheat_EOS_Setup.exe", "x");
    b.put("steamapps/appmanifest_5.acf", "\"AppState\" { \"appid\" \"5\" \"LastUpdated\" \"1000\" }");
    let w = ask().warnings;
    assert_eq!((w.len(), w[0].kind, w[0].anticheat), (1, "anticheat", Some("Easy Anti-Cheat")), "the loader came after the update");
    b.put("steamapps/appmanifest_5.acf", "\"AppState\" { \"appid\" \"5\" \"LastUpdated\" \"4000000000\" }");
    let w = ask().warnings;
    assert_eq!((w[1].kind, w[1].key.as_str(), w[1].game_at), ("older", "older:UE4SS:4000000000", Some(4_000_000_000)));
}

#[test]
fn redmod_needs_a_mod_and_arguments() {
    let b = Box_::new("redmod");
    let dir = b.p("Cyberpunk 2077");
    b.put("Cyberpunk 2077/tools/redmod/bin/redMod.exe", "x");
    let t = ModTools::default();
    assert!(look(&q(Os::Windows, &dir, "Cyberpunk 2077", &t)).groups.is_empty(), "the tool alone is part of the game");
    b.put("Cyberpunk 2077/mods/Cars/info.json", r#"{"name":"Better Cars","version":"1.1","customSounds":[]}"#);
    let r = look(&q(Os::Linux, &dir, "Cyberpunk 2077", &t));
    assert_eq!((names(kind(&r, "redmod")), args(&r, "redmod")), (vec![("Better Cars", false)], vec!["-modded".to_string()]));
    assert!(look(&Query { takes_args: false, ..q(Os::Windows, &dir, "x", &t) }).ways.is_empty());
}

#[test]
fn minecraft_instances() {
    let b = Box_::new("mc");
    let pack = |uid: &str| format!(r#"{{"components":[{{"uid":"net.minecraft","version":"1.21.1"}},{{"uid":"{uid}","version":"0.16.5"}}],"formatVersion":1}}"#);
    b.put("data/prismlauncher.cfg", "[General]\nInstanceDir=worlds\n");
    b.put("data/worlds/Fab/instance.cfg", "[General]\nname=Cosy world\nlastLaunchTime=1700000000000\n");
    b.put("data/worlds/Fab/mmc-pack.json", &pack("net.fabricmc.fabric-loader"));
    b.put("data/worlds/Fab/minecraft/mods/sodium-0.6.jar", "x");
    b.put("data/worlds/Fab/minecraft/mods/lithium.jar.disabled", "x");
    b.put("data/worlds/Forge/instance.cfg", "InstanceType=OneSix\n");
    b.put("data/worlds/Forge/mmc-pack.json", &pack("net.minecraftforge"));
    b.put("data/worlds/Forge/.minecraft/mods/jei.jar", "x");
    b.put("data/worlds/Plain/instance.cfg", "name=Plain\n");
    b.put("data/worlds/Plain/mmc-pack.json", r#"{"components":[{"uid":"net.minecraft"}]}"#);
    b.put(".minecraft/versions/fabric-loader-0.16.5-1.21.1/x.json", "{}");
    b.put(".minecraft/mods/iris.jar", "x");
    let tools = ModTools { prism: vec![b.p("data")], minecraft: Some(b.p(".minecraft")), ..Default::default() };
    for os in [Os::Windows, Os::Linux, Os::Macos] {
        let ask = Query {
            os,
            dir: None,
            titles: vec!["Minecraft"],
            steam: None,
            minecraft: Some(("prism", Path::new("prismlauncher"))),
            tools: &tools,
            takes_args: false,
            chosen: None,
            stop: &|| false,
        };
        let r = look(&ask);
        let g = kind(&r, "prism");
        assert_eq!((names(g), g.detail.as_deref()), (vec![("sodium-0.6", false), ("lithium", true)], Some("Cosy world · Fabric 0.16.5")));
        assert_eq!(ids(&r), [("", false), ("prism|Fab", true), ("prism|Forge", true)]);
        assert_eq!(args(&r, "prism|Forge"), ["--launch", "Forge"]);
        assert_eq!((kind(&r, "minecraft").name.as_str(), kind(&r, "minecraft").total), ("Fabric", 1));
        assert!(outside(&ask).is_empty());
    }
}

#[test]
fn small_readers() {
    assert_eq!(nexus_name("SkyUI-12604-5-2SE-1234567890"), ("SkyUI".into(), Some("5.2SE".into())));
    assert_eq!(nexus_name("A-B Mod-77-1-1700000000"), ("A-B Mod".into(), Some("1".into())));
    for s in ["Plain", "x-1-2-3", "-", ""] {
        assert_eq!(nexus_name(s).1, None);
    }
    assert!(mods_yml("[]\n").is_empty() && mods_yml("").is_empty() && mods_yml("- \n:\n    major: x\n- name\n").is_empty());
    let v: serde_json::Value = serde_json::from_str(&plain_json("{\"a\": \"//,}\", /* x */ \"b\": [1, 2, ], // y\n}")).unwrap();
    assert_eq!(v, serde_json::json!({ "a": "//,}", "b": [1, 2] }));
    assert!(is_way_id("mo2|a|b") && !is_way_id("a\nb") && !is_way_id(&"x".repeat(601)));
}

#[test]
fn the_walk_has_limits_and_follows_no_link() {
    let b = Box_::new("walk");
    b.put("outside/EasyAntiCheat/x", "x");
    let dir = b.p("game");
    b.put("game/a/b/c/d/e/f/g/EasyAntiCheat.exe", "too deep");
    assert_eq!(survey(&dir, &|| false).anticheat, None);
    #[cfg(unix)]
    std::os::unix::fs::symlink(b.p("outside"), dir.join("link")).unwrap();
    #[cfg(windows)]
    assert!(std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(dir.join("link")).arg(b.p("outside")).output().unwrap().status.success());
    assert_eq!(survey(&dir, &|| false).anticheat, None);
    assert!(files::dir_ok(&dir.join("link")), "a link at a known place counts");
    b.put("game/a/BattlEye/BEClient_x64.dll", "x");
    assert_eq!((survey(&dir, &|| false).anticheat, survey(&dir, &|| true).anticheat), (Some("BattlEye"), None));
    // without the link first: the folder it leads to is not the test's to delete
    #[cfg(windows)]
    std::fs::remove_dir(dir.join("link")).unwrap();
}
