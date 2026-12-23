//! Programs that manage mods: Mod Organizer 2, Vortex, r2modman and Thunderstore Mod Manager, Prism Launcher and MultiMC.
//! Their formats are written down in docs/ARCHITECTURE.md, "Mods".

use super::files::{clean, dir_ok, dirs, field, json, list, read, same, sub, Survey, SMALL};
use super::{group, Finds, Mod, Query, Start, Way, WAYS_MAX};
use hex_platform::drives::{key_within, path_key};
use hex_platform::modtools::R2;
use hex_platform::qini::QtIni;
use hex_platform::Os;
use serde::Deserialize;
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

/// A name that goes into a command line and into the stored choice.
fn plain_name(s: &str) -> bool {
    !s.is_empty() && s.len() <= 200 && !s.starts_with('-') && !s.chars().any(|c| c.is_control() || matches!(c, '|' | '"'))
}

// ---- Mod Organizer 2 ---------------------------------------------------------------------------------------------------------------

struct Instance {
    /// Empty for a portable one.
    name: String,
    /// The part of the choice that names it.
    key: String,
    exe: Option<PathBuf>,
    ini: QtIni,
    base: PathBuf,
}

impl Instance {
    fn path(&self, key: &str, usual: &str) -> PathBuf {
        match self.ini.get("Settings", key) {
            Some(p) => PathBuf::from(p.replace("%BASE_DIR%", &self.base.to_string_lossy())),
            None => self.base.join(usual),
        }
    }
    fn mods(&self) -> PathBuf {
        self.path("mod_directory", "mods")
    }
}

fn instances(q: &Query) -> Vec<Instance> {
    let Some(dir) = q.dir else { return Vec::new() };
    let mut out = Vec::new();
    let mut add = |at: &Path, name: String, key: String, exe: Option<PathBuf>| {
        let Some(ini) = read(&at.join("ModOrganizer.ini"), 4 * SMALL).map(|t| QtIni::parse(&t)) else { return };
        if !ini.get("General", "gamePath").is_some_and(|p| same(q.os, Path::new(p), dir)) {
            return;
        }
        let base = ini.get("Settings", "base_directory").map_or_else(|| at.to_path_buf(), PathBuf::from);
        out.push(Instance { name, key, exe, ini, base });
    };
    // a program that has an instance of its own beside it may be locked to that one
    let own = |e: &&PathBuf| e.parent().is_some_and(|d| d.join("ModOrganizer.ini").is_file());
    let shared = q.tools.mo2.iter().find(|e| !own(e)).or(q.tools.mo2.first());
    for d in q.tools.mo2_data.as_deref().map(dirs).unwrap_or_default().into_iter().take(100) {
        add(&d.path, d.name.clone(), d.name, shared.cloned());
    }
    for e in q.tools.mo2.iter().filter(own) {
        if let Some(d) = e.parent() {
            add(d, String::new(), format!("@{}", d.display()), Some(e.clone()));
        }
    }
    out
}

/// The program MO2 would start: the first of its list that lies in the game's folder. MO2 puts the script extender before the game.
fn program(q: &Query, i: &Instance) -> Option<String> {
    let dir = path_key(q.os, q.dir?);
    let list = i.ini.array("customExecutables");
    let ours = |b: &str| {
        let p = Path::new(b);
        key_within(&path_key(q.os, p), &dir) && !b.contains("..") && p.is_file()
    };
    let hit = list.iter().find(|r| r.get("hide") != Some(&"true") && r.get("binary").is_some_and(|b| ours(b)))?;
    hit.get("title").filter(|t| plain_name(t)).map(|t| t.to_string())
}

/// `+Name` on, `-Name` off, `*Name` not MO2's. The lines run from the last loaded to the first.
fn modlist(text: &str) -> Vec<Mod> {
    text.lines()
        .filter_map(|l| {
            let (on, name) = l.strip_prefix('+').map(|n| (true, n)).or_else(|| l.strip_prefix('-').map(|n| (false, n)))?;
            (!name.ends_with("_separator")).then(|| Mod { name: clean(name), off: !on, ..Default::default() })
        })
        .take(20_000)
        .collect()
}

pub(super) fn mo2(q: &Query, f: &mut Finds) {
    for i in instances(q) {
        let profiles = i.path("profiles_directory", "profiles");
        if !dir_ok(&profiles) {
            continue;
        }
        let all: Vec<String> = dirs(&profiles).into_iter().filter(|p| p.path.join("modlist.txt").is_file()).map(|p| p.name).take(200).collect();
        let id = |p: &str| format!("mo2|{}|{p}", i.key);
        let shown = all
            .iter()
            .find(|p| q.chosen == Some(&id(p)[..]))
            .or_else(|| all.iter().find(|p| i.ini.get("General", "selected_profile") == Some(p)))
            .or(all.first());
        let mods = shown.and_then(|p| read(&profiles.join(p).join("modlist.txt"), 4 * SMALL)).map(|t| modlist(&t)).unwrap_or_default();
        let mut g = group(&format!("mo2|{}", i.key), "mo2", "Mod Organizer 2").with_mods(mods);
        g.detail = shown.map(|p| clean(p));
        g.folder = Some(i.mods()).filter(|d| dir_ok(d));
        // an empty name is the portable instance
        let place = ["-i".to_string(), i.name.clone()];
        g.manager = i.exe.clone().filter(|_| i.name.is_empty() || plain_name(&i.name)).map(|e| (e, place.to_vec()));
        if let (Some((exe, place)), Some(title)) = (&g.manager, program(q, &i)) {
            for p in all.iter().filter(|p| plain_name(p)).take(WAYS_MAX) {
                let args = place.iter().cloned().chain(["-p", p, "run", "-e", &title].map(String::from)).collect();
                let start = Some(Start::Program { exe: exe.clone(), args });
                f.ways.push(Way { id: id(p), mods: true, name: g.name.clone(), detail: Some(clean(p)), start });
            }
        }
        f.groups.push(g);
    }
}

// ---- Vortex ------------------------------------------------------------------------------------------------------------------------

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Deployment {
    staging_path: Option<String>,
    game_id: Option<String>,
    files: Vec<Deployed>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Deployed {
    source: Option<String>,
    rel_path: Option<String>,
    target: Option<String>,
}

/// The deployed file and the folders above it, three levels deep: that is where a mod begins.
fn deployed(os: Os, at: &Path, x: &Deployed, out: &mut HashSet<String>) {
    let mut p = at.to_path_buf();
    let parts = [x.target.as_deref(), x.rel_path.as_deref()].into_iter().flatten().flat_map(|t| t.split(['/', '\\']));
    for part in parts.filter(|t| !t.is_empty()).take(3) {
        p.push(part);
        out.insert(path_key(os, &p));
    }
}

fn deployment(p: &Path) -> Option<Deployment> {
    serde_json::from_str(&read(p, 48 * SMALL)?).ok()
}

/// The folder of a mod from Nexus is `<name>-<mod number>-<version>-<time>`: only the name is for people.
pub(super) fn nexus_name(s: &str) -> (String, Option<String>) {
    let parts: Vec<&str> = s.split('-').collect();
    let digits = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
    if parts.len() >= 4 && parts.last().is_some_and(|t| digits(t) && (9..=11).contains(&t.len())) {
        if let Some(i) = (1..parts.len() - 2).find(|i| digits(parts[*i])) {
            return (clean(&parts[..i].join("-")), Some(clean(&parts[i + 1..parts.len() - 1].join("."))));
        }
    }
    (clean(s), None)
}

fn game_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && !s.starts_with('-') && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}

pub(super) fn vortex(q: &Query, s: &Survey, f: &mut Finds) {
    let mut sources = BTreeSet::new();
    let (mut staging, mut id) = (None, None);
    let mut any = false;
    for (at, d) in s.vortex.iter().filter_map(|p| Some((p.parent()?, deployment(p)?))) {
        any = true;
        for x in &d.files {
            deployed(q.os, at, x, &mut f.deployed);
        }
        sources.extend(d.files.into_iter().filter_map(|x| x.source));
        staging = staging.or(d.staging_path);
        id = id.or(d.game_id);
    }
    if !any || sources.is_empty() {
        return;
    }
    let mut g = group("vortex", "vortex", "Vortex");
    g.folder = staging.map(PathBuf::from).filter(|p| p.is_absolute() && dir_ok(p));
    // the staging folder says itself which game it is for
    let id = id.or_else(|| field(&json(&g.folder.as_ref()?.join("__vortex_staging_folder"), SMALL)?, "game").map(str::to_string));
    g.manager = q.tools.vortex.clone().map(|e| (e, id.filter(|i| game_id(i)).map(|i| vec!["--game".into(), i]).unwrap_or_default()));
    let named = |s: &String| {
        let (name, version) = nexus_name(s);
        Mod { name, version, ..Default::default() }
    };
    f.groups.push(g.with_mods(sources.iter().map(named).collect()));
}

// ---- r2modman and Thunderstore Mod Manager -----------------------------------------------------------------------------------------

fn letters(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// The folder a manager keeps for this game: named like the game, without spaces and signs.
fn r2_folder(q: &Query, t: &R2) -> Option<PathBuf> {
    let own = q.dir.and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned());
    let names: Vec<String> = q.titles.iter().map(|t| letters(t)).chain(own.as_deref().map(letters)).filter(|n| n.chars().count() >= 3).collect();
    dirs(&t.data).into_iter().find(|d| names.contains(&letters(&d.name)) && dir_ok(&d.path.join("profiles"))).map(|d| d.path)
}

/// `mods.yml` as js-yaml writes it: a list of maps with plain fields. Only the lines that are needed are read, so this is no YAML
/// reader; whatever looks different gives nothing.
pub(super) fn mods_yml(text: &str) -> Vec<Mod> {
    let value = |v: &str| {
        let v = v.trim();
        let inner = |q: char| v.strip_prefix(q).and_then(|v| v.strip_suffix(q));
        inner('"').map(|s| s.replace("\\\"", "\"")).or_else(|| inner('\'').map(|s| s.replace("''", "'"))).unwrap_or_else(|| v.to_string())
    };
    #[derive(Default)]
    struct Raw {
        full: String,
        shown: String,
        off: bool,
        version: [Option<u32>; 3],
    }
    let mut out: Vec<Raw> = Vec::new();
    let mut in_version = false;
    for l in text.lines().take(400_000) {
        let l = if let Some(r) = l.strip_prefix("- ") {
            if out.len() >= 5000 {
                break;
            }
            out.push(Raw::default());
            r
        } else if let Some(r) = l.strip_prefix("  ") {
            r
        } else {
            continue;
        };
        let Some(m) = out.last_mut() else { continue };
        if let Some(deep) = l.strip_prefix("  ") {
            if let (true, Some((k, v))) = (in_version, deep.split_once(':')) {
                let i = ["major", "minor", "patch"].iter().position(|n| *n == k);
                if let Some(i) = i {
                    m.version[i] = v.trim().parse().ok();
                }
            }
            continue;
        }
        let Some((k, v)) = l.split_once(':') else { continue };
        in_version = k == "versionNumber";
        match k {
            "name" => m.full = value(v),
            "displayName" => m.shown = value(v),
            "enabled" => m.off = v.trim() == "false",
            _ => {}
        }
    }
    out.into_iter()
        .map(|r| {
            let short = r.full.split_once('-').map_or(&r.full[..], |x| x.1);
            let name = clean(if r.shown.is_empty() { short } else { &r.shown }).replace('_', " ");
            let version = r.version.iter().flatten().map(u32::to_string).collect::<Vec<_>>().join(".");
            Mod { name, version: (!version.is_empty()).then_some(version), off: r.off, item: None }
        })
        .filter(|m| !m.name.is_empty())
        .collect()
}

pub(super) const PRELOADERS: [&str; 4] = ["BepInEx.Unity.Mono.Preloader.dll", "BepInEx.Unity.IL2CPP.dll", "BepInEx.Preloader.dll", "BepInEx.IL2CPP.dll"];

/// The names of Doorstop's arguments changed with version 4 (its README; r2modman decides by the same file).
pub(super) fn doorstop_args(dir: &Path) -> (&'static str, &'static str) {
    let major = read(&dir.join(".doorstop_version"), 200).and_then(|t| t.trim().split('.').next()?.parse::<u32>().ok());
    if major.is_some_and(|m| m >= 4) {
        ("--doorstop-enabled", "--doorstop-target-assembly")
    } else {
        ("--doorstop-enable", "--doorstop-target")
    }
}

pub(super) fn r2(q: &Query, f: &mut Finds) {
    for t in &q.tools.r2 {
        let Some(home) = r2_folder(q, t) else { continue };
        let profiles = home.join("profiles");
        let changed = |p: &PathBuf| std::fs::metadata(p.join("mods.yml")).and_then(|m| m.modified()).ok();
        let all: Vec<(String, PathBuf)> = dirs(&profiles)
            .into_iter()
            .filter(|p| p.name != "_profile_update" && p.path.join("mods.yml").is_file())
            .map(|p| (p.name, p.path))
            .take(200)
            .collect();
        let id = |p: &str| format!("r2|{}|{p}", t.id);
        let shown = all.iter().find(|p| q.chosen == Some(&id(&p.0)[..])).or_else(|| all.iter().max_by_key(|p| changed(&p.1)));
        let Some((name, path)) = shown else { continue };
        let mut g = group(&format!("r2|{}", t.id), "r2", t.name).with_mods(read(&path.join("mods.yml"), 16 * SMALL).map(|t| mods_yml(&t)).unwrap_or_default());
        if g.total == 0 {
            continue;
        }
        g.detail = Some(clean(name));
        g.folder = Some(path.clone());
        g.manager = t.exe.clone().map(|e| (e, Vec::new()));
        // Doorstop's own file must be in the game's folder already (r2modman puts it there at its first start). Under Wine it also needs
        // a setting of the prefix, which cannot be seen from here.
        if let Some(dir) = q.dir.filter(|d| q.takes_args && q.os == Os::Windows && d.join("winhttp.dll").is_file()) {
            let (on, target) = doorstop_args(dir);
            for (p, at) in all.iter().filter(|(p, _)| plain_name(p)).take(WAYS_MAX) {
                let Some(dll) = sub(at, "BepInEx/core").and_then(|c| PRELOADERS.iter().map(|n| c.join(n)).find(|x| x.is_file())) else { continue };
                let start = Some(Start::Args(vec![on.into(), "true".into(), target.into(), dll.to_string_lossy().into_owned()]));
                f.ways.push(Way { id: id(p), mods: true, name: g.name.clone(), detail: Some(clean(p)), start });
            }
        }
        f.groups.push(g);
    }
}

// ---- Prism Launcher and MultiMC ----------------------------------------------------------------------------------------------------

const MC_LOADERS: [(&str, &str); 4] =
    [("net.fabricmc.fabric-loader", "Fabric"), ("net.neoforged", "NeoForge"), ("net.minecraftforge", "Forge"), ("org.quiltmc.quilt-loader", "Quilt")];

/// Jar files of a `mods` folder. The archives stay closed: their file names say enough.
pub(super) fn jars(dir: &Path) -> Vec<Mod> {
    list(dir)
        .into_iter()
        .filter(|e| !e.dir)
        .filter_map(|e| {
            let n = e.name.to_ascii_lowercase();
            let off = n.ends_with(".jar.disabled");
            let cut = if off { 13 } else { 4 };
            (off || n.ends_with(".jar")).then(|| Mod { name: clean(e.name.get(..e.name.len() - cut).unwrap_or(&e.name)), off, ..Default::default() })
        })
        .collect()
}

pub(super) fn prism(q: &Query, f: &mut Finds) {
    let Some((which, exe)) = q.minecraft else { return };
    let (name, cfg, known) = match which {
        "prism" => ("Prism Launcher", "prismlauncher.cfg", &q.tools.prism),
        "multimc" => ("MultiMC", "multimc.cfg", &q.tools.multimc),
        _ => return,
    };
    // a portable copy keeps everything beside itself
    let beside = exe.parent().filter(|d| d.is_absolute());
    let homes = beside.map(|d| [d.join("UserData"), d.to_path_buf()]).into_iter().flatten().chain(known.iter().cloned());
    let Some((home, cfg)) = homes.filter(|h| dir_ok(h)).find_map(|h| read(&h.join(cfg), SMALL).map(|t| (h, QtIni::parse(&t)))) else { return };
    let get = |i: &QtIni, k: &str| i.get("General", k).or_else(|| i.get("", k)).map(str::to_string);
    let root = home.join(get(&cfg, "InstanceDir").unwrap_or_else(|| "instances".into()));
    if !dir_ok(&root) {
        return;
    }
    struct Inst {
        id: String,
        name: String,
        loader: String,
        mods: PathBuf,
        last: i64,
    }
    let mut all: Vec<Inst> = Vec::new();
    for d in dirs(&root).into_iter().take(500) {
        let Some(ini) = read(&d.path.join("instance.cfg"), SMALL).map(|t| QtIni::parse(&t)) else { continue };
        let Some(pack) = json(&d.path.join("mmc-pack.json"), SMALL) else { continue };
        let parts = pack.get("components").and_then(|c| c.as_array()).map(Vec::as_slice).unwrap_or_default();
        let version = |uid: &str| parts.iter().find(|c| field(c, "uid") == Some(uid)).map(|c| field(c, "version").map(clean).unwrap_or_default());
        let Some((loader, v)) = MC_LOADERS.iter().find_map(|(uid, n)| version(uid).map(|v| (*n, v))) else { continue };
        let Some(mods) = [".minecraft/mods", "minecraft/mods"].iter().find_map(|t| sub(&d.path, t)) else { continue };
        let name = get(&ini, "name").map(|n| clean(&n)).filter(|n| !n.is_empty()).unwrap_or_else(|| clean(&d.name));
        let last = get(&ini, "lastLaunchTime").and_then(|t| t.parse().ok()).unwrap_or(0);
        all.push(Inst { id: d.name, name, loader: format!("{loader} {v}").trim().to_string(), mods, last });
    }
    let id = |i: &Inst| format!("{which}|{}", i.id);
    let Some(shown) = all.iter().find(|i| q.chosen == Some(&id(i)[..])).or_else(|| all.iter().max_by_key(|i| i.last)) else { return };
    let mut g = group(which, "prism", name).with_mods(jars(&shown.mods));
    g.detail = Some(format!("{} · {}", shown.name, shown.loader));
    g.folder = Some(shown.mods.clone());
    f.groups.push(g);
    all.sort_by_key(|i| std::cmp::Reverse(i.last));
    for i in all.iter().filter(|i| plain_name(&i.id)).take(WAYS_MAX) {
        let start = Some(Start::LauncherArgs(vec!["--launch".into(), i.id.clone()]));
        f.ways.push(Way { id: id(i), mods: true, name: name.into(), detail: Some(i.name.clone()), start });
    }
}

// ---- disk space --------------------------------------------------------------------------------------------------------------------

/// Mod folders of managers for this game. Vortex is asked for only in the game's folder and right below it: no walk.
pub(super) fn outside(q: &Query) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = instances(q).iter().map(Instance::mods).collect();
    out.extend(q.tools.r2.iter().filter_map(|t| r2_folder(q, t)));
    if let Some(dir) = q.dir.filter(|_| q.tools.vortex.is_some()) {
        let near = std::iter::once(dir.to_path_buf()).chain(dirs(dir).into_iter().take(200).map(|d| d.path));
        out.extend(near.filter_map(|d| deployment(&d.join("vortex.deployment.json"))?.staging_path).map(PathBuf::from).filter(|p| p.is_absolute()).take(1));
    }
    out.retain(|d| dir_ok(d));
    out
}
