//! The user's own folders and the places capture programs write to. [`KnownFolders`] is plain data built by one pure rule per OS,
//! so the rules are tested everywhere; the adapters only fetch what they need (environment, registry, `user-dirs.dirs`).

use crate::caps::Support;
use crate::platform::Os;
use std::path::{Path, PathBuf};

/// What this computer calls the well-known folders. `None` or empty: the OS has no such thing, or it is on a network share.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KnownFolders {
    pub home: Option<PathBuf>,
    /// Where programs keep settings: `%APPDATA%`, `$XDG_CONFIG_HOME`, `~/Library/Application Support`.
    pub config: Option<PathBuf>,
    /// Data of programs on this computer only: `%LOCALAPPDATA%`, `$XDG_DATA_HOME`, `~/Library/Application Support`.
    pub local: Option<PathBuf>,
    /// State of programs: `$XDG_STATE_HOME`; elsewhere the same as `local`.
    pub state: Option<PathBuf>,
    pub documents: Option<PathBuf>,
    /// Windows only.
    pub saved_games: Option<PathBuf>,
    pub desktop: Option<PathBuf>,
    pub downloads: Option<PathBuf>,
    pub pictures: Option<PathBuf>,
    pub music: Option<PathBuf>,
    pub videos: Option<PathBuf>,
    /// `%PUBLIC%`. Windows only.
    pub public: Option<PathBuf>,
    /// `%ProgramData%`. Windows only.
    pub program_data: Option<PathBuf>,
    /// Where programs are installed for everybody.
    pub programs: Vec<PathBuf>,
    /// Belongs to the OS: nothing in it is ever the user's.
    pub system: Vec<PathBuf>,
    /// More folders that hold data of many programs, so none of them is one game's.
    pub crowded: Vec<PathBuf>,
}

/// Folders of capture programs that say themselves where they write. `None`: the usual place below [`KnownFolders::videos`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CaptureFolders {
    /// Capture programs of this OS put their files into the videos folder. False on macOS and Linux, where
    /// only Steam's own captures are read: `~/Movies` and `~/Videos` hold the user's own films.
    pub in_videos: bool,
    pub gamebar: Option<PathBuf>,
    pub nvidia: Option<PathBuf>,
    /// Where the system itself puts a picture of the screen (Win+PrtScn, the screenshot tool of the desktop).
    pub screenshots: Option<PathBuf>,
    /// GOG Galaxy: a folder per game.
    pub gog: Option<PathBuf>,
    /// Ubisoft Connect, under each of its names: a folder per game.
    pub ubisoft: Vec<PathBuf>,
    /// Medal: `Clips/<game>`.
    pub medal: Vec<PathBuf>,
}

/// The folders the programs document for themselves. `shots`: the system's own, when it says so.
pub fn windows_captures(k: &KnownFolders, drive: &Path, shots: Option<PathBuf>) -> CaptureFolders {
    let pictures = |n: &str| k.pictures.as_ref().map(|p| p.join(n));
    CaptureFolders {
        in_videos: true,
        gamebar: None,
        nvidia: None,
        screenshots: shots.or_else(|| pictures("Screenshots")),
        gog: k.documents.as_ref().map(|d| d.join("GOG Galaxy").join("Screenshots")),
        ubisoft: ["Ubisoft Connect", "UbisoftConnect", "Uplay"].into_iter().filter_map(pictures).collect(),
        medal: [Some(drive.join("Medal")), k.videos.as_ref().map(|v| v.join("Medal"))].into_iter().flatten().collect(),
    }
}

/// macOS asks the user before a program reads the desktop, the documents or the downloads. A gallery must not cause that question, so
/// screenshots are read only when the user moved them to a folder of their own.
pub fn macos_screenshots(location: &str, k: &KnownFolders) -> Option<PathBuf> {
    let l = location.trim();
    let p = match l.strip_prefix("~/") {
        Some(rest) => k.home.as_ref()?.join(rest),
        None => PathBuf::from(l),
    };
    let asks = [&k.desktop, &k.documents, &k.downloads].into_iter().flatten().any(|d| p.starts_with(d));
    (p.has_root() && !asks && k.home.as_ref() != Some(&p)).then_some(p)
}

pub trait UserFolders: Send + Sync {
    fn support(&self) -> Support {
        Support::Full
    }
    fn known(&self) -> KnownFolders;
    fn captures(&self) -> CaptureFolders {
        CaptureFolders::default()
    }
}

/// A fixed answer (tests, and systems without redirected folders).
#[derive(Debug, Clone, Default)]
pub struct FixedFolders(pub KnownFolders, pub CaptureFolders);

impl UserFolders for FixedFolders {
    fn known(&self) -> KnownFolders {
        self.0.clone()
    }
    fn captures(&self) -> CaptureFolders {
        self.1.clone()
    }
}

pub type Env<'a> = &'a dyn Fn(&str) -> Option<PathBuf>;

/// The real environment. Empty and relative values count as unset.
pub fn process_env(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from).filter(|p| p.is_absolute())
}

fn no_share(p: &Path) -> bool {
    let s = p.to_string_lossy();
    !s.starts_with(r"\\") || s.starts_with(r"\\?\") && !s.to_ascii_uppercase().starts_with(r"\\?\UNC\")
}

/// Windows. `env("SystemDrive")` is a full path (`C:\`). `shell`: a value of `Explorer\User Shell Folders`, expanded (OneDrive and the user move these folders).
pub fn windows(env: Env, shell: Env) -> KnownFolders {
    let home = env("USERPROFILE");
    let below = |n: &str| home.as_ref().map(|h| h.join(n));
    let user = |value: &str, usual: &str| shell(value).filter(|p| no_share(p)).or_else(|| below(usual));
    let drive = env("SystemDrive").unwrap_or_else(|| PathBuf::from("C:\\"));
    KnownFolders {
        config: env("APPDATA").or_else(|| below("AppData\\Roaming")),
        local: env("LOCALAPPDATA").or_else(|| below("AppData\\Local")),
        state: env("LOCALAPPDATA").or_else(|| below("AppData\\Local")),
        documents: user("Personal", "Documents"),
        saved_games: user("{4C5C32FF-BB9D-43B0-B5B4-2D72E54EAAA4}", "Saved Games"),
        desktop: user("Desktop", "Desktop"),
        downloads: user("{374DE290-123F-4565-9164-39C4925E467B}", "Downloads"),
        pictures: user("My Pictures", "Pictures"),
        music: user("My Music", "Music"),
        // read for captures, where a share is refused later with everything else that is not a local folder
        videos: shell("My Video").or_else(|| below("Videos")),
        public: env("PUBLIC"),
        program_data: Some(env("ProgramData").unwrap_or_else(|| drive.join("ProgramData"))),
        programs: vec![
            env("ProgramFiles").unwrap_or_else(|| drive.join("Program Files")),
            env("ProgramFiles(x86)").unwrap_or_else(|| drive.join("Program Files (x86)")),
        ],
        system: vec![env("SystemRoot").unwrap_or_else(|| drive.join("Windows"))],
        crowded: ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"].iter().filter_map(|k| env(k)).collect(),
        home,
    }
}

/// Linux. `user_dirs`: the text of `~/.config/user-dirs.dirs` (the folders have translated names, `~/Видео`).
pub fn linux(home: Option<PathBuf>, env: Env, user_dirs: &str) -> KnownFolders {
    let below = |n: &str| home.as_ref().map(|h| h.join(n));
    let dir = |key: &str, usual: &str| home.as_deref().and_then(|h| user_dir(user_dirs, key, h)).or_else(|| below(usual));
    KnownFolders {
        config: env("XDG_CONFIG_HOME").or_else(|| below(".config")),
        local: env("XDG_DATA_HOME").or_else(|| below(".local/share")),
        state: env("XDG_STATE_HOME").or_else(|| below(".local/state")),
        documents: dir("DOCUMENTS", "Documents"),
        desktop: dir("DESKTOP", "Desktop"),
        downloads: dir("DOWNLOAD", "Downloads"),
        pictures: dir("PICTURES", "Pictures"),
        music: dir("MUSIC", "Music"),
        videos: dir("VIDEOS", "Videos"),
        programs: vec!["/opt".into()],
        system: vec!["/usr".into(), "/etc".into(), "/proc".into(), "/sys".into(), "/dev".into(), "/boot".into()],
        crowded: [below(".var/app"), below(".local")].into_iter().flatten().collect(),
        home,
        ..Default::default()
    }
}

/// `XDG_VIDEOS_DIR="$HOME/Видео"`. A folder switched off is written as the home folder itself.
fn user_dir(text: &str, key: &str, home: &Path) -> Option<PathBuf> {
    let want = format!("XDG_{key}_DIR=");
    let v = text.lines().find_map(|l| l.trim().strip_prefix(want.as_str()))?.trim().trim_matches('"').replace("\\\"", "\"");
    let p = match v.strip_prefix("$HOME") {
        Some(rest) => home.join(rest.trim_start_matches('/')),
        None => PathBuf::from(&v),
    };
    (p.has_root() && p != home && p != home.join("")).then_some(p)
}

pub fn macos(home: Option<PathBuf>) -> KnownFolders {
    let below = |n: &str| home.as_ref().map(|h| h.join(n));
    let support = below("Library/Application Support");
    KnownFolders {
        config: support.clone(),
        local: support.clone(),
        state: support,
        documents: below("Documents"),
        desktop: below("Desktop"),
        downloads: below("Downloads"),
        pictures: below("Pictures"),
        music: below("Music"),
        videos: below("Movies"),
        programs: ["/Applications".into()].into_iter().chain(below("Applications")).collect(),
        system: vec!["/System".into(), "/usr".into()],
        crowded: ["Preferences", "Containers", "Group Containers", "Mobile Documents", "CloudStorage"]
            .iter()
            .filter_map(|d| below(&format!("Library/{d}")))
            .collect(),
        home,
        ..Default::default()
    }
}

impl KnownFolders {
    /// Every folder that holds things of many programs or of the user: never one game's own.
    pub fn shared(&self) -> Vec<PathBuf> {
        let one = [
            &self.home,
            &self.config,
            &self.local,
            &self.state,
            &self.documents,
            &self.saved_games,
            &self.desktop,
            &self.downloads,
            &self.pictures,
            &self.music,
            &self.videos,
            &self.public,
            &self.program_data,
        ];
        one.into_iter().flatten().chain(&self.programs).chain(&self.crowded).cloned().collect()
    }
}

/// `%NAME%` parts of a REG_EXPAND_SZ value; `None` when one is unknown or the result is no full path.
pub fn expand_percent(v: &str, env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let mut out = String::new();
    for (i, part) in v.split('%').enumerate() {
        if i % 2 == 1 {
            out.push_str(&env(part)?);
        } else {
            out.push_str(part);
        }
    }
    let b = out.as_bytes();
    let full = out.starts_with(r"\\") || b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/');
    full.then(|| PathBuf::from(out))
}

/// The usual folders of `os` below `home`, for tests.
pub fn usual(os: Os, home: &Path) -> KnownFolders {
    let none = |_: &str| None;
    match os {
        Os::Windows => windows(&|k| (k == "USERPROFILE").then(|| home.to_path_buf()), &none),
        Os::Linux => linux(Some(home.into()), &none, ""),
        Os::Macos => macos(Some(home.into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_follows_moved_folders_but_not_to_a_share() {
        let env = |k: &str| match k {
            "USERPROFILE" => Some(PathBuf::from(r"C:\Users\u")),
            "APPDATA" => Some(PathBuf::from(r"C:\Users\u\AppData\Roaming")),
            _ => None,
        };
        let shell = |k: &str| match k {
            "Personal" => Some(PathBuf::from(r"D:\OneDrive\Документы")),
            "{4C5C32FF-BB9D-43B0-B5B4-2D72E54EAAA4}" => Some(PathBuf::from(r"\\nas\u\Saved Games")),
            _ => None,
        };
        let k = windows(&env, &shell);
        assert_eq!(k.documents.unwrap(), Path::new(r"D:\OneDrive\Документы"));
        assert_eq!(k.saved_games.unwrap(), Path::new(r"C:\Users\u").join("Saved Games"));
        assert_eq!(k.videos.unwrap(), Path::new(r"C:\Users\u").join("Videos"));
        assert_eq!(k.system, [Path::new("C:\\").join("Windows")]);
    }

    #[test]
    fn linux_reads_translated_folder_names() {
        let t = "# comment\nXDG_VIDEOS_DIR=\"$HOME/Видео\"\nXDG_MUSIC_DIR=\"$HOME/\"\nXDG_DOWNLOAD_DIR=\"/data/dl\"\n";
        let k = linux(Some("/home/u".into()), &|k| (k == "XDG_STATE_HOME").then(|| "/s".into()), t);
        assert_eq!(k.videos.unwrap(), Path::new("/home/u/Видео"));
        assert_eq!(k.downloads.unwrap(), Path::new("/data/dl"));
        assert_eq!(k.music.unwrap(), Path::new("/home/u/Music"), "switched off");
        assert_eq!((k.config.unwrap(), k.state.unwrap()), ("/home/u/.config".into(), "/s".into()));
    }

    #[test]
    fn capture_programs_and_the_folders_macos_guards() {
        let k = usual(Os::Windows, Path::new("/u"));
        let c = windows_captures(&k, Path::new("/"), None);
        assert_eq!(c.screenshots.unwrap(), Path::new("/u").join("Pictures").join("Screenshots"));
        assert_eq!(c.medal, [Path::new("/Medal").to_path_buf(), Path::new("/u").join("Videos").join("Medal")]);
        assert_eq!((c.gog.is_some(), c.ubisoft.len()), (true, 3));
        let k = usual(Os::Macos, Path::new("/Users/u"));
        assert_eq!(macos_screenshots("~/Pictures/Shots\n", &k).unwrap(), Path::new("/Users/u/Pictures/Shots"));
        for guarded in ["~/Desktop", "/Users/u/Documents/Shots", "~/Downloads", "", "/Users/u", "Shots"] {
            assert!(macos_screenshots(guarded, &k).is_none(), "{guarded}");
        }
    }

    #[test]
    fn mac_folders_and_registry_text() {
        let k = usual(Os::Macos, Path::new("/Users/u"));
        assert_eq!(k.config.as_deref(), Some(Path::new("/Users/u/Library/Application Support")));
        assert!(k.shared().contains(&PathBuf::from("/Users/u/Library/Mobile Documents")) && k.saved_games.is_none());
        let env = |k: &str| (k == "USERPROFILE").then(|| r"C:\Users\u".to_string());
        assert_eq!(expand_percent(r"%USERPROFILE%\Videos", &env).unwrap(), Path::new(r"C:\Users\u\Videos"));
        assert!(expand_percent(r"%NOPE%\x", &env).is_none() && expand_percent("Videos", &env).is_none());
    }
}
