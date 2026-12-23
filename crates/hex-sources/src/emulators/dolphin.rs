//! Dolphin: the folders of `Dolphin.ini`, covers it downloaded itself, and `TimePlayed.ini`. GameCube and Wii are told apart by the disc.

use super::env::{text, walk, Env};
use super::find::{Emu, Start};
use super::formats::{read_at, Ini};
use super::{stem, systems, Ctx, Found};
use hex_platform::Os;
use std::path::{Path, PathBuf};

/// `.dol` and `.elf` are left out: next to games they are parts of an unpacked one.
const FILES: &[&str] = &["gcm", "tgc", "iso", "ciso", "gcz", "wbfs", "wia", "rvz", "nfs", "wad", "m3u"];

struct Dirs {
    config: PathBuf,
    cache: PathBuf,
}

fn dirs(env: &Env, start: &Start) -> Vec<Dirs> {
    let one = |user: PathBuf| Dirs { config: user.join("Config"), cache: user.join("Cache") };
    match (start, env.os) {
        (Start::Flatpak(id), _) => {
            let at = |d: &str| env.home(&format!(".var/app/{id}/{d}/dolphin-emu"));
            at("config").zip(at("cache")).map(|(config, cache)| Dirs { config, cache }).into_iter().collect()
        }
        (Start::File(p), Os::Windows) => {
            let dir = p.parent().unwrap_or(p);
            if dir.join("portable.txt").is_file() {
                return vec![one(dir.join("User"))];
            }
            [env.dolphin_user.clone(), env.documents("Dolphin Emulator"), env.config("Dolphin Emulator")].into_iter().flatten().map(one).collect()
        }
        (_, Os::Linux) => env.config("dolphin-emu").zip(env.home(".cache/dolphin-emu")).map(|(config, cache)| Dirs { config, cache }).into_iter().collect(),
        _ => env.config("Dolphin").map(one).into_iter().collect(),
    }
}

/// Id (`GALE01`), console and the name on the disc.
fn header(p: &Path) -> Option<(String, &'static str, String)> {
    let ext = p.extension()?.to_string_lossy().to_lowercase();
    let mut f = std::fs::File::open(p).ok()?;
    let at = match ext.as_str() {
        "wbfs" => 0x200,
        "rvz" | "wia" => 0x58,
        "ciso" => 0x8000,
        "iso" | "gcm" => 0,
        _ => return None,
    };
    let b = read_at(&mut f, at, 0x80)?;
    let system = if b[0x18..0x1c] == [0x5D, 0x1C, 0x9E, 0xA3] {
        "wii"
    } else if b[0x1c..0x20] == [0xC2, 0x33, 0x9F, 0x3D] {
        "gc"
    } else {
        return None;
    };
    let id = b[..6].iter().all(u8::is_ascii_alphanumeric).then(|| b[..6].iter().map(|c| *c as char).collect::<String>())?;
    let name: String = b[0x20..0x60].iter().take_while(|c| (0x20..0x7f).contains(*c)).map(|c| *c as char).collect();
    Some((id, system, name.trim().to_string()))
}

pub fn read(c: &mut Ctx<'_>) {
    let mut seen: Vec<PathBuf> = Vec::new();
    for i in c.of(Emu::Dolphin) {
        for d in dirs(c.env, &i.start) {
            if seen.contains(&d.config) {
                continue;
            }
            let Some(t) = text(&d.config.join("Dolphin.ini"), "Dolphin.ini", 4 << 20) else { continue };
            let ini = Ini::parse(&t);
            let deep = ini.get("General", "RecursiveISOPaths").is_some_and(|v| v.eq_ignore_ascii_case("true"));
            let base = i.dir();
            let mut files: Vec<PathBuf> = ini
                .section("General")
                .filter(|(k, _)| k.strip_prefix("ISOPath").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())))
                .filter_map(|(_, v)| c.env.path(v, base))
                .flat_map(|p| walk(&p, deep, FILES))
                .collect();
            files.sort();
            files.dedup();
            let times = text(&d.config.join("TimePlayed.ini"), "TimePlayed.ini", 4 << 20).map(|t| Ini::parse(&t));
            let covers = d.cache.join("GameCovers");
            let heads = crate::util::par_map(&files, 4, |p| header(p));
            for (p, h) in files.into_iter().zip(heads) {
                let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
                let system = h.as_ref().map(|h| h.1).or_else(|| match ext.as_str() {
                    "wbfs" | "wad" | "nfs" => Some("wii"),
                    "gcm" | "tgc" => Some("gc"),
                    // a compressed image: the folder says it, else GameCube
                    "gcz" | "m3u" | "ciso" => {
                        let dir = p.parent().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        Some(systems::by_folder(&dir).map(|s| s.id).filter(|s| *s == "wii").unwrap_or("gc"))
                    }
                    // an .iso without the mark of a Nintendo disc belongs to another console
                    _ => None,
                });
                let Some(s) = system.and_then(systems::by_id) else { continue };
                let file = stem(&p);
                // `GALE01.iso`, `Some Game [GALE01]/GALE01.wbfs`
                let name = h.as_ref().filter(|h| file.eq_ignore_ascii_case(&h.0)).map(|h| {
                    let dir =
                        p.parent().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned()).filter(|n| n.contains(&h.0) && n.len() > h.0.len() + 2);
                    dir.unwrap_or_else(|| h.2.clone())
                });
                let beside = c.disk.picture(p.parent().unwrap_or(&p), &format!("{file}.cover"));
                let cmd = i.play(&p);
                let Some(mut f) = Found::new(s, p, name.as_deref().map(|n| (n, false)), (i, cmd)) else { continue };
                f.cover = beside.or_else(|| c.disk.picture(&covers, &h.as_ref()?.0));
                f.secs = h.as_ref().and_then(|h| times.as_ref()?.get("TimePlayed", &h.0)?.parse::<u64>().ok()).unwrap_or(0) / 1000;
                c.push(Some(f));
            }
            seen.push(d.config);
        }
    }
}
