//! CrossOver and Whisky bottles (macOS): the Windows games installed in them, and how to start one with one click.
//!
//! A bottle is a Wine prefix (`<bottle>/drive_c`). Games come from two places inside it:
//! * Steam for Windows in the bottle: `drive_c/Program Files (x86)/Steam/steamapps/appmanifest_*.acf` (started through that
//!   Steam with `steam://rungameid/<id>`, so overlay, cloud saves and DRM work);
//! * Start Menu shortcuts (`*.lnk`) of everything else (installers put them there), minus uninstallers, manuals and the
//!   store clients themselves.
//!
//! Starting: CrossOver's own `wine --bottle <name>`, Whisky's Wine with `WINEPREFIX=<bottle>`; both run Wine's `start /unix`
//! on the shortcut (or Steam). Pure file reading; nothing here runs anything. Compiled and tested on every OS.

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

/// Every bottle of CrossOver and Whisky that has a `drive_c` and an installed app to run it.
pub fn find_bottles(home: &Path) -> Vec<Bottle> {
    let exists = |p: &Path| p.exists();
    let mut out = Vec::new();
    if let Some(wine) = crossover_wine(home, &exists) {
        for p in subdirs(&home.join("Library/Application Support/CrossOver/Bottles")) {
            if p.join("drive_c").is_dir() {
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                out.push(Bottle { name, path: p, runner: Runner::CrossOver { wine: wine.clone() } });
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

fn steam_games(b: &Bottle) -> Vec<BottleGame> {
    let c = b.path.join("drive_c");
    let Some(root) = ["Program Files (x86)/Steam", "Program Files/Steam"].iter().map(|r| c.join(r)).find(|p| p.join("steam.exe").is_file()) else {
        return Vec::new();
    };
    let apps = root.join("steamapps");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&apps)
        .map(|r| r.flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("appmanifest_"))).collect())
        .unwrap_or_default();
    files.sort();
    files
        .into_iter()
        .filter_map(|f| {
            let t = std::fs::read_to_string(&f).ok()?;
            let appid: u32 = acf_value(&t, "appid")?.parse().ok()?;
            let name = acf_value(&t, "name").filter(|n| !n.trim().is_empty())?;
            if steam_tool(appid, &name) {
                return None;
            }
            let dir = acf_value(&t, "installdir").map(|d| apps.join("common").join(d));
            Some(BottleGame {
                bottle: b.name.clone(),
                app: b.app(),
                id: format!("{}:{}/steam/{appid}", b.app(), b.name),
                title: name,
                install_dir: dir.filter(|d| d.is_dir()),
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
            Some(BottleGame {
                bottle: b.name.clone(),
                app: b.app(),
                id: format!("{}:{}/{}", b.app(), b.name, rel),
                title: stem,
                install_dir: None,
                size_bytes: None,
                steam_appid: None,
                cmd: start_cmd(b, &l, &[]),
            })
        })
        .collect()
}

/// Every game of one bottle: Steam's first, then the other shortcuts (a game listed by both stays Steam's).
pub fn games_in(b: &Bottle) -> Vec<BottleGame> {
    let mut v = steam_games(b);
    let steam_titles: std::collections::HashSet<String> = v.iter().map(|g| g.title.to_lowercase()).collect();
    v.extend(shortcut_games(b).into_iter().filter(|g| !steam_titles.contains(&g.title.to_lowercase())));
    v
}

/// Every game of every bottle on this Mac.
pub fn all_games(home: &Path) -> Vec<BottleGame> {
    find_bottles(home).iter().flat_map(games_in).collect()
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
        let g = games_in(&b);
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
