//! Which mods one game has, read from what mod programs, loaders and Steam left on the disk, and how the game is started with them.
//!
//! Nothing is written or changed here, and no program is asked. Every file belongs to another program, so all of it is untrusted: sizes
//! and counts have limits, names lose control characters, a link is followed only at a place that is known by name and never to a
//! network share, and the walk through a game's folder follows none.

mod files;
mod loaders;
mod managers;
mod names;
#[cfg(test)]
mod tests;
mod workshop;

pub use files::clean;

/// The protection against cheating whose files lie in this folder of a game. `stop` ends the look early.
pub fn anticheat_in(dir: &Path, stop: &dyn Fn() -> bool) -> Option<&'static str> {
    files::survey(dir, stop).anticheat
}

/// Whether there is one. None: not known, because the folder is not there or too large to be looked through, or `stop` came first.
pub fn is_guarded(dir: &Path, stop: &dyn Fn() -> bool) -> Option<bool> {
    let s = files::survey(dir, stop);
    (s.anticheat.is_some() || !s.cut && dir.is_dir()).then_some(s.anticheat.is_some())
}
use files::stamp;
use hex_platform::modtools::ModTools;
use hex_platform::Os;
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub use names::{ask_body, read_answer};
pub use workshop::updated_at;

/// Mods of one group that are named; the rest is only counted.
pub const LIST_MAX: usize = 300;
/// Ways to start offered for one manager.
const WAYS_MAX: usize = 12;

/// The question: one game and what is known about it.
pub struct Query<'a> {
    pub os: Os,
    pub dir: Option<&'a Path>,
    /// Titles it goes by (as shown, as the store calls it).
    pub titles: Vec<&'a str>,
    /// Steam's app id, for a copy of Steam.
    pub steam: Option<u32>,
    /// `prism` or `multimc`: the Minecraft launcher that starts, with its program.
    pub minecraft: Option<(&'a str, &'a Path)>,
    pub tools: &'a ModTools,
    /// Arguments reach the game.
    pub takes_args: bool,
    /// The way the user chose: its profile is the one shown.
    pub chosen: Option<&'a str>,
    /// A game was started: stop reading.
    pub stop: &'a dyn Fn() -> bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mod {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Installed and switched off.
    pub off: bool,
    /// Its number in the Steam Workshop.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub id: String,
    /// `workshop mo2 vortex r2 prism bepinex smapi ue4ss redmod paks minecraft`.
    pub kind: &'static str,
    /// Name of the product; empty for `paks`, which has none.
    pub name: String,
    /// The profile or instance on the screen, or the version of a loader.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    pub mods: Vec<Mod>,
    /// Mods that are switched on, also those that are not listed.
    pub on: usize,
    pub total: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
    /// These mods load whenever the game starts, whatever is chosen in Hex.
    pub always: bool,
    /// Where they are. Not told to the page, which names the group instead.
    #[serde(skip)]
    pub folder: Option<PathBuf>,
    /// The program that manages them, with its arguments.
    #[serde(skip)]
    pub manager: Option<(PathBuf, Vec<String>)>,
}

/// What a chosen way changes about the start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Start {
    /// Another program starts the game.
    Program { exe: PathBuf, args: Vec<String> },
    /// Another program file of the game's folder.
    GameExe(PathBuf),
    /// Arguments for the game.
    Args(Vec<String>),
    /// Arguments for the launcher that starts anyway.
    LauncherArgs(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Way {
    /// Kept in the launch options; empty is the plain start.
    pub id: String,
    /// `true`: the game has its mods this way.
    pub mods: bool,
    /// The product, and its profile or instance.
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip)]
    pub start: Option<Start>,
}

/// Something worth saying once. `key` names the exact fact, so a new fact is said again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Warning {
    pub key: String,
    /// `anticheat` or `older`.
    pub kind: &'static str,
    pub loader: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anticheat: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loader_at: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub groups: Vec<Group>,
    /// Empty when there is nothing to choose.
    pub ways: Vec<Way>,
    pub warnings: Vec<Warning>,
}

/// A loader in the game's folder.
struct Loader {
    name: &'static str,
    /// Its own file, which tells how old it is.
    file: PathBuf,
}

#[derive(Default)]
struct Finds {
    groups: Vec<Group>,
    /// Ways with mods.
    ways: Vec<Way>,
    /// The way that starts without what the plain start loads.
    off: Option<Way>,
    loaders: Vec<Loader>,
    /// Files and folders Vortex put into the game's folder, as path keys.
    deployed: HashSet<String>,
}

pub fn look(q: &Query) -> Report {
    let mut f = Finds::default();
    let mut anticheat = None;
    workshop::read(q, &mut f);
    managers::mo2(q, &mut f);
    managers::r2(q, &mut f);
    if let Some(dir) = q.dir.filter(|d| files::dir_ok(d)) {
        let s = files::survey(dir, q.stop);
        managers::vortex(q, &s, &mut f);
        loaders::read(q, dir, &s, &mut f);
        anticheat = s.anticheat;
    }
    managers::prism(q, &mut f);
    if let Some(d) = q.tools.minecraft.as_deref().filter(|_| q.minecraft.is_some()) {
        loaders::minecraft(d, &mut f);
    }
    // a mod that needs its loader does not load by itself
    let bare = f.ways.is_empty() && f.off.is_none();
    for g in f.groups.iter_mut().filter(|g| g.kind == "vortex") {
        g.always = bare;
    }
    // an empty loader beside a manager full of mods says nothing
    if f.groups.iter().any(|g| g.total > 0) {
        f.groups.retain(|g| g.total > 0);
    }
    let warnings = warnings(&f.loaders, anticheat, q.steam.and_then(|a| updated_at(q.dir?, a)));
    Report { ways: ways(&mut f), groups: f.groups, warnings }
}

/// The plain start first when it is the one without mods, so that a list reads from "without" to "with".
fn ways(f: &mut Finds) -> Vec<Way> {
    let ways = std::mem::take(&mut f.ways);
    let plain = |mods: bool, name: &str| Way { id: String::new(), mods, name: name.into(), detail: None, start: None };
    match f.off.take() {
        Some(off) => {
            let name = off.name.clone();
            [off, plain(true, &name)].into_iter().chain(ways).collect()
        }
        None if ways.is_empty() => Vec::new(),
        None => std::iter::once(plain(false, "")).chain(ways).collect(),
    }
}

fn warnings(loaders: &[Loader], anticheat: Option<&'static str>, updated: Option<i64>) -> Vec<Warning> {
    let mut out = Vec::new();
    for l in loaders {
        let base = |key: String, kind| Warning { key, kind, loader: l.name.into(), anticheat: None, game_at: None, loader_at: None };
        if let Some(a) = anticheat {
            out.push(Warning { anticheat: Some(a), ..base(format!("anticheat:{}", l.name), "anticheat") });
        }
        if let (Some(game), Some(own)) = (updated, stamp(&l.file)) {
            if own < game {
                out.push(Warning { game_at: Some(game), loader_at: Some(own), ..base(format!("older:{}:{game}", l.name), "older") });
            }
        }
    }
    out
}

/// A folder with mods outside of the game's own, for the disk space of the game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outside {
    pub dir: PathBuf,
    /// Steam says how large the Workshop items are; others are measured.
    pub bytes: Option<u64>,
}

/// Folders with this game's mods that lie outside its own. Cheap: a few small files, no walk.
pub fn outside(q: &Query) -> Vec<Outside> {
    let mut out = Vec::new();
    out.extend(workshop::outside(q));
    out.extend(managers::outside(q).into_iter().map(|dir| Outside { dir, bytes: None }));
    let own = q.dir.map(|d| hex_platform::drives::path_key(q.os, d));
    out.retain(|o| {
        let k = hex_platform::drives::path_key(q.os, &o.dir);
        own.as_ref().is_none_or(|d| !hex_platform::drives::key_within(&k, d) && !hex_platform::drives::key_within(d, &k))
    });
    out
}

/// A stored choice is one line of plain text.
pub fn is_way_id(s: &str) -> bool {
    s.len() <= 600 && !s.chars().any(char::is_control)
}

/// Only the Workshop, for the question about its names.
pub fn look_workshop(q: &Query) -> Option<Group> {
    let mut f = Finds::default();
    workshop::read(q, &mut f);
    f.groups.pop()
}

/// Reads only what the way `id` needs, for the start of the game. `None`: it is not here any more.
pub fn way(q: &Query, id: &str) -> Option<Way> {
    let mut f = Finds::default();
    let dir = q.dir.filter(|d| files::dir_ok(d));
    match id.split('|').next()? {
        "mo2" => managers::mo2(q, &mut f),
        "r2" => managers::r2(q, &mut f),
        "prism" | "multimc" => managers::prism(q, &mut f),
        "off" | "bepinex" | "redmod" | "smapi" => loaders::in_root(q, dir?, &mut f),
        _ => {}
    }
    f.off.into_iter().chain(f.ways).find(|w| w.id == id)
}

fn group(id: &str, kind: &'static str, name: &str) -> Group {
    Group { id: id.into(), kind, name: clean(name), ..Default::default() }
}

impl Group {
    /// Sorted by name, those that are switched on first; what is over the limit is only counted.
    fn with_mods(mut self, mut mods: Vec<Mod>) -> Group {
        mods.retain(|m| !m.name.is_empty());
        self.total = mods.len();
        self.on = mods.iter().filter(|m| !m.off).count();
        mods.sort_by_cached_key(|m| (m.off, m.name.to_lowercase()));
        mods.truncate(LIST_MAX);
        self.mods = mods;
        self
    }
}
