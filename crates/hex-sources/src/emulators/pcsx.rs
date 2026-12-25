//! PCSX2 (`inis/PCSX2.ini`) and DuckStation (`settings.ini`): both keep the game folders under `[GameList]`, covers in one folder by title or
//! product code, and `playtime.dat`.

use super::env::{text, walk, Env};
use super::find::{Emu, Install};
use super::formats::{playtime_dat, ps_serial, serial_in, Ini};
use super::{roots, stem, systems, Ctx, Found};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// `portable.txt` may name another folder.
fn portable2(dir: &Path) -> Option<PathBuf> {
    let named = std::fs::read(dir.join("portable.txt")).ok().filter(|b| b.len() <= 4096);
    let named = named.map(|b| super::env::tidy(&dir.join(String::from_utf8_lossy(&b).trim()))).filter(|p| !p.to_string_lossy().starts_with(r"\\"));
    named.or_else(|| ["portable.ini", "portable.txt"].iter().any(|f| dir.join(f).is_file()).then(|| dir.to_path_buf()))
}

/// Settings beside the program are enough for DuckStation.
fn portable1(dir: &Path) -> Option<PathBuf> {
    ["portable.txt", "settings.ini"].iter().any(|f| dir.join(f).is_file()).then(|| dir.to_path_buf())
}

pub fn read(c: &mut Ctx<'_>) {
    let e = c.env;
    let ps2 = [e.documents("PCSX2"), e.config("PCSX2")];
    for (i, root) in roots(&c.of(Emu::Pcsx2), e, portable2, &ps2, &["config/PCSX2"]) {
        list(c, i, &root, &root.join("inis/PCSX2.ini"), &root.join("inis/playtime.dat"), "ps2");
    }
    let ps1 = [e.documents("DuckStation"), e.local("DuckStation"), e.config("duckstation"), e.home(".local/share/duckstation")];
    for (i, root) in roots(&c.of(Emu::DuckStation), e, portable1, &ps1, &["config/duckstation", "data/duckstation"]) {
        list(c, i, &root, &root.join("settings.ini"), &root.join("playtime.dat"), "psx");
    }
}

/// The `[GameList]` folders without the excluded ones.
fn files(env: &Env, ini: &Ini, root: &Path, exts: &[&str]) -> Vec<PathBuf> {
    let out: Vec<PathBuf> = ini.all("GameList", "ExcludedPaths").filter_map(|p| env.path(p, Some(root))).collect();
    let mut v: Vec<PathBuf> = [("Paths", false), ("RecursivePaths", true)]
        .into_iter()
        .flat_map(|(k, deep)| ini.all("GameList", k).filter_map(|p| env.path(p, Some(root))).map(move |p| (p, deep)).collect::<Vec<_>>())
        .flat_map(|(p, deep)| walk(&p, deep, exts))
        .filter(|p| !out.iter().any(|x| p.starts_with(x)))
        .collect();
    v.sort();
    v.dedup();
    v
}

fn list(c: &mut Ctx<'_>, i: &Install, root: &Path, ini: &Path, times: &Path, system: &str) {
    let (Some(t), Some(s)) = (text(ini, "settings of the emulator", 4 << 20), systems::by_id(system)) else { return };
    let ini = Ini::parse(&t);
    let files = files(c.env, &ini, root, s.files);
    let covers = ini.get("Folders", "Covers").and_then(|p| c.env.path(p, Some(root))).unwrap_or_else(|| root.join("covers"));
    let times: HashMap<String, (u64, i64)> =
        text(times, "playtime.dat", 8 << 20).map(|t| playtime_dat(&t).into_iter().map(|(s, a, b)| (s, (a, b))).collect()).unwrap_or_default();
    // the code is read from the disc only when something is filed under it
    let by_code: HashMap<String, PathBuf> = covers_by_code(&covers);
    let need = !times.is_empty() || !by_code.is_empty();
    let codes = crate::util::par_map(&files, 4, |p| if need { serial_in(&stem(p)).or_else(|| ps_serial(p)) } else { None });
    for (p, code) in files.into_iter().zip(codes) {
        let name = stem(&p);
        let cmd = i.play(&p);
        let Some(mut f) = Found::new(s, p, None, (i, cmd)) else { continue };
        f.cover = c.disk.picture(&covers, &name).or_else(|| by_code.get(code.as_ref()?).cloned()).or_else(|| c.disk.picture(&covers, &f.title));
        if let Some((secs, last)) = code.and_then(|s| times.get(&s)) {
            (f.secs, f.last) = (*secs, Some(*last));
        }
        c.push(Some(f));
    }
}

/// `SLUS-20312.jpg`, `SLUS-20312_0643F90C.png`.
fn covers_by_code(dir: &Path) -> HashMap<String, PathBuf> {
    walk(dir, false, &["png", "jpg", "jpeg", "webp"])
        .into_iter()
        .filter_map(|p| {
            let s = stem(&p);
            let code = super::formats::serial(s.split_once('_').map_or(s.as_str(), |(a, _)| a))?;
            Some((code, p))
        })
        .collect()
}
