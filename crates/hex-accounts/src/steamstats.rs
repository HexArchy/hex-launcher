//! Steam achievements from the files the Steam client keeps on this PC: no network, no sign-in, no key.
//!
//! `<steam>/appcache/stats/UserGameStatsSchema_<appid>.bin` describes the game (achievement names, texts, icons, hidden flags) and
//! `UserGameStats_<accountid>_<appid>.bin` holds what this account earned (a bit mask per achievement stat + `AchievementTimes`).
//! Both are Valve's binary KeyValues. The client refreshes them when a game starts or its page is opened, so they can lag behind
//! an unlock made on another PC: the app prefers the signed-in answer of the Steam API when it has one and falls back to these.
//! Pure parsing plus small file lookups; nothing here reads tokens, `config.vdf` or `ssfn` files.

use crate::trophies::{icon_url, Raw};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// `steamid64 - accountid` for individual accounts.
const ID64_BASE: u64 = 76_561_197_960_265_728;
/// A stats / schema file is some KB (the biggest seen: under 1 MB); anything bigger is not one.
const MAX_FILE: u64 = 8 * 1024 * 1024;
const MAX_DEPTH: usize = 24;

/// A value of Valve's binary KeyValues.
#[derive(Debug, Clone, PartialEq)]
pub enum Kv {
    Str(String),
    Int(i64),
    Float(f32),
    Map(Vec<(String, Kv)>),
}

impl Kv {
    fn get(&self, key: &str) -> Option<&Kv> {
        match self {
            Kv::Map(v) => v.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v),
            _ => None,
        }
    }
    fn children(&self) -> &[(String, Kv)] {
        match self {
            Kv::Map(v) => v,
            _ => &[],
        }
    }
    fn int(&self) -> Option<i64> {
        match self {
            Kv::Int(i) => Some(*i),
            Kv::Str(s) => s.trim().parse().ok(),
            Kv::Float(f) => Some(*f as i64),
            Kv::Map(_) => None,
        }
    }
    fn text(&self) -> Option<&str> {
        match self {
            Kv::Str(s) => Some(s),
            _ => None,
        }
    }
}

struct Rd<'a> {
    b: &'a [u8],
    i: usize,
}

impl Rd<'_> {
    fn byte(&mut self) -> Option<u8> {
        let v = *self.b.get(self.i)?;
        self.i += 1;
        Some(v)
    }
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let s = self.b.get(self.i..self.i.checked_add(n)?)?;
        self.i += n;
        Some(s)
    }
    fn cstr(&mut self) -> Option<String> {
        let rest = self.b.get(self.i..)?;
        let n = rest.iter().position(|b| *b == 0)?;
        self.i += n + 1;
        Some(String::from_utf8_lossy(&rest[..n]).into_owned())
    }
    fn wstr(&mut self) -> Option<String> {
        let mut u = Vec::new();
        loop {
            let c = self.take(2)?;
            let w = u16::from_le_bytes([c[0], c[1]]);
            if w == 0 {
                break;
            }
            u.push(w);
        }
        Some(String::from_utf16_lossy(&u))
    }
}

fn read_map(r: &mut Rd, depth: usize) -> Option<Vec<(String, Kv)>> {
    if depth > MAX_DEPTH {
        return None;
    }
    let mut out = Vec::new();
    loop {
        let t = r.byte()?;
        if t == 8 {
            return Some(out);
        }
        let key = r.cstr()?;
        let v = match t {
            0 => Kv::Map(read_map(r, depth + 1)?),
            1 => Kv::Str(r.cstr()?),
            2 | 4 | 6 => {
                let b = r.take(4)?;
                let n = [b[0], b[1], b[2], b[3]];
                // a mask is read as a signed number, like Steam writes it (-1 = every bit)
                Kv::Int(if t == 2 { i32::from_le_bytes(n) as i64 } else { u32::from_le_bytes(n) as i64 })
            }
            3 => {
                let b = r.take(4)?;
                Kv::Float(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            }
            5 => Kv::Str(r.wstr()?),
            7 | 10 => {
                let b = r.take(8)?;
                let n = [b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]];
                Kv::Int(if t == 7 { u64::from_le_bytes(n) as i64 } else { i64::from_le_bytes(n) })
            }
            _ => return None,
        };
        out.push((key, v));
    }
}

/// Parses a binary KeyValues file. A file cut short (Steam writing it) keeps what was read before the cut, but an empty result is `None`.
pub fn parse_binary_kv(data: &[u8]) -> Option<Kv> {
    let mut r = Rd { b: data, i: 0 };
    let mut out = Vec::new();
    // the top level is a list of entries; it ends with 0x08 or at the end of the file
    while let Some(t) = r.byte() {
        if t == 8 {
            break;
        }
        let Some(key) = r.cstr() else { break };
        if t != 0 {
            break; // a top-level scalar is not a stats file
        }
        match read_map(&mut r, 1) {
            Some(m) => out.push((key, Kv::Map(m))),
            None => break,
        }
    }
    (!out.is_empty()).then_some(Kv::Map(out))
}

// ------------------------------------------------------------------------------------------------ schema + player

/// One achievement of the schema: which stat and bit it lives in, and how it looks.
#[derive(Debug, Clone, PartialEq)]
pub struct SchemaAch {
    pub stat: String,
    pub bit: u32,
    pub raw: Raw,
}

/// The localized text of `display.name` / `display.desc`: the asked language, else English, else any other plain text.
fn localized(v: Option<&Kv>, lang: &str) -> String {
    let Some(v) = v else { return String::new() };
    match v {
        Kv::Str(s) => s.clone(),
        Kv::Map(m) => {
            let by = |l: &str| m.iter().find(|(k, _)| k.eq_ignore_ascii_case(l)).and_then(|(_, v)| v.text()).filter(|s| !s.is_empty());
            by(lang)
                .or_else(|| by("english"))
                .or_else(|| m.iter().filter(|(k, _)| !k.eq_ignore_ascii_case("token")).find_map(|(_, v)| v.text().filter(|s| !s.is_empty())))
                .unwrap_or_default()
                .to_string()
        }
        _ => String::new(),
    }
}

fn icon_of(appid: u32, file: Option<&Kv>) -> Option<String> {
    let f = file?.text()?.trim();
    // only `<40 hex>.jpg|png` names are accepted; the URL is rebuilt on the one image host by `icon_url`
    let f = f.rsplit(['/', '\\']).next()?;
    icon_url(&format!("https://cdn.akamai.steamstatic.com/steamcommunity/public/images/apps/{appid}/{f}"))
}

/// The achievements of `UserGameStatsSchema_<appid>.bin`, in schema order. A game without any gives an empty list.
pub fn parse_schema(data: &[u8], appid: u32, lang: &str) -> Vec<SchemaAch> {
    let Some(root) = parse_binary_kv(data) else { return Vec::new() };
    // `<appid> { stats { <statid> { type, bits { <n> { name, display, hidden, icon, icon_gray } } } } }`
    let Some(stats) = root.children().iter().find_map(|(_, g)| g.get("stats")) else { return Vec::new() };
    let mut out = Vec::new();
    for (stat, s) in stats.children() {
        let Some(bits) = s.get("bits") else { continue };
        for (bit, a) in bits.children() {
            let (Ok(n), Some(name)) = (bit.parse::<u32>(), a.get("name").and_then(Kv::text)) else { continue };
            if n > 31 || name.is_empty() {
                continue;
            }
            let disp = a.get("display");
            // Steam writes `hidden`, `icon` and `icon_gray` inside `display`; an older shape had them next to it
            let look = |k: &str| disp.and_then(|d| d.get(k)).or_else(|| a.get(k));
            let clip =
                |s: String, max: usize| -> String { s.chars().filter(|c| !c.is_control() || *c == '\n').take(max).collect::<String>().trim().to_string() };
            out.push(SchemaAch {
                stat: stat.clone(),
                bit: n,
                raw: Raw {
                    id: name.to_string(),
                    name: Some(clip(localized(disp.and_then(|d| d.get("name")), lang), 200))
                        .filter(|n| !n.is_empty())
                        .unwrap_or_else(|| clip(name.to_string(), 200)),
                    desc: clip(localized(disp.and_then(|d| d.get("desc")), lang), 500),
                    unlocked: false,
                    at: None,
                    icon: icon_of(appid, look("icon")),
                    icon_locked: icon_of(appid, look("icon_gray")),
                    hidden: look("hidden").and_then(Kv::int).map(|h| h != 0),
                },
            });
        }
    }
    out
}

/// `statid -> (bit mask, unlock times by bit)` of `UserGameStats_<accountid>_<appid>.bin`.
fn parse_player(data: &[u8]) -> Option<HashMap<String, (u32, HashMap<u32, i64>)>> {
    let root = parse_binary_kv(data)?;
    let cache = root.get("cache")?;
    let mut out = HashMap::new();
    for (stat, v) in cache.children() {
        let mask = v.get("data").and_then(Kv::int).map(|d| d as u32).unwrap_or(0);
        let times = v
            .get("AchievementTimes")
            .map(|t| t.children().iter().filter_map(|(k, v)| Some((k.parse::<u32>().ok()?, v.int()?))).filter(|(_, t)| *t > 0).collect())
            .unwrap_or_default();
        out.insert(stat.clone(), (mask, times));
    }
    Some(out)
}

/// The schema joined with what the account earned. `None`: the game has no achievements in the schema, or the account has no stats file for it yet.
pub fn join(schema: &[SchemaAch], player: &[u8]) -> Option<Vec<Raw>> {
    if schema.is_empty() {
        return None;
    }
    let p = parse_player(player)?;
    Some(
        schema
            .iter()
            .map(|a| {
                let (mask, times) = p.get(&a.stat).map(|(m, t)| (*m, Some(t))).unwrap_or((0, None));
                let at = times.and_then(|t| t.get(&a.bit)).copied();
                let unlocked = mask & (1u32 << a.bit) != 0 || at.is_some();
                Raw { unlocked, at: at.filter(|_| unlocked), ..a.raw.clone() }
            })
            .collect(),
    )
}

// ------------------------------------------------------------------------------------------------ files

fn read_small(p: &Path) -> Option<Vec<u8>> {
    let md = std::fs::metadata(p).ok()?;
    if !md.is_file() || md.len() > MAX_FILE {
        return None;
    }
    std::fs::read(p).ok()
}

fn stats_dir(steam_root: &Path) -> PathBuf {
    steam_root.join("appcache").join("stats")
}

/// The 32-bit account id of a SteamID64 (`None` when it is not an individual's id).
pub fn account_id(id64: &str) -> Option<u32> {
    let n: u64 = id64.trim().parse().ok()?;
    n.checked_sub(ID64_BASE).filter(|a| *a > 0 && *a <= u32::MAX as u64).map(|a| a as u32)
}

/// The SteamID64 of an account id.
pub fn id64_of(account: u32) -> String {
    (ID64_BASE + u64::from(account)).to_string()
}

/// `(accountid, appid)` of every `UserGameStats_<accountid>_<appid>.bin` in the stats folder.
fn stat_files(steam_root: &Path) -> Vec<(u32, u32)> {
    let Ok(rd) = std::fs::read_dir(stats_dir(steam_root)) else { return Vec::new() };
    rd.flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let rest = name.strip_prefix("UserGameStats_")?.strip_suffix(".bin")?;
            let (acc, app) = rest.split_once('_')?;
            Some((acc.parse().ok()?, app.parse().ok()?))
        })
        .collect()
}

/// The id64 of the account Steam signed in last (`MostRecent`), else the first one in `config/loginusers.vdf`.
fn most_recent_user(steam_root: &Path) -> Option<u32> {
    let t = std::fs::read_to_string(steam_root.join("config").join("loginusers.vdf")).ok()?;
    let v = hex_sources::vdf::parse_text(&t).ok()?;
    let users = v.get("users")?;
    let flagged = users.children().iter().find(|(_, u)| u.get_str("MostRecent").is_some_and(|m| m.trim() == "1"));
    let (id, _) = flagged.or_else(|| users.children().first())?;
    account_id(id)
}

/// Which account's files to read: the asked one (`preferred` id64, e.g. the signed-in account) when it has stats here, else the last
/// signed-in Steam user, else the account with the most files. `None` = this PC has no stats at all.
pub fn local_account(steam_root: &Path, preferred: Option<&str>) -> Option<u32> {
    let files = stat_files(steam_root);
    if files.is_empty() {
        return None;
    }
    let has = |a: u32| files.iter().any(|(acc, _)| *acc == a);
    if let Some(a) = preferred.and_then(account_id).filter(|a| has(*a)) {
        return Some(a);
    }
    if let Some(a) = most_recent_user(steam_root).filter(|a| has(*a)) {
        return Some(a);
    }
    let mut n: HashMap<u32, usize> = HashMap::new();
    for (a, _) in &files {
        *n.entry(*a).or_default() += 1;
    }
    n.into_iter().max_by_key(|(a, c)| (*c, std::cmp::Reverse(*a))).map(|(a, _)| a)
}

/// Appids this account has a stats file for.
pub fn local_appids(steam_root: &Path, account: u32) -> Vec<u32> {
    let mut v: Vec<u32> = stat_files(steam_root).into_iter().filter(|(a, _)| *a == account).map(|(_, app)| app).collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// One game's achievements from the local files. `None` = the game has none, or Steam has not written this account's stats for it yet.
pub fn read_game(steam_root: &Path, account: u32, appid: u32, lang: &str) -> Option<Vec<Raw>> {
    let dir = stats_dir(steam_root);
    let schema = read_small(&dir.join(format!("UserGameStatsSchema_{appid}.bin")))?;
    let player = read_small(&dir.join(format!("UserGameStats_{account}_{appid}.bin")))?;
    join(&parse_schema(&schema, appid, lang), &player)
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- a tiny writer for the binary format, so the fixtures are readable
    fn s(out: &mut Vec<u8>, t: u8, k: &str, v: &str) {
        out.push(t);
        out.extend(k.as_bytes());
        out.push(0);
        out.extend(v.as_bytes());
        out.push(0);
    }
    fn int(out: &mut Vec<u8>, k: &str, v: i32) {
        out.push(2);
        out.extend(k.as_bytes());
        out.push(0);
        out.extend(v.to_le_bytes());
    }
    fn open(out: &mut Vec<u8>, k: &str) {
        out.push(0);
        out.extend(k.as_bytes());
        out.push(0);
    }
    fn close(out: &mut Vec<u8>) {
        out.push(8);
    }

    const H1: &str = "0123456789abcdef0123456789abcdef01234567";
    const H2: &str = "89abcdef0123456789abcdef0123456789abcdef";

    /// stat 1 = a plain counter, stat 7 = three achievements (the 3rd hidden, no russian text for the 2nd).
    fn schema() -> Vec<u8> {
        let mut o = Vec::new();
        open(&mut o, "440");
        open(&mut o, "stats");
        open(&mut o, "1");
        s(&mut o, 1, "type", "INT");
        s(&mut o, 1, "name", "kills");
        close(&mut o);
        open(&mut o, "7");
        s(&mut o, 1, "type", "ACHIEVEMENTS");
        open(&mut o, "bits");
        for (bit, name, ru, hidden) in [("0", "WIN_ONE", Some("Первая победа"), 0), ("1", "WIN_TWO", None, 0), ("2", "SECRET", Some("Тайна"), 1)]
        {
            open(&mut o, bit);
            s(&mut o, 1, "name", name);
            open(&mut o, "display");
            open(&mut o, "name");
            s(&mut o, 1, "english", &format!("{name} en"));
            if let Some(r) = ru {
                s(&mut o, 1, "russian", r);
            }
            s(&mut o, 1, "token", &format!("TOK_{name}"));
            close(&mut o);
            open(&mut o, "desc");
            s(&mut o, 1, "english", "Do the thing");
            close(&mut o);
            int(&mut o, "hidden", hidden);
            s(&mut o, 1, "icon", &format!("{H1}.jpg"));
            s(&mut o, 1, "icon_gray", &format!("{H2}.jpg"));
            close(&mut o); // display
            close(&mut o); // bit
        }
        close(&mut o); // bits
        close(&mut o); // stat 7
        close(&mut o); // stats
        close(&mut o); // 440
        o
    }

    /// stat 1 = a counter, stat 7 = bits 0 and 2 set, with the time of bit 0 only (a time-less unlock is still an unlock).
    fn player(mask: i32) -> Vec<u8> {
        let mut o = Vec::new();
        open(&mut o, "cache");
        int(&mut o, "crc", 123);
        int(&mut o, "PendingChanges", 0);
        open(&mut o, "1");
        int(&mut o, "data", 5);
        close(&mut o);
        open(&mut o, "7");
        int(&mut o, "data", mask);
        open(&mut o, "AchievementTimes");
        int(&mut o, "0", 1_700_000_000);
        close(&mut o);
        close(&mut o);
        close(&mut o);
        o
    }

    #[test]
    fn binary_kv_scalars_and_nesting() {
        let mut o = Vec::new();
        open(&mut o, "a");
        int(&mut o, "n", -1);
        o.extend([7, b'u', 0]);
        o.extend(0x1_0000_0000u64.to_le_bytes());
        o.extend([5, b'w', 0, b'H', 0, b'i', 0, 0, 0]);
        o.extend([3, b'f', 0]);
        o.extend(1.5f32.to_le_bytes());
        open(&mut o, "in");
        s(&mut o, 1, "k", "v");
        close(&mut o);
        close(&mut o);
        close(&mut o); // top level end
        let kv = parse_binary_kv(&o).unwrap();
        let a = kv.get("a").unwrap();
        assert_eq!(a.get("n").and_then(Kv::int), Some(-1));
        assert_eq!(a.get("u").and_then(Kv::int), Some(1 << 32));
        assert_eq!(a.get("w").and_then(Kv::text), Some("Hi"));
        assert_eq!(a.get("f"), Some(&Kv::Float(1.5)));
        assert_eq!(a.get("in").and_then(|i| i.get("k")).and_then(Kv::text), Some("v"));
    }

    #[test]
    fn broken_input_is_none_not_a_panic() {
        assert!(parse_binary_kv(&[]).is_none());
        assert!(parse_binary_kv(&[0, b'x']).is_none());
        assert!(parse_binary_kv(&[9, 9, 9, 9]).is_none());
        let mut deep = Vec::new();
        for _ in 0..200 {
            open(&mut deep, "d");
        }
        assert!(parse_binary_kv(&deep).is_none(), "depth is capped");
        // cut in the middle of a value: the part before the cut is kept
        let mut cut = player(5);
        cut.truncate(cut.len() - 20);
        let _ = parse_binary_kv(&cut);
    }

    #[test]
    fn schema_has_names_by_language_hidden_and_icons() {
        let ru = parse_schema(&schema(), 440, "russian");
        assert_eq!(
            ru.iter().map(|a| (a.stat.as_str(), a.bit, a.raw.id.as_str())).collect::<Vec<_>>(),
            [("7", 0, "WIN_ONE"), ("7", 1, "WIN_TWO"), ("7", 2, "SECRET")]
        );
        assert_eq!(ru[0].raw.name, "Первая победа");
        assert_eq!(ru[1].raw.name, "WIN_TWO en", "english when the language is missing; never the token");
        assert_eq!(ru[2].raw.hidden, Some(true));
        assert_eq!(ru[0].raw.hidden, Some(false));
        assert_eq!(ru[0].raw.desc, "Do the thing");
        assert_eq!(ru[0].raw.icon.as_deref(), Some(format!("https://cdn.akamai.steamstatic.com/steamcommunity/public/images/apps/440/{H1}.jpg").as_str()));
        assert!(ru[0].raw.icon_locked.as_deref().unwrap().ends_with(&format!("{H2}.jpg")));
        let en = parse_schema(&schema(), 440, "english");
        assert_eq!(en[0].raw.name, "WIN_ONE en");
    }

    #[test]
    fn a_nameless_achievement_shows_its_api_name() {
        let mut o = Vec::new();
        open(&mut o, "9");
        open(&mut o, "stats");
        open(&mut o, "2");
        open(&mut o, "bits");
        open(&mut o, "0");
        s(&mut o, 1, "name", "green_3");
        open(&mut o, "display");
        open(&mut o, "name");
        s(&mut o, 1, "token", "T");
        close(&mut o);
        close(&mut o);
        close(&mut o);
        close(&mut o);
        close(&mut o);
        close(&mut o);
        close(&mut o);
        assert_eq!(parse_schema(&o, 9, "english")[0].raw.name, "green_3");
    }

    #[test]
    fn a_hostile_icon_name_is_dropped() {
        let mut o = Vec::new();
        open(&mut o, "9");
        open(&mut o, "stats");
        open(&mut o, "2");
        open(&mut o, "bits");
        open(&mut o, "0");
        s(&mut o, 1, "name", "A");
        s(&mut o, 1, "icon", "../../evil.jpg");
        close(&mut o);
        close(&mut o);
        close(&mut o);
        close(&mut o);
        close(&mut o);
        let a = parse_schema(&o, 9, "english");
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].raw.icon, None);
    }

    #[test]
    fn join_reads_the_bit_mask_and_the_times() {
        // bits 0 and 2 set
        let r = join(&parse_schema(&schema(), 440, "english"), &player(0b101)).unwrap();
        assert_eq!(r.iter().map(|x| x.unlocked).collect::<Vec<_>>(), [true, false, true]);
        assert_eq!(r[0].at, Some(1_700_000_000));
        assert_eq!(r[2].at, None);
        // -1 is every bit
        assert!(join(&parse_schema(&schema(), 440, "english"), &player(-1)).unwrap().iter().all(|x| x.unlocked));
        // no achievements in the schema / no player file content
        assert!(join(&[], &player(1)).is_none());
        assert!(join(&parse_schema(&schema(), 440, "english"), b"junk").is_none());
    }

    #[test]
    fn account_id_from_id64() {
        assert_eq!(account_id("76561198000000001"), Some(39_734_273));
        assert_eq!(account_id("1234"), None);
        assert_eq!(account_id("abc"), None);
    }

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-steamstats-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("appcache").join("stats")).unwrap();
        std::fs::create_dir_all(d.join("config")).unwrap();
        d
    }

    #[test]
    fn files_end_to_end_and_account_choice() {
        let d = tmp("e2e");
        let st = d.join("appcache").join("stats");
        std::fs::write(st.join("UserGameStatsSchema_440.bin"), schema()).unwrap();
        std::fs::write(st.join("UserGameStats_100_440.bin"), player(0b1)).unwrap();
        std::fs::write(st.join("UserGameStats_200_440.bin"), player(0b11)).unwrap();
        std::fs::write(st.join("UserGameStats_200_441.bin"), player(0)).unwrap();
        std::fs::write(st.join("notes.txt"), "x").unwrap();
        // 200 is the MostRecent user, 100 is listed first
        let lu = |a: u32, b: u32| {
            format!(
                "\"users\"\n{{\n\t\"{}\"\n\t{{\n\t\t\"MostRecent\"\t\"0\"\n\t}}\n\t\"{}\"\n\t{{\n\t\t\"MostRecent\"\t\"1\"\n\t}}\n}}\n",
                ID64_BASE + a as u64,
                ID64_BASE + b as u64
            )
        };
        std::fs::write(d.join("config").join("loginusers.vdf"), lu(100, 200)).unwrap();
        assert_eq!(local_account(&d, None), Some(200));
        assert_eq!(local_account(&d, Some(&(ID64_BASE + 100).to_string())), Some(100), "the asked account wins when it has files");
        assert_eq!(local_account(&d, Some(&(ID64_BASE + 300).to_string())), Some(200), "an account without files is ignored");
        assert_eq!(local_appids(&d, 200), [440, 441]);
        let g = read_game(&d, 200, 440, "english").unwrap();
        assert_eq!(g.iter().filter(|x| x.unlocked).count(), 2);
        assert_eq!(read_game(&d, 100, 440, "english").unwrap().iter().filter(|x| x.unlocked).count(), 1);
        assert!(read_game(&d, 200, 441, "english").is_none(), "no schema = no achievements");
        assert!(read_game(&d, 999, 440, "english").is_none(), "no stats file for that account");
        // no loginusers.vdf: the account with the most files
        std::fs::remove_file(d.join("config").join("loginusers.vdf")).unwrap();
        assert_eq!(local_account(&d, None), Some(200));
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(local_account(&d, None), None);
    }
}
