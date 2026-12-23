//! ES-DE and EmulationStation (EmuDeck sets up the first): their game folders, `gamelist.xml` with names, and the pictures they downloaded.
//! How a game starts is taken from the front end's own choice of emulator when Hex knows that emulator, never as a command line to run.

use super::env::{text, walk};
use super::find::{Emu, Install};
use super::formats::{attr, field, records, xml, Xml};
use super::retroarch::Retro;
use super::systems::{self, System};
use super::{stem, Ctx, Found};
use hex_core::LaunchCmd;
use hex_platform::Os;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// One set of folders: where the games lie, the lists, the pictures, the files that say which emulators a console has.
struct Front {
    roms: PathBuf,
    lists: Option<PathBuf>,
    media: Option<PathBuf>,
    systems: Vec<PathBuf>,
}

/// A way to start a console's games as `es_systems.xml` names it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Way {
    Core(String),
    Own(Emu),
}

struct Command {
    label: String,
    way: Way,
}

fn fronts(c: &Ctx<'_>) -> Vec<Front> {
    let e = c.env;
    let mut homes: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
    let mut resources: Vec<PathBuf> = Vec::new();
    let os = match e.os {
        Os::Windows => "windows",
        Os::Linux => "linux",
        Os::Macos => "macos",
    };
    let file = format!("resources/systems/{os}/es_systems.xml");
    // the program's folder: portable copies keep everything beside it, and its resources can be read there
    let mut programs: Vec<PathBuf> = e.installed.clone();
    programs.extend(e.linked.iter().filter_map(|p| p.parent().map(Path::to_path_buf)));
    programs.extend(e.folders.programs.iter().flat_map(|p| [p.join("ES-DE"), p.join("ES-DE.app/Contents/Resources")]));
    programs.extend(e.drives.iter().flat_map(|d| [d.join("ES-DE"), d.join("Emulation/tools/EmulationStation-DE"), d.join("Emulators/ES-DE")]));
    programs.extend([e.config("EmuDeck/EmulationStation-DE"), e.home("EmuDeck/EmulationStation-DE")].into_iter().flatten());
    for p in programs {
        let known = p.join(&file);
        let known = if known.is_file() { known } else { p.join(format!("systems/{os}/es_systems.xml")) };
        if known.is_file() {
            resources.push(known);
        }
        if p.join("portable.txt").is_file() {
            homes.push((p.join("ES-DE"), Some(p.clone())));
        }
    }
    resources.extend(
        [PathBuf::from(format!("/usr/share/es-de/{file}")), format!("/usr/local/share/es-de/{file}").into()]
            .into_iter()
            .filter(|p| e.os == Os::Linux && p.is_file()),
    );
    homes.extend([e.esde_data.clone(), e.home("ES-DE"), e.home(".emulationstation")].into_iter().flatten().map(|p| (p, None)));
    let mut out: Vec<Front> = Vec::new();
    for (home, program) in homes {
        if !home.is_dir() {
            continue;
        }
        let set = ["settings/es_settings.xml", "es_settings.xml", "es_settings.cfg"]
            .iter()
            .find_map(|f| text(&home.join(f), "es_settings.xml", 1 << 20))
            .unwrap_or_default();
        let mut values: HashMap<String, String> = HashMap::new();
        xml(&set, |x| {
            if let Xml::Open("string", a, _) = x {
                values.extend(attr(a, "name").zip(attr(a, "value")));
            }
        });
        let dir = |key: &str| {
            let v = values.get(key)?.replace("%ESPATH%", &program.as_deref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default());
            e.path(&v, Some(program.as_deref().unwrap_or(&home)))
        };
        let Some(roms) = dir("ROMDirectory").or_else(|| program.as_ref().map(|p| p.join("ROMs")).filter(|p| p.is_dir())).or_else(|| e.home("ROMs")) else {
            continue;
        };
        let mut systems = vec![home.join("custom_systems/es_systems.xml")];
        systems.extend(resources.iter().cloned());
        let media = dir("MediaDirectory").or_else(|| Some(home.join("downloaded_media")));
        out.push(Front { roms, lists: Some(home.join("gamelists")), media, systems });
    }
    // EmuDeck without its front end: the folders it made for the games
    let deck = [".config/EmuDeck/settings.sh", "emudeck/settings.sh", "EmuDeck/settings.ps1"].iter().filter_map(|f| e.home(f));
    for f in deck.chain(e.config("EmuDeck/settings.ps1")) {
        let Some(t) = text(&f, "settings of EmuDeck", 1 << 20) else { continue };
        let roms = t
            .lines()
            .filter_map(|l| l.split_once('='))
            .find(|(k, _)| k.trim().trim_start_matches('$').eq_ignore_ascii_case("romsPath"))
            .map(|x| x.1.trim().trim_matches(['"', '\'']).to_string());
        let home = e.folders.home.as_deref().map(|h| h.to_string_lossy().into_owned()).unwrap_or_default();
        if let Some(roms) = roms.and_then(|r| e.path(&r.replace("$HOME", &home), None)).filter(|r| !out.iter().any(|x| x.roms == *r)) {
            out.push(Front { roms, lists: None, media: None, systems: resources.clone() });
        }
    }
    out
}

/// `%EMULATOR_RETROARCH% -L %CORE_RETROARCH%\snes9x_libretro.dll %ROM%` -> the core's file; `%EMULATOR_PCSX2% ...` -> PCSX2.
fn way(command: &str) -> Option<Way> {
    if let Some((_, rest)) = command.split_once("%CORE_RETROARCH%") {
        let name: String =
            rest.trim_start_matches(['/', '\\']).chars().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '+')).collect();
        return (name.contains("_libretro.") && !name.contains("..")).then_some(Way::Core(name));
    }
    let name = command.split("%EMULATOR_").nth(1)?.split('%').next()?;
    let emu = match name {
        "DOLPHIN" => Emu::Dolphin,
        "PCSX2" => Emu::Pcsx2,
        "DUCKSTATION" => Emu::DuckStation,
        "PPSSPP" => Emu::Ppsspp,
        "RPCS3" => Emu::Rpcs3,
        "CEMU" => Emu::Cemu,
        "RYUJINX" => Emu::Ryujinx,
        _ => return None,
    };
    Some(Way::Own(emu))
}

/// Folder name of a console -> its commands, in the front end's order.
fn commands(files: &[PathBuf]) -> HashMap<String, Vec<Command>> {
    let mut out: HashMap<String, Vec<Command>> = HashMap::new();
    for f in files {
        let Some(t) = text(f, "es_systems.xml", 16 << 20) else { continue };
        let (mut name, mut inside, mut label) = (String::new(), "", String::new());
        let mut list: Vec<Command> = Vec::new();
        xml(&t, |x| match x {
            Xml::Open("system", ..) => (name, list) = (String::new(), Vec::new()),
            Xml::Open("name", ..) => inside = "name",
            Xml::Open("command", a, _) => (inside, label) = ("command", attr(a, "label").unwrap_or_default()),
            Xml::Open(..) => inside = "",
            Xml::Text(t) => match inside {
                "name" => name = t,
                "command" => list.extend(way(&t).map(|way| Command { label: std::mem::take(&mut label), way })),
                _ => {}
            },
            Xml::Close("system") if !name.is_empty() => {
                // the user's own file comes first and wins
                out.entry(std::mem::take(&mut name)).or_insert_with(|| std::mem::take(&mut list));
            }
            Xml::Close(_) => inside = "",
        });
    }
    out
}

#[derive(Default, Clone)]
struct Meta {
    name: Option<String>,
    hidden: bool,
    emulator: Option<String>,
}

/// Paths are relative to the console's folder (`./Game.zip`).
fn gamelist(file: &Path, dir: &Path, c: &Ctx<'_>) -> (HashMap<PathBuf, Meta>, Option<String>) {
    let mut out = HashMap::new();
    let Some(t) = text(file, "gamelist.xml", 128 << 20) else { return (out, None) };
    let mut all = None;
    // it stands beside the list, not inside
    records(&t[..t.find("<gameList").unwrap_or(0)], "alternativeEmulator", |r| all = field(r, "label").map(String::from));
    let mut n = 0usize;
    records(&t, "game", |r| {
        n += 1;
        if let Some(p) = field(r, "path").and_then(|p| c.env.path(p, Some(dir))) {
            let is = |k: &str| field(r, k) == Some("true");
            let meta = Meta {
                name: field(r, "name").map(String::from),
                hidden: is("hidden") || is("nogamecount"),
                emulator: field(r, "altemulator").map(String::from),
            };
            out.insert(p, meta);
        }
    });
    if n == 0 && !t.contains("gameList") {
        crate::report::problem("gamelist.xml", "in an unknown format");
    }
    (out, all)
}

pub fn read(c: &mut Ctx<'_>, retro: &[Retro<'_>]) {
    for f in fronts(c) {
        let known = commands(&f.systems);
        let Ok(rd) = std::fs::read_dir(&f.roms) else { continue };
        let mut dirs: Vec<(String, PathBuf)> = rd.flatten().take(1000).map(|d| (d.file_name().to_string_lossy().into_owned(), d.path())).collect();
        dirs.sort();
        for (folder, dir) in dirs {
            let Some(s) = systems::by_folder(&folder) else { continue };
            // the RPCS3 reader knows these better: a disc is a whole folder
            if s.id == "ps3" {
                continue;
            }
            let beside = dir.join("gamelist.xml");
            let list = f.lists.as_ref().map(|l| l.join(&folder).join("gamelist.xml")).filter(|p| p.is_file()).unwrap_or(beside);
            let (meta, all) = gamelist(&list, &dir, c);
            let mut files = walk(&dir, true, s.files);
            // the discs of a list are parts of it
            let parts = parts_of_lists(&files);
            files.retain(|p| !parts.contains(p));
            let have: HashSet<PathBuf> = files.iter().cloned().collect();
            files.extend(meta.keys().filter(|p| !have.contains(*p) && !parts.contains(*p) && c.disk.has(p)).cloned());
            files.sort();
            let media = f.media.as_ref().map(|m| m.join(&folder));
            let list = known.get(&folder).map_or(&[][..], Vec::as_slice);
            for p in files {
                let m = meta.get(&p).cloned().unwrap_or_default();
                if m.hidden {
                    continue;
                }
                let wanted = m.emulator.as_ref().or(all.as_ref());
                let first = list.iter().filter(|x| wanted == Some(&x.label));
                let found = first.chain(list).find_map(|x| start(c, retro, &x.way, &p)).or_else(|| usual(c, retro, s, &p));
                let Some((i, cmd)) = found else {
                    c.waiting += usize::from(!retro.is_empty());
                    continue;
                };
                let rel = p.strip_prefix(&dir).ok().and_then(Path::parent).map(Path::to_path_buf).unwrap_or_default();
                let file = stem(&p);
                let Some(mut g) = Found::new(s, p, m.name.as_deref().map(|n| (n, true)), (i, cmd)) else { continue };
                if let Some(media) = &media {
                    let art = |kind: &str| c.disk.picture(&media.join(kind).join(&rel), &file);
                    g.cover = art("covers");
                    g.logo = art("marquees");
                    g.hero = art("fanart");
                }
                c.push(Some(g));
            }
        }
    }
}

fn start<'a>(c: &Ctx<'a>, retro: &[Retro<'a>], way: &Way, game: &Path) -> Option<(&'a Install, LaunchCmd)> {
    match way {
        Way::Own(e) => c.installs.iter().find(|i| i.emu == *e).map(|i| (i, i.play(game))),
        Way::Core(name) => retro.iter().find_map(|r| {
            let core = r.cores.join(name);
            c.disk.has(&core).then(|| (r.install, r.install.play_core(&core, &game.to_string_lossy())))
        }),
    }
}

/// Without the front end's own word: the console's emulator, else the core the user plays this console with in RetroArch.
fn usual<'a>(c: &Ctx<'a>, retro: &[Retro<'a>], s: &System, game: &Path) -> Option<(&'a Install, LaunchCmd)> {
    c.own(s)
        .map(|i| (i, i.play(game)))
        .or_else(|| retro.iter().find_map(|r| Some((r.install, r.install.play_core(r.by_system.get(s.id)?, &game.to_string_lossy())))))
}

/// The files that `.m3u` lists name.
fn parts_of_lists(files: &[PathBuf]) -> HashSet<PathBuf> {
    let mut out = HashSet::new();
    for l in files.iter().filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("m3u"))) {
        let Some(t) = text(l, "*.m3u", 256 << 10) else { continue };
        for line in t.lines().map(str::trim).filter(|x| !x.is_empty() && !x.starts_with('#')) {
            if let Some(d) = l.parent() {
                out.insert(super::env::tidy(&d.join(line)));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_emulators_are_taken_from_a_command() {
        assert_eq!(way(r"%EMULATOR_RETROARCH% -L %CORE_RETROARCH%\a_b_libretro.dll %ROM%"), Some(Way::Core("a_b_libretro.dll".into())));
        assert_eq!(way("%EMULATOR_PCSX2% -batch %ROM%"), Some(Way::Own(Emu::Pcsx2)));
        for bad in ["rm -rf %ROM%", "%EMULATOR_RETROARCH% -L %CORE_RETROARCH%/../../evil %ROM%", "%EMULATOR_", "%CORE_RETROARCH%", "%EMULATOR_XX% %ROM%"] {
            assert_eq!(way(bad), None, "{bad}");
        }
    }
}
