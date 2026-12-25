//! Valve KeyValues: text format (`.vdf`, `.acf`) and the binary `appinfo.vdf`. Pure parsing, no IO.

use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq)]
pub enum Vdf {
    Str(String),
    Obj(Vec<(String, Vdf)>),
}

impl Vdf {
    /// Case-insensitive child lookup (first match).
    pub fn get(&self, key: &str) -> Option<&Vdf> {
        match self {
            Vdf::Obj(v) => v.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v),
            Vdf::Str(_) => None,
        }
    }
    pub fn path(&self, keys: &[&str]) -> Option<&Vdf> {
        keys.iter().try_fold(self, |n, k| n.get(k))
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Vdf::Str(s) => Some(s),
            Vdf::Obj(_) => None,
        }
    }
    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.get(key)?.as_str()
    }
    pub fn get_u64(&self, key: &str) -> Option<u64> {
        self.get_str(key)?.trim().parse().ok()
    }
    pub fn children(&self) -> &[(String, Vdf)] {
        match self {
            Vdf::Obj(v) => v,
            Vdf::Str(_) => &[],
        }
    }
}

#[derive(Debug, PartialEq)]
enum Tok {
    Str(String),
    Open,
    Close,
}

fn tokenize(text: &str) -> Result<Vec<Tok>, String> {
    let chars: Vec<char> = text.trim_start_matches('\u{feff}').chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '{' {
            out.push(Tok::Open);
            i += 1;
        } else if c == '}' {
            out.push(Tok::Close);
            i += 1;
        } else if c == '"' {
            i += 1;
            let mut s = String::new();
            loop {
                let Some(&ch) = chars.get(i) else { return Err("unterminated string".into()) };
                i += 1;
                match ch {
                    '"' => break,
                    '\\' => {
                        let Some(&e) = chars.get(i) else { return Err("bad escape".into()) };
                        i += 1;
                        match e {
                            'n' => s.push('\n'),
                            't' => s.push('\t'),
                            '\\' => s.push('\\'),
                            '"' => s.push('"'),
                            other => {
                                s.push('\\');
                                s.push(other);
                            }
                        }
                    }
                    other => s.push(other),
                }
            }
            out.push(Tok::Str(s));
        } else {
            let start = i;
            while i < chars.len() && !chars[i].is_whitespace() && !matches!(chars[i], '{' | '}' | '"') {
                i += 1;
            }
            out.push(Tok::Str(chars[start..i].iter().collect()));
        }
    }
    Ok(out)
}

/// Parse text KeyValues. The result is an `Obj` holding the top-level pairs.
pub fn parse_text(text: &str) -> Result<Vdf, String> {
    let toks = tokenize(text)?;
    let mut pos = 0;
    let items = parse_items(&toks, &mut pos, true, 0)?;
    Ok(Vdf::Obj(items))
}

fn parse_items(toks: &[Tok], pos: &mut usize, top: bool, depth: usize) -> Result<Vec<(String, Vdf)>, String> {
    if depth > 64 {
        return Err("nesting too deep".into());
    }
    let mut items = Vec::new();
    loop {
        match toks.get(*pos) {
            None => {
                return if top { Ok(items) } else { Err("unexpected end".into()) };
            }
            Some(Tok::Close) => {
                *pos += 1;
                return if top { Err("unbalanced }".into()) } else { Ok(items) };
            }
            Some(Tok::Open) => return Err("unexpected {".into()),
            Some(Tok::Str(key)) => {
                *pos += 1;
                match toks.get(*pos) {
                    Some(Tok::Str(v)) => {
                        items.push((key.clone(), Vdf::Str(v.clone())));
                        *pos += 1;
                    }
                    Some(Tok::Open) => {
                        *pos += 1;
                        let sub = parse_items(toks, pos, false, depth + 1)?;
                        items.push((key.clone(), Vdf::Obj(sub)));
                    }
                    _ => return Err(format!("missing value for key {key}")),
                }
            }
        }
    }
}

/// Facts about one app from `appinfo.vdf` -> `appinfo/common`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppMeta {
    pub name: Option<String>,
    /// `Game`, `Tool`, `Application`, `DLC`, `Demo`, `Music`, ...
    pub kind: Option<String>,
}

struct Rd<'a> {
    b: &'a [u8],
    p: usize,
}

impl<'a> Rd<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.p.checked_add(n).filter(|&e| e <= self.b.len()).ok_or("truncated")?;
        let s = &self.b[self.p..end];
        self.p = end;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn cbytes(&mut self) -> Result<&'a [u8], String> {
        let rest = &self.b[self.p..];
        let n = rest.iter().position(|&c| c == 0).ok_or("unterminated string")?;
        self.p += n + 1;
        Ok(&rest[..n])
    }
    fn cstr(&mut self) -> Result<String, String> {
        Ok(String::from_utf8_lossy(self.cbytes()?).into_owned())
    }
}

/// The value of a plain key as [`Vdf::Str`] holds it.
fn scalar(t: u8, r: &mut Rd) -> Result<String, String> {
    Ok(match t {
        1 => r.cstr()?,
        2 | 4 | 6 => (r.u32()? as i32).to_string(),
        3 => f32::from_le_bytes(r.take(4)?.try_into().unwrap()).to_string(),
        5 => {
            let mut units = Vec::new();
            loop {
                let u = u16::from_le_bytes(r.take(2)?.try_into().unwrap());
                if u == 0 {
                    break;
                }
                units.push(u);
            }
            String::from_utf16_lossy(&units)
        }
        7 => u64::from_le_bytes(r.take(8)?.try_into().unwrap()).to_string(),
        0x0A => i64::from_le_bytes(r.take(8)?.try_into().unwrap()).to_string(),
        other => return Err(format!("unknown kv type {other}")),
    })
}

fn bin_object(r: &mut Rd, strings: Option<&[&[u8]]>, depth: usize) -> Result<Vec<(String, Vdf)>, String> {
    if depth > 64 {
        return Err("nesting too deep".into());
    }
    let mut items = Vec::new();
    loop {
        let t = r.u8()?;
        if t == 8 {
            return Ok(items);
        }
        let key = match strings {
            Some(tab) => {
                let i = r.u32()? as usize;
                String::from_utf8_lossy(tab.get(i).ok_or("bad string index")?).into_owned()
            }
            None => r.cstr()?,
        };
        let val = if t == 0 { Vdf::Obj(bin_object(r, strings, depth + 1)?) } else { Vdf::Str(scalar(t, r)?) };
        items.push((key, val));
    }
}

/// Steps over a plain value without building it.
fn skip_scalar(t: u8, r: &mut Rd) -> Result<(), String> {
    match t {
        1 => {
            r.cbytes()?;
        }
        2 | 3 | 4 | 6 => {
            r.take(4)?;
        }
        5 => while r.take(2)? != [0u8, 0] {},
        7 | 0x0A => {
            r.take(8)?;
        }
        other => return Err(format!("unknown kv type {other}")),
    }
    Ok(())
}

/// Where the walk through one app's tree is: only `appinfo` -> `common` -> `name` / `type` are kept, the rest (most of a file that
/// can be hundreds of megabytes) is stepped over. The first match of a key counts, and the whole entry is still checked for damage.
#[derive(Clone, Copy, PartialEq)]
enum At {
    Root,
    AppInfo,
    Common,
    Elsewhere,
}

#[derive(Default)]
struct Found {
    app: bool,
    common: bool,
    name: Option<Option<String>>,
    kind: Option<Option<String>>,
}

fn walk_app(r: &mut Rd, strings: Option<&[&[u8]]>, depth: usize, at: At, f: &mut Found) -> Result<(), String> {
    if depth > 64 {
        return Err("nesting too deep".into());
    }
    loop {
        let t = r.u8()?;
        if t == 8 {
            return Ok(());
        }
        let key: &[u8] = match strings {
            Some(tab) => {
                let i = r.u32()? as usize;
                tab.get(i).copied().ok_or("bad string index")?
            }
            None => r.cbytes()?,
        };
        let is = |name: &str| key.eq_ignore_ascii_case(name.as_bytes());
        if t == 0 {
            let next = match at {
                At::Root if !f.app && is("appinfo") => {
                    f.app = true;
                    At::AppInfo
                }
                At::AppInfo if !f.common && is("common") => {
                    f.common = true;
                    At::Common
                }
                At::Common if f.name.is_none() && is("name") => {
                    f.name = Some(None);
                    At::Elsewhere
                }
                At::Common if f.kind.is_none() && is("type") => {
                    f.kind = Some(None);
                    At::Elsewhere
                }
                _ => At::Elsewhere,
            };
            walk_app(r, strings, depth + 1, next, f)?;
            continue;
        }
        match at {
            At::Common if f.name.is_none() && is("name") => f.name = Some(Some(scalar(t, r)?)),
            At::Common if f.kind.is_none() && is("type") => f.kind = Some(Some(scalar(t, r)?)),
            _ => {
                f.app |= at == At::Root && is("appinfo");
                // a plain `common` hides a later object of that name, as a first-match lookup would
                f.common |= at == At::AppInfo && is("common");
                skip_scalar(t, r)?;
            }
        }
    }
}

/// Parse Steam's binary `appinfo.vdf` (versions 39, 40, 41, and one part of the split version 42) into `appid -> AppMeta`.
/// A damaged entry is skipped; a damaged header is an error.
pub fn parse_appinfo(data: &[u8]) -> Result<HashMap<u32, AppMeta>, String> {
    let mut out = HashMap::new();
    each_app(
        data,
        |_| true,
        |appid, r, strings| {
            let mut f = Found::default();
            if walk_app(r, strings, 0, At::Root, &mut f).is_ok() && f.common {
                out.insert(appid, AppMeta { name: f.name.flatten(), kind: f.kind.flatten() });
            }
            true
        },
    )?;
    Ok(out)
}

/// Where the library pictures of an app are, under the app's folder on Steam's picture hosts: `name` or `<40 hex digits>/name`,
/// best first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LibraryArt {
    pub cover: Vec<String>,
    pub hero: Vec<String>,
    pub logo: Vec<String>,
}

/// Whether `path` names a picture in an app's own folder and nothing else: it becomes part of a web address.
pub fn art_path_ok(path: &str) -> bool {
    let (hash, name) = path.split_once('/').map_or((None, path), |(h, n)| (Some(h), n));
    hash.is_none_or(|h| h.len() == 40 && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
        && (1..=80).contains(&name.len())
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
        && !name.contains("..")
        && [".jpg", ".jpeg", ".png"].iter().any(|e| name.ends_with(e))
}

/// The pictures the app list names for the apps in `want`; an app without any is not in the answer, a damaged entry is skipped.
pub fn library_art(data: &[u8], want: &HashSet<u32>) -> Result<HashMap<u32, LibraryArt>, String> {
    let mut out = HashMap::new();
    let mut left = want.len();
    if left == 0 {
        return Ok(out);
    }
    each_app(
        data,
        |id| want.contains(&id),
        |appid, r, strings| {
            if let Ok(root) = bin_object(r, strings, 0) {
                let root = Vdf::Obj(root);
                let of = |kind: &str| -> Vec<String> {
                    let files = root.path(&["appinfo", "common", "library_assets_full", kind]);
                    let in_size = |size: &str| {
                        let by_language = files?.get(size)?;
                        let first = || by_language.children().iter().filter(|(_, v)| v.as_str().is_some()).min_by_key(|(k, _)| k.to_ascii_lowercase());
                        by_language.get_str("english").or_else(|| first()?.1.as_str())
                    };
                    ["image2x", "image"].iter().filter_map(|s| in_size(s)).filter(|p| art_path_ok(p)).map(String::from).collect()
                };
                let art = LibraryArt { cover: of("library_capsule"), hero: of("library_hero"), logo: of("library_logo") };
                if art != LibraryArt::default() {
                    out.insert(appid, art);
                }
            }
            left -= 1;
            left > 0
        },
    )?;
    Ok(out)
}

/// The `appinfo` tree of one app (`common`, `config`, `depots`); the others are skipped without being decoded.
pub fn appinfo_entry(data: &[u8], appid: u32) -> Option<Vdf> {
    let mut found = None;
    let read = |_, r: &mut Rd, strings: Option<&[&[u8]]>| {
        found = bin_object(r, strings, 0).ok().and_then(|root| Vdf::Obj(root).get("appinfo").cloned());
        false
    };
    each_app(data, |id| id == appid, read).ok()?;
    found
}

/// Calls `f` with the body of every app in `want`, until it answers false; the others are stepped over.
fn each_app(data: &[u8], want: impl Fn(u32) -> bool, mut f: impl FnMut(u32, &mut Rd, Option<&[&[u8]]>) -> bool) -> Result<(), String> {
    let mut r = Rd { b: data, p: 0 };
    let magic = r.u32()?;
    if magic >> 8 != 0x075644 {
        return Err(format!("not an appinfo file (magic {magic:#x})"));
    }
    let version = magic & 0xff;
    if version == 0x2a {
        return each_app_split(r, want, f);
    }
    if !(0x27..=0x29).contains(&version) {
        return Err(format!("unsupported appinfo version {version:#x}"));
    }
    let _universe = r.u32()?;
    let mut strings: Option<Vec<&[u8]>> = None;
    if version >= 0x29 {
        let off = u64::from_le_bytes(r.take(8)?.try_into().unwrap()) as usize;
        let mut t = Rd { b: data, p: off };
        let count = t.u32()? as usize;
        let mut v = Vec::with_capacity(count.min(1 << 20));
        for _ in 0..count {
            v.push(t.cbytes()?);
        }
        strings = Some(v);
    }
    let hdr = if version >= 0x28 { 60 } else { 40 };
    while let Ok(appid) = r.u32() {
        if appid == 0 {
            break;
        }
        let Ok(size) = r.u32() else { break };
        let size = size as usize;
        let Ok(body) = r.take(size) else { break };
        if size < hdr || !want(appid) {
            continue;
        }
        let mut br = Rd { b: &body[hdr..], p: 0 };
        if !f(appid, &mut br, strings.as_deref()) {
            break;
        }
    }
    Ok(())
}

/// Version 42 (first seen in December 2026): `appcache/appinfo/appinfo_00.vdf` to `appinfo_ff.vdf`, each with some of the apps. After the
/// magic: universe, number of this file, number of files, apps, bytes of the index, strings, bytes of the strings, bytes of the data,
/// checksum (8 bytes). Then the index, the strings, the data. An index entry is app id, offset, size, bytes that follow in the entry.
fn each_app_split(mut r: Rd, want: impl Fn(u32) -> bool, mut f: impl FnMut(u32, &mut Rd, Option<&[&[u8]]>) -> bool) -> Result<(), String> {
    /// The checksum in front of an app's tree.
    const SUM: usize = 20;
    r.take(12)?;
    let (apps, index, count, text, data) = (r.u32()?, r.u32()? as usize, r.u32()? as usize, r.u32()? as usize, r.u32()? as usize);
    r.take(8)?;
    let mut index = Rd { b: r.take(index)?, p: 0 };
    let mut text = Rd { b: r.take(text)?, p: 0 };
    let data = r.take(data)?;
    let mut strings = Vec::with_capacity(count.min(1 << 20));
    for _ in 0..count {
        strings.push(text.cbytes()?);
    }
    for _ in 0..apps {
        let (appid, at, size, more) = (index.u32()?, index.u32()? as usize, index.u32()? as usize, index.u32()? as usize);
        index.take(more)?;
        if !want(appid) {
            continue;
        }
        let body = at.checked_add(size).and_then(|end| data.get(at..end)).and_then(|b| b.get(SUM..));
        if body.is_some_and(|b| !f(appid, &mut Rd { b, p: 0 }, Some(&strings))) {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_basic() {
        let t = "// c\n\"AppState\"\n{\n\t\"appid\"\t\t\"228980\"\n\t\"name\" \"A \\\"B\\\"\"\n\t\"InstalledDepots\" { \"1\" { \"size\" \"5\" } }\n}\n";
        let v = parse_text(t).unwrap();
        let s = v.get("appstate").unwrap();
        assert_eq!(s.get_u64("appid"), Some(228980));
        assert_eq!(s.get_str("name"), Some("A \"B\""));
        assert_eq!(s.path(&["InstalledDepots", "1"]).unwrap().get_u64("size"), Some(5));
    }

    #[test]
    fn text_paths_and_bom() {
        let v = parse_text("\u{feff}\"libraryfolders\" { \"0\" { \"path\" \"C:\\\\Program Files (x86)\\\\Steam\" } }").unwrap();
        assert_eq!(v.path(&["libraryfolders", "0"]).unwrap().get_str("path"), Some(r"C:\Program Files (x86)\Steam"));
    }

    #[test]
    fn text_errors() {
        assert!(parse_text("\"a\" {").is_err());
        assert!(parse_text("}").is_err());
        assert!(parse_text("\"a\"").is_err());
        assert!(parse_text("\"abc").is_err());
    }

    fn kv_str(out: &mut Vec<u8>, key: u32, val: &str) {
        out.push(1);
        out.extend(key.to_le_bytes());
        out.extend(val.as_bytes());
        out.push(0);
    }

    #[test]
    fn appinfo_v42_is_split_into_files() {
        let strings = ["appinfo", "common", "name", "type"];
        let tree = |name: &str| {
            let mut b = vec![7u8; 20];
            b.push(0);
            b.extend(0u32.to_le_bytes());
            b.push(0);
            b.extend(1u32.to_le_bytes());
            kv_str(&mut b, 2, name);
            kv_str(&mut b, 3, "Game");
            b.extend([8, 8, 8]);
            b
        };
        let (one, two) = (tree("One"), tree("Two"));
        let mut index: Vec<u8> = vec![];
        // what follows in an entry is not always 64 bytes long
        for (id, at, size, more) in [(400u32, 0, one.len(), 66usize), (480, one.len(), two.len(), 64), (490, 9999, 50, 64)] {
            for n in [id, at as u32, size as u32, more as u32] {
                index.extend(n.to_le_bytes());
            }
            index.extend(vec![0; more]);
        }
        let text: Vec<u8> = strings.iter().flat_map(|s| s.bytes().chain([0])).collect();
        let mut file = 0x0756_442au32.to_le_bytes().to_vec();
        for n in [1, 0, 256, 3, index.len(), strings.len(), text.len(), one.len() + two.len(), 0, 0] {
            file.extend((n as u32).to_le_bytes());
        }
        for part in [&index, &text, &one, &two] {
            file.extend(part.iter());
        }
        let m = parse_appinfo(&file).unwrap();
        assert_eq!((m.len(), m[&400].name.as_deref(), m[&480].name.as_deref()), (2, Some("One"), Some("Two")));
        assert_eq!(appinfo_entry(&file, 480).unwrap().path(&["common", "name"]).unwrap().as_str(), Some("Two"));
        assert!(appinfo_entry(&file, 5).is_none() && appinfo_entry(&file, 490).is_none());
        assert!(parse_appinfo(&file[..60]).is_err());
    }

    /// A binary tree with its keys collected into the string table.
    fn write_tree(v: &[(String, Vdf)], keys: &mut Vec<String>, out: &mut Vec<u8>) {
        for (k, v) in v {
            let at = keys.iter().position(|x| x == k).unwrap_or_else(|| {
                keys.push(k.clone());
                keys.len() - 1
            }) as u32;
            match v {
                Vdf::Str(s) => kv_str(out, at, s),
                Vdf::Obj(o) => {
                    out.push(0);
                    out.extend(at.to_le_bytes());
                    write_tree(o, keys, out);
                }
            }
        }
        out.push(8);
    }

    /// The same apps as one version 41 file and as one part of version 42.
    fn app_lists(apps: &[(u32, &str)]) -> [Vec<u8>; 2] {
        let (mut keys, mut bodies) = (Vec::new(), Vec::new());
        for (id, text) in apps {
            let Vdf::Obj(tree) = parse_text(text).unwrap() else { panic!() };
            let mut b = Vec::new();
            write_tree(&tree, &mut keys, &mut b);
            bodies.push((*id, b));
        }
        let table: Vec<u8> = keys.iter().flat_map(|s| s.bytes().chain([0])).collect();
        let mut v41 = [0x0756_4429u32.to_le_bytes(), 1u32.to_le_bytes()].concat();
        let entries: Vec<u8> =
            bodies.iter().flat_map(|(id, b)| [&id.to_le_bytes()[..], &(b.len() as u32 + 60).to_le_bytes(), &[0; 60], b].concat()).chain([0; 4]).collect();
        v41.extend((16 + entries.len() as u64).to_le_bytes());
        v41.extend(entries);
        v41.extend((keys.len() as u32).to_le_bytes());
        v41.extend(&table);
        let (mut index, mut data) = (Vec::new(), Vec::new());
        for (id, b) in &bodies {
            for n in [*id, data.len() as u32, b.len() as u32 + 20, 0] {
                index.extend(n.to_le_bytes());
            }
            data.extend([7; 20]);
            data.extend(b);
        }
        let mut v42 = 0x0756_442au32.to_le_bytes().to_vec();
        for n in [1, 0, 1, bodies.len(), index.len(), keys.len(), table.len(), data.len(), 0, 0] {
            v42.extend((n as u32).to_le_bytes());
        }
        v42.extend([index, table, data].concat());
        [v41, v42]
    }

    #[test]
    fn library_art_names_the_pictures_of_the_wanted_apps() {
        let h = "0123456789abcdef0123456789abcdef01234567";
        let app = |assets: &str| format!(r#""appinfo" {{ "appid" "1" "common" {{ "name" "X" "library_assets_full" {{ {assets} }} }} }}"#);
        let full = app(&format!(
            r#""library_capsule" {{ "image" {{ "english" "{h}/c.jpg" "french" "{h}/cf.jpg" }} "image2x" {{ "french" "{h}/cf2.jpg" "english" "{h}/c2.jpg" }} }}
               "library_hero" {{ "image" {{ "russian" "hr.jpg" "german" "hg.jpg" }} }}
               "library_logo" {{ "image2x" {{ "english" "../x.png" }} "image" {{ "english" "logo.png" }} "logo_position" {{ "width_pct" "50" }} }}"#
        ));
        let bad = app(r#""library_capsule" { "image" { "english" "a/b/c.png" } "image2x" { "english" "https://evil.example/x.png" } } "library_hero" "x""#);
        let plain = r#""appinfo" { "common" { "name" "Y" } }"#;
        let files = app_lists(&[(10, &full), (20, &bad), (30, plain), (40, &full)]);
        for f in &files {
            let m = library_art(f, &HashSet::from([10, 20, 30, 50])).unwrap();
            assert_eq!(m.len(), 1, "unusable and missing ones are left out, 40 was not asked for");
            let a = &m[&10];
            assert_eq!(a.cover, [format!("{h}/c2.jpg"), format!("{h}/c.jpg")]);
            assert_eq!((a.hero.clone(), a.logo.clone()), (vec!["hg.jpg".to_string()], vec!["logo.png".to_string()]));
            assert_eq!(parse_appinfo(f).unwrap().len(), 4);
            assert!(library_art(f, &HashSet::new()).unwrap().is_empty());
        }
        let split = files[1].len();
        // the first entry is damaged, the last one is still read
        let mut torn = files[1].clone();
        let at = torn.windows(20).position(|w| w == [7; 20]).unwrap() + 20;
        assert!(at < split);
        torn[at] = 0x55;
        let m = library_art(&torn, &HashSet::from([10, 40])).unwrap();
        assert_eq!(m.keys().collect::<Vec<_>>(), [&40]);
        assert!(library_art(b"nonsense-data-here", &HashSet::from([1])).is_err());
    }

    #[test]
    fn only_pictures_in_the_folder_of_the_app_are_named() {
        let h = "0123456789abcdef0123456789abcdef01234567";
        for ok in ["logo.png", "library_600x900.jpg", &format!("{h}/library_capsule_2x.jpg"), "a-b.jpeg"] {
            assert!(art_path_ok(ok), "{ok}");
        }
        let long = format!("{}.jpg", "a".repeat(80));
        let upper = format!("{}/a.jpg", h.to_uppercase());
        for bad in ["", "../x.png", "a/b/c.png", "https://evil.example/x.png", "a..b.png", "x.gif", "x.png?y", "x y.png", "/x.png", "abc/x.png", &long, &upper]
        {
            assert!(!art_path_ok(bad), "{bad}");
        }
        assert!(!art_path_ok(&format!("{h}/{h}/x.png")) && !art_path_ok(&format!("{h}/")));
    }

    #[test]
    fn appinfo_v41() {
        // string table: 0 appinfo, 1 common, 2 name, 3 type, 4 appid
        let strings = ["appinfo", "common", "name", "type", "appid"];
        let mut entry = vec![0u8; 60];
        entry.push(0);
        entry.extend(0u32.to_le_bytes()); // appinfo {
        entry.push(2);
        entry.extend(4u32.to_le_bytes());
        entry.extend(1172470u32.to_le_bytes());
        entry.push(0);
        entry.extend(1u32.to_le_bytes()); // common {
        kv_str(&mut entry, 2, "Apex Legends");
        kv_str(&mut entry, 3, "Game");
        entry.push(8);
        entry.push(8);
        entry.push(8); // end of root
        let mut file = Vec::new();
        file.extend(0x0756_4429u32.to_le_bytes());
        file.extend(1u32.to_le_bytes());
        let table_off_pos = file.len();
        file.extend(0u64.to_le_bytes());
        file.extend(1172470u32.to_le_bytes());
        file.extend((entry.len() as u32).to_le_bytes());
        file.extend(&entry);
        file.extend(0u32.to_le_bytes());
        let off = file.len() as u64;
        file[table_off_pos..table_off_pos + 8].copy_from_slice(&off.to_le_bytes());
        file.extend((strings.len() as u32).to_le_bytes());
        for s in strings {
            file.extend(s.as_bytes());
            file.push(0);
        }
        let m = parse_appinfo(&file).unwrap();
        assert_eq!(m[&1172470].name.as_deref(), Some("Apex Legends"));
        assert_eq!(m[&1172470].kind.as_deref(), Some("Game"));
        assert!(parse_appinfo(&file[..20]).is_err());
        assert!(parse_appinfo(b"nonsense-data-here").is_err());
    }
}
