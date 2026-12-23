//! Mod loaders inside a game's folder: BepInEx, SMAPI, UE4SS, REDmod, the `~mods` folders of the Unreal Engine, Fabric and Forge.

use super::files::{clean, dirs, field, json, list, read_start, sub, Item, Survey, SMALL};
use super::managers::{doorstop_args, jars, PRELOADERS};
use super::{group, Finds, Loader, Mod, Query, Start, Way};
use hex_platform::drives::path_key;
use hex_platform::Os;
use std::collections::HashSet;
use std::path::Path;

pub(super) fn read(q: &Query, dir: &Path, s: &Survey, f: &mut Finds) {
    bepinex(q, dir, f);
    if let Some(d) = &s.smapi {
        smapi(q, d, f);
    }
    if let Some(d) = &s.ue4ss {
        ue4ss(q, d, f);
    }
    redmod(q, dir, f);
    paks(q, s, f);
}

/// The loaders that offer a way to start, all of them in the game's own folder.
pub(super) fn in_root(q: &Query, dir: &Path, f: &mut Finds) {
    bepinex(q, dir, f);
    redmod(q, dir, f);
    if dir.join("StardewModdingAPI.exe").is_file() {
        smapi(q, dir, f);
    }
}

/// What Vortex put into these folders is named once, under Vortex.
fn own(q: &Query, f: &Finds, e: &Item) -> bool {
    f.deployed.is_empty() || !f.deployed.contains(&path_key(q.os, &e.path))
}

/// The version after `mark` in the first lines of a loader's log.
fn logged(log: &Path, mark: &str) -> Option<String> {
    let t = read_start(log)?;
    let v: String =
        t.split_once(mark)?.1.trim_start_matches(['v', ' ']).chars().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-')).take(24).collect();
    v.starts_with(|c: char| c.is_ascii_digit()).then_some(v)
}

fn with_manifest(e: &Item) -> Mod {
    let m = json(&e.path.join("manifest.json"), SMALL);
    let text = |k: &str| m.as_ref().and_then(|m| field(m, k)).map(clean).filter(|s| !s.is_empty());
    let version = text("version_number").or_else(|| text("version"));
    Mod { name: text("name").unwrap_or_else(|| clean(&e.name)).replace('_', " "), version, ..Default::default() }
}

/// `BepInEx/plugins`: a folder or a single `.dll` each. Doorstop (`winhttp.dll`, `doorstop_config.ini`) loads BepInEx on Windows, and
/// its own argument switches that for one start.
fn bepinex(q: &Query, dir: &Path, f: &mut Finds) {
    let Some(core) = sub(dir, "BepInEx/core") else { return };
    let Some(file) = PRELOADERS.iter().map(|n| core.join(n)).find(|p| p.is_file()) else { return };
    let plugins = sub(dir, "BepInEx/plugins");
    let mods = plugins.as_deref().map(list).unwrap_or_default();
    let mods = mods.iter().filter(|e| own(q, f, e)).filter_map(|e| match e.dir {
        true => Some(with_manifest(e)),
        false => e.name.to_ascii_lowercase().ends_with(".dll").then(|| Mod { name: clean(&e.name[..e.name.len() - 4]), ..Default::default() }),
    });
    let mut g = group("bepinex", "bepinex", "BepInEx").with_mods(mods.collect());
    g.detail = logged(&dir.join("BepInEx").join("LogOutput.log"), "] BepInEx ");
    g.folder = plugins.or(Some(core));
    let config = super::files::read(&dir.join("doorstop_config.ini"), SMALL).filter(|_| dir.join("winhttp.dll").is_file());
    if let Some(enabled) = config.as_deref().and_then(doorstop_enabled) {
        let way = |id: &str, on: bool| Way {
            id: id.into(),
            mods: on,
            name: "BepInEx".into(),
            detail: None,
            start: Some(Start::Args(vec![doorstop_args(dir).0.into(), on.to_string()])),
        };
        match (q.os == Os::Windows && q.takes_args, enabled) {
            (true, true) => f.off = Some(way("off", false)),
            (true, false) => f.ways.push(way("bepinex", true)),
            (false, _) => g.always = enabled,
        }
    }
    f.loaders.push(Loader { name: "BepInEx", file });
    f.groups.push(g);
}

fn doorstop_enabled(ini: &str) -> Option<bool> {
    let line = ini
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with(['#', ';']))
        .find_map(|l| l.split_once('=').filter(|(k, _)| k.trim().eq_ignore_ascii_case("enabled")))?;
    Some(line.1.trim().eq_ignore_ascii_case("true"))
}

/// Stardew Valley: `Mods/<folder>/manifest.json`, folders may be grouped, one that starts with a dot is switched off.
fn smapi(q: &Query, dir: &Path, f: &mut Finds) {
    let mut mods = Vec::new();
    let mut todo: Vec<_> = sub(dir, "Mods").map(|m| dirs(&m)).unwrap_or_default().into_iter().map(|e| (e, 0, false)).collect();
    let mut budget = 5000;
    while let Some((e, depth, off)) = todo.pop() {
        if !own(q, f, &e) && e.path.join("manifest.json").is_file() {
            continue;
        }
        budget -= 1;
        if budget == 0 || (q.stop)() {
            break;
        }
        let off = off || e.name.starts_with('.');
        if e.path.join("manifest.json").is_file() {
            let m = json(&e.path.join("manifest.json"), SMALL);
            let get = |k: &str| m.as_ref().and_then(|m| field(m, k)).map(clean);
            // its own helpers
            if get("UniqueID").is_some_and(|u| u.starts_with("SMAPI.")) {
                continue;
            }
            mods.push(Mod { name: get("Name").unwrap_or_else(|| clean(e.name.trim_start_matches('.'))), version: get("Version"), off, item: None });
        } else if depth < 3 {
            todo.extend(dirs(&e.path).into_iter().map(|d| (d, depth + 1, off)));
        }
    }
    let mut g = group("smapi", "smapi", "SMAPI").with_mods(mods);
    let deps = super::files::read(&dir.join("StardewModdingAPI.deps.json"), SMALL);
    g.detail = deps.and_then(|t| Some(clean(t.split_once("\"StardewModdingAPI/")?.1.split('"').next()?))).filter(|v| v.len() < 40);
    g.folder = sub(dir, "Mods").or_else(|| Some(dir.to_path_buf()));
    let exe = dir.join("StardewModdingAPI.exe");
    if q.os == Os::Windows && exe.is_file() {
        f.ways.push(Way { id: "smapi".into(), mods: true, name: "SMAPI".into(), detail: None, start: Some(Start::GameExe(exe)) });
    } else {
        // on macOS and Linux SMAPI's installer takes the place of the game's start script
        g.always = q.os != Os::Windows;
    }
    f.loaders.push(Loader { name: "SMAPI", file: dir.join("StardewModdingAPI.dll") });
    f.groups.push(g);
}

/// The mods UE4SS brings along (its repository, `assets/Mods`).
const UE4SS_OWN: [&str; 11] = [
    "actordumpermod",
    "bpml_genericfunctions",
    "bpmodloadermod",
    "cheatmanagerenablermod",
    "consolecommandsmod",
    "consoleenablermod",
    "jsbluaprofilermod",
    "keybinds",
    "linetracemod",
    "shared",
    "splitscreenmod",
];

/// Unreal Engine: `Mods/<name>`, switched on in `mods.txt` (`Name : 1`), in `mods.json` or by a file `enabled.txt`.
fn ue4ss(q: &Query, dir: &Path, f: &mut Finds) {
    let root = sub(dir, "Mods");
    let mut on: HashSet<String> = HashSet::new();
    if let Some(r) = &root {
        for l in super::files::read(&r.join("mods.txt"), SMALL).unwrap_or_default().lines() {
            if let Some((n, v)) = l.split(';').next().and_then(|l| l.split_once(':')) {
                if v.trim() == "1" {
                    on.insert(n.trim().to_lowercase());
                }
            }
        }
        for m in json(&r.join("mods.json"), SMALL).as_ref().and_then(|v| v.as_array()).into_iter().flatten() {
            if m.get("mod_enabled").and_then(|b| b.as_bool()) == Some(true) {
                on.extend(field(m, "mod_name").map(str::to_lowercase));
            }
        }
    }
    let mods = root.as_deref().map(dirs).unwrap_or_default();
    let mods = mods.into_iter().filter(|e| !UE4SS_OWN.contains(&e.name.to_ascii_lowercase().as_str()) && own(q, f, e)).map(|e| {
        let off = !on.contains(&e.name.to_lowercase()) && !e.path.join("enabled.txt").is_file();
        Mod { name: clean(&e.name), off, ..Default::default() }
    });
    let mut g = group("ue4ss", "ue4ss", "UE4SS").with_mods(mods.collect());
    g.detail = logged(&dir.join("UE4SS.log"), "UE4SS - ");
    g.folder = root.or_else(|| Some(dir.to_path_buf()));
    g.always = true;
    f.loaders.push(Loader { name: "UE4SS", file: dir.join("UE4SS.dll") });
    f.groups.push(g);
}

/// Cyberpunk 2077: CD PROJEKT RED's own tool. The game loads its mods only when it is started with `-modded`.
fn redmod(q: &Query, dir: &Path, f: &mut Finds) {
    if !sub(dir, "tools/redmod/bin").is_some_and(|b| b.join("redMod.exe").is_file()) {
        return;
    }
    let root = sub(dir, "mods");
    let mods = root.as_deref().map(dirs).unwrap_or_default().into_iter().filter(|e| own(q, f, e)).filter_map(|e| {
        let i = json(&e.path.join("info.json"), SMALL)?;
        Some(Mod { name: field(&i, "name").map(clean).unwrap_or_else(|| clean(&e.name)), version: field(&i, "version").map(clean), ..Default::default() })
    });
    let mut g = group("redmod", "redmod", "REDmod").with_mods(mods.collect());
    // the tool comes with the game: without a mod in its folder there is nothing to say
    if !root.as_deref().is_some_and(|r| !dirs(r).is_empty()) {
        return;
    }
    g.folder = root;
    if q.takes_args {
        f.ways.push(Way { id: "redmod".into(), mods: true, name: "REDmod".into(), detail: None, start: Some(Start::Args(vec!["-modded".into()])) });
    }
    f.groups.push(g);
}

fn paks(q: &Query, s: &Survey, f: &mut Finds) {
    let mut names = HashSet::new();
    let mut mods = Vec::new();
    for d in &s.paks {
        let deeper = dirs(d).into_iter().take(200).flat_map(|x| list(&x.path));
        for e in list(d).into_iter().chain(deeper).filter(|e| !e.dir && own(q, f, e)) {
            // one mod is up to three files of the same name: .pak, .utoc, .ucas
            let Some((stem, ext)) = e.name.rsplit_once('.') else { continue };
            if ext.eq_ignore_ascii_case("pak") && names.insert(stem.to_lowercase()) {
                mods.push(Mod { name: clean(stem.trim_end_matches("_P")), ..Default::default() });
            }
        }
    }
    let mut g = group("paks", "paks", "").with_mods(mods);
    if g.total > 0 {
        g.folder = s.paks.first().cloned();
        g.always = true;
        f.groups.push(g);
    }
}

/// The official Minecraft launcher: Fabric, Forge and Quilt are versions of their own, all of them share one `mods` folder.
pub(super) fn minecraft(dir: &Path, f: &mut Finds) {
    let versions = sub(dir, "versions").map(|v| dirs(&v)).unwrap_or_default();
    let is = |n: &str| {
        let n = n.to_ascii_lowercase();
        [("neoforge", "NeoForge"), ("fabric-loader", "Fabric"), ("quilt-loader", "Quilt"), ("forge", "Forge")]
            .into_iter()
            .find(|(k, _)| n.contains(k))
            .map(|x| x.1)
    };
    let mut names: Vec<&str> = versions.iter().filter_map(|v| is(&v.name)).collect();
    names.sort_unstable();
    names.dedup();
    let Some(folder) = sub(dir, "mods").filter(|_| !names.is_empty()) else { return };
    let mut g = group("minecraft", "minecraft", &names.join(", ")).with_mods(jars(&folder));
    if g.total > 0 {
        g.folder = Some(folder);
        f.groups.push(g);
    }
}
