//! RetroArch: its playlists, with the core each one or each game is set to. Pictures from its thumbnails, play time from its runtime logs.
//! A game without a core is not guessed: it waits until the user picks one in RetroArch (or its console has an emulator of its own here).

use super::env::{text, Env};
use super::find::{Emu, Install};
use super::formats::Ini;
use super::systems::{self, System};
use super::{stem, Ctx, Found};
use hex_core::{LaunchCmd, ScannedGame};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// What ES-DE needs of a RetroArch: where its cores lie, and which one the user's playlists use per console.
pub struct Retro<'a> {
    pub install: &'a Install,
    pub cores: PathBuf,
    pub by_system: HashMap<&'static str, PathBuf>,
}

struct Item {
    path: String,
    label: String,
    core: String,
    db: String,
}

struct Playlist {
    default_core: String,
    items: Vec<Item>,
}

fn parse(t: &str) -> Option<Playlist> {
    if t.trim_start().starts_with('{') {
        let v: serde_json::Value = serde_json::from_str(t).ok()?;
        let s = |v: &serde_json::Value, k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        let items = v.get("items").and_then(|i| i.as_array()).into_iter().flatten();
        return Some(Playlist {
            default_core: s(&v, "default_core_path"),
            items: items
                .map(|i| Item { path: s(i, "path"), label: s(i, "label"), core: s(i, "core_path"), db: s(i, "db_name") })
                .filter(|i| !i.path.is_empty())
                .collect(),
        });
    }
    // before 1.7.6: six lines per game, then settings as `key = "value"`
    let lines: Vec<&str> = t.lines().map(str::trim).collect();
    let end = lines.iter().position(|l| l.starts_with("default_core_path =")).unwrap_or(lines.len());
    let default_core = lines.get(end).and_then(|l| l.split_once('=')).map(|(_, v)| v.trim().trim_matches('"').to_string()).unwrap_or_default();
    let items: Vec<Item> = lines[..end]
        .as_chunks::<6>()
        .0
        .iter()
        .map(|l| Item { path: l[0].into(), label: l[1].into(), core: l[2].into(), db: l[5].into() })
        .filter(|i| !i.path.is_empty())
        .collect();
    (!items.is_empty() || !default_core.is_empty()).then_some(Playlist { default_core, items })
}

/// Settings folders, the first with a `retroarch.cfg`.
fn config(env: &Env, i: &Install) -> Option<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    if let Some(p) = i.flatpak_data(env, "config/retroarch") {
        v.push(p);
    } else {
        if env.os == hex_platform::Os::Windows {
            v.extend(i.dir().map(Path::to_path_buf));
        }
        let usual: &[&str] = if env.os == hex_platform::Os::Linux { &["retroarch"] } else { &["RetroArch", "RetroArch/config"] };
        v.extend(usual.iter().filter_map(|d| env.config(d)));
    }
    v.into_iter().find(|d| d.join("retroarch.cfg").is_file())
}

pub fn read<'a>(c: &mut Ctx<'a>) -> Vec<Retro<'a>> {
    let mut out = Vec::new();
    let mut seen: Vec<PathBuf> = Vec::new();
    for i in c.of(Emu::RetroArch) {
        let Some(root) = config(c.env, i).filter(|r| !seen.contains(r)) else { continue };
        seen.push(root.clone());
        let ini = Ini::parse(&text(&root.join("retroarch.cfg"), "retroarch.cfg", 4 << 20).unwrap_or_default());
        // the data folder of macOS lies one above its config folder
        let data = if root.ends_with("config") { root.parent().unwrap_or(&root).to_path_buf() } else { root.clone() };
        let dir = |key: &str, usual: PathBuf| match ini.get("", key).filter(|v| *v != "default") {
            // `:` is the folder of the program
            Some(v) => {
                v.strip_prefix(':').map_or_else(|| c.env.path(v, Some(&root)), |r| Some(i.dir()?.join(r.trim_start_matches(['/', '\\'])))).unwrap_or(usual)
            }
            None => usual,
        };
        let usual_lists = Some(data.join("playlists")).filter(|p| p.is_dir()).or_else(|| c.env.documents("RetroArch/playlists")).unwrap_or_default();
        let lists = dir("playlist_directory", usual_lists);
        let thumbs = dir("thumbnails_directory", data.join("thumbnails"));
        let cores = dir("libretro_directory", data.join("cores"));
        let logs = dir("runtime_log_directory", lists.join("logs"));
        let mut r = Retro { install: i, cores, by_system: HashMap::new() };
        c.thumbs.push(thumbs.clone());
        playlists(c, &mut r, &[lists, root], &thumbs, &Logs::new(&logs));
        out.push(r);
    }
    out
}

fn playlists(c: &mut Ctx<'_>, r: &mut Retro<'_>, dirs: &[PathBuf], thumbs: &Path, logs: &Logs) {
    let mut all: Vec<(String, Playlist)> = Vec::new();
    let (mut n, mut bad) = (0, 0);
    for d in dirs {
        for p in super::env::walk(d, false, &["lpl"]) {
            let name = stem(&p);
            // history and favourites name games too; music, pictures and films do not
            if name.starts_with("content_") && !matches!(name.as_str(), "content_history" | "content_favorites") {
                continue;
            }
            n += 1;
            let Some(t) = text(&p, "*.lpl", 64 << 20) else { continue };
            if t.starts_with("#RZIPv") {
                crate::report::problem("*.lpl", "compressed playlists are not read (RetroArch: Settings > Playlists > Compress)");
                continue;
            }
            match parse(&t) {
                Some(l) => all.push((name, l)),
                None => bad += 1,
            }
        }
    }
    crate::report::not_understood("*.lpl", bad, n);
    let core = |c: &Ctx<'_>, text: &str| {
        if text.is_empty() || text == "DETECT" {
            return None;
        }
        c.env.path(text, None).filter(|p| c.disk.has(p))
    };
    let system = |list: &str, i: &Item| -> Option<&'static System> {
        systems::by_playlist(list)
            .or_else(|| systems::by_playlist(i.db.strip_suffix(".lpl").unwrap_or(&i.db)))
            .or_else(|| {
                let file = i.path.split('#').next_back()?;
                let ext = Path::new(file).extension()?.to_string_lossy().to_lowercase();
                let mut s = systems::SYSTEMS.iter().filter(|s| s.files.contains(&ext.as_str()));
                s.next().filter(|_| s.next().is_none())
            })
            .or_else(|| systems::by_folder(&Path::new(&i.path).parent()?.file_name()?.to_string_lossy()))
    };
    // first which core the user plays each console with, then the games
    let mut votes: HashMap<&'static str, HashMap<PathBuf, usize>> = HashMap::new();
    for (name, l) in &all {
        let default = core(c, &l.default_core);
        for i in &l.items {
            if let (Some(s), Some(p)) = (system(name, i), core(c, &i.core).or_else(|| default.clone())) {
                *votes.entry(s.id).or_default().entry(p).or_default() += 1;
            }
        }
    }
    r.by_system = votes.into_iter().filter_map(|(s, v)| Some((s, v.into_iter().max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))?.0))).collect();
    for (name, l) in &all {
        let default = core(c, &l.default_core);
        for i in &l.items {
            // `set.zip#game.sfc`: a file inside an archive
            let archive =
                [".zip#", ".7z#", ".apk#"].iter().find_map(|x| i.path.to_lowercase().find(x).map(|n| n + x.len() - 1)).filter(|n| i.path.is_char_boundary(*n));
            let (file, inner) = archive.map_or((i.path.as_str(), None), |n| (&i.path[..n], i.path.get(n + 1..)));
            let (Some(s), Some(p)) = (system(name, i), c.env.path(file, None).filter(|p| c.disk.has(p))) else { continue };
            let label = if i.label.is_empty() || i.label == "DETECT" { inner.map(|n| stem(Path::new(n))) } else { Some(i.label.clone()) };
            let own = c.own(s);
            let (install, cmd) = if let Some(k) = core(c, &i.core).or_else(|| default.clone()).or_else(|| r.by_system.get(s.id).cloned()) {
                let content = inner.map_or_else(|| p.to_string_lossy().into_owned(), |n| format!("{}#{n}", p.to_string_lossy()));
                (r.install, r.install.play_core(&k, &content))
            } else if let Some(o) = own.filter(|_| inner.is_none()) {
                (o, o.play(&p))
            } else {
                c.waiting += 1;
                continue;
            };
            let file_stem = stem(&p);
            let Some(mut f) = Found::new(s, p, label.as_deref().map(|n| (n, false)), (install, cmd)) else { continue };
            if let Some(n) = inner {
                // several games of one archive are several games
                f.key = super::id_part(&super::title::read(&stem(Path::new(n)), true).title);
                f.path = PathBuf::from(format!("{}#{n}", f.path.to_string_lossy()));
            }
            let label = label.unwrap_or_else(|| file_stem.clone());
            let db = i.db.strip_suffix(".lpl").unwrap_or(&i.db);
            let short = label.split(['(', '[']).next().unwrap_or("").trim().to_string();
            let art = |kind: &str| {
                [name.as_str(), db].into_iter().filter(|d| !d.is_empty() && !d.contains(['/', '\\']) && *d != "..").find_map(|d| {
                    let dir = thumbs.join(d).join(kind);
                    [&label, &file_stem, &short].into_iter().find_map(|n| c.disk.picture(&dir, &safe(n)))
                })
            };
            f.cover = art("Named_Boxarts");
            f.logo = art("Named_Logos");
            if let Some((secs, last)) = logs.of(&file_stem).or_else(|| logs.of(&stem(Path::new(inner?)))) {
                (f.secs, f.last) = (secs, last);
            }
            c.push(Some(f));
        }
    }
}

/// Games still without a cover: RetroArch may have a picture of the same game under another name (another region, another revision), also
/// for a game that a different emulator runs.
pub fn covers(thumbs: &[PathBuf], games: &mut [(ScannedGame, LaunchCmd)]) {
    let key = |t: &str| crate::normalize_title(&safe(t).replace('_', " "));
    let mut lists: HashMap<&'static str, HashMap<String, PathBuf>> = HashMap::new();
    for (g, _) in games.iter_mut().filter(|(g, _)| g.cover.is_none()) {
        let Some(s) = g.native_id.split_once('.').and_then(|(s, _)| systems::by_id(s)) else { continue };
        let known = lists.entry(s.id).or_insert_with(|| {
            let mut all: Vec<(bool, bool, String, PathBuf)> = Vec::new();
            for dir in thumbs.iter().flat_map(|t| s.playlists.iter().map(move |p| t.join(p).join("Named_Boxarts"))) {
                for p in super::env::walk(&dir, false, &["png", "jpg", "jpeg", "webp"]) {
                    let n = super::title::read(&stem(&p), true);
                    all.push((n.unfinished, n.asia_only, key(&n.title), p));
                }
            }
            all.sort();
            let mut m = HashMap::new();
            all.into_iter().filter(|x| !x.2.is_empty()).for_each(|x| {
                m.entry(x.2).or_insert(x.3);
            });
            m
        });
        g.cover = known.get(&key(&g.title)).cloned();
    }
}

/// A thumbnail's file name: RetroArch writes `_` for signs a file name cannot hold.
fn safe(label: &str) -> String {
    label.chars().map(|c| if "&*/:`<>?\\|\"".contains(c) { '_' } else { c }).collect()
}

/// `<logs>/<core>/<game>.lrtl`. Only the files of listed games are opened.
struct Logs(HashMap<String, Vec<PathBuf>>);

impl Logs {
    fn new(dir: &Path) -> Logs {
        let mut m: HashMap<String, Vec<PathBuf>> = HashMap::new();
        for p in super::env::walk(dir, true, &["lrtl"]) {
            m.entry(stem(&p)).or_default().push(p);
        }
        Logs(m)
    }
    /// Seconds played with all cores, and when last. The log gives that time without a time zone; the file was written at that moment, so
    /// its own date is used when the two agree.
    fn of(&self, name: &str) -> Option<(u64, Option<i64>)> {
        let mut out: Option<(u64, Option<i64>)> = None;
        for p in self.0.get(name)? {
            let Some(v) = text(p, "*.lrtl", 64 << 10).and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) else { continue };
            let get = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("");
            let secs = get("runtime").split(':').try_fold(0u64, |a, x| a.checked_mul(60)?.checked_add(x.parse().ok()?)).unwrap_or(0);
            let wrote = std::fs::metadata(p)
                .ok()
                .and_then(|m| m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok())
                .and_then(|d| i64::try_from(d.as_secs()).ok());
            let last = wrote.zip(crate::util::unix_seconds(get("last_played"))).filter(|(w, l)| (w - l).abs() < 15 * 3600).map(|x| x.0);
            let o = out.get_or_insert((0, None));
            *o = (o.0.saturating_add(secs), o.1.max(last));
        }
        out
    }
}
