//! Cemu: its own list with names and play time (`GameCache` of `settings.xml`), and the folders set in it.

use super::env::{text, walk};
use super::find::Emu;
use super::formats::{field, records, xml, Xml};
use super::{roots, systems, Ctx, Found};
use std::path::{Path, PathBuf};

pub fn read(c: &mut Ctx<'_>) {
    let e = c.env;
    let Some(s) = systems::by_id("wiiu") else { return };
    let portable = |dir: &Path| [dir.join("portable"), dir.to_path_buf()].into_iter().find(|d| d.join("settings.xml").is_file());
    for (i, root) in roots(&c.of(Emu::Cemu), e, portable, &[e.config("Cemu")], &["config/Cemu"]) {
        let Some(t) = text(&root.join("settings.xml"), "settings.xml", 16 << 20) else { continue };
        let base = i.dir();
        let mut known: Vec<PathBuf> = Vec::new();
        let (list, folders) = (part(&t, "GameCache"), part(&t, "GamePaths"));
        let mut games = Vec::new();
        records(list, "Entry", |r| {
            let id =
                field(r, "title_id").and_then(|v| v.parse::<i64>().ok().map(|n| n as u64).or_else(|| u64::from_str_radix(v.trim_start_matches("0x"), 16).ok()));
            // updates (0005000E) and add-ons (0005000C) are listed too
            if id.is_some_and(|id| !matches!(id >> 32, 0x0005_0000 | 0x0005_0002)) {
                return;
            }
            let Some(p) = field(r, "path").and_then(|p| e.path(p, base)) else { return };
            let name = field(r, "custom_name").or_else(|| field(r, "name")).map(|n| n.replace(['\n', '\r'], " "));
            let n = |k: &str| field(r, k).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            games.push((p, name, id, u64::try_from(n("time_played")).unwrap_or(0), n("last_played")));
        });
        for (p, name, id, secs, last) in games {
            if !p.exists() {
                continue;
            }
            known.push(p.clone());
            let cmd = i.play(&p);
            let place = unpacked(&p);
            if let Some(mut f) = Found::new(s, p, name.as_deref().map(|n| (n, true)), (i, cmd)) {
                // unpacked games start from `code/<short name>.rpx`, which says little
                if let Some(id) = id.filter(|_| f.path.extension().is_some_and(|x| x.eq_ignore_ascii_case("rpx"))) {
                    f.key = format!("{id:016x}");
                }
                f.place = place;
                (f.secs, f.last) = (secs, (last > 0).then_some(last));
                c.push(Some(f));
            }
        }
        let mut dirs = Vec::new();
        xml(folders, |x| {
            if let Xml::Text(t) = x {
                dirs.push(t);
            }
        });
        for p in dirs.iter().filter_map(|d| e.path(d, base)).flat_map(|d| walk(&d, true, &["wua", "wud", "wux", "rpx"])) {
            if known.contains(&p) {
                continue;
            }
            let mut name = None;
            if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("rpx")) {
                let Some(meta) = p.parent().filter(|d| d.ends_with("code")).and_then(Path::parent).map(|g| g.join("meta/meta.xml")) else { continue };
                let Some(t) = text(&meta, "meta.xml", 1 << 20) else { continue };
                let mut id = None;
                records(&t, "menu", |r| {
                    name = field(r, "longname_en").map(|n| n.replace(['\n', '\r'], " "));
                    id = field(r, "title_id").and_then(|v| u64::from_str_radix(v, 16).ok());
                });
                if name.is_none() || known.iter().any(|k| p.starts_with(k)) || id.is_some_and(|id| !matches!(id >> 32, 0x0005_0000 | 0x0005_0002)) {
                    continue;
                }
            }
            let cmd = i.play(&p);
            let place = unpacked(&p);
            c.push(Found::new(s, p, name.as_deref().map(|n| (n, true)), (i, cmd)).map(|f| Found { place, ..f }));
        }
    }
}

/// The folder of an unpacked game: `Game/code/game.rpx` -> `Game`.
fn unpacked(p: &Path) -> Option<PathBuf> {
    let dir = p.parent()?;
    (p.extension().is_some_and(|x| x.eq_ignore_ascii_case("rpx")) && dir.file_name().is_some_and(|n| n.eq_ignore_ascii_case("code")))
        .then(|| dir.parent().map(Path::to_path_buf))
        .flatten()
}

/// The text between `<name>` and `</name>`.
fn part<'a>(t: &'a str, name: &str) -> &'a str {
    let Some(a) = t.find(&format!("<{name}>")) else { return "" };
    let rest = &t[a + name.len() + 2..];
    &rest[..rest.find(&format!("</{name}>")).unwrap_or(rest.len())]
}
