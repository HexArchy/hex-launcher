//! Cemu: its own list with names (`GameCache` of `settings.xml`) and the folders set in it. Since 2.0 the play time is kept the way the
//! console does (`PlayStats.dat` on its drive), and the list holds only what was counted before.

use super::env::Env;
use super::env::{text, walk};
use super::find::Emu;
use super::find::{Install, Start};
use super::formats::{attr, field, records, unescape, xml, Xml};
use super::{roots, systems, Ctx, Found};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Where the console's drive and the list of titles lie: beside the settings, but in a folder of its own on Linux.
fn data(env: &Env, i: &Install, root: &Path) -> PathBuf {
    let own = match &i.start {
        Start::Flatpak(_) => i.flatpak_data(env, "data/Cemu"),
        _ if env.os == hex_platform::Os::Linux && env.config("Cemu").as_deref() == Some(root) => env.home(".local/share/Cemu"),
        _ => None,
    };
    own.unwrap_or_else(|| root.to_path_buf())
}

/// Seconds played and the last day (at noon) by title id: a count, then entries of 20 bytes, all big-endian.
fn play_stats(b: &[u8]) -> HashMap<u64, (u64, i64)> {
    const DAY_ZERO: i64 = 946_684_800; // 2000-01-01
    let Some((n, rest)) = b.split_first_chunk::<4>() else { return HashMap::new() };
    let n = usize::try_from(u32::from_be_bytes(*n)).unwrap_or(0);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(i64::MAX, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
    rest.as_chunks::<20>()
        .0
        .iter()
        .take(n.min(256))
        .map(|e| {
            let id = e[..8].iter().fold(0, |v, b| v << 8 | u64::from(*b));
            let minutes = e[8..12].iter().fold(0, |v, b| v << 8 | u64::from(*b));
            let day = i64::from(u16::from_be_bytes([e[16], e[17]]));
            (id, (minutes * 60, (DAY_ZERO + day * 86_400 + 43_200).min(now)))
        })
        .collect()
}

/// The title ids Cemu found in the files of its folders. A `.wua` says it nowhere outside.
fn title_ids(env: &Env, data: &Path) -> HashMap<PathBuf, u64> {
    let mut out = HashMap::new();
    let Some(t) = text(&data.join("title_list_cache.xml"), "title_list_cache.xml", 16 << 20) else { return out };
    records(&t, "title", |r| {
        let id = r.iter().find(|x| x.0 == "@").and_then(|a| attr(&a.1, "titleId")).and_then(|v| u64::from_str_radix(&v, 16).ok());
        // the update and the add-ons of a game may lie in the same file
        if let Some((id, p)) = id.filter(|id| matches!(id >> 32, 0x0005_0000 | 0x0005_0002)).zip(field(r, "path").and_then(|p| env.path(p, None))) {
            out.entry(p).or_insert(id);
        }
    });
    out
}

pub fn read(c: &mut Ctx<'_>) {
    let e = c.env;
    let Some(s) = systems::by_id("wiiu") else { return };
    let portable = |dir: &Path| [dir.join("portable"), dir.to_path_buf()].into_iter().find(|d| d.join("settings.xml").is_file());
    for (i, root) in roots(&c.of(Emu::Cemu), e, portable, &[e.config("Cemu")], &["config/Cemu"]) {
        let Some(t) = text(&root.join("settings.xml"), "settings.xml", 16 << 20) else { continue };
        let base = i.dir();
        let data = data(e, i, &root);
        let drive = e.path(&unescape(part(&t, "mlc_path")), base);
        let stats = drive.unwrap_or_else(|| data.join("mlc01")).join("usr/save/system/pdm/80000001/PlayStats.dat");
        let stats = std::fs::metadata(&stats).ok().filter(|m| m.len() < 1 << 20).and_then(|_| std::fs::read(&stats).ok());
        let stats = stats.map(|b| play_stats(&b)).unwrap_or_default();
        let ids = if stats.is_empty() { HashMap::new() } else { title_ids(e, &data) };
        let played = |id: Option<u64>, p: &Path| id.or_else(|| ids.get(p).copied()).and_then(|id| stats.get(&id)).copied();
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
            let since = played(id, &p);
            if let Some(mut f) = Found::new(s, p, name.as_deref().map(|n| (n, true)), (i, cmd)) {
                // unpacked games start from `code/<short name>.rpx`, which says little
                if let Some(id) = id.filter(|_| f.path.extension().is_some_and(|x| x.eq_ignore_ascii_case("rpx"))) {
                    f.key = format!("{id:016x}");
                }
                f.place = place;
                (f.secs, f.last) = (secs, (last > 0).then_some(last));
                if let Some((secs, last)) = since {
                    (f.secs, f.last) = (f.secs.saturating_add(secs), f.last.max(Some(last)));
                }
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
            let (mut name, mut id) = (None, None);
            if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("rpx")) {
                let Some(meta) = p.parent().filter(|d| d.ends_with("code")).and_then(Path::parent).map(|g| g.join("meta/meta.xml")) else { continue };
                let Some(t) = text(&meta, "meta.xml", 1 << 20) else { continue };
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
            let (secs, last) = played(id, &p).map_or((0, None), |(s, l)| (s, Some(l)));
            c.push(Found::new(s, p, name.as_deref().map(|n| (n, true)), (i, cmd)).map(|f| Found { place, secs, last, ..f }));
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
