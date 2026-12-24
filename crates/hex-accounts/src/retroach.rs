//! RetroAchievements: what the user earned in games of old consoles, asked with their own web API key.
//!
//! The public web API only (`https://retroachievements.org/API/`, documented at api-docs.retroachievements.org): names, texts, pictures and
//! dates. The logic of the achievements is not public domain and is never asked for. A game is matched by one means only, the checksum
//! their own emulators use ([`fingerprint`]); a title is never enough. Discs have rules of their own per console and are left out.
//! Their answers and the game files are untrusted: sizes and counts are capped.

use crate::error::{AccError, Result};
use crate::http::Http;
use crate::trophies::{assemble, clean, GameTrophies, Raw, MAX_ITEMS};
use crate::util::urlencode;
use md5::{Digest, Md5};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// The one host asked. The pictures come from `media.retroachievements.org`.
pub const HOSTS: &[&str] = &["retroachievements.org"];
const API: &str = "https://retroachievements.org/API/";
/// The largest cartridge of these consoles has 64 MB (Nintendo DS: 512 MB, of which only parts are read).
const MAX_ROM: u64 = 128 << 20;

/// Their number of a console, for the systems of `hex_sources::emulators` whose games are one file with a plain checksum.
pub fn console(system: &str) -> Option<u32> {
    Some(match system {
        "md" => 1,
        "n64" => 2,
        "snes" => 3,
        "gb" => 4,
        "gba" => 5,
        "gbc" => 6,
        "nes" => 7,
        "pce" => 8,
        "32x" => 10,
        "sms" => 11,
        "lynx" => 13,
        "ngp" | "ngpc" => 14,
        "gg" => 15,
        "jaguar" => 17,
        "nds" => 18,
        "odyssey2" => 23,
        "pokemini" => 24,
        "a2600" => 25,
        "arcade" => 27,
        "vb" => 28,
        "sg1000" => 33,
        "coleco" => 44,
        "intv" => 45,
        "vectrex" => 46,
        "a7800" => 51,
        "ws" | "wsc" => 53,
        "fds" => 81,
        _ => return None,
    })
}

fn md5_hex(parts: &[&[u8]]) -> String {
    let mut h = Md5::new();
    parts.iter().for_each(|p| h.update(p));
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// The checksum RetroAchievements knows a game by. `None`: not such a file, or too big.
pub fn fingerprint(system: &str, file: &Path) -> Option<String> {
    console(system)?;
    if system == "arcade" {
        // a set of files that is known by its name
        let name = file.file_stem()?.to_str()?;
        return (!name.is_empty() && name.len() <= 64).then(|| md5_hex(&[name.as_bytes()]));
    }
    // a pipe or a device never ends
    let meta = std::fs::metadata(file).ok().filter(|m| m.is_file())?;
    let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "7z" => None,
        "zip" => of_zip(system, std::fs::File::open(file).ok()?),
        _ if system == "nds" => of_nds(&mut std::fs::File::open(file).ok()?),
        _ if meta.len() > MAX_ROM => None,
        _ => of_rom(system, &capped(std::fs::File::open(file).ok()?)?),
    }
}

fn capped(r: impl Read) -> Option<Vec<u8>> {
    let mut b = Vec::new();
    r.take(MAX_ROM + 1).read_to_end(&mut b).ok()?;
    (b.len() as u64 <= MAX_ROM).then_some(b)
}

/// An archive counts only when it holds one file: with several nobody can say which one the emulator starts.
fn of_zip(system: &str, f: impl Read + Seek) -> Option<String> {
    let mut z = zip::ZipArchive::new(f).ok()?;
    if z.len() > 64 {
        return None;
    }
    let mut only = None;
    for i in 0..z.len() {
        if z.by_index_raw(i).ok()?.is_file() && only.replace(i).is_some() {
            return None;
        }
    }
    let e = z.by_index(only?).ok()?;
    if e.size() > MAX_ROM {
        return None;
    }
    let b = capped(e)?;
    if system == "nds" {
        of_nds(&mut std::io::Cursor::new(b))
    } else {
        of_rom(system, &b)
    }
}

fn of_rom(system: &str, b: &[u8]) -> Option<String> {
    if b.is_empty() {
        return None;
    }
    // a header some copiers put before the game
    let skip = match system {
        "nes" if b.starts_with(b"NES\x1a") => 16,
        "fds" if b.starts_with(b"FDS\x1a") => 16,
        "snes" if b.len() % 0x2000 == 512 => 512,
        "pce" if b.len() % 0x2_0000 == 512 => 512,
        "a7800" if b.get(1..10) == Some(b"ATARI7800") => 128,
        "lynx" if b.starts_with(b"LYNX\0") => 64,
        _ => 0,
    };
    if system == "n64" {
        // three byte orders of the same cartridge; the checksum is of the console's own
        return match b[0] {
            0x80 => Some(md5_hex(&[b])),
            0x37 => Some(md5_hex(&[&swapped(b, 2)])),
            0x40 => Some(md5_hex(&[&swapped(b, 4)])),
            _ => None,
        };
    }
    Some(md5_hex(&[b.get(skip..).filter(|r| !r.is_empty())?]))
}

fn swapped(b: &[u8], word: usize) -> Vec<u8> {
    let mut v = b.to_vec();
    v.chunks_exact_mut(word).for_each(<[u8]>::reverse);
    v
}

/// The header, the two programs and the title of the cartridge.
fn of_nds(f: &mut (impl Read + Seek)) -> Option<String> {
    let mut head = [0u8; 512];
    f.seek(SeekFrom::Start(0)).ok()?;
    f.read_exact(&mut head).ok()?;
    let mut at = 0u64;
    if head[..4] == [0x2e, 0, 0, 0xea] && head[0xb0..0xb4] == [0x44, 0x46, 0x96, 0] {
        // a header of the SuperCard before the game's own
        at = 512;
        f.read_exact(&mut head).ok()?;
    }
    let n = |o: usize| u32::from_le_bytes([head[o], head[o + 1], head[o + 2], head[o + 3]]);
    let (arm9, arm7) = ((n(0x20), n(0x2c)), (n(0x30), n(0x3c)));
    if u64::from(arm9.1) + u64::from(arm7.1) > 16 << 20 {
        return None;
    }
    let mut part = |from: u32, len: u32| {
        let mut b = Vec::new();
        f.seek(SeekFrom::Start(at + u64::from(from))).ok()?;
        f.take(u64::from(len)).read_to_end(&mut b).ok()?;
        Some(b)
    };
    let (a, b, mut icon) = (part(arm9.0, arm9.1)?, part(arm7.0, arm7.1)?, part(n(0x68), 0xa00)?);
    if a.len() != arm9.1 as usize || b.len() != arm7.1 as usize {
        return None;
    }
    icon.resize(0xa00, 0);
    Some(md5_hex(&[&head[..0x160], &a, &b, &icon]))
}

/// The name of an account there.
pub fn user_ok(u: &str) -> bool {
    (2..=30).contains(&u.len()) && u.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
pub fn key_ok(k: &str) -> bool {
    (16..=64).contains(&k.len()) && k.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn ask(http: &dyn Http, call: &str, key: &str) -> Result<Value> {
    let r = http.get(&format!("{API}{call}&y={}", urlencode(key)), &[])?;
    match r.status {
        200 => serde_json::from_str(&r.body).map_err(|_| AccError::Parse("retroachievements".into())),
        401 | 403 | 419 => Err(AccError::Auth("retroachievements".into())),
        404 => Ok(Value::Null),
        429 => Err(AccError::RateLimited),
        s => Err(AccError::Network(format!("retroachievements {s}"))),
    }
}

/// The name as the site writes it; `None`: nobody there has it.
pub fn fetch_user(http: &dyn Http, user: &str, key: &str) -> Result<Option<String>> {
    let v = ask(http, &format!("API_GetUserProfile.php?u={}", urlencode(user)), key)?;
    Ok(v["User"].as_str().filter(|u| user_ok(u)).map(str::to_string))
}

/// Checksum -> game of one console, the games with achievements only. They ask to keep this answer for long.
pub fn fetch_games(http: &dyn Http, console: u32, key: &str) -> Result<BTreeMap<String, u32>> {
    let v = ask(http, &format!("API_GetGameList.php?i={console}&f=1&h=1"), key)?;
    let list = v.as_array().ok_or_else(|| AccError::Parse("retroachievements".into()))?;
    let mut out = BTreeMap::new();
    for g in list.iter().take(50_000) {
        let Some(id) = number(&g["ID"]).filter(|i| *i > 0) else { continue };
        for h in g["Hashes"].as_array().into_iter().flatten().take(500).filter_map(Value::as_str) {
            if h.len() == 32 && h.bytes().all(|b| b.is_ascii_hexdigit()) {
                out.insert(h.to_ascii_lowercase(), id);
            }
        }
    }
    Ok(out)
}

fn number(v: &Value) -> Option<u32> {
    v.as_u64().or_else(|| v.as_str()?.parse().ok()).and_then(|n| u32::try_from(n).ok())
}

/// The achievements of one game with what `user` earned.
pub fn fetch_progress(http: &dyn Http, game: u32, user: &str, key: &str) -> Result<Option<GameTrophies>> {
    let v = ask(http, &format!("API_GetGameInfoAndUserProgress.php?g={game}&u={}", urlencode(user)), key)?;
    Ok(parse_progress(&v))
}

pub fn parse_progress(v: &Value) -> Option<GameTrophies> {
    let players = number(&v["NumDistinctPlayers"]).filter(|n| *n > 0);
    let mut global = HashMap::new();
    let mut raws = Vec::new();
    // an empty list comes as `[]`
    for a in v["Achievements"].as_object()?.values().take(MAX_ITEMS) {
        let Some(id) = number(&a["ID"]).filter(|i| *i > 0).map(|i| i.to_string()) else { continue };
        let name = clean(a["Title"].as_str().unwrap_or(""), 120);
        if name.is_empty() {
            continue;
        }
        if let (Some(got), Some(all)) = (number(&a["NumAwarded"]), players) {
            global.insert(id.clone(), (got as f32 * 100.0 / all as f32).min(100.0));
        }
        // earned with or without the help of saved states: both are earned
        let days = ["DateEarned", "DateEarnedHardcore"].iter().filter_map(|k| a[*k].as_str()).filter(|d| !d.is_empty());
        let days: Vec<Option<i64>> = days.map(hex_sources::util::unix_seconds).collect();
        let badge = a["BadgeName"].as_str().filter(|b| (1..=20).contains(&b.len()) && b.bytes().all(|c| c.is_ascii_alphanumeric()));
        let picture = |tail: &str| badge.map(|b| format!("https://media.retroachievements.org/Badge/{b}{tail}.png"));
        raws.push(Raw {
            id,
            name,
            desc: clean(a["Description"].as_str().unwrap_or(""), 400),
            unlocked: !days.is_empty(),
            at: days.into_iter().flatten().filter(|t| *t > 0).min(),
            icon: picture(""),
            icon_locked: picture("_lock"),
            hidden: Some(false),
        });
    }
    (!raws.is_empty()).then(|| assemble(0, "retro", raws, &HashMap::new(), &global))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::mock::MockHttp;
    use crate::trophies::Tier;
    use serde_json::json;
    use std::io::Write;

    fn md5(b: &[u8]) -> Option<String> {
        Some(md5_hex(&[b]))
    }

    #[test]
    fn headers_and_byte_orders_do_not_change_the_checksum() {
        assert_eq!(md5(b"abc").as_deref(), Some("900150983cd24fb0d6963f7d28e17f72"));
        let game: Vec<u8> = (0..0x8000u32).map(|i| (i % 251) as u8).collect();
        let with = |h: &[u8], n: usize| [h, &vec![0; n - h.len()][..], &game[..]].concat();
        for (s, head, n) in
            [("nes", &b"NES\x1a"[..], 16), ("fds", b"FDS\x1a", 16), ("snes", b"", 512), ("a7800", b"\x01ATARI7800", 128), ("lynx", b"LYNX\0", 64)]
        {
            assert_eq!(of_rom(s, &with(head, n)), md5(&game), "{s}");
            assert_eq!(of_rom(s, &game), md5(&game), "{s}");
        }
        let cart = [&[0x80, 0x37, 0x12, 0x40][..], &game[..]].concat();
        for word in [2, 4] {
            assert_eq!(of_rom("n64", &swapped(&cart, word)), md5(&cart));
        }
        assert_eq!(of_rom("n64", &cart), md5(&cart));
        assert_eq!((of_rom("n64", b"?"), of_rom("nes", b"NES\x1a"), of_rom("gb", b""), of_rom("lynx", b"LYNX\0")), (None, None, None, None));
        assert_eq!((console("ps2"), console("n64")), (None, Some(2)));
    }

    #[test]
    fn nintendo_ds_reads_its_parts_and_never_past_the_end() {
        let mut rom = vec![7u8; 0x4000];
        let mut put = |at: usize, v: u32| rom[at..at + 4].copy_from_slice(&v.to_le_bytes());
        for (at, v) in [(0x20, 0x1000), (0x2c, 0x100), (0x30, 0x2000), (0x3c, 0x80), (0x68, 0x3f00)] {
            put(at, v);
        }
        let mut icon = rom[0x3f00..].to_vec();
        icon.resize(0xa00, 0);
        let want = Some(md5_hex(&[&rom[..0x160], &rom[0x1000..0x1100], &rom[0x2000..0x2080], &icon]));
        assert_eq!(of_nds(&mut std::io::Cursor::new(&rom)), want);
        for (at, v) in [(0x2c, u32::MAX), (0x2c, 0x10_0000), (0x20, 0xffff_0000)] {
            let mut bad = rom.clone();
            bad[at..at + 4].copy_from_slice(&u32::to_le_bytes(v));
            assert_eq!(of_nds(&mut std::io::Cursor::new(&bad)), None);
        }
        assert_eq!(of_nds(&mut std::io::Cursor::new(b"short")), None);
    }

    #[test]
    fn an_archive_counts_with_one_file_only() {
        let zip = |names: &[&str]| {
            let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            for n in names {
                z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(b"game").unwrap();
            }
            z.finish().unwrap()
        };
        assert_eq!(of_zip("gb", zip(&["a.gb"])), md5(b"game"));
        assert_eq!(of_zip("gb", zip(&["a.gb", "b.gb"])), None);
        assert_eq!(of_zip("gb", zip(&[])), None);
        assert_eq!(of_zip("gb", std::io::Cursor::new(b"PK no".to_vec())), None);
        let dir = std::env::temp_dir().join(format!("hex-ra-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("mslug.zip");
        std::fs::write(&f, zip(&["1.bin", "2.bin"]).into_inner()).unwrap();
        assert_eq!((fingerprint("arcade", &f), fingerprint("gb", &f), fingerprint("gb", &dir), fingerprint("psx", &f)), (md5(b"mslug"), None, None, None));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn progress_becomes_trophies() {
        let v = json!({ "ID": 1, "NumDistinctPlayers": 200, "Achievements": {
            "9": { "ID": 9, "Title": "First", "Description": "Start", "NumAwarded": 150, "BadgeName": "00136", "DateEarned": "2024-05-06 10:00:00", "DateEarnedHardcore": "2024-05-07 10:00:00" },
            "10": { "ID": "10", "Title": "Last", "NumAwarded": 4, "BadgeName": "../x" },
            "11": { "ID": 11, "Title": 5 }, "12": 3 } });
        let g = parse_progress(&v).unwrap();
        assert_eq!((g.total, g.unlocked, g.source.as_str()), (2, 1, "retro"));
        assert_eq!((g.items[0].at, g.items[0].tier, g.items[1].tier), (Some(1_714_989_600), Tier::Common, Tier::UltraRare));
        assert_eq!(g.items[0].icon.as_deref(), Some("https://media.retroachievements.org/Badge/00136.png"));
        assert!(g.items[1].icon.is_none() && g.items[1].name == "Last");
        for odd in [json!(null), json!([]), json!({ "Achievements": [] }), json!({ "Achievements": {} })] {
            assert!(parse_progress(&odd).is_none());
        }
    }

    #[test]
    fn the_key_goes_to_the_api_only_and_refusals_are_told_apart() {
        let h = MockHttp::default();
        h.on(
            "https://retroachievements.org/API/API_GetGameList.php?i=4",
            200,
            r#"[{"ID":5,"Hashes":["ABCDEF0123456789abcdef0123456789","short",3]},{"ID":0},7]"#,
        );
        h.on("https://retroachievements.org/API/API_GetUserProfile.php?u=Ann", 200, r#"{"User":"Ann","ULID":"x"}"#);
        h.on("https://retroachievements.org/API/API_GetUserProfile.php?u=nobody", 404, "[]");
        h.on("https://retroachievements.org/API/API_GetGameInfo", 401, r#"{"message":"Unauthenticated."}"#);
        assert_eq!(fetch_games(&h, 4, "KEY").unwrap(), BTreeMap::from([("abcdef0123456789abcdef0123456789".to_string(), 5)]));
        assert_eq!(fetch_user(&h, "Ann", "KEY").unwrap().as_deref(), Some("Ann"));
        assert_eq!(fetch_user(&h, "nobody", "KEY").unwrap(), None);
        assert!(matches!(fetch_progress(&h, 5, "Ann", "KEY"), Err(AccError::Auth(m)) if !m.contains("KEY")));
        assert!(user_ok("Ann_1") && !user_ok("a b") && !user_ok("") && !key_ok("short") && !key_ok("0123456789abcdef&u=x"));
    }
}
