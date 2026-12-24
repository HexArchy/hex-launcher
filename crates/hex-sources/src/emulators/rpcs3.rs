//! RPCS3: `games.yml` (discs the user added) and the games installed in its `dev_hdd0`. Title, icon and picture come from the game itself.

use super::env::{text, Env};
use super::find::{Emu, Install};
use super::formats::{sfo, Ini};
use super::{roots, systems, Ctx, Found};
use std::path::{Path, PathBuf};

fn exists(p: PathBuf) -> Option<PathBuf> {
    p.is_file().then_some(p)
}

/// `KEY: value` lines; quotes as YAML writes them.
fn yml(text: &str) -> impl Iterator<Item = (String, String)> + '_ {
    text.lines().filter_map(|l| {
        let (k, v) = l.split_once(": ")?;
        let v = v.trim();
        let plain = |q: char| v.strip_prefix(q).and_then(|v| v.strip_suffix(q));
        let v = plain('"').map(|v| v.replace("\\\\", "\\")).or_else(|| plain('\'').map(|v| v.replace("''", "'"))).unwrap_or_else(|| v.to_string());
        Some((k.trim().trim_matches('"').to_string(), v))
    })
}

/// The settings folders of every RPCS3 on this PC.
fn settings<'a>(list: &[&'a Install], e: &Env) -> Vec<(&'a Install, PathBuf)> {
    // Windows: everything lies beside the program, or in `portable`
    let portable = |dir: &Path| {
        let p = dir.join("portable");
        if p.is_dir() {
            Some(p)
        } else {
            (dir.join("config").is_dir() || dir.join("dev_hdd0").is_dir()).then(|| dir.to_path_buf())
        }
    };
    roots(list, e, portable, &[e.config("rpcs3")], &["config/rpcs3"])
}

/// The folder that stands for the console's drive.
fn drive(root: &Path, e: &Env) -> PathBuf {
    [root.join("config/vfs.yml"), root.join("vfs.yml")]
        .iter()
        .find_map(|f| text(f, "vfs.yml", 1 << 20))
        .and_then(|t| {
            let v: Vec<_> = yml(&t).collect();
            let get = |k: &str| v.iter().find(|x| x.0.trim_matches('/') == k).map(|x| x.1.clone()).filter(|v| !v.is_empty());
            let base = get("$(EmulatorDir)").and_then(|p| e.path(&p, Some(root))).unwrap_or_else(|| root.to_path_buf());
            let p = get("dev_hdd0")?;
            e.path(p.strip_prefix("$(EmulatorDir)").unwrap_or(&p), Some(&base))
        })
        .unwrap_or_else(|| root.join("dev_hdd0"))
}

fn hdds_of(e: &Env) -> Vec<PathBuf> {
    let all = super::find::installs(e);
    let list: Vec<&Install> = all.iter().filter(|i| i.emu == Emu::Rpcs3).collect();
    settings(&list, e).into_iter().map(|(_, r)| drive(&r, e)).filter(|d| d.is_dir()).collect()
}

/// The `dev_hdd0` of every RPCS3 on this PC: the console keeps its users and their trophies there. `folders`: `gamefolders.json`.
pub fn hdds(folders: &Path) -> Vec<PathBuf> {
    let mut e = Env::real();
    e.added = super::added::read(folders);
    hdds_of(&e)
}

/// The trophy sets a game brings, by its folder: the names of the folders in `TROPDIR`.
pub fn trophy_sets(game: &Path) -> Vec<String> {
    let base = [game.join("PS3_GAME"), game.to_path_buf()].into_iter().find(|d| d.join("PARAM.SFO").is_file());
    let Some(rd) = base.and_then(|b| std::fs::read_dir(b.join("TROPDIR")).ok()) else { return Vec::new() };
    let mut v: Vec<String> = rd.flatten().take(64).filter(crate::util::entry_is_dir).filter_map(|d| d.file_name().into_string().ok()).collect();
    v.sort();
    v
}

pub fn read(c: &mut Ctx<'_>) {
    let e = c.env;
    let Some(s) = systems::by_id("ps3") else { return };
    for (i, root) in settings(&c.of(Emu::Rpcs3), e) {
        let mut dirs: Vec<(String, PathBuf, bool)> = Vec::new();
        for f in ["config/games.yml", "games.yml"] {
            if let Some(t) = text(&root.join(f), "games.yml", 4 << 20) {
                dirs.extend(yml(&t).filter_map(|(id, p)| Some((id, e.path(&p, Some(&root))?, false))));
            }
        }
        let hdd = drive(&root, e);
        if let Ok(rd) = std::fs::read_dir(hdd.join("game")) {
            dirs.extend(rd.flatten().take(5000).map(|d| (d.file_name().to_string_lossy().into_owned(), d.path(), true)));
        }
        let times = text(&root.join("GuiConfigs/persistent_settings.dat"), "persistent_settings.dat", 8 << 20).map(|t| Ini::parse(&t));
        for (id, dir, hdd) in dirs {
            // `EBOOT.BIN` itself, a disc folder with `PS3_GAME`, or the game's folder
            let base = [dir.join("PS3_GAME"), dir.clone()].into_iter().find(|d| d.join("PARAM.SFO").is_file());
            let Some(base) = base else { continue };
            let info = std::fs::metadata(base.join("PARAM.SFO")).ok().filter(|m| m.len() < 1 << 20).and_then(|_| std::fs::read(base.join("PARAM.SFO")).ok());
            let info = info.map(|b| sfo(&b)).unwrap_or_default();
            let get = |k: &str| info.iter().find(|x| x.0 == k).map(|x| x.1.replace(['\n', '\r'], " "));
            // on the drive: DG and HG start, GD is data or an update of a disc
            if hdd && !matches!(get("CATEGORY").as_deref(), Some("DG" | "HG")) {
                continue;
            }
            let Some(boot) = exists(base.join("USRDIR/EBOOT.BIN")) else { continue };
            let serial = get("TITLE_ID").unwrap_or(id);
            let cmd = i.play(&boot);
            let title = get("TITLE").unwrap_or_else(|| serial.clone());
            let Some(mut f) = Found::new(s, boot, Some((&title, true)), (i, cmd)) else { continue };
            // every file is called EBOOT.BIN: the product code is the one stable name
            f.key = super::id_part(&serial);
            f.place = Some(if dir.is_dir() { dir } else { base.clone() });
            f.icon = exists(base.join("ICON0.PNG"));
            f.hero = exists(base.join("PIC1.PNG"));
            if let Some(t) = &times {
                f.secs = t.get("Playtime", &serial).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0) / 1000;
                f.last = t.get("LastPlayed", &serial).and_then(|v| crate::util::unix_seconds(&format!("{} 12:00:00", v.get(..10)?))).map(|t| t.min(now()));
            }
            c.push(Some(f));
        }
    }
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

#[cfg(test)]
mod tests {
    use super::super::tests::Pc;
    use super::*;

    #[test]
    fn the_drive_and_the_sets_of_a_game() {
        let pc = Pc::new(hex_platform::Os::Linux);
        assert!(hdds_of(&pc.env).is_empty());
        pc.put("usr/bin/rpcs3", "").dir("home/.config/rpcs3/dev_hdd0");
        assert_eq!(hdds_of(&pc.env), [pc.at("home/.config/rpcs3/dev_hdd0")]);
        pc.put("home/.config/rpcs3/vfs.yml", "$(EmulatorDir): \"\"\n/dev_hdd0/: ~/ps3\n").dir("home/ps3");
        assert_eq!(hdds_of(&pc.env), [pc.at("home/ps3")]);
        pc.put("disc/PS3_GAME/PARAM.SFO", "").dir("disc/PS3_GAME/TROPDIR/NPWR00002_00").dir("disc/PS3_GAME/TROPDIR/NPWR00001_00");
        assert_eq!(trophy_sets(&pc.at("disc")), ["NPWR00001_00", "NPWR00002_00"]);
        assert!(trophy_sets(&pc.at("none")).is_empty());
    }
}
