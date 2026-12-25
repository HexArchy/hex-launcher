//! Trophies of the PlayStation 3 emulator RPCS3, from the files it keeps on this PC. Read only.
//!
//! `<dev_hdd0>/home/<user>/trophy/<set>/` holds what the console itself would: `TROPCONF.SFM` (XML: the list, with names in the game's own
//! language), `TROP.SFM` and `TROP_<nn>.SFM` (the names in other languages), `TROPUSR.DAT` (what is earned, big endian) and one picture per
//! trophy, `TROP<nnn>.PNG`. In `TROPUSR.DAT` every trophy has a block of type 6: a head of 16 bytes (type, size 0x60, number, zero), then
//! 0x60 bytes, in them at 0 the number, at 4 whether it is earned, and at 16 the time in microseconds since the year 1.
//! All of it is another program's: sizes and counts are capped, and anything odd is left out.

use crate::trophies::{assemble, by_id, clean, GameTrophies, Raw, Tier};
use crate::trophypage::unescape;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const MAX_LIST: u64 = 2 << 20;
const MAX_EARNED: u64 = 1 << 20;
const MAX_PICTURE: u64 = 4 << 20;
/// A set has 128 at most.
const MAX_TROPHIES: usize = 256;
/// Seconds from the year 1 to 1970.
const YEAR_ONE: i64 = 62_135_596_800;

/// `NPWR01234_00`.
pub fn set_ok(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() == 12
        && b[..4].iter().all(u8::is_ascii_uppercase)
        && b[4..9].iter().all(u8::is_ascii_digit)
        && b[9] == b'_'
        && b[10..].iter().all(u8::is_ascii_digit)
}

/// An ordinary file of a sensible size; never a link, a pipe or a device.
fn plain(p: &Path, max: u64) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file() && m.len() <= max)
}

fn load(p: &Path, max: u64) -> Option<Vec<u8>> {
    plain(p, max).then(|| std::fs::read(p).ok()).flatten()
}

fn attr<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    let rest = head.split_once(&format!(" {name}=\""))?.1;
    Some(rest.split_once('"')?.0)
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Entry {
    id: u32,
    hidden: bool,
    grade: char,
    name: String,
    desc: String,
}

fn parse_list(xml: &str) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for block in xml.split("<trophy ").skip(1).take(MAX_TROPHIES) {
        let block = block.split("</trophy>").next().unwrap_or("");
        let head = format!(" {}", block.split('>').next().unwrap_or(""));
        let Some(id) = attr(&head, "id").and_then(|v| v.trim().parse::<u32>().ok()).filter(|i| *i < 1000) else { continue };
        let text = |tag: &str, max| {
            let t = block.split_once(&format!("<{tag}>")).and_then(|x| x.1.split_once(&format!("</{tag}>"))).map_or("", |x| x.0);
            clean(&unescape(t), max)
        };
        if out.iter().any(|e| e.id == id) {
            continue;
        }
        let grade = attr(&head, "ttype").and_then(|v| v.chars().next()).unwrap_or('B');
        // not said: a secret, a name shown too early cannot be taken back
        out.push(Entry { id, hidden: attr(&head, "hidden") != Some("no"), grade, name: text("name", 120), desc: text("detail", 400) });
    }
    out
}

/// Number of the trophy -> when (`None`: not known).
fn parse_earned(b: &[u8]) -> HashMap<u32, Option<i64>> {
    let n = |o: usize| b.get(o..o + 4).map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]));
    let mut out = HashMap::new();
    let mut at = 0;
    while at + 16 + 0x60 <= b.len() {
        if (n(at), n(at + 4)) != (Some(6), Some(0x60)) {
            at += 16;
            continue;
        }
        let d = at + 16;
        if let (Some(id), Some(1)) = (n(d).filter(|i| *i < 1000), n(d + 4)) {
            let us = b[d + 16..d + 24].iter().fold(0u64, |v, x| (v << 8) | u64::from(*x));
            let t = i64::try_from(us / 1_000_000).unwrap_or(0) - YEAR_ONE;
            // the console is of 2006; a clock set wrong is no date
            out.insert(id, (1_136_073_600..4_102_444_800).contains(&t).then_some(t));
        }
        at = d + 0x60;
    }
    out
}

/// The console's number of a language.
fn language(steam: &str) -> Option<u8> {
    let all = [
        "japanese",
        "english",
        "french",
        "spanish",
        "german",
        "italian",
        "dutch",
        "portuguese",
        "russian",
        "koreana",
        "tchinese",
        "schinese",
        "finnish",
        "swedish",
        "danish",
        "norwegian",
        "polish",
        "brazilian",
    ];
    all.iter().position(|l| *l == steam).and_then(|i| u8::try_from(i).ok())
}

/// The folder of a set of the console's user who played last.
fn folder(hdds: &[PathBuf], set: &str) -> Option<PathBuf> {
    if !set_ok(set) {
        return None;
    }
    let mut best: Option<(SystemTime, PathBuf)> = None;
    for users in hdds.iter().filter_map(|h| std::fs::read_dir(h.join("home")).ok()) {
        for u in users.flatten().take(100) {
            let dir = u.path().join("trophy").join(set);
            let Ok(m) = std::fs::symlink_metadata(dir.join("TROPUSR.DAT")) else { continue };
            let t = m.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            if plain(&dir.join("TROPCONF.SFM"), MAX_LIST) && best.as_ref().is_none_or(|b| t > b.0) {
                best = Some((t, dir));
            }
        }
    }
    best.map(|b| b.1)
}

/// The entries of the lists, secrets with their names where they have one, and the metal of each.
fn entries(hdds: &[PathBuf], sets: &[String], lang: &str) -> (Vec<Raw>, HashMap<String, Tier>) {
    let mut raws = Vec::new();
    let mut grades: HashMap<String, Tier> = HashMap::new();
    for set in sets.iter().take(8) {
        let Some(dir) = folder(hdds, set) else { continue };
        let list = |name: &str| load(&dir.join(name), MAX_LIST).map(|b| parse_list(&String::from_utf8_lossy(&b))).unwrap_or_default();
        let entries = list("TROPCONF.SFM");
        let names = language(lang).map(|n| list(&format!("TROP_{n:02}.SFM"))).filter(|l| !l.is_empty()).unwrap_or_else(|| list("TROP.SFM"));
        let earned = load(&dir.join("TROPUSR.DAT"), MAX_EARNED).map(|b| parse_earned(&b)).unwrap_or_default();
        for e in entries {
            let own = names.iter().find(|n| n.id == e.id && !n.name.is_empty()).unwrap_or(&e);
            let got = earned.get(&e.id);
            let secret = e.hidden && got.is_none();
            let id = format!("{set}:{}", e.id);
            // a secret has no name in some lists; without one it is no use to show an earned one either
            if own.name.is_empty() && !secret {
                continue;
            }
            // the picture of a secret stays one too
            let icon = Some(dir.join(format!("TROP{:03}.PNG", e.id))).filter(|p| !secret && plain(p, MAX_PICTURE)).and_then(|p| Some(p.to_str()?.to_string()));
            grades.insert(id.clone(), grade(e.grade));
            raws.push(Raw {
                id,
                name: own.name.clone(),
                desc: own.desc.clone(),
                unlocked: got.is_some(),
                at: got.copied().flatten(),
                icon_locked: icon.clone(),
                icon,
                hidden: Some(e.hidden),
            });
        }
    }
    (raws, grades)
}

/// Name and description of one trophy, also of a secret.
pub fn text_of(hdds: &[PathBuf], sets: &[String], lang: &str, id: &str) -> Option<(String, String)> {
    entries(hdds, sets, lang).0.into_iter().find(|r| r.id == id).map(|r| (r.name, r.desc))
}

/// The trophies of a game whose own files name `sets`. `None`: it was never started in RPCS3, or it has none.
pub fn read(hdds: &[PathBuf], sets: &[String], lang: &str) -> Option<GameTrophies> {
    let (raws, grades) = entries(hdds, sets, lang);
    if raws.is_empty() {
        return None;
    }
    let looks = by_id(&raws);
    let mut g = assemble(0, "rpcs3", raws, &looks, &HashMap::new());
    for t in &mut g.items {
        t.tier = grades.get(&t.id).copied().unwrap_or(Tier::Common);
        t.graded = true;
    }
    Some(g)
}

/// The metal the game's makers gave it. Hex draws its tiers in the same metals.
fn grade(c: char) -> Tier {
    match c {
        'P' => Tier::UltraRare,
        'G' => Tier::VeryRare,
        'S' => Tier::Rare,
        _ => Tier::Common,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "<!--Sce-Np-Trophy-Signature: 00--><trophyconf version=\"1.1\"><npcommid>NPWR00001_00</npcommid><title-name>Game</title-name>\n\
        <trophy id=\"000\" hidden=\"no\" ttype=\"P\" pid=\"-1\"><name>All &amp; more</name><detail>Get all</detail></trophy>\n\
        <trophy id=\"001\" hidden=\"no\" ttype=\"B\" pid=\"0\"><name>First</name><detail>Start</detail></trophy>\n\
        <trophy id=\"002\" hidden=\"yes\" ttype=\"G\" pid=\"0\"><name>Secret</name><detail>Spoiler</detail></trophy></trophyconf>";

    /// The blocks of the file this reader looks at, and one of another type before them.
    fn earned(rows: &[(u32, u32, u64)]) -> Vec<u8> {
        let mut b = vec![0u8; 0x30];
        b.extend([0, 0, 0, 4, 0, 0, 0, 0x50].iter().chain([0u8; 8 + 0x50].iter()));
        for (id, got, us) in rows {
            b.extend([6u32, 0x60, *id, 0].iter().flat_map(|v| v.to_be_bytes()));
            let mut d = [0u8; 0x60];
            d[..4].copy_from_slice(&id.to_be_bytes());
            d[4..8].copy_from_slice(&got.to_be_bytes());
            d[16..24].copy_from_slice(&us.to_be_bytes());
            b.extend(d);
        }
        b
    }
    fn us(unix: i64) -> u64 {
        u64::try_from((unix + YEAR_ONE) * 1_000_000).unwrap()
    }

    struct Home(PathBuf);
    impl Home {
        fn new(name: &str) -> Home {
            let d = std::env::temp_dir().join(format!("hex-ps3-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            Home(d)
        }
        fn put(&self, user: &str, file: &str, b: impl AsRef<[u8]>) {
            let d = self.0.join("home").join(user).join("trophy/NPWR00001_00");
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join(file), b).unwrap();
        }
        fn read(&self, lang: &str) -> Option<GameTrophies> {
            read(std::slice::from_ref(&self.0), &["NPWR00001_00".into(), "../../x".into()], lang)
        }
    }
    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_set_becomes_trophies_with_their_own_metals_and_secrets_stay() {
        let h = Home::new("set");
        assert!(h.read("english").is_none());
        h.put("00000001", "TROPCONF.SFM", LIST);
        h.put("00000001", "TROPUSR.DAT", earned(&[(0, 0, 0), (1, 1, us(1_700_000_000)), (2, 0, 0)]));
        h.put("00000001", "TROP001.PNG", "png");
        h.put("00000001", "TROP002.PNG", "png");
        h.put("00000001", "TROP_08.SFM", "<trophyconf><trophy id=\"001\"><name>Первый</name><detail>Начать</detail></trophy></trophyconf>");
        let g = h.read("russian").unwrap();
        assert_eq!((g.total, g.unlocked, g.source.as_str()), (3, 1, "rpcs3"));
        let (first, all, secret) = (&g.items[0], &g.items[1], &g.items[2]);
        assert_eq!((first.name.as_str(), first.at, first.tier), ("Первый", Some(1_700_000_000), Tier::Common));
        assert!(first.icon.as_ref().is_some_and(|p| p.ends_with("TROP001.PNG")));
        assert_eq!((all.name.as_str(), all.tier, all.unlocked), ("All & more", Tier::UltraRare, false));
        assert!(secret.hidden && secret.name.is_empty() && secret.desc.is_empty() && secret.icon.is_none() && secret.can_show);
        let text = text_of(std::slice::from_ref(&h.0), &["NPWR00001_00".into()], "russian", &secret.id);
        assert_eq!(text, Some(("Secret".into(), "Spoiler".into())), "only when it is asked for");
        assert_eq!(h.read("english").unwrap().items[0].name, "First");
    }

    #[test]
    fn the_user_who_played_last_is_read() {
        let h = Home::new("users");
        for (u, got) in [("00000001", 1), ("00000002", 0)] {
            h.put(u, "TROPCONF.SFM", LIST);
            h.put(u, "TROPUSR.DAT", earned(&[(1, got, us(1_700_000_000))]));
        }
        let old = std::fs::File::options().write(true).open(h.0.join("home/00000002/trophy/NPWR00001_00/TROPUSR.DAT")).unwrap();
        old.set_modified(SystemTime::UNIX_EPOCH).unwrap();
        assert_eq!(h.read("english").unwrap().unlocked, 1);
    }

    #[test]
    fn broken_files_give_less_and_never_a_panic() {
        let whole = earned(&[(1, 1, us(1_700_000_000)), (999_999, 1, 0), (2, 1, u64::MAX), (0, 7, 5)]);
        assert_eq!(parse_earned(&whole), HashMap::from([(1, Some(1_700_000_000)), (2, None)]));
        for n in 0..whole.len() {
            parse_earned(&whole[..n]);
        }
        for odd in ["", "<trophy ", "<trophy id=\"", "<trophy id=\"-1\"></trophy>", "<trophy id=\"99999999999\">", "<trophy id=\"1000\">"] {
            assert!(parse_list(odd).is_empty(), "{odd}");
        }
        assert_eq!(parse_list("<trophy id=\"3\"><name>x").first().map(|e| (e.hidden, e.name.as_str())), Some((true, "")));
        assert_eq!(parse_list(&"<trophy id=\"1\"><name>x</name></trophy>".repeat(5000)).len(), 1);
        assert!(set_ok("NPWR12345_00") && !set_ok("NPWR12345_0/") && !set_ok("..") && !set_ok("npwr12345_00"));
    }
}
