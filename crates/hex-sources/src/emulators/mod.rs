//! Games of the console emulators this computer already has: RetroArch, Dolphin, PCSX2, DuckStation, PPSSPP, RPCS3, Cemu, Ryujinx, and the
//! front ends ES-DE / EmulationStation (which EmuDeck sets up too).
//!
//! Read is only what an emulator lists itself and the folders set in it. Hex never looks for game files anywhere else, and never names,
//! links or fetches games, BIOS files or cores. Several files of one game (discs, regions, versions) are one tile; the title is cleaned of
//! the tags of a dump. A start goes through the emulator, with the path as one argument of its own and without a shell.
//!
//! One source with one switch; the console's name is on the game (`ScannedGame::system`).

pub mod added;
mod cemu;
mod dolphin;
mod env;
mod esde;
mod find;
mod formats;
mod pcsx;
mod ppsspp;
mod retroarch;
mod rpcs3;
mod ryujinx;
mod shots;
mod systems;
#[cfg(test)]
mod tests;
mod title;

use crate::report;
use env::{Disk, Env};
use find::{Emu, Install};
use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use systems::System;

pub use rpcs3::{hdds as rpcs3_drives, trophy_sets};
pub use shots::screenshot_folders;

/// More games than this are not a library but a full set; the rest is left out (and said in the diagnosis).
const MAX_GAMES: usize = 20_000;

/// One game file an emulator knows.
struct Found {
    system: &'static System,
    path: PathBuf,
    title: String,
    /// A person or a database wrote the title, it was not taken from a file name.
    written: bool,
    /// Id and disc come from the file name, so a title that is corrected later keeps the game's favourites and play time.
    key: String,
    disc: Option<u32>,
    poor: u8,
    /// The folder that is the game, when it is not one file (an unpacked disc).
    place: Option<PathBuf>,
    /// The emulator's program.
    runner: Option<PathBuf>,
    cmd: LaunchCmd,
    names: String,
    /// Started by the console's own emulator rather than a core of RetroArch.
    own: bool,
    cover: Option<PathBuf>,
    hero: Option<PathBuf>,
    logo: Option<PathBuf>,
    icon: Option<PathBuf>,
    secs: u64,
    last: Option<i64>,
}

/// Names that say nothing: the folder's name is asked instead.
fn says_nothing(stem: &str) -> bool {
    let s = stem.to_lowercase();
    matches!(s.as_str(), "eboot" | "game" | "disc" | "disk" | "image" | "rom" | "iso" | "track" | "track01" | "main" | "default" | "index")
}

pub fn stem(p: &Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

impl Found {
    /// `name`: what the list calls the game, and whether that is a written name (else a dump name). `None` for a system file.
    fn new(system: &'static System, path: PathBuf, name: Option<(&str, bool)>, start: (&Install, LaunchCmd)) -> Option<Found> {
        let mut file = stem(&path);
        if says_nothing(&file) {
            file = path.parent().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned()).unwrap_or(file);
        }
        let by_file = title::read(&file, true);
        let name = name.map(|(n, w)| (n.trim(), w)).filter(|(n, _)| !n.is_empty());
        let named = name.map_or_else(|| by_file.clone(), |(n, written)| title::read(n, !written));
        if by_file.bios || named.bios || named.title.is_empty() {
            return None;
        }
        Some(Found {
            system,
            title: named.title,
            written: name.is_some_and(|n| n.1),
            key: id_part(&by_file.title),
            disc: by_file.disc.or(named.disc),
            poor: u8::from(by_file.unfinished || named.unfinished) * 2 + u8::from(by_file.asia_only || named.asia_only),
            place: None,
            runner: start.0.program().map(Path::to_path_buf),
            cmd: start.1,
            names: start.0.names.clone(),
            own: start.0.emu != Emu::RetroArch,
            path,
            cover: None,
            hero: None,
            logo: None,
            icon: None,
            secs: 0,
            last: None,
        })
    }
    /// Smaller is better: which of several files the tile starts.
    fn rank(&self) -> (bool, u32, bool, u8, bool, usize) {
        let list = self.path.extension().is_some_and(|x| x.eq_ignore_ascii_case("m3u"));
        (!list, self.disc.unwrap_or(1), self.secs == 0 && self.last.is_none(), self.poor, !self.own, self.path.as_os_str().len())
    }
    /// Fills the gaps of `self` from another record of the same game.
    fn learn(&mut self, o: &mut Found) {
        self.secs = self.secs.max(o.secs);
        self.last = self.last.max(o.last);
        for (a, b) in [(&mut self.cover, &mut o.cover), (&mut self.hero, &mut o.hero), (&mut self.logo, &mut o.logo), (&mut self.icon, &mut o.icon)] {
            if a.is_none() {
                *a = b.take();
            }
        }
        if o.written && !self.written {
            self.title = std::mem::take(&mut o.title);
            self.written = true;
        }
    }
}

/// `the-legend-of-zelda`; letters that are not Latin leave a short fingerprint, so two Japanese titles do not become one.
fn id_part(title: &str) -> String {
    let n = crate::normalize_title(title);
    let slug = crate::util::slugify(&n);
    if !slug.is_empty() && n.is_ascii() {
        return slug;
    }
    // FNV-1a: has to stay the same in every build
    let h = (if n.is_empty() { title } else { &n }).bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("{slug}{}{:08x}", if slug.is_empty() { "" } else { "-" }, h >> 32)
}

/// What the readers share.
struct Ctx<'a> {
    env: &'a Env,
    disk: Disk,
    installs: &'a [Install],
    out: Vec<Found>,
    /// Games an emulator lists without saying how to start them (RetroArch: no core chosen yet).
    waiting: usize,
    /// RetroArch's folders of pictures.
    thumbs: Vec<PathBuf>,
}

impl<'a> Ctx<'a> {
    fn of(&self, emu: Emu) -> Vec<&'a Install> {
        self.installs.iter().filter(|i| i.emu == emu).collect()
    }
    /// The console's own emulator, when it is installed.
    fn own(&self, s: &System) -> Option<&'a Install> {
        s.emus.iter().find_map(|e| self.installs.iter().find(|i| i.emu == *e))
    }
    fn push(&mut self, f: Option<Found>) {
        self.out.extend(f);
    }
}

/// Settings folders of an emulator: `portable(dir)` answers with the folder of a portable copy; the others share `usual`. A folder is given once.
fn roots<'a>(
    list: &[&'a Install],
    env: &Env,
    portable: impl Fn(&Path) -> Option<PathBuf>,
    usual: &[Option<PathBuf>],
    flatpak: &[&str],
) -> Vec<(&'a Install, PathBuf)> {
    let mut out: Vec<(&Install, PathBuf)> = Vec::new();
    for i in list {
        let own: Vec<PathBuf> = if let Some(p) = i.dir().and_then(&portable) {
            vec![p]
        } else if matches!(i.start, find::Start::Flatpak(_)) {
            flatpak.iter().filter_map(|r| i.flatpak_data(env, r)).collect()
        } else {
            usual.iter().flatten().cloned().collect()
        };
        for p in own {
            if p.is_dir() && !out.iter().any(|x| x.1 == p) {
                out.push((i, p));
            }
        }
    }
    out
}

/// One tile per game: first by file, then by console and title.
fn merge(found: Vec<Found>) -> Vec<(ScannedGame, LaunchCmd)> {
    let mut files: Vec<Found> = Vec::with_capacity(found.len());
    let mut by_path: HashMap<(&'static str, String), usize> = HashMap::new();
    for mut f in found {
        match by_path.entry((f.system.id, f.path.to_string_lossy().to_lowercase())) {
            std::collections::hash_map::Entry::Occupied(e) => {
                let a = &mut files[*e.get()];
                if f.own && !a.own {
                    std::mem::swap(a, &mut f);
                }
                a.learn(&mut f);
            }
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert(files.len());
                files.push(f);
            }
        }
    }
    let mut groups: BTreeMap<(&'static str, String), Vec<Found>> = BTreeMap::new();
    for f in files {
        let t = crate::normalize_title(&f.title);
        groups.entry((f.system.id, if t.is_empty() { f.title.to_lowercase() } else { t })).or_default().push(f);
    }
    let mut taken: HashSet<String> = HashSet::new();
    let mut out = Vec::with_capacity(groups.len());
    for ((system, _), mut g) in groups {
        if out.len() >= MAX_GAMES {
            report::problem("games", format!("more than {MAX_GAMES}, the rest is not shown"));
            break;
        }
        g.sort_by(|a, b| a.rank().cmp(&b.rank()).then_with(|| a.path.cmp(&b.path)));
        // the smallest key: which file is started may change, the id may not
        let key = g.iter().map(|f| f.key.clone()).min().unwrap_or_default();
        let mut places: Vec<PathBuf> = Vec::new();
        for f in &g {
            let p = f.place.clone().unwrap_or_else(|| outer(&f.path));
            if !places.contains(&p) {
                places.push(p);
            }
        }
        let mut rest = g.into_iter();
        let Some(mut f) = rest.next() else { continue };
        rest.for_each(|mut o| f.learn(&mut o));
        let mut id = format!("{system}.{key}");
        if !taken.insert(id.clone()) {
            id = format!("{id}-{}", id_part(&f.title));
            if !taken.insert(id.clone()) {
                continue;
            }
        }
        let mut s = ScannedGame::new(Source::Emulators, id, f.title, true);
        s.system = Some(f.system.name.to_string());
        (s.cover, s.hero, s.logo, s.icon) = (f.cover, f.hero, f.logo, f.icon);
        (s.playtime_secs, s.last_played) = (f.secs, f.last.filter(|t| *t > 0));
        s.exe_hint = Some(f.names);
        (s.files, s.runner) = (places, f.runner);
        out.push((s, f.cmd));
    }
    out
}

/// `set.zip#game.sfc` -> `set.zip`.
fn outer(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    let low = s.to_ascii_lowercase();
    [".zip#", ".7z#", ".apk#"].iter().find_map(|x| low.find(x).map(|n| n + x.len() - 1)).map_or_else(|| p.to_path_buf(), |n| PathBuf::from(&s[..n]))
}

struct Read {
    games: Vec<(ScannedGame, LaunchCmd)>,
    names: Vec<&'static str>,
    waiting: usize,
}

fn read(env: &Env) -> Read {
    let installs = find::installs(env);
    let mut names: Vec<&'static str> = Vec::new();
    for i in &installs {
        if !names.contains(&i.emu.name()) {
            names.push(i.emu.name());
        }
    }
    report::note(format!("emulators: {}", if names.is_empty() { "none".to_string() } else { names.join(", ") }));
    if installs.is_empty() {
        return Read { games: Vec::new(), names, waiting: 0 };
    }
    let mut c = Ctx { env, disk: Disk::new(env.os), installs: &installs, out: Vec::new(), waiting: 0, thumbs: Vec::new() };
    let step = |what: &str, c: &mut Ctx<'_>, f: &mut dyn FnMut(&mut Ctx<'_>)| {
        let n = c.out.len();
        f(c);
        report::note(format!("{what}: {} files", c.out.len() - n));
    };
    step("PCSX2, DuckStation", &mut c, &mut pcsx::read);
    step("Dolphin", &mut c, &mut dolphin::read);
    step("PPSSPP", &mut c, &mut ppsspp::read);
    step("RPCS3", &mut c, &mut rpcs3::read);
    step("Cemu", &mut c, &mut cemu::read);
    step("Ryujinx", &mut c, &mut ryujinx::read);
    let retro = retroarch::read(&mut c);
    step("ES-DE", &mut c, &mut |c| esde::read(c, &retro));
    report::read(c.out.len());
    let waiting = c.waiting;
    if waiting > 0 {
        report::note(format!("without a core: {waiting}"));
    }
    let mut games = merge(c.out);
    retroarch::covers(&c.thumbs, &mut games);
    Read { games, names, waiting }
}

/// What Settings says about this source.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    /// The emulators found, by name.
    pub names: Vec<String>,
    /// Games RetroArch lists but cannot start before the user picks a core for them there.
    pub waiting: usize,
}

/// What the last scan of this process found; empty before the first one.
pub fn info() -> Info {
    lock(&INFO).clone()
}

static INFO: Mutex<Info> = Mutex::new(Info { names: Vec::new(), waiting: 0 });

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[derive(Default)]
pub struct EmulatorSource {
    /// `gamefolders.json` of the profile, see [`added`].
    folders: Option<PathBuf>,
    /// How each game starts, from the last scan.
    starts: Mutex<HashMap<String, LaunchCmd>>,
}

impl EmulatorSource {
    pub fn new() -> Self {
        Self::default()
    }
    /// Also the emulators in the folders this file remembers.
    pub fn with_folders(mut self, file: PathBuf) -> Self {
        self.folders = Some(file);
        self
    }
    fn env(&self) -> Env {
        let mut e = Env::real();
        e.added = self.folders.as_deref().map(added::read).unwrap_or_default();
        e
    }
    fn scan_env(&self, env: &Env) -> Read {
        let mut r = read(env);
        *lock(&self.starts) = r.games.iter_mut().map(|(g, c)| (g.id(), std::mem::replace(c, LaunchCmd::exe("", vec![])))).collect();
        r
    }
}

impl LibrarySource for EmulatorSource {
    fn id(&self) -> Source {
        Source::Emulators
    }
    /// Never "installed": like every group of small sources it is shown through its games.
    fn detect(&self) -> LauncherInfo {
        LauncherInfo::default()
    }
    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        let r = self.scan_env(&self.env());
        *lock(&INFO) = Info { names: r.names.iter().map(|n| (*n).to_string()).collect(), waiting: r.waiting };
        Ok(r.games.into_iter().map(|g| g.0).collect())
    }
    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        let known = |s: &Self| lock(&s.starts).get(&game.id).cloned();
        known(self)
            .or_else(|| {
                // started from the saved library before the first scan of this run
                self.scan_env(&self.env());
                known(self)
            })
            .ok_or_else(|| SourceError::Other("the game file or its emulator was not found".into()))
    }
    fn install_cmd(&self, _: &Game) -> Result<LaunchCmd, SourceError> {
        Err(SourceError::Unsupported("emulators have nothing to install".into()))
    }
    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        Err(SourceError::Unsupported("several emulators".into()))
    }
}
