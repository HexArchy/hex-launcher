//! Finds the games in a folder of DRM-free games: one proposal per subfolder with a title, the program to start and how sure
//! the guess is. Nothing is run. Only names, sizes, `goggame-*.info` files and (through the caller) the version resource of the
//! few best programs are read. Links and junctions are never followed.

use crate::custom::{clean_stem, is_interpreter, usable, GENERIC_DIRS};
use serde::{Deserialize, Serialize};
use std::collections::{HashSet, VecDeque};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct Limits {
    pub folders: usize,
    pub rows: usize,
    /// Levels below a game's folder. Unreal inside a wrapper folder needs four.
    pub depth: usize,
    pub entries_per_folder: usize,
    pub time: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { folders: 2000, rows: 500, depth: 4, entries_per_folder: 6000, time: Duration::from_secs(60) }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Sure {
    High,
    Medium,
    Low,
}

/// The main reason a row is not certain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Why {
    /// Several programs fit about equally well.
    Several,
    /// The program is not named like the folder.
    Name,
    /// Only a launcher, a tool or a settings program was found.
    Launcher,
    /// Nothing in the folder looks like a game.
    NotGame,
    /// It starts with arguments, which the user has to see first.
    Args,
    /// A single program outside of any game folder.
    Loose,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub path: PathBuf,
    /// Relative to the game's folder, for display.
    pub rel: String,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// The game's folder, or the program itself for a loose one.
    pub dir: PathBuf,
    pub title: String,
    /// Best first.
    pub programs: Vec<Program>,
    pub sure: Sure,
    pub why: Option<Why>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Skipped {
    pub launcher: u32,
    pub added: u32,
    pub installer: u32,
    pub empty: u32,
    pub links: u32,
    pub unreadable: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Cap {
    Folders,
    Rows,
    Time,
}

#[derive(Debug, Clone, Default)]
pub struct Report {
    pub found: Vec<Found>,
    pub skipped: Skipped,
    pub capped: Option<Cap>,
    pub cancelled: bool,
    /// The folder went away (drive unplugged): the result says nothing about what is in it.
    pub gone: bool,
}

/// What the library already has.
#[derive(Debug, Clone, Default)]
pub struct Known {
    /// Install folders the store sources report ([`path_key`]).
    pub store_dirs: Vec<String>,
    /// Programs of the custom games ([`path_key`]).
    pub custom: Vec<String>,
    /// Folders to leave out (already offered), used by the background check ([`path_key`]).
    pub ignore: HashSet<String>,
    /// Folders to look at last (offered before): a capped search then gets further each time ([`path_key`]).
    pub last: HashSet<String>,
}

pub type Versions<'a> = &'a dyn Fn(&Path) -> (Option<String>, Option<String>);

/// One spelling per path: no `\\?\`, one kind of slash, no trailing one, lower case.
pub fn path_key(p: &Path) -> String {
    let s = p.to_string_lossy();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s).replace('/', "\\").to_lowercase();
    s.trim_end_matches('\\').to_string()
}

/// Is `a` the folder `b` or inside it (both [`path_key`])?
pub fn within(a: &str, b: &str) -> bool {
    !b.is_empty() && a.strip_prefix(b).is_some_and(|r| r.is_empty() || r.starts_with('\\'))
}

// ------------------------------------------------------------------ names

fn compact(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// "UnityCrashHandler64" -> unity, crash, handler, 64.
fn tokens(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let cs: Vec<char> = s.chars().collect();
    for (i, &c) in cs.iter().enumerate() {
        if !c.is_alphanumeric() {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            continue;
        }
        if let Some(&p) = i.checked_sub(1).and_then(|j| cs.get(j)) {
            let camel = p.is_lowercase() && c.is_uppercase();
            // "HTMLEditor": the last capital starts the word
            let run = p.is_uppercase() && c.is_uppercase() && cs.get(i + 1).is_some_and(|n| n.is_lowercase());
            let digit = p.is_alphanumeric() && p.is_ascii_digit() != c.is_ascii_digit();
            if (camel || run || digit) && !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        }
        cur.extend(c.to_lowercase());
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

const INSTALL_WORDS: &[&str] = &["setup", "install", "installer", "installation"];
/// Parts of names (letters and digits only) no game program has.
const HARD: &[&str] = &[
    "uninst",
    "unins0",
    "crashhandler",
    "crashreport",
    "crashpad",
    "crashsender",
    "crashdump",
    "bssndrpt",
    "redist",
    "dxsetup",
    "dxwebsetup",
    "dotnetfx",
    "ndp4",
    "prereq",
    "oalinst",
    "physxsystem",
    "easyanticheat",
    "beservice",
    "battleye",
    "subprocess",
    "webengineprocess",
    "webhelper",
    "errorreport",
    "overlayui",
    "touchup",
    "createdump",
    "notificationhelper",
    "elevationservice",
    "autorun",
    "ffmpeg",
    "zsync",
];
const HARD_NAMES: &[&str] = &["7z", "7za", "7zr", "unrar", "wget", "aria2c", "nacl64", "xdelta3", "quicksfv", "dowser", "gdb", "dxdiag"];
/// Programs that come with a game but are not the game, unless the folder is called that too.
const SOFT: &[&str] = &[
    "editor",
    "config",
    "configuration",
    "configurator",
    "settings",
    "options",
    "server",
    "dedicated",
    "benchmark",
    "tool",
    "tools",
    "toolkit",
    "modkit",
    "sdk",
    "test",
    "debug",
    "patch",
    "patcher",
    "update",
    "updater",
    "bootstrapper",
    "trainer",
    "register",
    "registration",
    "activation",
    "manual",
    "readme",
    "viewer",
    "helper",
    "service",
    "report",
    "reporter",
    "crash",
    "diagnostics",
    "diag",
    "compiler",
    "converter",
    "unpacker",
    "packer",
    "extractor",
    "decoder",
    "encoder",
    "support",
    "repair",
    "language",
    "feedback",
    "telemetry",
];
/// Words that tell builds of one game apart.
const BUILD_WORDS: &[&str] = &[
    "win", "windows", "shipping", "x", "bit", "final", "release", "retail", "dx", "vulkan", "vk", "opengl", "gl", "steam", "gog", "launcher", "exe", "the",
    "64", "32", "86", "9", "10", "11", "12",
];
const STORE_CLIENTS: &[&str] = &[
    "steam.exe",
    "epicgameslauncher.exe",
    "galaxyclient.exe",
    "eadesktop.exe",
    "origin.exe",
    "ubisoftconnect.exe",
    "upc.exe",
    "battle.net.exe",
    "riotclientservices.exe",
    "playnite.desktopapp.exe",
    "heroic.exe",
    "itch.exe",
    "amazon games.exe",
    "hex-launcher.exe",
];
/// Folders that are parts of a game, not games.
const PART_DIRS: &[&str] = &[
    "binaries",
    "bin",
    "bin32",
    "bin64",
    "win32",
    "win64",
    "x64",
    "x86",
    "engine",
    "content",
    "data",
    "system",
    "release",
    "retail",
    "game",
    "client",
    "app",
    "lib",
    "libs",
    "launcher",
    "tools",
    "tool",
    "mods",
    "plugins",
    "assets",
    "resources",
    "locales",
    "support",
    "docs",
    "manual",
    "exe",
    "dosbox",
    "server",
    "editor",
    "sdk",
    "bonus",
    "extras",
    "soundtrack",
    "windows",
    "build",
    "final",
    "program",
    "main",
];
/// Never looked into: they only hold installers and helpers, or thousands of data files.
const PRUNE: &[&str] = &[
    "_commonredist",
    "commonredist",
    "redist",
    "_redist",
    "redistributables",
    "redistributable",
    "__installer",
    "directx",
    "vcredist",
    "dotnet",
    "easyanticheat",
    "battleye",
    "node_modules",
    "__support",
    "installers",
    "prerequisites",
    "monobleedingedge",
    "streamingassets",
];
const SYSTEM_DIRS: &[&str] =
    &["windows", "program files", "program files (x86)", "programdata", "users", "perflogs", "recovery", "msocache", "windows.old", "documents and settings"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Game,
    Soft,
    Installer,
    Junk,
}

fn lower_name(p: &Path) -> String {
    p.file_name().map_or_else(String::new, |n| n.to_string_lossy().to_lowercase())
}
fn stem(p: &Path) -> String {
    p.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned())
}
fn name_of(p: &Path) -> String {
    p.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

fn kind_of(path: &Path, folder: &str) -> Kind {
    let s = stem(path);
    let (c, toks, f, ftoks) = (compact(&s), tokens(&s), compact(folder), tokens(folder));
    if is_interpreter(path) || HARD_NAMES.contains(&c.as_str()) {
        return Kind::Junk;
    }
    if HARD.iter().any(|h| c.contains(h) && !f.contains(h)) {
        return Kind::Junk;
    }
    let installs = toks.first().is_some_and(|t| t.starts_with("setup")) || c.ends_with("setup") || c.ends_with("installer");
    if installs || toks.iter().any(|t| INSTALL_WORDS.contains(&t.as_str())) {
        return Kind::Installer;
    }
    if toks.iter().any(|t| SOFT.contains(&t.as_str()) && !ftoks.contains(t)) {
        return Kind::Soft;
    }
    // "hadesserver" has no word border: the rest must be the game's name, so "Observer" stays a game
    let glued = ["editor", "server", "config", "settings", "benchmark", "updater"]
        .iter()
        .any(|w| c.strip_suffix(w).is_some_and(|rest| rest.chars().count() >= 3 && f.contains(rest) && !f.contains(&c)));
    if glued {
        Kind::Soft
    } else {
        Kind::Game
    }
}

fn is_launcher(path: &Path, folder: &str) -> bool {
    let c = compact(&stem(path));
    c.contains("launcher") && !compact(folder).contains("launcher")
}

/// Can this program be the game itself, by its name? `about`: what the game and its folder are called.
pub(crate) fn is_game_program(path: &Path, about: &str) -> bool {
    kind_of(path, about) == Kind::Game && !is_launcher(path, about)
}

/// The program's name without build words: "Hades-Win64-Shipping" and "Hades" are the same.
fn core_name(name: &str, folder: &str) -> String {
    let ft = tokens(folder);
    let kept: String = tokens(name).into_iter().filter(|t| !BUILD_WORDS.contains(&t.as_str()) || ft.contains(t)).collect();
    let kept = kept.strip_suffix("launcher").map(str::to_string).unwrap_or(kept);
    if kept.is_empty() {
        compact(name)
    } else {
        kept
    }
}

fn roman(t: &str) -> Option<&'static str> {
    Some(match t {
        "ii" => "2",
        "iii" => "3",
        "iv" => "4",
        "v" => "5",
        "vi" => "6",
        "vii" => "7",
        "viii" => "8",
        "ix" => "9",
        _ => return None,
    })
}

/// How well a program name fits a folder name, 0 to 60.
fn similar(name: &str, folder: &str) -> i32 {
    let (e, f) = (core_name(name, folder), compact(folder));
    let (en, fnn) = (e.chars().count(), f.chars().count());
    if en == 0 || fnn == 0 {
        return 0;
    }
    let ft = tokens(folder);
    let no_the: String = ft.iter().filter(|t| *t != "the").map(String::as_str).collect();
    let arabic: String = ft.iter().filter(|t| *t != "the").map(|t| roman(t).unwrap_or(t)).collect();
    if e == f || e == no_the || e == arabic {
        return 60;
    }
    if (en >= 3 && (f.contains(&e) || arabic.contains(&e))) || (fnn >= 3 && e.contains(&f)) {
        return 48;
    }
    let initials = |num: bool| -> String {
        ft.iter()
            .map(|t| match (num, roman(t)) {
                (true, Some(r)) => r.to_string(),
                _ if t.chars().all(|c| c.is_ascii_digit()) => t.clone(),
                _ => t.chars().take(1).collect(),
            })
            .collect()
    };
    if en >= 2 && [initials(false), initials(true)].iter().any(|i| *i == e || (en >= 3 && i.starts_with(&e))) {
        return 45;
    }
    let same = e.chars().zip(no_the.chars()).take_while(|(a, b)| a == b).count();
    if same >= 4 && same * 10 >= en * 6 {
        return 35;
    }
    if tokens(name).iter().any(|t| t.chars().count() >= 4 && ft.contains(t)) {
        return 28;
    }
    0
}

const JUNK_WORDS: &[&str] = &["gog", "repack", "portable", "win64", "win32", "win", "windows", "x64", "x86", "64bit", "32bit", "pc", "setup"];

fn is_version(w: &str) -> bool {
    let l = w.to_lowercase();
    let v = l.strip_prefix('v').unwrap_or(&l);
    let numeric = v.starts_with(|c: char| c.is_ascii_digit()) && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_');
    // a plain number is a sequel, "2.0" may be part of a name; "v2", "1.0.5" and "v1.2b" are versions
    numeric && (l.starts_with('v') || v.matches('.').count() >= 2)
}

/// A readable title from a folder name: no versions, no `[tags]`, no `_` or `.` between words.
pub fn clean_title(name: &str) -> String {
    let mut s = String::new();
    let mut depth = 0u32;
    for c in name.chars() {
        match c {
            '[' | '(' | '{' => depth += 1,
            ']' | ')' | '}' => {
                depth = depth.saturating_sub(1);
                s.push(' ');
            }
            _ if depth == 0 => s.push(c),
            _ => {}
        }
    }
    if s.trim().is_empty() {
        s = name.to_string();
    }
    let mut s = s.replace('_', " ").trim().to_string();
    if !s.contains(' ') && s.contains('.') {
        // "S.T.A.L.K.E.R." keeps its dots, "Some.Game.v1.2" does not; a version at the end goes first, while it still has its dots
        let single = s.split('.').filter(|p| !p.is_empty()).all(|p| p.chars().count() == 1);
        if !single {
            let parts: Vec<&str> = s.split('.').collect();
            let cut = parts.iter().position(|p| is_version(p) && p.to_lowercase().starts_with('v')).filter(|i| *i > 0).unwrap_or(parts.len());
            s = parts.get(..cut).unwrap_or(&parts).join(" ");
        }
    }
    if !s.contains(' ') && !s.contains('.') && s.contains('-') {
        s = s.replace('-', " ");
    }
    let mut words: Vec<&str> = s.split_whitespace().collect();
    let lower = |w: &str| w.to_lowercase();
    // cut from the end only: a word in the middle belongs to the name
    while words.len() > 1 {
        let last = words.last().copied().unwrap_or("");
        let before = words.get(words.len().saturating_sub(2)).copied().unwrap_or("");
        let l = lower(last);
        let two = words.len() > 2 && l.starts_with(|c: char| c.is_ascii_digit()) && matches!(lower(before).as_str(), "build" | "version" | "ver" | "update");
        if two {
            words.truncate(words.len() - 2);
        } else if is_version(last) || JUNK_WORDS.contains(&l.as_str()) || matches!(l.as_str(), "drm-free" | "drmfree" | "-" | "–") {
            words.pop();
        } else {
            break;
        }
    }
    let t = words.join(" ");
    let t = t.trim_matches(|c: char| c == '-' || c == '–' || c == ',' || c.is_whitespace());
    if t.contains(' ') || t.contains('.') {
        t.to_string()
    } else {
        clean_stem(t)
    }
}

fn generic(name: &str) -> bool {
    let l = name.trim().to_lowercase();
    GENERIC_DIRS.contains(&l.as_str()) || PART_DIRS.contains(&l.as_str()) || !usable(name)
}

// ------------------------------------------------------------------ reading a folder

struct Exe {
    path: PathBuf,
    depth: usize,
    size: u64,
}

#[derive(Default)]
struct Tree {
    exes: Vec<Exe>,
    /// Names of the direct subfolders.
    subdirs: Vec<String>,
    /// Lower-case paths of the `*_Data` folders (Unity).
    data_dirs: HashSet<String>,
    gog: Vec<PathBuf>,
    /// Files only games have, and whether one lies in the folder itself.
    sign: bool,
    sign_top: bool,
    top_files: bool,
    store: bool,
    unreadable: bool,
}

struct Ctx<'a> {
    cancel: &'a AtomicBool,
    end: Instant,
    lim: &'a Limits,
    known: &'a Known,
    versions: Versions<'a>,
    apps: bool,
}

impl Ctx<'_> {
    fn stop(&self) -> bool {
        self.cancel.load(Ordering::Relaxed) || Instant::now() >= self.end
    }
}

/// On a Mac a program is a folder: `Game.app` with `Contents` in it.
fn is_app(low: &str, path: &Path) -> bool {
    cfg!(target_os = "macos") && low.ends_with(".app") && path.join("Contents").is_dir()
}

/// Does the app call itself a game (`LSApplicationCategoryType` in Info.plist, as text or binary)?
fn says_game(app: &Path) -> bool {
    const KEY: &[u8] = b"public.app-category.";
    let p = app.join("Contents").join("Info.plist");
    if !cfg!(target_os = "macos") || std::fs::metadata(&p).map_or(true, |m| m.len() > 1024 * 1024) {
        return false;
    }
    let Ok(b) = std::fs::read(&p) else { return false };
    let Some(rest) = b.windows(KEY.len()).position(|w| w == KEY).and_then(|i| b.get(i + KEY.len()..)) else { return false };
    let n = rest.iter().take_while(|c| c.is_ascii_lowercase() || **c == b'-').count();
    rest.get(..n).is_some_and(|c| c.ends_with(b"games"))
}

fn game_file(n: &str) -> bool {
    const NAMES: &[&str] =
        &["unityplayer.dll", "data.win", "gameassembly.dll", "fna.dll", "monogame.framework.dll", "steam_appid.txt", "package.nw", "oggdec.dll"];
    const STARTS: &[&str] =
        &["steam_api", "galaxy", "eossdk", "sdl2", "sdl3", "fmod", "bink", "xinput", "openal", "physx", "goggame", "d3dcompiler", "d3dx9", "xaudio", "nvngx"];
    const ENDS: &[&str] = &[".pak", ".pck", ".rpa", ".rgssad", ".rgss2a", ".rgss3a", ".bsa", ".vpk", ".ucas", ".bank", ".wad", ".love"];
    NAMES.contains(&n) || (n.ends_with(".dll") && STARTS.iter().any(|s| n.starts_with(s))) || ENDS.iter().any(|e| n.ends_with(e))
}

fn store_mark(n: &str, dir: bool) -> bool {
    if dir {
        matches!(n, ".egstore" | "steamapps" | ".itch" | "__installer")
    } else {
        matches!(n, "uplay_install.state" | ".build.info" | "microsoftgame.config" | "appxmanifest.xml") || STORE_CLIENTS.contains(&n)
    }
}

/// Breadth first, so that the programs near the top are seen before the entry limit.
fn read_tree(dir: &Path, cx: &Ctx, depth_max: usize) -> Tree {
    let mut t = Tree::default();
    let mut left = cx.lim.entries_per_folder;
    let mut queue = VecDeque::from([(dir.to_path_buf(), 0usize)]);
    while let Some((d, depth)) = queue.pop_front() {
        if cx.stop() || left == 0 {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&d) else {
            t.unreadable |= depth == 0;
            continue;
        };
        for e in rd.flatten() {
            if left == 0 || (left.is_multiple_of(256) && cx.stop()) {
                break;
            }
            left -= 1;
            // the type of the entry itself: a link or a junction is neither a folder nor a file here
            let Ok(ft) = e.file_type() else { continue };
            let os = e.file_name();
            let Some(name) = os.to_str() else { continue }; // cannot be stored or started
            let low = name.to_lowercase();
            if ft.is_dir() && is_app(&low, &e.path()) {
                // no `sign_top`: several apps side by side are several games, not one game's folder
                t.sign |= says_game(&e.path());
                t.exes.push(Exe { path: e.path(), depth, size: 0 });
            } else if ft.is_dir() {
                // EA keeps its own `__Installer`; other games ship a folder of that name without the EA list
                let mark = store_mark(&low, true) && (low != "__installer" || e.path().join("installerdata.xml").is_file());
                t.store |= depth == 0 && mark;
                if depth == 0 {
                    t.subdirs.push(name.to_string());
                }
                if low.ends_with("_data") {
                    t.data_dirs.insert(path_key(&e.path()));
                    t.sign = true;
                    t.sign_top |= depth == 0;
                } else if depth < depth_max && !PRUNE.contains(&low.as_str()) && !low.starts_with(['.', '$']) {
                    queue.push_back((e.path(), depth + 1));
                }
            } else if ft.is_file() {
                t.top_files |= depth == 0;
                t.store |= depth <= 1 && store_mark(&low, false);
                if game_file(&low) {
                    t.sign = true;
                    t.sign_top |= depth == 0;
                }
                if depth <= 1 && low.starts_with("goggame-") && low.ends_with(".info") {
                    t.gog.push(e.path());
                    t.sign = true;
                    t.sign_top |= depth == 0;
                }
                if low.ends_with(".exe") {
                    t.exes.push(Exe { path: e.path(), depth, size: e.metadata().map_or(0, |m| m.len()) });
                }
            }
        }
    }
    t
}

// ------------------------------------------------------------------ GOG's own description

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[derive(Default)]
struct GogInfo {
    name: String,
    game_id: String,
    root_game_id: String,
    play_tasks: Vec<GogTask>,
}
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct GogTask {
    is_primary: bool,
    path: String,
    arguments: String,
    working_dir: String,
}

/// A relative path from a file, kept inside `dir`.
fn inside(dir: &Path, rel: &str) -> Option<PathBuf> {
    let rel = if cfg!(windows) { rel.to_string() } else { rel.replace('\\', "/") };
    let r = Path::new(&rel);
    (!rel.is_empty() && r.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir))).then(|| dir.join(r))
}

/// Title and main program from `goggame-<id>.info` (the base game, not an add-on).
fn gog_info(files: &[PathBuf]) -> Option<(String, Option<Program>)> {
    let mut files = files.to_vec();
    files.sort();
    for f in files.iter().take(20) {
        if std::fs::metadata(f).map_or(true, |m| m.len() == 0 || m.len() > 1024 * 1024) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(f) else { continue };
        let Ok(i) = serde_json::from_str::<GogInfo>(text.trim_start_matches('\u{feff}')) else { continue };
        if i.name.trim().is_empty() || (!i.root_game_id.is_empty() && i.root_game_id != i.game_id) {
            continue;
        }
        let dir = f.parent()?;
        let program = i.play_tasks.iter().find(|t| t.is_primary).and_then(|t| {
            let path = inside(dir, &t.path)?;
            let ok = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) && !is_interpreter(&path);
            ok.then(|| Program {
                rel: String::new(),
                args: crate::custom::split_args(&t.arguments),
                cwd: inside(dir, &t.working_dir).filter(|d| d.is_dir()),
                path,
            })
        });
        return Some((i.name.trim().to_string(), program));
    }
    None
}

// ------------------------------------------------------------------ judging a folder

enum Verdict {
    Game(Box<Found>),
    /// A folder of games ("RPG"): look at its subfolders one by one.
    Group,
    Store,
    Added,
    Installer,
    Empty,
    Unreadable,
}

fn rel_of(p: &Path, base: &Path) -> String {
    p.strip_prefix(base).unwrap_or(p).to_string_lossy().into_owned()
}

fn part_dir(name: &str) -> bool {
    let l = name.to_lowercase();
    PART_DIRS.contains(&l.as_str()) || PRUNE.contains(&l.as_str()) || GENERIC_DIRS.contains(&l.as_str()) || l.ends_with("_data")
}

fn known_verdict(dir: &Path, cx: &Ctx) -> Option<Verdict> {
    let k = path_key(dir);
    if cx.known.store_dirs.iter().any(|s| within(&k, s) || within(s, &k)) {
        return Some(Verdict::Store);
    }
    cx.known.custom.iter().any(|c| within(c, &k)).then_some(Verdict::Added)
}

/// `split`: the folder may turn out to be a group of games.
fn judge(dir: &Path, t: &Tree, cx: &Ctx, split: bool) -> Verdict {
    if t.unreadable {
        return Verdict::Unreadable;
    }
    if t.store {
        return Verdict::Store;
    }
    let folder = name_of(dir);
    let first = |e: &Exe| -> String {
        e.path.strip_prefix(dir).ok().and_then(|r| r.components().next()).map_or_else(String::new, |c| c.as_os_str().to_string_lossy().into_owned())
    };
    let exes: Vec<(&Exe, Kind)> = t.exes.iter().map(|e| (e, kind_of(&e.path, &folder))).collect();

    if split && t.gog.is_empty() && !t.sign_top && !exes.iter().any(|(e, k)| e.depth == 0 && *k != Kind::Junk) {
        let homes: HashSet<String> = exes.iter().filter(|(e, k)| e.depth > 0 && *k == Kind::Game && !part_dir(&first(e))).map(|(e, _)| first(e)).collect();
        if homes.len() >= 2 {
            return Verdict::Group;
        }
    }
    if let Some(v) = known_verdict(dir, cx) {
        return v;
    }

    let gog = gog_info(&t.gog);
    // a wrapper ("RPG\Gothic\Gothic.exe"): the inner folder's name counts too
    let mut names = vec![folder.clone()];
    for (e, _) in exes.iter().filter(|(_, k)| *k == Kind::Game) {
        let f = first(e);
        if e.depth > 0 && !part_dir(&f) && !names.contains(&f) {
            names.push(f);
        }
    }
    names.truncate(6);
    let fit = |s: &str| names.iter().map(|n| similar(s, &clean_title(n))).max().unwrap_or(0);

    let biggest = exes.iter().filter(|(_, k)| *k == Kind::Game).map(|(e, _)| e.size).max().unwrap_or(0);
    let mut scored: Vec<(i32, &Exe, Kind)> = exes
        .iter()
        .filter(|(_, k)| matches!(k, Kind::Game | Kind::Soft))
        .map(|(e, k)| {
            let s = stem(&e.path);
            let toks = tokens(&s);
            let has = |w: &str| toks.iter().any(|t| t == w);
            let mut n = fit(&s) - 6 * e.depth as i32;
            let unity = e.path.parent().is_some_and(|p| t.data_dirs.contains(&path_key(&p.join(format!("{s}_Data")))));
            n += if unity { 50 } else { 0 };
            n += if has("shipping") { 15 } else { 0 };
            n += if e.size > 0 && e.size == biggest { 8 } else { 0 };
            n += if has("game") || has("start") || has("play") || compact(&s) == "nw" { 10 } else { 0 };
            n += if has("64") { 2 } else { 0 };
            n -= if has("32") || has("86") { 3 } else { 0 };
            n -= if is_launcher(&e.path, &folder) { 35 } else { 0 };
            n -= if *k == Kind::Soft { 60 } else { 0 };
            (n, *e, *k)
        })
        .collect();
    let by = |a: &(i32, &Exe, Kind), b: &(i32, &Exe, Kind)| b.0.cmp(&a.0).then(a.1.depth.cmp(&b.1.depth)).then_with(|| a.1.path.cmp(&b.1.path));
    scored.sort_by(by);
    // the version resource of the few best ones
    let mut product: Vec<(PathBuf, String)> = Vec::new();
    for row in scored.iter_mut().take(3) {
        if cx.stop() {
            break;
        }
        let (p, d) = (cx.versions)(&row.1.path);
        if let Some(name) = [p, d].into_iter().flatten().find(|s| usable(s)) {
            row.0 += if fit(&name) > 0 { 20 } else { 0 };
            product.push((row.1.path.clone(), name));
        }
    }
    scored.sort_by(by);

    let mut programs: Vec<Program> =
        scored.iter().take(40).map(|(_, e, _)| Program { path: e.path.clone(), rel: rel_of(&e.path, dir), args: vec![], cwd: None }).collect();
    let (gog_title, gog_main) = gog.map_or((None, None), |(n, p)| (Some(n), p));
    let mut from_gog = false;
    if let Some(mut p) = gog_main.filter(|p| p.path.is_file()) {
        let k = path_key(&p.path);
        programs.retain(|x| path_key(&x.path) != k);
        p.rel = rel_of(&p.path, dir);
        programs.insert(0, p);
        from_gog = true;
    }
    let Some(best) = programs.first() else {
        return if exes.iter().any(|(_, k)| *k == Kind::Installer) { Verdict::Installer } else { Verdict::Empty };
    };

    let (sure, why) = if !best.args.is_empty() {
        (Sure::Low, Some(Why::Args))
    } else if from_gog {
        (Sure::High, None)
    } else {
        let (score, e, kind) = scored.first().map_or((0, None, Kind::Soft), |(s, e, k)| (*s, Some(*e), *k));
        let core = |p: &Path| core_name(&stem(p), &folder);
        let named = |e: Option<&Exe>| {
            e.is_some_and(|e| {
                let unity = e.path.parent().is_some_and(|p| t.data_dirs.contains(&path_key(&p.join(format!("{}_Data", stem(&e.path))))));
                unity || fit(&stem(&e.path)) >= 35 || product.iter().any(|(p, n)| *p == e.path && fit(n) >= 35)
            })
        };
        // builds of the same game (x64, DX12, the Unreal starter) do not compete with each other
        let rival = e.and_then(|e| scored.iter().skip(1).find(|(_, o, k)| *k == Kind::Game && core(&o.path) != core(&e.path))).map(|r| r.0);
        let clear = rival.is_none_or(|r| score - r >= 15);
        if kind == Kind::Soft || is_launcher(&best.path, &folder) {
            (Sure::Low, Some(Why::Launcher))
        } else if cx.apps && !t.sign {
            (Sure::Low, Some(Why::NotGame))
        } else if !clear {
            (Sure::Low, Some(Why::Several))
        } else if named(e) {
            (Sure::High, None)
        } else if score >= 20 || t.sign {
            (Sure::Medium, Some(Why::Name))
        } else {
            (Sure::Low, Some(Why::NotGame))
        }
    };
    let prod = product.iter().find(|(p, _)| *p == best.path).map(|(_, n)| n.as_str());
    let title = gog_title.unwrap_or_else(|| pick_title(&names, &best.path, prod));
    Verdict::Game(Box::new(Found { dir: dir.to_path_buf(), title: clip_title(&title), programs, sure, why }))
}

/// The store takes one line of at most 120 characters.
fn clip_title(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(120).collect::<String>().trim().to_string()
}

fn pick_title(names: &[String], exe: &Path, product: Option<&str>) -> String {
    let good: Vec<String> = names.iter().map(|n| clean_title(n)).filter(|n| !generic(n)).collect();
    let s = stem(exe);
    let mut best: Option<(&String, i32)> = None;
    for n in &good {
        let v = similar(&s, n);
        if best.is_none_or(|(_, b)| v > b) {
            best = Some((n, v)); // on a tie the outer folder stays
        }
    }
    match (best, product) {
        // the same name, better spelled ("HollowKnight" / "Hollow Knight")
        (Some((n, _)), Some(p)) if compact(n) == compact(p) => p.trim().to_string(),
        (Some((n, _)), _) => n.clone(),
        (None, Some(p)) => p.trim().to_string(),
        (None, None) => {
            let c = clean_title(&s);
            if c.is_empty() {
                s
            } else {
                c
            }
        }
    }
}

fn loose(p: &Path, cx: &Ctx) -> Found {
    let (prod, desc) = (cx.versions)(p);
    let title = [prod, desc].into_iter().flatten().find(|s| usable(s)).unwrap_or_else(|| pick_title(&[], p, None));
    let program = Program { path: p.to_path_buf(), rel: name_of(p), args: vec![], cwd: None };
    // /Applications is full of apps that are not games
    let sure = if says_game(p) { Sure::Medium } else { Sure::Low };
    Found { dir: p.to_path_buf(), title: clip_title(&title), programs: vec![program], sure, why: Some(Why::Loose) }
}

/// Looks at `root`. `progress(done, total)` is called per folder; `cancel` stops within one folder read.
pub fn scan(root: &Path, known: &Known, lim: &Limits, versions: Versions, cancel: &AtomicBool, progress: &mut dyn FnMut(usize, usize)) -> Report {
    let mut rep = Report::default();
    let root_key = path_key(root);
    let comps: Vec<String> = root_key.split('\\').map(str::to_string).collect();
    let has = |n: &str| comps.iter().any(|c| c == n);
    let cx = Ctx { cancel, end: Instant::now() + lim.time, lim, known, versions, apps: comps.iter().any(|c| c.starts_with("program files")) };
    let Ok(rd) = std::fs::read_dir(root) else {
        rep.gone = true;
        return rep;
    };
    // everything under a store's own library belongs to that store
    let store_root = has("steamapps") || has("windowsapps") || has("xboxgames");

    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut top_exes: Vec<PathBuf> = Vec::new();
    for (i, e) in rd.flatten().enumerate() {
        if i >= 50_000 || (i % 256 == 0 && cx.stop()) {
            break;
        }
        let Ok(ft) = e.file_type() else { continue };
        let os = e.file_name();
        let Some(name) = os.to_str() else { continue };
        let low = name.to_lowercase();
        if ft.is_symlink() {
            rep.skipped.links += 1;
        } else if ft.is_dir() && is_app(&low, &e.path()) {
            top_exes.push(e.path());
        } else if ft.is_dir() {
            let system = low.starts_with(['$', '.']) || low == "system volume information" || (root.parent().is_none() && SYSTEM_DIRS.contains(&low.as_str()));
            if !system {
                dirs.push(e.path());
            }
        } else if ft.is_file() && low.ends_with(".exe") {
            top_exes.push(e.path());
        }
    }
    dirs.sort_by_key(|d| (known.last.contains(&path_key(d)), lower_name(d)));
    top_exes.sort();

    // the user may have picked one game's folder
    let parts = dirs.iter().filter(|d| part_dir(&name_of(d))).count();
    let folder = name_of(root);
    let top_game = top_exes.iter().any(|p| kind_of(p, &folder) == Kind::Game);
    let shallow = if top_game || parts > 0 { Some(read_tree(root, &cx, 0)) } else { None };
    let one = shallow.as_ref().is_some_and(|t| !t.gog.is_empty() || (top_game && t.sign_top)) || (parts > 0 && dirs.len() - parts <= parts);
    if one {
        progress(0, 1);
        single(root, &cx, store_root, &mut rep);
        progress(1, 1);
        return finish(rep, root, &cx);
    }

    if dirs.len() > lim.folders {
        dirs.truncate(lim.folders);
        rep.capped = Some(Cap::Folders);
    }
    // a store that reports the whole folder (or a parent) as one game must not hide everything in it
    let narrowed = Known { store_dirs: known.store_dirs.iter().filter(|s| !within(&root_key, s)).cloned().collect(), ..known.clone() };
    let cx = Ctx { known: &narrowed, ..cx };
    let total = dirs.len();
    for (i, d) in dirs.iter().enumerate() {
        progress(i, total);
        if cx.stop() || rep.capped == Some(Cap::Rows) {
            break;
        }
        if store_root {
            rep.skipped.launcher += 1;
            continue;
        }
        one_folder(d, &cx, true, &mut rep);
    }
    progress(total, total);

    let skipped_games = rep.skipped.launcher + rep.skipped.added;
    if !cx.stop() && !store_root {
        if top_game && rep.found.is_empty() && skipped_games == 0 && known.ignore.is_empty() {
            rep.skipped = Skipped { links: rep.skipped.links, ..Skipped::default() };
            single(root, &cx, false, &mut rep);
        } else {
            for p in top_exes.iter().filter(|p| kind_of(p, "") == Kind::Game) {
                let k = path_key(p);
                if known.custom.contains(&k) {
                    rep.skipped.added += 1;
                } else if !known.ignore.contains(&k) && rep.found.len() < lim.rows {
                    rep.found.push(loose(p, &cx));
                }
            }
        }
    }
    finish(rep, root, &cx)
}

fn finish(mut rep: Report, root: &Path, cx: &Ctx) -> Report {
    rep.cancelled = cx.cancel.load(Ordering::Relaxed);
    if Instant::now() >= cx.end {
        rep.capped = Some(Cap::Time);
    }
    rep.gone = !root.is_dir();
    rep
}

fn single(root: &Path, cx: &Ctx, store_root: bool, rep: &mut Report) {
    if store_root {
        rep.skipped.launcher += 1;
    } else {
        one_folder(root, cx, false, rep);
    }
}

fn one_folder(d: &Path, cx: &Ctx, split: bool, rep: &mut Report) {
    if cx.known.ignore.contains(&path_key(d)) {
        return;
    }
    if store_mark(&lower_name(d), true) {
        rep.skipped.launcher += 1;
        return;
    }
    let t = read_tree(d, cx, cx.lim.depth);
    if cx.stop() {
        return; // half read: no verdict
    }
    match judge(d, &t, cx, split) {
        Verdict::Game(f) => {
            if rep.found.len() >= cx.lim.rows {
                rep.capped = Some(Cap::Rows);
            } else {
                rep.found.push(*f);
            }
        }
        Verdict::Group => {
            let mut subs = t.subdirs;
            subs.sort_by_key(|s| s.to_lowercase());
            for s in subs.iter().filter(|s| !s.starts_with(['.', '$'])) {
                if cx.stop() {
                    return;
                }
                one_folder(&d.join(s), cx, false, rep);
            }
        }
        Verdict::Store => rep.skipped.launcher += 1,
        Verdict::Added => rep.skipped.added += 1,
        Verdict::Installer => rep.skipped.installer += 1,
        Verdict::Empty => rep.skipped.empty += 1,
        Verdict::Unreadable => rep.skipped.unreadable += 1,
    }
}

#[cfg(test)]
#[path = "folderscan_tests.rs"]
mod tests;
