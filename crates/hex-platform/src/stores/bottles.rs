//! CrossOver and Whisky bottles (macOS): the Windows games installed in them, and how to start one with one click.
//!
//! A bottle is a Wine prefix (`<bottle>/drive_c`). Games come from two places inside it:
//! * Steam for Windows in the bottle: `drive_c/Program Files (x86)/Steam/steamapps/appmanifest_*.acf` (started through that
//!   Steam with `steam://rungameid/<id>`, so overlay, cloud saves and DRM work), and the other libraries that Steam names;
//! * Start Menu shortcuts (`*.lnk`) of everything else (installers put them there), minus uninstallers, manuals and the
//!   store clients themselves.
//!
//! Starting: CrossOver's own `wine --bottle <name>`, Whisky's Wine with `WINEPREFIX=<bottle>`; both run Wine's `start /unix`
//! on the shortcut (or Steam). Pure file reading; nothing here runs anything. Compiled and tested on every OS.

use crate::{drives, vdf, winepath};
use hex_core::LaunchCmd;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Runner {
    /// `.../CrossOver.app/Contents/SharedSupport/CrossOver/bin/wine` (takes `--bottle <name>`).
    CrossOver { wine: PathBuf },
    /// Whisky's bundled Wine (`wine64`), pointed at the bottle with `WINEPREFIX`.
    Whisky { wine: PathBuf },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bottle {
    /// CrossOver: the folder name (what `--bottle` takes); Whisky: the name in its Metadata.plist.
    pub name: String,
    pub path: PathBuf,
    pub runner: Runner,
}

impl Bottle {
    /// `crossover` or `whisky`.
    pub fn app(&self) -> &'static str {
        match self.runner {
            Runner::CrossOver { .. } => "crossover",
            Runner::Whisky { .. } => "whisky",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BottleGame {
    pub bottle: String,
    /// `crossover` or `whisky`.
    pub app: &'static str,
    /// Stable inside the library: `<app>:<bottle>/steam/<appid>` or `<app>:<bottle>/<shortcut path inside drive_c>`.
    pub id: String,
    pub title: String,
    pub install_dir: Option<PathBuf>,
    /// The program its shortcut starts, below `install_dir`.
    pub exe_hint: Option<String>,
    pub size_bytes: Option<u64>,
    /// The Steam app id when the game is Steam's (art, store page).
    pub steam_appid: Option<u32>,
    pub cmd: LaunchCmd,
}

const CROSSOVER_APPS: [&str; 2] = ["CrossOver.app", "CrossOver Preview.app"];

/// CrossOver's `wine` launcher script, from the app in /Applications or ~/Applications.
pub fn crossover_wine(home: &Path, exists: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    [PathBuf::from("/Applications"), home.join("Applications")]
        .iter()
        .flat_map(|d| CROSSOVER_APPS.iter().map(move |a| d.join(a).join("Contents/SharedSupport/CrossOver/bin/wine")))
        .find(|p| exists(p))
}

/// Whisky's Wine (it downloads it on first start into its Application Support folder).
pub fn whisky_wine(home: &Path, exists: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    let p = home.join("Library/Application Support/com.isaacmarovitz.Whisky/Libraries/Wine/bin/wine64");
    exists(&p).then_some(p)
}

/// The installed CrossOver / Whisky app bundle (for the launcher button), CrossOver first.
pub fn client_app(home: &Path) -> Option<PathBuf> {
    let dirs = [PathBuf::from("/Applications"), home.join("Applications")];
    dirs.iter().flat_map(|d| CROSSOVER_APPS.iter().chain(["Whisky.app"].iter()).map(move |a| d.join(a))).find(|p| p.join("Contents").is_dir())
}

/// The name a Whisky bottle shows (`<key>name</key><string>...</string>` in Metadata.plist), else its folder name.
pub fn whisky_name(plist: &str) -> Option<String> {
    let at = plist.find("<key>name</key>")?;
    let rest = &plist[at + "<key>name</key>".len()..];
    let s = rest.find("<string>")? + "<string>".len();
    let e = rest[s..].find("</string>")? + s;
    let n = xml_unescape(rest[s..e].trim());
    (!n.is_empty()).then_some(n)
}

fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default();
    v.sort();
    v
}

/// Where CrossOver keeps its bottles: the folder chosen in its settings (`BottleDir`, documented by CodeWeavers), then the usual one.
pub fn crossover_dirs(home: &Path, setting: Option<&str>) -> Vec<PathBuf> {
    let usual = home.join("Library/Application Support/CrossOver/Bottles");
    let own = setting.map(str::trim).and_then(|s| match s.strip_prefix("~/") {
        Some(rest) => Some(home.join(rest)),
        None => s.starts_with('/').then(|| PathBuf::from(s)),
    });
    let mut v: Vec<PathBuf> = own.into_iter().filter(|p| *p != usual).collect();
    v.push(usual);
    v
}

#[cfg(target_os = "macos")]
fn bottle_setting() -> Option<String> {
    crate::unix::run_capture("/usr/bin/defaults", &["read", "com.codeweavers.CrossOver", "BottleDir"], std::time::Duration::from_secs(3))
}

#[cfg(not(target_os = "macos"))]
fn bottle_setting() -> Option<String> {
    None
}

/// Every bottle of CrossOver and Whisky that has a `drive_c` and an installed app to run it. `away` gets the folders on drives that are
/// not connected.
pub fn find_bottles(home: &Path, away: &mut Vec<PathBuf>) -> Vec<Bottle> {
    let exists = |p: &Path| p.exists();
    let mut out: Vec<Bottle> = Vec::new();
    if let Some(wine) = crossover_wine(home, &exists) {
        for dir in crossover_dirs(home, bottle_setting().as_deref()) {
            if drives::is_away(&dir) {
                away.push(dir);
                continue;
            }
            for p in subdirs(&dir) {
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                // CrossOver starts a bottle by its name: the second of two is out of reach
                if p.join("drive_c").is_dir() && !out.iter().any(|b| b.name == name) {
                    out.push(Bottle { name, path: p, runner: Runner::CrossOver { wine: wine.clone() } });
                }
            }
        }
    }
    if let Some(wine) = whisky_wine(home, &exists) {
        for p in subdirs(&home.join("Library/Containers/com.isaacmarovitz.Whisky/Bottles")) {
            if p.join("drive_c").is_dir() {
                let name = std::fs::read_to_string(p.join("Metadata.plist"))
                    .ok()
                    .and_then(|s| whisky_name(&s))
                    .unwrap_or_else(|| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
                out.push(Bottle { name, path: p, runner: Runner::Whisky { wine: wine.clone() } });
            }
        }
    }
    out
}

/// `wine start /unix <target> [args]` for the bottle's runner.
pub fn start_cmd(b: &Bottle, target: &Path, args: &[String]) -> LaunchCmd {
    let mut tail = vec!["start".to_string(), "/unix".to_string(), target.to_string_lossy().into_owned()];
    tail.extend(args.iter().cloned());
    match &b.runner {
        Runner::CrossOver { wine } => {
            let mut a = vec!["--bottle".to_string(), b.name.clone()];
            a.extend(tail);
            LaunchCmd::exe(wine.to_string_lossy(), a)
        }
        Runner::Whisky { wine } => {
            let mut a = vec![format!("WINEPREFIX={}", b.path.to_string_lossy()), wine.to_string_lossy().into_owned()];
            a.extend(tail);
            LaunchCmd::exe("/usr/bin/env", a)
        }
    }
}

/// `"key"  "value"` pairs of a Steam `.acf` (only the flat ones are needed: appid, name, installdir, SizeOnDisk).
pub fn acf_value(text: &str, key: &str) -> Option<String> {
    let needle = format!("\"{}\"", key.to_ascii_lowercase());
    for line in text.lines() {
        let l = line.trim();
        if l.to_ascii_lowercase().starts_with(&needle) {
            let rest = l[needle.len()..].trim();
            let v = rest.strip_prefix('"')?.strip_suffix('"')?;
            return Some(v.replace("\\\\", "\\"));
        }
    }
    None
}

/// Steam's own tools and runtimes, never games.
fn steam_tool(appid: u32, name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    appid == 228980 || n.contains("redistributable") || n.starts_with("proton") || n.starts_with("steam linux runtime") || n.contains("steamworks common")
}

/// At most 1 MiB: these are small files, and another program wrote them.
fn read_small(p: &Path) -> Option<Vec<u8>> {
    let m = std::fs::metadata(p).ok()?;
    (m.is_file() && m.len() <= 1 << 20).then(|| std::fs::read(p).ok())?
}

/// The library folders that the Steam in `root` names, as this computer sees them, `root` first.
fn steam_libraries(b: &Bottle, root: &Path) -> Vec<PathBuf> {
    const MOST: usize = 16;
    let text = read_small(&root.join("steamapps/libraryfolders.vdf")).map(|t| String::from_utf8_lossy(&t).into_owned()).unwrap_or_default();
    let list = vdf::parse_text(&text).ok();
    let named = list.as_ref().and_then(|l| l.get("libraryfolders")).into_iter().flat_map(|l| l.children());
    let mut out = vec![root.to_path_buf()];
    for (key, lib) in named {
        // older clients write the path itself
        let path = lib.as_str().or_else(|| lib.get_str("path")).filter(|_| key.bytes().all(|c| c.is_ascii_digit()));
        let Some(p) = path.and_then(|p| winepath::in_bottle(&b.path, p)) else { continue };
        let low = |p: &Path| p.to_string_lossy().replace('\\', "/").to_lowercase();
        if out.len() < MOST && !out.iter().any(|o| low(o) == low(&p)) {
            out.push(p);
        }
    }
    out
}

fn steam_games(b: &Bottle, is_away: &dyn Fn(&Path) -> bool, away: &mut Vec<PathBuf>) -> Vec<BottleGame> {
    let c = b.path.join("drive_c");
    let Some(root) = ["Program Files (x86)/Steam", "Program Files/Steam"].iter().map(|r| c.join(r)).find(|p| p.join("steam.exe").is_file()) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = Vec::new();
    for lib in steam_libraries(b, &root) {
        if is_away(&lib) {
            away.push(lib);
            continue;
        }
        let own = |p: &PathBuf| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("appmanifest_"));
        let mut here: Vec<PathBuf> = std::fs::read_dir(lib.join("steamapps")).map(|r| r.flatten().map(|e| e.path()).filter(own).collect()).unwrap_or_default();
        here.sort();
        files.extend(here);
    }
    let mut seen = std::collections::HashSet::new();
    files
        .into_iter()
        .filter_map(|f| {
            let t = std::fs::read_to_string(&f).ok()?;
            let appid: u32 = acf_value(&t, "appid")?.parse().ok()?;
            let name = acf_value(&t, "name").filter(|n| !n.trim().is_empty())?;
            if steam_tool(appid, &name) || !seen.insert(appid) {
                return None;
            }
            let dir = acf_value(&t, "installdir").and_then(|d| Some(f.parent()?.join("common").join(d)));
            Some(BottleGame {
                bottle: b.name.clone(),
                app: b.app(),
                id: format!("{}:{}/steam/{appid}", b.app(), b.name),
                title: name,
                install_dir: dir.filter(|d| d.is_dir()),
                exe_hint: None,
                size_bytes: acf_value(&t, "SizeOnDisk").and_then(|s| s.parse().ok()).filter(|n| *n > 0),
                steam_appid: Some(appid),
                cmd: start_cmd(b, &root.join("steam.exe"), &[format!("steam://rungameid/{appid}")]),
            })
        })
        .collect()
}

/// Start Menu entries that are not games: uninstallers, documents, web links, the store clients and Wine's own tools.
pub fn not_a_game(stem: &str) -> bool {
    let n = stem.to_ascii_lowercase();
    const WORDS: [&str; 16] = [
        "uninstall",
        "deinstall",
        "readme",
        "read me",
        "manual",
        "help",
        "website",
        "web site",
        "support",
        "license",
        "eula",
        "release notes",
        "changelog",
        "documentation",
        "settings",
        "config",
    ];
    const CLIENTS: [&str; 10] =
        ["steam", "epic games launcher", "ea", "ea app", "origin", "ubisoft connect", "battle.net", "gog galaxy", "rockstar games launcher", "wine"];
    WORDS.iter().any(|w| n.contains(w)) || CLIENTS.contains(&n.as_str())
}

fn walk_lnk(dir: &Path, depth: u8, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut v: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    v.sort();
    for p in v {
        if p.is_dir() {
            // Steam's folder holds its client and the .url copies of games the Steam reader lists already
            let skip = p.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("steam"));
            if depth > 0 && !skip {
                walk_lnk(&p, depth - 1, out);
            }
        } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
            out.push(p);
        }
    }
}

/// The folder and program a shortcut leads to: only on `C:`, only when it is there, and only when the folder can be the game's own.
fn shortcut_target(c: &Path, link: &Path) -> Option<(PathBuf, String)> {
    let target = crate::lnk::parse_lnk(&read_small(link)?)?.target?;
    let rest = target.strip_prefix("C:\\").or_else(|| target.strip_prefix("c:\\"))?;
    if !rest.to_ascii_lowercase().ends_with(".exe") {
        return None;
    }
    let (folder, _) = rest.rsplit_once('\\')?;
    let folder = folder.trim_matches('\\').to_lowercase();
    if ["", "program files", "program files (x86)", "users", "windows"].contains(&folder.as_str()) || folder.starts_with("windows\\") {
        return None;
    }
    let exe = winepath::find_below(c, rest).filter(|p| p.is_file())?;
    Some((exe.parent()?.to_path_buf(), exe.file_name()?.to_string_lossy().into_owned()))
}

fn shortcut_games(b: &Bottle) -> Vec<BottleGame> {
    let c = b.path.join("drive_c");
    let mut menus = vec![c.join("ProgramData/Microsoft/Windows/Start Menu/Programs")];
    for u in subdirs(&c.join("users")) {
        menus.push(u.join("AppData/Roaming/Microsoft/Windows/Start Menu/Programs"));
        menus.push(u.join("Desktop"));
    }
    let mut links = Vec::new();
    for m in &menus {
        walk_lnk(m, 2, &mut links);
    }
    let mut seen = std::collections::HashSet::new();
    links
        .into_iter()
        .filter_map(|l| {
            let stem = l.file_stem()?.to_string_lossy().trim().to_string();
            if stem.is_empty() || not_a_game(&stem) || !seen.insert(stem.to_lowercase()) {
                return None;
            }
            let rel = l.strip_prefix(&c).ok()?.to_string_lossy().replace('\\', "/");
            let (install_dir, exe_hint) = shortcut_target(&c, &l).unzip();
            Some(BottleGame {
                bottle: b.name.clone(),
                app: b.app(),
                id: format!("{}:{}/{}", b.app(), b.name, rel),
                title: stem,
                install_dir,
                exe_hint,
                size_bytes: None,
                steam_appid: None,
                cmd: start_cmd(b, &l, &[]),
            })
        })
        .collect()
}

/// Every game of one bottle: Steam's first, then the other shortcuts (a game listed by both stays Steam's).
pub fn games_in(b: &Bottle, is_away: &dyn Fn(&Path) -> bool, away: &mut Vec<PathBuf>) -> Vec<BottleGame> {
    let mut v = steam_games(b, is_away, away);
    let steam_titles: std::collections::HashSet<String> = v.iter().map(|g| g.title.to_lowercase()).collect();
    v.extend(shortcut_games(b).into_iter().filter(|g| !steam_titles.contains(&g.title.to_lowercase())));
    v
}

/// Every game of every bottle on this Mac, and the folders with games on drives that are not connected.
pub fn all_games(home: &Path) -> (Vec<BottleGame>, Vec<PathBuf>) {
    let mut away = Vec::new();
    let bottles = find_bottles(home, &mut away);
    let games = bottles.iter().flat_map(|b| games_in(b, &drives::is_away, &mut away)).collect();
    (games, away)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-bottles-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn touch(p: &Path, body: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    }

    #[test]
    fn whisky_names_and_acf_values() {
        let pl = "<dict><key>id</key><string>x</string><key>name</key><string>Games &amp; Co</string></dict>";
        assert_eq!(whisky_name(pl).as_deref(), Some("Games & Co"));
        assert_eq!(whisky_name("<dict/>"), None);
        let acf = "\"AppState\"\n{\n\t\"appid\"\t\t\"1091500\"\n\t\"name\"\t\t\"Cyberpunk 2077\"\n\t\"SizeOnDisk\"\t\t\"70000\"\n\t\"installdir\"\t\t\"Cyberpunk 2077\"\n}";
        assert_eq!(acf_value(acf, "appid").as_deref(), Some("1091500"));
        assert_eq!(acf_value(acf, "sizeondisk").as_deref(), Some("70000"));
        assert_eq!(acf_value(acf, "missing"), None);
    }

    #[test]
    fn where_crossover_keeps_its_bottles() {
        let (home, usual) = (Path::new("/Users/u"), PathBuf::from("/Users/u/Library/Application Support/CrossOver/Bottles"));
        let dirs = |s: Option<&str>| crossover_dirs(home, s);
        assert_eq!(dirs(None), std::slice::from_ref(&usual));
        assert_eq!(dirs(Some("/Volumes/SSD/Bottles\n")), [PathBuf::from("/Volumes/SSD/Bottles"), usual.clone()]);
        assert_eq!(dirs(Some("~/Bottles")), [PathBuf::from("/Users/u/Bottles"), usual.clone()]);
        for s in ["Bottles", "", "~/Library/Application Support/CrossOver/Bottles"] {
            assert_eq!(dirs(Some(s)), std::slice::from_ref(&usual), "{s}");
        }
    }

    /// The least a `.lnk` with a target needs.
    fn lnk(target: &str) -> Vec<u8> {
        let mut b = vec![0u8; 0x4C];
        (b[0], b[0x14]) = (0x4C, 0x2);
        let info = [0x1C + target.len() as u32 + 2, 0x1C, 1, 0, 0x1C, 0, 0x1C + target.len() as u32 + 1];
        b.extend(info.iter().flat_map(|n| n.to_le_bytes()));
        b.extend(target.as_bytes());
        b.extend([0, 0]);
        b
    }

    #[test]
    fn a_shortcut_tells_folder_and_program() {
        let d = tmp("lnk");
        let c = d.join("drive_c");
        for f in ["Games/Moon/Bin/Moon.exe", "Program Files/x.exe", "windows/system32/notepad.exe"] {
            touch(&c.join(f), "");
        }
        let at = |target: &str| {
            std::fs::write(d.join("a.lnk"), lnk(target)).unwrap();
            shortcut_target(&c, &d.join("a.lnk"))
        };
        let (dir, exe) = at(r"C:\GAMES\moon\Bin\moon.EXE").unwrap();
        assert!(dir.join(&exe).is_file() && exe.eq_ignore_ascii_case("moon.exe") && dir.ends_with("Bin") | dir.ends_with("bin"), "{dir:?} {exe}");
        for bad in
            [r"C:\Program Files\x.exe", r"C:\windows\system32\notepad.exe", r"C:\x.exe", r"C:\Games\gone.exe", r"D:\Games\Moon\Bin\Moon.exe", r"C:\Games\Moon"]
        {
            assert_eq!(at(bad), None, "{bad}");
        }
        std::fs::write(d.join("a.lnk"), "no link").unwrap();
        assert_eq!(shortcut_target(&c, &d.join("a.lnk")), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn games_of_every_steam_library() {
        let d = tmp("libs");
        let c = d.join("drive_c");
        let steam = c.join("Program Files (x86)/Steam");
        touch(&steam.join("steam.exe"), "");
        let acf = |id: u32, name: &str| format!("\"AppState\"\n{{\n\"appid\" \"{id}\"\n\"name\" \"{name}\"\n\"installdir\" \"{name}\"\n}}");
        touch(&steam.join("steamapps/appmanifest_10.acf"), &acf(10, "One"));
        touch(&c.join("Lib/steamapps/appmanifest_10.acf"), &acf(10, "One again"));
        touch(&c.join("Lib/steamapps/appmanifest_20.acf"), &acf(20, "Two"));
        touch(&c.join("Lib/steamapps/common/Two/two.exe"), "");
        let b = Bottle { name: "G".into(), path: d.clone(), runner: Runner::CrossOver { wine: PathBuf::from("/A/wine") } };
        let new = r#""libraryfolders" { "contentstatsid" "7" "0" { "path" "C:\\Program Files (x86)\\Steam" } "1" { "path" "C:\\Lib" } "2" { "path" "C:\\Far" } "3" { "path" "Q:\\Lib" } }"#;
        let old = r#""LibraryFolders" { "TimeNextStatsReport" "7" "1" "C:\\Lib" "2" "C:\\Far" }"#;
        for list in [new, old] {
            touch(&steam.join("steamapps/libraryfolders.vdf"), list);
            let mut away = Vec::new();
            let g = steam_games(&b, &|p| p.ends_with("Far"), &mut away);
            assert_eq!(
                g.iter().map(|g| (g.id.as_str(), g.title.as_str())).collect::<Vec<_>>(),
                [("crossover:G/steam/10", "One"), ("crossover:G/steam/20", "Two")]
            );
            assert_eq!(g[1].install_dir, Some(c.join("Lib/steamapps/common/Two")));
            assert_eq!(away, [c.join("Far")]);
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn filters_tools_and_non_games() {
        assert!(steam_tool(228980, "Steamworks Common Redistributables"));
        assert!(!steam_tool(1091500, "Cyberpunk 2077"));
        for s in ["Uninstall Foo", "Steam", "Readme", "EA app", "Battle.net", "Foo Website"] {
            assert!(not_a_game(s), "{s}");
        }
        for s in ["Elden Ring", "The Witcher 3", "Easy Anti Cheat Game"] {
            assert!(!not_a_game(s), "{s}");
        }
    }

    #[test]
    fn reads_steam_and_shortcuts_and_builds_runner_commands() {
        let d = tmp("read");
        let c = d.join("drive_c");
        let steam = c.join("Program Files (x86)/Steam");
        touch(&steam.join("steam.exe"), "");
        touch(
            &steam.join("steamapps/appmanifest_1091500.acf"),
            "\"AppState\"\n{\n\"appid\" \"1091500\"\n\"name\" \"Cyberpunk 2077\"\n\"installdir\" \"Cyberpunk 2077\"\n}",
        );
        touch(&steam.join("steamapps/appmanifest_228980.acf"), "\"AppState\"\n{\n\"appid\" \"228980\"\n\"name\" \"Steamworks Common Redistributables\"\n}");
        let menu = c.join("ProgramData/Microsoft/Windows/Start Menu/Programs");
        touch(&menu.join("Elden Ring/ELDEN RING.lnk"), "");
        touch(&menu.join("Elden Ring/Uninstall ELDEN RING.lnk"), "");
        touch(&menu.join("Steam/Steam.lnk"), "");
        touch(&c.join("users/crossover/Desktop/Cyberpunk 2077.lnk"), "");
        let b = Bottle { name: "Games".into(), path: d.clone(), runner: Runner::CrossOver { wine: PathBuf::from("/A/wine") } };
        let g = games_in(&b, &|_| false, &mut Vec::new());
        let titles: Vec<&str> = g.iter().map(|x| x.title.as_str()).collect();
        assert_eq!(titles, vec!["Cyberpunk 2077", "ELDEN RING"], "Steam's copy wins, tools and uninstallers are out");
        assert_eq!(g[0].id, "crossover:Games/steam/1091500");
        assert_eq!(g[0].steam_appid, Some(1091500));
        match &g[0].cmd {
            LaunchCmd::Exe { exe, args, .. } => {
                assert_eq!(exe, "/A/wine");
                assert_eq!(&args[..4], ["--bottle", "Games", "start", "/unix"]);
                assert!(Path::new(&args[4]).ends_with("Steam/steam.exe"), "{}", args[4]);
                assert_eq!(args[5], "steam://rungameid/1091500");
            }
            _ => panic!("exe"),
        }
        let w = Bottle { name: "W".into(), path: d.clone(), runner: Runner::Whisky { wine: PathBuf::from("/W/wine64") } };
        match start_cmd(&w, &menu.join("Elden Ring/ELDEN RING.lnk"), &[]) {
            LaunchCmd::Exe { exe, args, .. } => {
                assert_eq!(exe, "/usr/bin/env");
                assert_eq!(args[0], format!("WINEPREFIX={}", d.to_string_lossy()));
                assert_eq!(&args[1..4], ["/W/wine64", "start", "/unix"]);
            }
            _ => panic!("exe"),
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
