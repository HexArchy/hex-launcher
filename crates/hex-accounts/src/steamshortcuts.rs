//! `userdata/<account>/config/shortcuts.vdf`: the programs a user added to Steam. Reading and editing of its bytes, nothing else.
//!
//! The format is Valve's binary KeyValues (public in the Source SDK 2013, `tier1/KeyValues`): a type byte, the key with a zero behind
//! it, the value; [`END`] closes an object. One object `shortcuts` holds one object per entry, named "0", "1", ... An entry has text
//! fields (`AppName`, `Exe`, `StartDir`, `icon`, `LaunchOptions`...), 32-bit numbers (`appid`, `IsHidden`, `LastPlayTime`...) and the
//! object `tags`. Which fields there are is known from open tools that write the file (Lutris, SteamTinkerLaunch), not from Valve.
//!
//! So the file is never read into a model and written back: [`Shortcuts`] knows where each entry lies, and an edit cuts or inserts
//! bytes there. What Hex does not know stays as it is, and a file that does not add up is not touched at all.

use std::ops::Range;

const OBJECT: u8 = 0;
const TEXT: u8 = 1;
const INT: u8 = 2;
const END: u8 = 8;
/// Far more than anybody has; a larger file is not one of Steam's.
pub const MAX_BYTES: usize = 8 << 20;
const MAX_DEPTH: usize = 8;

/// What an entry of our own says. Not tied to Hex: a single game would be written the same way.
#[derive(Debug, Clone, Copy)]
pub struct NewEntry<'a> {
    pub name: &'a str,
    /// Paths without quotes; they are added here.
    pub exe: &'a str,
    pub dir: &'a str,
    pub icon: &'a str,
    pub options: &'a str,
}

#[derive(Debug, Clone)]
struct Field {
    kind: u8,
    key: Range<usize>,
    value: Range<usize>,
}

#[derive(Debug, Clone)]
struct Entry {
    all: Range<usize>,
    key: Range<usize>,
    fields: Vec<Field>,
}

#[derive(Debug, Clone)]
pub struct Shortcuts {
    raw: Vec<u8>,
    entries: Vec<Entry>,
    /// The [`END`] of the object `shortcuts`: new entries go before it.
    end: usize,
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn byte(&mut self) -> Option<u8> {
        let b = *self.b.get(self.at)?;
        self.at += 1;
        Some(b)
    }
    /// A text up to its zero; the range is without it.
    fn text(&mut self) -> Option<Range<usize>> {
        let len = self.b.get(self.at..)?.iter().position(|b| *b == 0)?;
        let r = self.at..self.at + len;
        self.at += len + 1;
        Some(r)
    }
    fn skip(&mut self, n: usize) -> Option<Range<usize>> {
        let r = self.at..self.at.checked_add(n).filter(|e| *e <= self.b.len())?;
        self.at = r.end;
        Some(r)
    }
    /// The value behind a key. An unknown kind has an unknown length, so it ends the reading.
    fn value(&mut self, kind: u8, depth: usize) -> Option<Range<usize>> {
        match kind {
            OBJECT => {
                let start = self.at;
                self.fields(depth + 1, &mut |_| {})?;
                Some(start..self.at)
            }
            TEXT => self.text(),
            INT | 3 | 4 | 6 => self.skip(4),
            7 | 10 => self.skip(8),
            _ => None,
        }
    }
    /// Everything up to and with the [`END`] of the object we are in.
    fn fields(&mut self, depth: usize, each: &mut dyn FnMut(Field)) -> Option<()> {
        if depth > MAX_DEPTH {
            return None;
        }
        loop {
            let kind = self.byte()?;
            if kind == END {
                return Some(());
            }
            let key = self.text()?;
            let value = self.value(kind, depth)?;
            each(Field { kind, key, value });
        }
    }
}

impl Default for Shortcuts {
    /// The file of somebody who never added anything.
    fn default() -> Self {
        let raw = b"\0shortcuts\0\x08\x08".to_vec();
        Shortcuts { end: raw.len() - 2, raw, entries: Vec::new() }
    }
}

impl Shortcuts {
    /// `None` when the bytes are not a whole shortcuts file.
    pub fn parse(raw: Vec<u8>) -> Option<Shortcuts> {
        if raw.len() > MAX_BYTES {
            return None;
        }
        let mut r = Reader { b: &raw, at: 0 };
        let mut entries = Vec::new();
        if r.byte()? != OBJECT || !raw[r.text()?].eq_ignore_ascii_case(b"shortcuts") {
            return None;
        }
        let end = loop {
            let start = r.at;
            let kind = r.byte()?;
            if kind == END {
                break start;
            }
            let key = r.text()?;
            if kind != OBJECT {
                r.value(kind, 1)?;
                continue;
            }
            let mut fields = Vec::new();
            r.fields(2, &mut |f| fields.push(f))?;
            entries.push(Entry { all: start..r.at, key, fields });
        };
        // the end of the file itself; some tools leave it out
        if !matches!(raw.get(r.at), None | Some(&END)) {
            return None;
        }
        Some(Shortcuts { raw, entries, end })
    }

    pub fn bytes(&self) -> &[u8] {
        &self.raw
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Steam and other tools do not agree on upper and lower case of the keys.
    fn field(&self, i: usize, kind: u8, key: &str) -> Option<&Field> {
        self.entries.get(i)?.fields.iter().find(|f| f.kind == kind && self.raw[f.key.clone()].eq_ignore_ascii_case(key.as_bytes()))
    }
    pub fn text(&self, i: usize, key: &str) -> Option<&str> {
        std::str::from_utf8(&self.raw[self.field(i, TEXT, key)?.value.clone()]).ok()
    }
    /// A path field without its quotes.
    pub fn path(&self, i: usize, key: &str) -> Option<&str> {
        let t = self.text(i, key)?.trim();
        Some(t.strip_prefix('"').and_then(|t| t.strip_suffix('"')).unwrap_or(t))
    }
    /// The number Steam names the pictures after.
    pub fn app_id(&self, i: usize) -> Option<u32> {
        let v = &self.raw[self.field(i, INT, "appid")?.value.clone()];
        Some(u32::from_le_bytes(v.try_into().ok()?)).filter(|n| *n != 0)
    }

    /// The number a new entry gets: made from path and name as other tools do, moved on when it is taken.
    pub fn free_id(&self, name: &str, exe: &str) -> u32 {
        let taken: std::collections::HashSet<u32> = (0..self.len()).filter_map(|i| self.app_id(i)).collect();
        let mut id = crc32(format!("\"{exe}\"{name}").as_bytes()) | HIGH;
        while taken.contains(&id) {
            id = id.wrapping_add(1) | HIGH;
        }
        id
    }

    /// The same file with one more entry at its end. `None` for a text that cannot be written.
    pub fn with(&self, id: u32, e: &NewEntry) -> Option<Shortcuts> {
        let next = self.entries.iter().filter_map(|x| std::str::from_utf8(&self.raw[x.key.clone()]).ok()?.parse::<u32>().ok()).max();
        let next = next.map_or(Some(0), |n| n.checked_add(1))?;
        let mut b = vec![OBJECT];
        put_text(&mut b, &next.to_string())?;
        put_int(&mut b, "appid", id);
        for (key, value) in [
            ("AppName", e.name.to_string()),
            ("Exe", quoted(e.exe)?),
            ("StartDir", quoted(e.dir)?),
            ("icon", e.icon.to_string()),
            ("ShortcutPath", String::new()),
            ("LaunchOptions", e.options.to_string()),
        ] {
            b.push(TEXT);
            put_text(&mut b, key)?;
            put_text(&mut b, &value)?;
        }
        for (key, value) in [("IsHidden", 0), ("AllowDesktopConfig", 1), ("AllowOverlay", 1), ("OpenVR", 0), ("LastPlayTime", 0)] {
            put_int(&mut b, key, value);
        }
        b.extend(b"\0tags\0\x08\x08");
        self.spliced(self.end..self.end, &b, self.len() + 1)
    }

    /// The same file without entry `i`. The numbers of the others stay, so there may be a gap until Steam writes the file itself.
    pub fn without(&self, i: usize) -> Option<Shortcuts> {
        self.spliced(self.entries.get(i)?.all.clone(), &[], self.len() - 1)
    }

    /// The same file with other paths in entry `i`: the program has moved, everything the user set in Steam stays.
    pub fn moved(&self, i: usize, exe: &str, dir: &str) -> Option<Shortcuts> {
        let mut s = self.clone();
        for (key, value) in [("Exe", quoted(exe)?), ("StartDir", quoted(dir)?)] {
            if let Some(at) = s.field(i, TEXT, key).map(|f| f.value.clone()) {
                s = s.spliced(at, value.as_bytes(), s.len())?;
            }
        }
        Some(s)
    }

    /// What was written has to read back as the number of entries it should have.
    fn spliced(&self, at: Range<usize>, new: &[u8], entries: usize) -> Option<Shortcuts> {
        let mut raw = self.raw.clone();
        raw.splice(at, new.iter().copied());
        Shortcuts::parse(raw).filter(|s| s.len() == entries)
    }
}

/// Numbers of added programs have the highest bit, so they never meet an app of the store.
const HIGH: u32 = 0x8000_0000;

fn put_text(b: &mut Vec<u8>, s: &str) -> Option<()> {
    if s.contains('\0') {
        return None;
    }
    b.extend(s.as_bytes());
    b.push(0);
    Some(())
}

fn put_int(b: &mut Vec<u8>, key: &str, v: u32) {
    b.push(INT);
    b.extend(key.as_bytes());
    b.push(0);
    b.extend(v.to_le_bytes());
}

fn quoted(path: &str) -> Option<String> {
    (!path.is_empty() && !path.contains(['"', '\0'])).then(|| format!("\"{path}\""))
}

fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |c, b| (0..8).fold(c ^ u32::from(*b), |c, _| if c & 1 == 1 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 }))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const HEX: NewEntry = NewEntry { name: "Hex Launcher", exe: "/opt/hex", dir: "/opt", icon: "/i.png", options: "--big-screen" };

    /// Two entries as other tools write them: lower-case keys, tags, numbers and kinds Hex has no use for, a text that is not UTF-8.
    pub fn foreign() -> Vec<u8> {
        let mut b = b"\0shortcuts\0".to_vec();
        b.extend(b"\x000\0\x02appid\0\x01\x02\x03\x84\x01appname\0Emu\0\x01exe\0\"/usr/bin/emu\" -x\0\x01StartDir\0\0\x02LastPlayTime\0\x08\x08\0\0");
        b.extend(b"\0tags\0\x010\0favorite\0\x08\x07Later\0\x08\x08\x08\x08\x08\x08\x08\x08\x01Odd\0\xff\xfe\0\x08");
        b.extend(b"\x003\0\x01AppName\0Old\0\x01Exe\0\"C:\\old.exe\"\0\0More\0\0Deep\0\x03f\0\0\0\x80\x3f\x08\x08\x08");
        b.extend(b"\x08\x08");
        b
    }

    #[test]
    fn a_foreign_file_is_read() {
        let s = Shortcuts::parse(foreign()).unwrap();
        assert_eq!((s.len(), s.text(0, "AppName"), s.app_id(0), s.app_id(1)), (2, Some("Emu"), Some(0x8403_0201), None));
        assert_eq!((s.path(1, "Exe"), s.text(0, "Odd")), (Some("C:\\old.exe"), None));
    }

    #[test]
    fn the_entries_of_others_stay_byte_for_byte() {
        let old = foreign();
        let s = Shortcuts::parse(old.clone()).unwrap();
        let id = s.free_id(HEX.name, HEX.exe);
        let added = s.with(id, &HEX).unwrap();
        // everything before the two closing bytes, then ours, then the closing bytes
        assert!(added.bytes().starts_with(&old[..old.len() - 2]) && added.bytes().ends_with(&[8, 8, 8, 8]));
        assert_eq!((added.len(), added.app_id(2), added.path(2, "Exe"), added.text(2, "Exe")), (3, Some(id), Some("/opt/hex"), Some("\"/opt/hex\"")));
        assert!(added.bytes()[old.len() - 2..].starts_with(b"\x004\0"), "behind the highest number");
        assert_eq!(added.without(2).unwrap().bytes(), old, "taking it off gives the old file");
        // from the middle too
        let first = added.without(0).unwrap();
        assert_eq!((first.len(), first.text(0, "AppName"), first.app_id(1)), (2, Some("Old"), Some(id)));
    }

    #[test]
    fn a_moved_program_changes_only_its_paths() {
        let s = Shortcuts::parse(foreign()).unwrap().with(HIGH | 7, &HEX).unwrap();
        let m = s.moved(2, "/home/deck/Hex.AppImage", "/home/deck").unwrap();
        assert_eq!((m.path(2, "Exe"), m.path(2, "StartDir"), m.app_id(2)), (Some("/home/deck/Hex.AppImage"), Some("/home/deck"), Some(HIGH | 7)));
        assert_eq!(m.moved(2, HEX.exe, HEX.dir).unwrap().bytes(), s.bytes());
    }

    #[test]
    fn an_empty_file_gets_its_first_entry() {
        let s = Shortcuts::default().with(HIGH, &HEX).unwrap();
        assert!(s.bytes().starts_with(b"\0shortcuts\0\x000\0\x02appid\0\0\0\0\x80\x01AppName\0Hex Launcher\0"));
        assert_eq!(s.without(0).unwrap().bytes(), Shortcuts::default().bytes());
    }

    #[test]
    fn half_a_file_or_another_one_is_refused() {
        let whole = foreign();
        for n in 0..whole.len() - 1 {
            assert!(Shortcuts::parse(whole[..n].to_vec()).is_none(), "cut at {n}");
        }
        assert!(Shortcuts::parse(whole[..whole.len() - 1].to_vec()).is_some(), "only the last closing byte is missing");
        assert!(Shortcuts::parse(b"\0other\0\x08\x08".to_vec()).is_none());
        assert!(Shortcuts::parse(b"\0shortcuts\0\x08more".to_vec()).is_none());
        assert!(Shortcuts::parse(b"\0shortcuts\0\0a\0\x05w\0\0\0\x08\x08\x08".to_vec()).is_none(), "a kind of unknown length");
        let mut deep = b"\0shortcuts\0".to_vec();
        deep.extend(b"\0a\0".repeat(50));
        deep.extend([END; 60]);
        assert!(Shortcuts::parse(deep).is_none());
    }

    #[test]
    fn what_cannot_be_written_is_not() {
        let s = Shortcuts::default();
        assert!(s.with(HIGH, &NewEntry { exe: "/a\"b", ..HEX }).is_none());
        assert!(s.with(HIGH, &NewEntry { name: "a\0b", ..HEX }).is_none());
        assert!(s.with(HIGH, &NewEntry { exe: "", ..HEX }).is_none());
    }

    #[test]
    fn numbers_are_free_and_high() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        let s = Shortcuts::default();
        let id = s.free_id("n", "/e");
        assert!(id & HIGH != 0);
        assert_ne!(s.with(id, &HEX).unwrap().free_id("n", "/e"), id);
    }
}
