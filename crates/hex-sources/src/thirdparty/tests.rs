//! Detection against fake PCs: one fixture per OS, no real file is touched.

use super::*;
use crate::reg::Uninstall;
use std::collections::{BTreeSet, HashMap};

fn key(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_lowercase()
}

#[derive(Default)]
struct Pc {
    os: Option<Os>,
    env: HashMap<String, String>,
    files: BTreeSet<String>,
    texts: HashMap<String, String>,
    dirs: BTreeSet<String>,
    uninstalls: Vec<Uninstall>,
    appx: Vec<String>,
    handlers: HashMap<String, String>,
    /// Every path given, as written (for the case of names in `list`).
    orig: Vec<String>,
}

impl Pc {
    fn new(os: Os) -> Pc {
        Pc { os: Some(os), ..Default::default() }
    }
    fn env(mut self, k: &str, v: &str) -> Self {
        self.env.insert(k.into(), v.into());
        self
    }
    fn file(mut self, p: &str) -> Self {
        self.orig.push(p.replace('\\', "/"));
        let k = key(Path::new(p));
        let mut cur = k.as_str();
        while let Some((parent, _)) = cur.rsplit_once('/') {
            self.dirs.insert(parent.to_string());
            cur = parent;
        }
        self.files.insert(k);
        self
    }
    fn dir(mut self, p: &str) -> Self {
        self.orig.push(p.replace('\\', "/"));
        self.dirs.insert(key(Path::new(p)));
        self
    }
    fn text(mut self, p: &str, t: &str) -> Self {
        self.texts.insert(key(Path::new(p)), t.into());
        self.file(p)
    }
}

impl Probe for Pc {
    fn os(&self) -> Os {
        self.os.unwrap()
    }
    fn var(&self, name: &str) -> Option<PathBuf> {
        self.env.get(name).map(PathBuf::from)
    }
    fn is_file(&self, p: &Path) -> bool {
        self.files.contains(&key(p))
    }
    fn is_dir(&self, p: &Path) -> bool {
        self.dirs.contains(&key(p))
    }
    fn list(&self, dir: &Path) -> Vec<String> {
        let d = format!("{}/", key(dir));
        let mut v: Vec<String> =
            self.orig.iter().filter(|o| o.to_lowercase().starts_with(&d)).map(|o| o[d.len()..].split('/').next().unwrap().to_string()).collect();
        v.sort();
        v.dedup();
        v
    }
    fn read_text(&self, p: &Path) -> Option<String> {
        self.texts.get(&key(p)).cloned()
    }
    fn uninstalls(&self) -> Vec<Uninstall> {
        self.uninstalls.clone()
    }
    fn handler(&self, scheme: &str) -> Option<PathBuf> {
        self.handlers.get(scheme).map(PathBuf::from)
    }
    fn appx_packages(&self) -> Vec<String> {
        self.appx.clone()
    }
}

fn win() -> Pc {
    Pc::new(Os::Windows)
        .env("HOME", r"C:\Users\Ann")
        .env("APPDATA", r"C:\Users\Ann\AppData\Roaming")
        .env("LOCALAPPDATA", r"C:\Users\Ann\AppData\Local")
        .env("ProgramFiles", r"C:\Program Files")
        .env("ProgramFiles(x86)", r"C:\Program Files (x86)")
}
fn linux() -> Pc {
    Pc::new(Os::Linux).env("HOME", "/home/ann")
}
fn mac() -> Pc {
    Pc::new(Os::MacOs).env("HOME", "/Users/ann")
}

fn ids(pc: &Pc) -> Vec<&'static str> {
    detect_in(pc, GROUPS).into_iter().flat_map(|g| g.launchers.into_iter().map(|l| l.id)).collect()
}

fn cmd(pc: &Pc, id: &str) -> LaunchCmd {
    detect_in(pc, GROUPS)
        .into_iter()
        .flat_map(|g| g.launchers)
        .find(|l| l.id == id)
        .unwrap_or_else(|| panic!("{id} not found"))
        .cmd
        .unwrap_or_else(|| panic!("{id} needs Java"))
}

fn exe(c: &LaunchCmd) -> (&str, &[String]) {
    match c {
        LaunchCmd::Exe { exe, args, .. } => (exe, args),
        other => panic!("not an exe: {other:?}"),
    }
}

#[test]
fn nothing_installed_nothing_listed() {
    for pc in [win(), linux(), mac()] {
        assert!(detect_in(&pc, GROUPS).is_empty());
    }
}

#[test]
fn windows_classic_exe_uninstall_entry_and_store_package() {
    let pc = win().file(r"C:\Program Files (x86)\Minecraft Launcher\MinecraftLauncher.exe");
    assert_eq!(ids(&pc), ["minecraft-launcher"]);
    assert_eq!(exe(&cmd(&pc, "minecraft-launcher")).0, r"C:\Program Files (x86)\Minecraft Launcher\MinecraftLauncher.exe");

    // registered only in the uninstall list, in a folder of the user's choice
    let mut pc = win().file(r"D:\Games\Prism\prismlauncher.exe");
    pc.uninstalls.push(Uninstall { key: "k".into(), name: "Prism Launcher".into(), location: Some(r"D:\Games\Prism".into()), ..Default::default() });
    assert_eq!(exe(&cmd(&pc, "prism")).0, r"D:\Games\Prism\prismlauncher.exe");

    // an entry without a folder falls back to DisplayIcon
    let mut pc = win().file(r"E:\Lunar\Lunar Client.exe");
    pc.uninstalls.push(Uninstall {
        key: "k".into(),
        name: "Lunar Client 3.1".into(),
        icon: Some(r#""E:\Lunar\Lunar Client.exe",0"#.into()),
        ..Default::default()
    });
    assert_eq!(ids(&pc), ["lunar"]);

    // the Microsoft Store / Xbox app package starts through its AppsFolder id
    let mut pc = win();
    pc.appx.push("Microsoft.4297127D64EC6_1.0.18.0_x64__8wekyb3d8bbwe".into());
    pc.appx.push("Microsoft.Other_1.0_x64__8wekyb3d8bbwe".into());
    let c = cmd(&pc, "minecraft-launcher");
    assert_eq!(exe(&c), ("explorer.exe", &["shell:AppsFolder\\Microsoft.4297127D64EC6_8wekyb3d8bbwe!Minecraft".to_string()][..]));
}

#[test]
fn windows_per_user_installs_of_the_modern_launchers() {
    let pc = win()
        .file(r"C:\Users\Ann\AppData\Local\Programs\lunarclient\Lunar Client.exe")
        .file(r"C:\Users\Ann\AppData\Local\Modrinth App\Modrinth App.exe")
        .file(r"C:\Users\Ann\AppData\Local\Programs\CurseForge Windows\CurseForge.exe")
        .file(r"C:\Users\Ann\AppData\Local\Programs\Badlion Client\Badlion Client.exe")
        .file(r"C:\Users\Ann\AppData\Local\Programs\feather-launcher\Feather Launcher.exe")
        .file(r"C:\Users\Ann\AppData\Local\labymodlauncher\LabyModLauncher.exe")
        .file(r"C:\Users\Ann\AppData\Local\Programs\ftb-app\FTB Electron App.exe")
        .file(r"C:\Users\Ann\AppData\Local\Programs\PolyMC\polymc.exe");
    assert_eq!(ids(&pc), ["polymc", "curseforge", "modrinth", "lunar", "badlion", "feather", "labymod", "ftb"]);
}

#[test]
fn tlauncher_exe_is_found_and_its_installer_is_not() {
    let pc = win().file(r"C:\Users\Ann\AppData\Roaming\.minecraft\TLauncher.exe");
    assert_eq!(ids(&pc), ["tlauncher"]);
    // an installer in Downloads proves nothing and must never be started
    let pc = win().file(r"C:\Users\Ann\Downloads\TLauncher-Installer-1.2.exe").dir(r"C:\Users\Ann\AppData\Roaming\.tlauncher");
    assert!(ids(&pc).is_empty());
}

#[test]
fn tlauncher_jar_needs_its_data_folder_and_a_java() {
    let jar = r"C:\Users\Ann\Downloads\TLauncher-2.9.jar";
    // loose jar, no TLauncher data folder: not counted
    assert!(ids(&win().file(jar)).is_empty());
    // data folder but no Java: listed, but it can not start (the UI says "requires Java")
    let pc = win().file(jar).dir(r"C:\Users\Ann\AppData\Roaming\.tlauncher");
    assert_eq!(ids(&pc), ["tlauncher"]);
    assert!(detect_in(&pc, GROUPS)[0].launchers[0].cmd.is_none());
    // the Java Minecraft's own launcher unpacked
    let java = r"C:\Users\Ann\AppData\Roaming\.minecraft\runtime\java-runtime-gamma\windows-x64\java-runtime-gamma\bin\javaw.exe";
    let pc = win().file(jar).dir(r"C:\Users\Ann\AppData\Roaming\.tlauncher").file(java);
    let c = cmd(&pc, "tlauncher");
    let (e, a) = exe(&c);
    assert_eq!(e, java.replace('/', "\\"));
    assert_eq!(a, ["-jar", jar]);
    // JAVA_HOME wins
    let pc = pc.file(r"C:\jdk\bin\javaw.exe").env("JAVA_HOME", r"C:\jdk");
    assert_eq!(exe(&cmd(&pc, "tlauncher")).0, r"C:\jdk\bin\javaw.exe");
}

#[test]
fn windows_system_java_folders() {
    let pc = win().file(r"C:\Users\Ann\AppData\Roaming\.minecraft\TLauncher.jar").file(r"C:\Program Files\Eclipse Adoptium\jdk-17.0.9.9-hotspot\bin\javaw.exe");
    assert_eq!(exe(&cmd(&pc, "tlauncher")).0, r"C:\Program Files\Eclipse Adoptium\jdk-17.0.9.9-hotspot\bin\javaw.exe");
}

#[test]
fn linux_binaries_desktop_files_and_flatpak() {
    let pc = linux()
        .file("/opt/minecraft-launcher/minecraft-launcher")
        .text(
            "/usr/share/applications/org.prismlauncher.PrismLauncher.desktop",
            "[Desktop Entry]\nName=Prism Launcher\nExec=env QT_QPA_PLATFORM=xcb prismlauncher %U\nIcon=org.prismlauncher.PrismLauncher\n[Desktop Action x]\nExec=other\n",
        )
        .dir("/home/ann/.local/share/flatpak/app/com.modrinth.ModrinthApp")
        .dir("/var/lib/flatpak/app/org.polymc.PolyMC");
    assert_eq!(ids(&pc), ["minecraft-launcher", "prism", "polymc", "modrinth"]);
    assert_eq!(exe(&cmd(&pc, "prism")), ("prismlauncher", &[][..]));
    assert_eq!(exe(&cmd(&pc, "modrinth")), ("flatpak", &["run".to_string(), "com.modrinth.ModrinthApp".to_string()][..]));
}

#[test]
fn linux_desktop_exec_with_quotes_and_field_codes() {
    let pc = linux().text("/home/ann/.local/share/applications/curseforge.desktop", "[Desktop Entry]\nExec=\"/opt/Cur Forge/curseforge\" --no-sandbox %U\n");
    assert_eq!(exe(&cmd(&pc, "curseforge")), ("/opt/Cur Forge/curseforge", &["--no-sandbox".to_string()][..]));
}

#[test]
fn linux_tlauncher_jar_through_system_java() {
    let pc = linux().file("/home/ann/Downloads/TLauncher-2.9.jar").dir("/home/ann/.tlauncher").file("/usr/lib/jvm/java-21-openjdk-amd64/bin/java");
    let c = cmd(&pc, "tlauncher");
    assert_eq!(exe(&c), ("/usr/lib/jvm/java-21-openjdk-amd64/bin/java", &["-jar".to_string(), "/home/ann/Downloads/TLauncher-2.9.jar".to_string()][..]));
    // PATH is the last resort
    let pc = linux()
        .file("/home/ann/Downloads/TLauncher-2.9.jar")
        .dir("/home/ann/.tlauncher")
        .file("/opt/j/bin/java")
        .env("PATH", &std::env::join_paths(["/usr/bin", "/opt/j/bin"]).unwrap().to_string_lossy());
    assert_eq!(exe(&cmd(&pc, "tlauncher")).0, "/opt/j/bin/java");
}

#[test]
fn macos_bundles_and_jars() {
    let pc = mac()
        .dir("/Applications/Minecraft.app")
        .dir("/Users/ann/Applications/Prism Launcher.app")
        .dir("/Applications/Lunar Client.app")
        .file("/Users/ann/Downloads/SKlauncher-3.2.jar")
        .file("/Library/Java/JavaVirtualMachines/temurin-17.jdk/Contents/Home/bin/java");
    assert_eq!(ids(&pc), ["minecraft-launcher", "prism", "sklauncher", "lunar"]);
    assert_eq!(exe(&cmd(&pc, "prism")), ("open", &["-a".to_string(), "/Users/ann/Applications/Prism Launcher.app".to_string()][..]));
    assert_eq!(exe(&cmd(&pc, "sklauncher")).0, "/Library/Java/JavaVirtualMachines/temurin-17.jdk/Contents/Home/bin/java");
}

#[test]
fn rules_of_another_os_never_fire() {
    // a Windows-looking tree on a Linux PC, and a Linux-looking one on Windows
    assert!(ids(&linux().file("/home/ann/AppData/Local/Programs/lunarclient/Lunar Client.exe")).is_empty());
    assert!(ids(&win().file("/opt/minecraft-launcher/minecraft-launcher")).is_empty());
}

#[test]
fn group_wire_form_default_and_choice() {
    let pc = linux().file("/usr/bin/minecraft-launcher").file("/usr/bin/prismlauncher");
    let found = detect_in(&pc, GROUPS);
    let g = to_group(&found[0], None);
    assert_eq!((g.id.as_str(), g.name.as_str(), g.current.as_str(), g.chosen), ("minecraft", "Minecraft", "minecraft-launcher", false));
    assert_eq!(g.launchers.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(), ["minecraft-launcher", "prism"]);
    let g = to_group(&found[0], Some("prism"));
    assert_eq!((g.current.as_str(), g.chosen), ("prism", true));
    // a remembered launcher that was uninstalled falls back to the first one
    let g = to_group(&found[0], Some("polymc"));
    assert_eq!((g.current.as_str(), g.chosen), ("minecraft-launcher", false));
    assert!(serde_json::to_string(&g).unwrap().contains("\"launchers\""));
}

#[test]
fn launch_follows_the_choice_and_refuses_unknown_launchers() {
    let pc = linux().file("/usr/bin/minecraft-launcher").file("/usr/bin/prismlauncher");
    let found = detect_in(&pc, GROUPS);
    let dir = std::env::temp_dir().join(format!("hex-tp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ch = Choices::new(Some(dir.join("c.json")));
    assert_eq!(exe(&launch_cmd_for(&found, "minecraft", None, &ch).unwrap()).0, "/usr/bin/minecraft-launcher");
    ch.set("minecraft", "prism").unwrap();
    assert_eq!(ch.get("minecraft").as_deref(), Some("prism"));
    assert_eq!(exe(&launch_cmd_for(&found, "minecraft", None, &ch).unwrap()).0, "/usr/bin/prismlauncher");
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // it may be replaced but not read just now
        let _held = std::fs::File::options().read(true).share_mode(4).open(dir.join("c.json")).unwrap();
        assert!(ch.set("terraria", "x").is_err());
    }
    assert_eq!(ch.get("minecraft").as_deref(), Some("prism"), "one choice more does not cost the others");
    // an explicit launcher overrides the remembered one
    assert_eq!(exe(&launch_cmd_for(&found, "minecraft", Some("minecraft-launcher"), &ch).unwrap()).0, "/usr/bin/minecraft-launcher");
    assert!(launch_cmd_for(&found, "minecraft", Some("lunar"), &ch).is_err());
    assert!(launch_cmd_for(&found, "terraria", None, &ch).is_err());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn table_is_well_formed() {
    let mut seen = BTreeSet::new();
    for g in GROUPS {
        assert!(!g.launchers.is_empty());
        for l in g.launchers {
            assert!(seen.insert(l.id), "duplicate launcher id {}", l.id);
            // every launcher is findable on Windows, and on the other OSes where it has a build we can recognise
            assert!([&l.windows, &l.linux, &l.macos].iter().any(|p| !p.rules.is_empty() || !p.loose.is_empty()), "{} has no rule", l.id);
            // the Windows build is the one every launcher has
            assert!(!l.windows.rules.is_empty() || !l.windows.loose.is_empty(), "{} has no Windows rule", l.id);
        }
    }
    assert!(GROUPS.iter().any(|g| g.id == "minecraft"));
    // the 16 launchers named by the owner
    assert!(GROUPS[0].launchers.len() >= 16);
}

#[test]
fn jar_launcher_without_java_is_listed_as_unavailable() {
    let jar = "/home/ann/Downloads/TLauncher-2.9.jar";
    let pc = linux().file(jar).dir("/home/ann/.tlauncher");
    let found = detect_in(&pc, GROUPS);
    assert_eq!(found.len(), 1);
    assert!(found[0].launchers[0].cmd.is_none());
    let g = to_group(&found[0], None);
    assert!(g.launchers[0].needs_java);
    assert_eq!(g.current, "tlauncher");
    // it can not be started: a plain error, no command
    let ch = Choices::new(None);
    assert!(launch_cmd_for(&found, "minecraft", None, &ch).is_err());
    assert!(launch_cmd_for(&found, "minecraft", Some("tlauncher"), &ch).is_err());
    // the wire form carries the flag
    assert!(serde_json::to_string(&g).unwrap().contains("\"needsJava\":true"));
}

#[test]
fn java_missing_never_hides_a_launcher_that_can_start_and_is_not_the_default() {
    // Prism starts, the TLauncher jar waits for Java: Prism is the default even though TLauncher comes first in the table
    let pc = linux().file("/usr/bin/prismlauncher").file("/home/ann/Downloads/TLauncher-2.9.jar").dir("/home/ann/.tlauncher");
    let found = detect_in(&pc, GROUPS);
    let g = to_group(&found[0], None);
    assert_eq!(g.launchers.iter().map(|l| (l.id.as_str(), l.needs_java)).collect::<Vec<_>>(), [("tlauncher", true), ("prism", false)]);
    assert_eq!((g.current.as_str(), g.chosen), ("prism", false));
    // a remembered launcher that needs Java is not honoured
    assert_eq!(to_group(&found[0], Some("tlauncher")).current, "prism");
    let ch = Choices::new(None);
    assert_eq!(exe(&launch_cmd_for(&found, "minecraft", None, &ch).unwrap()).0, "/usr/bin/prismlauncher");
    // Java appears: the same jar now starts
    let pc = pc.file("/usr/lib/jvm/java-21-openjdk-amd64/bin/java");
    assert!(detect_in(&pc, GROUPS)[0].launchers.iter().all(|l| l.cmd.is_some()));
}

#[test]
fn a_launchable_copy_beats_a_jar_that_needs_java() {
    // both the exe and the jar are there (no Java): the exe starts, the jar is not what is reported
    let pc = win().file(r"C:\Users\Ann\AppData\Roaming\.minecraft\TLauncher.jar").file(r"C:\Users\Ann\AppData\Roaming\.minecraft\TLauncher.exe");
    assert_eq!(exe(&cmd(&pc, "tlauncher")).0, r"C:\Users\Ann\AppData\Roaming\.minecraft\TLauncher.exe");
}

#[test]
fn modrinth_lives_in_local_appdata_not_in_programs() {
    // Tauri 2 NSIS, currentUser: %LOCALAPPDATA%\Modrinth App (winget DefaultInstallLocation)
    assert_eq!(ids(&win().file(r"C:\Users\Ann\AppData\Local\Modrinth App\Modrinth App.exe")), ["modrinth"]);
    assert!(ids(&win().file(r"C:\Users\Ann\AppData\Local\Programs\Modrinth App\Modrinth App.exe")).is_empty());
}

#[test]
fn windows_install_folders_from_the_installers() {
    let pc = win()
        .file(r"C:\Users\Ann\AppData\Local\Programs\PrismLauncher\prismlauncher.exe")
        .file(r"C:\Users\Ann\AppData\Roaming\ATLauncher\ATLauncher.exe")
        .file(r"C:\Users\Ann\AppData\Local\Programs\gdlauncher\GDLauncher.exe")
        .file(r"C:\Program Files\Badlion Client\Badlion Client.exe")
        .file(r"C:\Users\Ann\AppData\Local\Microsoft\WinGet\Packages\MultiMC.MultiMC_Microsoft.Winget.Source_8wekyb3d8bbwe\MultiMC\MultiMC.exe");
    assert_eq!(ids(&pc), ["prism", "multimc", "atlauncher", "gdlauncher", "badlion"]);
    // guessed folders that no installer uses are not looked at
    let pc = win().file(r"C:\Program Files\FTB App\FTB App.exe").file(r"C:\Users\Ann\AppData\Local\Programs\ATLauncher\ATLauncher.exe");
    assert!(ids(&pc).is_empty());
}

#[test]
fn linux_flathub_ids_and_macos_cask_bundles() {
    let pc = linux()
        .dir("/var/lib/flatpak/app/com.overwolf.curseforge")
        .dir("/var/lib/flatpak/app/dev.ftb.ftb-app")
        .dir("/var/lib/flatpak/app/net.labymod.LabyMod")
        .dir("/var/lib/flatpak/app/com.lunarclient.LunarClient")
        .dir("/var/lib/flatpak/app/ch.tlaun.TL");
    assert_eq!(ids(&pc), ["tlauncher", "curseforge", "lunar", "labymod", "ftb"]);
    // no Flathub app exists for GDLauncher
    assert!(ids(&linux().dir("/var/lib/flatpak/app/org.gdlauncher.GDLauncher")).is_empty());
    let pc = mac()
        .dir("/Applications/Laby Launcher.app")
        .dir("/Applications/FTB Electron App.app")
        .dir("/Applications/Badlion Client.app")
        .dir("/Applications/Modrinth App.app");
    assert_eq!(ids(&pc), ["modrinth", "badlion", "labymod", "ftb"]);
    // the "Feather" cask is a Bitcoin wallet, not the Minecraft client
    assert!(ids(&mac().dir("/Applications/Feather.app")).is_empty());
}

#[test]
fn roblox_and_its_bootstrappers() {
    let player = r"C:\Users\Ann\AppData\Local\Roblox\Versions\version-abc\RobloxPlayerBeta.exe";
    let strap = r"C:\Users\Ann\AppData\Local\Bloxstrap\Bloxstrap.exe";
    let mut pc = win().file(player);
    assert!(ids(&pc).is_empty(), "a left-over version nobody registered");
    pc.handlers.insert("roblox-player".into(), player.into());
    assert_eq!(ids(&pc), ["roblox"]);
    assert!(matches!(cmd(&pc, "roblox"), LaunchCmd::Exe { exe, args, .. } if exe == player && args.is_empty()));
    // Bloxstrap takes the links over; it shows a menu unless told to play
    let mut pc = pc.file(strap);
    pc.handlers.insert("roblox-player".into(), strap.into());
    assert_eq!(ids(&pc), ["bloxstrap"]);
    assert!(matches!(cmd(&pc, "bloxstrap"), LaunchCmd::Exe { exe, args, .. } if exe == strap && args == ["-player"]));
    // the registered program is gone
    let mut pc = win();
    pc.handlers.insert("roblox-player".into(), player.into());
    assert!(ids(&pc).is_empty());
    assert_eq!(ids(&mac().dir("/Applications/Roblox.app")), ["roblox"]);
    assert_eq!(ids(&linux().dir("/home/ann/.local/share/flatpak/app/org.vinegarhq.Sober")), ["roblox"]);
}
