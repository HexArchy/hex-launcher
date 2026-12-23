//! Settings files written by Qt programs (`QSettings`, IniFormat): Mod Organizer 2, Prism Launcher, MultiMC. Only read.
//! The format is described in Qt's documentation of `QSettings::IniFormat`.

use std::collections::BTreeMap;

#[derive(Debug, Default)]
pub struct QtIni {
    /// (section, key), both in lower case; keys of the part before any section have an empty one.
    values: BTreeMap<(String, String), String>,
}

const MAX_LINES: usize = 200_000;

impl QtIni {
    pub fn parse(text: &str) -> QtIni {
        let mut out = QtIni::default();
        let mut section = String::new();
        for line in text.trim_start_matches('\u{feff}').lines().take(MAX_LINES) {
            let l = line.trim();
            if l.is_empty() || l.starts_with([';', '#']) {
                continue;
            }
            if let Some(s) = l.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                section = s.trim().to_lowercase();
            } else if let Some((k, v)) = l.split_once('=') {
                out.values.insert((section.clone(), k.trim().to_lowercase()), decode(v.trim()));
            }
        }
        out
    }

    /// `section` is `General` for what Qt calls a key without a group.
    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.values.get(&(section.to_lowercase(), key.to_lowercase())).map(String::as_str).filter(|v| !v.is_empty())
    }

    /// The entries of `beginReadArray(name)`: field name to value, in the array's order.
    pub fn array(&self, name: &str) -> Vec<BTreeMap<&str, &str>> {
        let name = name.to_lowercase();
        let mut rows: BTreeMap<u32, BTreeMap<&str, &str>> = BTreeMap::new();
        for ((s, k), v) in &self.values {
            if *s != name {
                continue;
            }
            if let Some((n, field)) = k.split_once('\\').and_then(|(n, f)| Some((n.parse().ok()?, f))) {
                rows.entry(n).or_default().insert(field, v);
            }
        }
        rows.into_values().collect()
    }
}

fn decode(v: &str) -> String {
    let quoted = v.starts_with('"');
    let mut it = v.chars().peekable();
    if quoted {
        it.next();
    }
    // Qt writes UTF-16 units, or single bytes inside `@ByteArray()`, as `\x...`
    let mut units: Vec<u16> = Vec::with_capacity(v.len());
    let mut buf = [0; 2];
    while let Some(c) = it.next() {
        match c {
            '"' if quoted => break,
            '\\' => match it.next() {
                Some('n') => units.push(b'\n'.into()),
                Some('r') => units.push(b'\r'.into()),
                Some('t') => units.push(b'\t'.into()),
                Some('0') => units.push(0),
                Some('x') => {
                    let mut n = 0u32;
                    while let Some(d) = it.peek().and_then(|c| c.to_digit(16)) {
                        n = n << 4 | d;
                        it.next();
                        if n > 0xfff {
                            break;
                        }
                    }
                    units.push(n as u16);
                }
                Some(c) => units.extend_from_slice(c.encode_utf16(&mut buf)),
                None => {}
            },
            c => units.extend_from_slice(c.encode_utf16(&mut buf)),
        }
    }
    let s = String::from_utf16_lossy(&units);
    if let Some(inner) = s.strip_prefix("@ByteArray(").and_then(|r| r.strip_suffix(')')) {
        let mut bytes = Vec::with_capacity(inner.len());
        for c in inner.chars() {
            match u8::try_from(u32::from(c)) {
                Ok(b) => bytes.push(b),
                Err(_) => bytes.extend_from_slice(c.to_string().as_bytes()),
            }
        }
        // bytes that are no UTF-8 were plain letters in the file
        return String::from_utf8(bytes).unwrap_or_else(|_| inner.to_string());
    }
    match s.strip_prefix('@') {
        Some(r) if r.starts_with('@') => r.to_string(),
        Some(_) if s.ends_with(')') && s.contains('(') => String::new(), // @Variant(...), @Size(...): nothing that is read here
        _ => s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mod_organizer_file() {
        let t = "\u{feff}[General]\r\ngameName=Skyrim Special Edition\r\nselected_profile=@ByteArray(\\xd0\\x98\\xd0\\xb3\\xd1\\x80\\xd0\\xb0)\r\n\
                 gamePath=@ByteArray(D:\\\\Games\\\\Skyrim)\r\nstate=@Variant(\\0\\0\\x1)\r\n[customExecutables]\r\nsize=2\r\n1\\title=SKSE\r\n\
                 1\\binary=D:/Games/Skyrim/skse64_loader.exe\r\n10\\title=\"a, b\"\r\n2\\title=\\x418gra\r\n";
        let i = QtIni::parse(t);
        assert_eq!(i.get("general", "GamePath"), Some(r"D:\Games\Skyrim"));
        assert_eq!(i.get("General", "selected_profile"), Some("Игра"));
        assert_eq!(i.get("General", "state"), None);
        let a = i.array("customExecutables");
        assert_eq!(a.iter().map(|r| r["title"]).collect::<Vec<_>>(), ["SKSE", "Иgra", "a, b"]);
        assert_eq!(a[0]["binary"], "D:/Games/Skyrim/skse64_loader.exe");
    }

    #[test]
    fn broken_files_give_nothing() {
        for t in ["", "[", "=", "[x]\n\\", "a=\\x", "a=\"", "a=@ByteArray(", "1\\=\n[a]\n1\\b"] {
            let i = QtIni::parse(t);
            assert!(i.array("a").is_empty() && i.get("", "zz").is_none());
        }
        assert_eq!(QtIni::parse("a=@@x").get("", "a"), Some("@x"));
    }
}
