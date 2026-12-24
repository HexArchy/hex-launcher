//! PPSSPP: recent and pinned games and the folder its browser stands in (`ppsspp.ini`), and the games installed on its memory stick.

use super::env::{text, walk};
use super::find::Emu;
use super::formats::{disc_file, read_at, sfo, Ini};
use super::{roots, stem, systems, Ctx, Found};
use std::path::{Path, PathBuf};

/// `ULUS10041` of a disc image.
fn disc_id(p: &Path) -> Option<String> {
    let b = disc_file(p, "UMD_DATA.BIN")?;
    let id: String = String::from_utf8_lossy(b.split(|c| *c == b'|').next()?).chars().filter(char::is_ascii_alphanumeric).collect();
    (id.len() == 9).then_some(id)
}

/// The text values inside an `EBOOT.PBP`.
fn pbp(p: &Path) -> Vec<(String, String)> {
    let get = || {
        let mut f = std::fs::File::open(p).ok()?;
        let h = read_at(&mut f, 0, 16)?;
        let n = |i: usize| h.get(i..i + 4).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes);
        let (a, b) = (n(8)?, n(12)?);
        let len = usize::try_from(b.checked_sub(a)?).ok()?;
        (h.starts_with(b"\0PBP") && len <= 1 << 20).then(|| read_at(&mut f, u64::from(a), len))?
    };
    get().map(|b| sfo(&b)).unwrap_or_default()
}

pub fn read(c: &mut Ctx<'_>) {
    let e = c.env;
    let Some(s) = systems::by_id("psp") else { return };
    // Windows: the memory stick lies beside the program, unless an installer left `installed.txt` (with the folder in it, or empty)
    let portable = |dir: &Path| match std::fs::read(dir.join("installed.txt")) {
        Ok(b) => e.path(String::from_utf8_lossy(&b).lines().next().unwrap_or("").trim_start_matches('\u{feff}'), None),
        Err(_) => Some(dir.join("memstick")).filter(|d| d.join("PSP").is_dir()),
    };
    let usual = [e.documents("PPSSPP"), e.config("ppsspp"), e.home(".config/ppsspp"), e.config("PPSSPP")];
    for (i, root) in roots(&c.of(Emu::Ppsspp), e, portable, &usual, &["config/ppsspp"]) {
        let Some(t) = text(&root.join("PSP/SYSTEM/ppsspp.ini"), "ppsspp.ini", 4 << 20) else { continue };
        let ini = Ini::parse(&t);
        let mut files: Vec<PathBuf> = Vec::new();
        for p in ini.section("Recent").filter(|x| x.0.starts_with("FileName")).chain(ini.section("PinnedPaths")).filter_map(|x| e.path(x.1, Some(&root))) {
            let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            if s.files.contains(&ext.as_str()) && c.disk.has(&p) {
                files.push(p);
            } else if ext.is_empty() && p.is_dir() {
                folder(&p, &mut files);
            }
        }
        if let Some(d) = ini.get("General", "CurrentDirectory").and_then(|p| e.path(p, Some(&root))) {
            folder(&d, &mut files);
        }
        for p in walk(&root.join("PSP/GAME"), true, &["pbp"]) {
            if p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("EBOOT.PBP")) {
                files.push(p);
            }
        }
        files.sort();
        files.dedup();
        for p in files {
            let info = if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("pbp")) { pbp(&p) } else { Vec::new() };
            let get = |k: &str| info.iter().find(|x| x.0 == k).map(|x| x.1.clone());
            // a patch of a game on a disc
            if get("CATEGORY").is_some_and(|c| c == "PG") {
                continue;
            }
            let id = get("DISC_ID").or_else(|| disc_id(&p));
            let folder = p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("EBOOT.PBP")).then(|| p.parent().map(Path::to_path_buf)).flatten();
            let title = get("TITLE").map(|t| t.replace(['\n', '\r'], " "));
            let cmd = i.play(&p);
            let Some(mut f) = Found::new(s, p, title.as_deref().map(|t| (t, true)), (i, cmd)) else { continue };
            f.place = folder;
            if let Some(v) = id.and_then(|id| ini.get("PlayTime", &id).map(String::from)) {
                let mut n = v.split(',').map(|x| x.trim().parse::<i64>().unwrap_or(0));
                f.secs = n.next().and_then(|n| u64::try_from(n).ok()).unwrap_or(0);
                f.last = n.next().filter(|n| *n > 0);
            }
            c.push(Some(f));
        }
    }
}

/// A folder of the file browser may hold anything: only what is surely for the PSP is taken.
fn folder(dir: &Path, out: &mut Vec<PathBuf>) {
    let psp = dir.file_name().is_some_and(|n| systems::by_folder(&n.to_string_lossy()).is_some_and(|s| s.id == "psp"));
    out.extend(walk(dir, false, &["iso", "cso", "chd"]).into_iter().filter(|p| {
        let iso = p.extension().is_some_and(|x| x.eq_ignore_ascii_case("iso"));
        if iso {
            disc_id(p).is_some()
        } else {
            psp || stem(p).to_lowercase().contains("psp")
        }
    }));
}
