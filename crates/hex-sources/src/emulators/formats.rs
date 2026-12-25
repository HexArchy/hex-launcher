//! Small readers for the file formats emulators use. Everything here comes from files of other programs: sizes are limited, nothing panics,
//! and what does not fit is skipped.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// `[section]` / `key = value` lines. A key may repeat; quotes around a value are dropped.
pub struct Ini(Vec<(String, String, String)>);

impl Ini {
    pub fn parse(text: &str) -> Ini {
        let mut out = Vec::new();
        let mut section = String::new();
        for l in text.lines().map(str::trim) {
            if let Some(s) = l.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                section = s.trim().to_string();
            } else if let Some((k, v)) = l.split_once('=').filter(|_| !l.starts_with([';', '#'])) {
                let v = v.trim();
                let v = v.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(v);
                out.push((section.clone(), k.trim().to_string(), v.to_string()));
            }
        }
        Ini(out)
    }
    pub fn section<'a>(&'a self, section: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
        self.0.iter().filter(move |x| x.0.eq_ignore_ascii_case(section)).map(|x| (x.1.as_str(), x.2.as_str()))
    }
    pub fn all<'a>(&'a self, section: &'a str, key: &'a str) -> impl Iterator<Item = &'a str> {
        self.section(section).filter(move |x| x.0.eq_ignore_ascii_case(key)).map(|x| x.1)
    }
    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.0.iter().rev().find(|x| x.0.eq_ignore_ascii_case(section) && x.1.eq_ignore_ascii_case(key)).map(|x| x.2.as_str()).filter(|v| !v.is_empty())
    }
}

/// One step through an XML text.
#[derive(Debug, PartialEq, Eq)]
pub enum Xml<'a> {
    /// Name, the raw attributes, closed at once (`<a/>`).
    Open(&'a str, &'a str, bool),
    Text(String),
    Close(&'a str),
}

/// A forgiving walk through XML in one pass. Entities other than the five named ones and character numbers stay as written, so nothing expands.
pub fn xml(text: &str, mut f: impl FnMut(Xml<'_>)) {
    let mut rest = text;
    while let Some(i) = rest.find('<') {
        let t = rest[..i].trim();
        if !t.is_empty() {
            f(Xml::Text(unescape(t)));
        }
        rest = &rest[i..];
        let skip = |r: &'_ str, end: &str| r.find(end).map_or(r.len(), |e| e + end.len());
        if rest.starts_with("<!--") {
            rest = &rest[skip(rest, "-->")..];
        } else if let Some(c) = rest.strip_prefix("<![CDATA[") {
            let e = c.find("]]>").unwrap_or(c.len());
            f(Xml::Text(c[..e].to_string()));
            rest = &rest[skip(rest, "]]>")..];
        } else if rest.starts_with("<?") || rest.starts_with("<!") {
            rest = &rest[skip(rest, ">")..];
        } else {
            let Some(e) = tag_end(rest) else { return };
            let body = &rest[1..e];
            rest = &rest[e + 1..];
            if let Some(n) = body.strip_prefix('/') {
                f(Xml::Close(n.trim()));
            } else {
                let (body, closed) = body.strip_suffix('/').map_or((body, false), |b| (b, true));
                let (name, attrs) = body.split_once(char::is_whitespace).unwrap_or((body, ""));
                f(Xml::Open(name, attrs, closed));
            }
        }
    }
}

/// The `>` that ends a tag, not one inside a quoted value.
fn tag_end(s: &str) -> Option<usize> {
    let mut quote = 0u8;
    for (i, b) in s.bytes().enumerate() {
        match b {
            b'"' | b'\'' if quote == 0 => quote = b,
            _ if b == quote => quote = 0,
            b'>' if quote == 0 => return Some(i),
            _ => {}
        }
    }
    None
}

pub fn attr(attrs: &str, name: &str) -> Option<String> {
    let mut rest = attrs;
    while let Some((k, v)) = rest.split_once('=') {
        let v = v.trim_start();
        let q = v.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let (val, after) = v[1..].split_once(q)?;
        if k.trim() == name {
            return Some(unescape(val));
        }
        rest = after;
    }
    None
}

pub fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.bytes().take(12).position(|b| b == b';');
        let c = end.and_then(|e| match &rest[1..e] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            n => match n.strip_prefix('#')? {
                h if h.starts_with(['x', 'X']) => u32::from_str_radix(&h[1..], 16).ok(),
                d => d.parse().ok(),
            }
            .and_then(char::from_u32),
        });
        match (c, end) {
            (Some(c), Some(e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The `name` elements as records of their simple children: `<game><path>..</path><name>..</name></game>`.
/// Each field comes under its element name, the raw attributes of the record under `@`.
pub fn records(text: &str, name: &str, mut f: impl FnMut(&[(String, String)])) {
    let mut cur: Option<Vec<(String, String)>> = None;
    let mut depth = 0usize;
    let mut field: Option<String> = None;
    xml(text, |x| match x {
        Xml::Open(n, a, closed) if cur.is_none() => {
            if n == name && !closed {
                cur = Some(if a.trim().is_empty() { Vec::new() } else { vec![("@".to_string(), a.to_string())] });
                depth = 0;
            }
        }
        Xml::Open(n, _, false) => {
            depth += 1;
            field = (depth == 1).then(|| n.to_string());
        }
        Xml::Open(..) => {}
        Xml::Text(t) => {
            if let (Some(n), Some(c)) = (&field, &mut cur) {
                match c.last_mut().filter(|l| l.0 == *n) {
                    Some(l) => l.1.push_str(&t),
                    None => c.push((n.clone(), t)),
                }
            }
        }
        Xml::Close(n) => {
            if depth == 0 {
                if n == name {
                    if let Some(c) = cur.take() {
                        f(&c);
                    }
                }
            } else {
                depth -= 1;
                field = None;
            }
        }
    });
}

pub fn field<'a>(rec: &'a [(String, String)], name: &str) -> Option<&'a str> {
    rec.iter().find(|x| x.0 == name).map(|x| x.1.trim()).filter(|v| !v.is_empty())
}

fn le16(b: &[u8], i: usize) -> Option<usize> {
    Some(usize::from(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?)))
}
fn le32(b: &[u8], i: usize) -> Option<usize> {
    usize::try_from(u32::from_le_bytes(b.get(i..i.checked_add(4)?)?.try_into().ok()?)).ok()
}

/// Text values of a `PARAM.SFO` (PlayStation 3, PSP).
pub fn sfo(b: &[u8]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if b.get(..4) != Some(b"\0PSF") {
        return out;
    }
    let (Some(keys), Some(data), Some(n)) = (le32(b, 8), le32(b, 12), le32(b, 16)) else { return out };
    for i in 0..n.min(256) {
        let e = 20 + i * 16;
        let (Some(k), Some(fmt), Some(len), Some(at)) = (le16(b, e), le16(b, e + 2), le32(b, e + 4), le32(b, e + 12)) else { break };
        // 0x0204: text that ends with a zero byte
        if fmt != 0x0204 {
            continue;
        }
        let zero = |s: &[u8]| String::from_utf8_lossy(&s[..s.iter().position(|c| *c == 0).unwrap_or(s.len())]).into_owned();
        let key = keys.checked_add(k).and_then(|i| b.get(i..));
        let val = data.checked_add(at).and_then(|i| b.get(i..i.checked_add(len)?));
        if let (Some(key), Some(val)) = (key, val) {
            out.push((zero(&key[..key.len().min(64)]), zero(val)));
        }
    }
    out
}

pub fn read_at(f: &mut File, at: u64, len: usize) -> Option<Vec<u8>> {
    f.seek(SeekFrom::Start(at)).ok()?;
    let mut v = vec![0; len];
    f.read_exact(&mut v).ok()?;
    Some(v)
}

/// The first bytes of a small file in the root folder of a disc image (ISO 9660; 2048-byte sectors, or raw ones of 2352).
pub fn disc_file(image: &Path, name: &str) -> Option<Vec<u8>> {
    let mut f = File::open(image).ok()?;
    let (size, skip) =
        [(2048u64, 0u64), (2352, 24), (2352, 16)].into_iter().find(|(s, k)| read_at(&mut f, 16 * s + k + 1, 5).is_some_and(|v| v == b"CD001"))?;
    let mut sector = |n: usize| read_at(&mut f, u64::try_from(n).ok()?.checked_mul(size)?.checked_add(skip)?, 2048);
    let pvd = sector(16)?;
    let (root, len) = (le32(&pvd, 156 + 2)?, le32(&pvd, 156 + 10)?);
    for s in 0..len.div_ceil(2048).min(32) {
        let d = sector(root.checked_add(s)?)?;
        let mut i = 0;
        while let Some(&l) = d.get(i).filter(|l| **l >= 34) {
            let n = usize::from(*d.get(i + 32)?);
            let id = String::from_utf8_lossy(d.get(i + 33..i + 33 + n)?).into_owned();
            if id.split(';').next().is_some_and(|x| x.eq_ignore_ascii_case(name)) {
                let mut v = sector(le32(&d, i + 2)?)?;
                v.truncate(le32(&d, i + 10)?);
                return Some(v);
            }
            i += usize::from(l);
        }
    }
    None
}

/// The file with the data of a `.cue` sheet, in the same folder.
pub fn cue_image(cue: &Path) -> Option<PathBuf> {
    let t = super::env::text(cue, "*.cue", 256 * 1024)?;
    let l = t.lines().map(str::trim).find(|l| l.get(..5).is_some_and(|x| x.eq_ignore_ascii_case("file ")))?[5..].trim();
    let name = match l.strip_prefix('"') {
        Some(r) => r.split('"').next()?,
        None => l.rsplit_once(' ')?.0,
    };
    (!name.contains(['/', '\\'])).then(|| cue.with_file_name(name))
}

/// `SLUS-20312` of a PlayStation 1 or 2 disc.
pub fn ps_serial(file: &Path) -> Option<String> {
    let ext = file.extension()?.to_string_lossy().to_lowercase();
    let image = match ext.as_str() {
        "cue" => cue_image(file)?,
        "iso" | "img" | "bin" | "mdf" => file.to_path_buf(),
        _ => return None,
    };
    let cnf = disc_file(&image, "SYSTEM.CNF")?;
    let cnf = String::from_utf8_lossy(&cnf);
    let boot = cnf.lines().find(|l| l.trim_start().to_uppercase().starts_with("BOOT"))?.split_once('=')?.1;
    let name = boot.rsplit(['\\', '/', ':']).next()?.split(';').next()?.trim().to_uppercase();
    serial(&name)
}

/// `SLUS_203.12` -> `SLUS-20312`.
pub fn serial(s: &str) -> Option<String> {
    let c: String = s.chars().filter(char::is_ascii_alphanumeric).collect();
    let ok = c.len() == 9 && c[..4].bytes().all(|b| b.is_ascii_uppercase()) && c[4..].bytes().all(|b| b.is_ascii_digit());
    ok.then(|| format!("{}-{}", &c[..4], &c[4..]))
}

/// A product code written in a file name: `Game [SLUS-20312].chd`.
pub fn serial_in(name: &str) -> Option<String> {
    name.split(['[', ']', '(', ')', ' ']).find_map(serial).or_else(|| serial(name.get(..11)?))
}

/// Lines of PCSX2's and DuckStation's `playtime.dat`: serial, seconds in all, when it was last played.
pub fn playtime_dat(text: &str) -> Vec<(String, u64, i64)> {
    text.lines()
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            Some((w.next()?.to_string(), w.next()?.parse().ok()?, w.next()?.parse().ok()?))
        })
        .collect()
}

#[cfg(test)]
pub mod make {
    //! Test images built by hand.
    use std::path::Path;

    /// A disc image with one file in its root folder.
    pub fn disc(p: &Path, name: &str, content: &[u8], raw: bool) {
        let (size, skip) = if raw { (2352, 24) } else { (2048, 0) };
        let mut img = vec![0u8; size * 20];
        let mut put = |sector: usize, at: usize, b: &[u8]| {
            let i = sector * size + skip + at;
            img[i..i + b.len()].copy_from_slice(b);
        };
        put(16, 0, b"\x01CD001");
        put(16, 158, &18u32.to_le_bytes());
        put(16, 166, &2048u32.to_le_bytes());
        let id = format!("{name};1");
        let mut rec = vec![0u8; 33];
        rec[2..6].copy_from_slice(&19u32.to_le_bytes());
        rec[10..14].copy_from_slice(&u32::try_from(content.len()).unwrap().to_le_bytes());
        rec[32] = u8::try_from(id.len()).unwrap();
        rec.extend(id.as_bytes());
        rec[0] = u8::try_from(rec.len()).unwrap();
        put(18, 0, &rec);
        put(19, 0, content);
        std::fs::write(p, img).unwrap();
    }

    pub fn sfo(pairs: &[(&str, &str)]) -> Vec<u8> {
        let (mut keys, mut data, mut idx) = (Vec::new(), Vec::new(), Vec::new());
        for (k, v) in pairs {
            idx.extend(u16::try_from(keys.len()).unwrap().to_le_bytes());
            idx.extend(0x0204u16.to_le_bytes());
            idx.extend(u32::try_from(v.len() + 1).unwrap().to_le_bytes());
            idx.extend(u32::try_from(v.len() + 1).unwrap().to_le_bytes());
            idx.extend(u32::try_from(data.len()).unwrap().to_le_bytes());
            keys.extend(k.as_bytes());
            keys.push(0);
            data.extend(v.as_bytes());
            data.push(0);
        }
        let at = 20 + idx.len();
        let mut b = b"\0PSF\x01\x01\0\0".to_vec();
        b.extend(u32::try_from(at).unwrap().to_le_bytes());
        b.extend(u32::try_from(at + keys.len()).unwrap().to_le_bytes());
        b.extend(u32::try_from(pairs.len()).unwrap().to_le_bytes());
        b.extend(idx);
        b.extend(keys);
        b.extend(data);
        b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ini_values() {
        let i = Ini::parse("; c\n[GameList]\nPaths = D:\\a\nPaths=\"D:\\b c\"\n#x=1\n[Other]\nPaths = no\nEmpty =\nbroken line\n[");
        assert_eq!(i.all("gamelist", "paths").collect::<Vec<_>>(), [r"D:\a", r"D:\b c"]);
        assert_eq!((i.get("Other", "Paths"), i.get("Other", "Empty"), i.get("x", "y")), (Some("no"), None, None));
    }

    #[test]
    fn xml_records() {
        let t = r#"<?xml version="1.0"?><!DOCTYPE x><alt><label>L</label></alt><gameList><!-- <game> --><game id="1"><path>./A &amp; B&#x21;.zip</path><name><![CDATA[A < B]]></name><deep><name>no</name></deep><empty/></game>
            <game><path>./c</path></game><game><path>cut"#;
        let mut v = Vec::new();
        records(t, "game", |r| v.push((field(r, "path").map(String::from), field(r, "name").map(String::from))));
        assert_eq!(v, [(Some("./A & B!.zip".into()), Some("A < B".into())), (Some("./c".into()), None)]);
        assert_eq!(attr(r#"name="ROM" value="a &quot;b&quot; > c""#, "value").as_deref(), Some("a \"b\" > c"));
        for bad in ["<", "<a", "<a b='>", "&#xffffffff;", "<![CDATA[", "<!--", "</", "<>", "&", "<a/></a></a>", "é<é é=é>é"] {
            xml(bad, |_| {});
            records(bad, "a", |_| {});
            unescape(bad);
            attr(bad, "b");
        }
    }

    #[test]
    fn disc_images_and_codes() {
        let d = std::env::temp_dir().join(format!("hex-emu-iso-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        make::disc(&d.join("a.iso"), "SYSTEM.CNF", b"BOOT2 = cdrom0:\\SLUS_203.12;1\r\nVER = 1.00\r\n", false);
        assert_eq!(ps_serial(&d.join("a.iso")).as_deref(), Some("SLUS-20312"));
        make::disc(&d.join("b.bin"), "SYSTEM.CNF", b"BOOT=cdrom:\\SCES_000.01;1", true);
        std::fs::write(d.join("b.cue"), "FILE \"b.bin\" BINARY\n TRACK 01 MODE2/2352").unwrap();
        assert_eq!(ps_serial(&d.join("b.cue")).as_deref(), Some("SCES-00001"));
        std::fs::write(d.join("evil.cue"), "FILE \"..\\..\\x.bin\" BINARY").unwrap();
        assert_eq!(cue_image(&d.join("evil.cue")), None);
        // cut at every length: nothing panics
        let whole = std::fs::read(d.join("a.iso")).unwrap();
        for n in (0..whole.len()).step_by(977) {
            std::fs::write(d.join("cut.iso"), &whole[..n]).unwrap();
            ps_serial(&d.join("cut.iso"));
        }
        assert_eq!(serial_in("Game [SLUS-20312]").as_deref(), Some("SLUS-20312"));
        assert_eq!(serial_in("SLUS_203.12.Game").as_deref(), Some("SLUS-20312"));
        assert_eq!(serial_in("Ünïcödé näme"), None);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn sfo_values_and_garbage() {
        let b = make::sfo(&[("CATEGORY", "DG"), ("TITLE", "Игра")]);
        assert_eq!(sfo(&b), [("CATEGORY".into(), "DG".into()), ("TITLE".into(), "Игра".into())]);
        for n in 0..b.len() {
            sfo(&b[..n]);
        }
        let mut x = b;
        for i in 4..x.len() {
            x[i] = 0xff;
            sfo(&x);
        }
        assert_eq!(playtime_dat("SLUS-20312   120   1700000000\nbad\n x y z\n"), [("SLUS-20312".to_string(), 120, 1_700_000_000)]);
    }
}
