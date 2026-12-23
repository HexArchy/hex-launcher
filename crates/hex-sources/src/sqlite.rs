//! Read-only reader for the SQLite files other launchers keep (itch, Amazon Games): whole tables, chosen columns, no SQL.
//!
//! No C library, and nothing is ever written: SQLite itself would create `-shm` / `-wal` files next to another program's
//! database and could checkpoint it. The file and its write-ahead log are copied into memory, so a running launcher is never
//! blocked; a copy taken in the middle of a write is noticed and taken again. Only the tables asked for are
//! decoded: an adapter must never ask for one with sign-in keys (itch keeps them in `profiles`). Format: <https://www.sqlite.org/fileformat2.html>.

use crate::report;
use hex_core::SourceError;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Larger files are refused: a launcher's list of games is a few megabytes.
const MAX_FILE: u64 = 512 * 1024 * 1024;
const MAX_CELL: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Value {
    #[default]
    Null,
    Int(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}

impl Value {
    pub fn int(&self) -> Option<i64> {
        match self {
            Value::Int(i) => Some(*i),
            Value::Real(f) => Some(*f as i64),
            Value::Text(s) => s.trim().parse().ok(),
            _ => None,
        }
    }
    /// Text that is not blank (numbers are written out).
    pub fn text(&self) -> Option<String> {
        match self {
            Value::Text(s) => Some(s.clone()).filter(|s| !s.trim().is_empty()),
            Value::Int(i) => Some(i.to_string()),
            _ => None,
        }
    }
}

pub struct Db {
    file: Vec<u8>,
    /// Newest committed copy of a page in the write-ahead log: offset into `log`.
    wal: HashMap<u32, usize>,
    log: Vec<u8>,
    page: usize,
    usable: usize,
    utf16: Option<bool>,
}

fn bad(what: &str) -> SourceError {
    SourceError::Parse(format!("sqlite: {what}"))
}

fn be16(b: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?) as usize)
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn beside(p: &Path, suffix: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

fn read_capped(p: &Path) -> std::io::Result<Vec<u8>> {
    if std::fs::metadata(p)?.len() > MAX_FILE {
        return Err(std::io::Error::other("file too large"));
    }
    std::fs::read(p)
}

fn read_optional(p: &Path) -> std::io::Result<Vec<u8>> {
    match read_capped(p) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        r => r,
    }
}

/// A rollback journal with a live header: a write is under way (or was cut off), so the main file may be half written.
fn journal_live(p: &Path) -> bool {
    use std::io::Read;
    let mut h = [0u8; 8];
    std::fs::File::open(beside(p, "-journal")).and_then(|mut f| f.read_exact(&mut h)).is_ok() && h == [0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7]
}

fn varint(b: &[u8], at: &mut usize) -> Option<i64> {
    let mut v: u64 = 0;
    for i in 0..9 {
        let x = *b.get(*at)?;
        *at += 1;
        if i == 8 {
            return Some(((v << 8) | u64::from(x)) as i64);
        }
        v = (v << 7) | u64::from(x & 0x7f);
        if x & 0x80 == 0 {
            break;
        }
    }
    Some(v as i64)
}

/// Offsets of the newest committed page copies in a write-ahead log. Frames of an older generation (other salt), with a wrong
/// checksum or after the last commit do not count.
fn wal_index(log: &[u8], page: usize) -> HashMap<u32, usize> {
    let mut out = HashMap::new();
    let (Some(magic), Some(size)) = (be32(log, 0), be32(log, 8)) else { return out };
    if magic & !1 != 0x377f_0682 || size as usize != page || log.len() < 32 {
        return out;
    }
    let big = magic & 1 == 1;
    let sum = |b: &[u8], mut s: (u32, u32)| {
        for w in b.as_chunks::<8>().0 {
            let word = |i: usize| {
                let a = [w[i], w[i + 1], w[i + 2], w[i + 3]];
                if big {
                    u32::from_be_bytes(a)
                } else {
                    u32::from_le_bytes(a)
                }
            };
            s.0 = s.0.wrapping_add(word(0)).wrapping_add(s.1);
            s.1 = s.1.wrapping_add(word(4)).wrapping_add(s.0);
        }
        s
    };
    let mut s = sum(&log[..24], (0, 0));
    if (be32(log, 24), be32(log, 28)) != (Some(s.0), Some(s.1)) {
        return out;
    }
    let mut pending: Vec<(u32, usize)> = Vec::new();
    let mut at = 32;
    while at + 24 + page <= log.len() {
        let f = &log[at..at + 24 + page];
        s = sum(&f[24..], sum(&f[..8], s));
        if f[8..16] != log[16..24] || (be32(f, 16), be32(f, 20)) != (Some(s.0), Some(s.1)) {
            break;
        }
        pending.push((be32(f, 0).unwrap_or(0), at + 24));
        if be32(f, 4).unwrap_or(0) != 0 {
            out.extend(pending.drain(..));
        }
        at += 24 + page;
    }
    out
}

impl Db {
    /// Reads the database and its log. Never locks, creates or changes a file.
    pub fn open(path: &Path) -> Result<Db, SourceError> {
        for attempt in 0..5 {
            if attempt > 0 {
                std::thread::sleep(Duration::from_millis(120));
            }
            if journal_live(path) {
                continue;
            }
            let log = read_optional(&beside(path, "-wal"))?;
            let file = read_capped(path)?;
            // unchanged log and change counter: nothing was written while the two files were read
            let mut head = [0u8; 28];
            {
                use std::io::Read;
                std::fs::File::open(path)?.read_exact(&mut head).map_err(|_| bad("not a database"))?;
            }
            if journal_live(path) || file.get(..28) != Some(&head[..]) || read_optional(&beside(path, "-wal"))? != log {
                continue;
            }
            return Db::from_bytes(file, log);
        }
        Err(SourceError::Io("the launcher is writing its database".into()))
    }

    fn from_bytes(file: Vec<u8>, log: Vec<u8>) -> Result<Db, SourceError> {
        if !file.starts_with(b"SQLite format 3\0") || file.len() < 100 {
            return Err(bad("not a database"));
        }
        let page = match be16(&file, 16) {
            Some(1) => 65536,
            Some(n) if n >= 512 && n.is_power_of_two() => n,
            _ => return Err(bad("page size")),
        };
        let usable = page - file[20] as usize;
        if usable < 480 {
            return Err(bad("reserved space"));
        }
        let mut db = Db { wal: wal_index(&log, page), file, log, page, usable, utf16: None };
        // the text encoding of a database born in its log is only on the log's copy of page 1
        db.utf16 = match db.page_at(1).and_then(|p| be32(p, 56)) {
            Some(2) => Some(true),
            Some(3) => Some(false),
            _ => None,
        };
        Ok(db)
    }

    fn page_at(&self, n: u32) -> Option<&[u8]> {
        if let Some(o) = self.wal.get(&n) {
            return self.log.get(*o..*o + self.page);
        }
        let o = (n as usize).checked_sub(1)?.checked_mul(self.page)?;
        self.file.get(o..o.checked_add(self.page)?)
    }

    fn string(&self, b: &[u8]) -> String {
        match self.utf16 {
            None => String::from_utf8_lossy(b).into_owned(),
            Some(le) => {
                let u: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| if le { u16::from_le_bytes(*c) } else { u16::from_be_bytes(*c) }).collect();
                String::from_utf16_lossy(&u)
            }
        }
    }

    /// The whole payload of a table-leaf cell whose local part starts at `at`.
    fn payload(&self, page: &[u8], at: usize, len: usize) -> Option<Vec<u8>> {
        if len > MAX_CELL {
            return None;
        }
        let max = self.usable - 35;
        if len <= max {
            return page.get(at..at + len).map(<[u8]>::to_vec);
        }
        let min = (self.usable - 12) * 32 / 255 - 23;
        let k = min + (len - min) % (self.usable - 4);
        let local = if k <= max { k } else { min };
        let mut out = page.get(at..at + local)?.to_vec();
        let mut next = be32(page, at + local)?;
        while out.len() < len {
            // each page of the chain adds bytes, so a damaged chain that loops still ends
            let p = self.page_at(next)?;
            let n = (len - out.len()).min(self.usable - 4);
            out.extend_from_slice(p.get(4..4 + n)?);
            next = be32(p, 0)?;
        }
        Some(out)
    }

    fn record(&self, b: &[u8]) -> Option<Vec<Value>> {
        let mut h = 0;
        let end = usize::try_from(varint(b, &mut h)?).ok().filter(|e| *e <= b.len())?;
        let mut at = end;
        let mut out = Vec::new();
        while h < end {
            let t = varint(b, &mut h)?;
            let len = match t {
                0 | 8 | 9 => 0,
                1..=4 => t as usize,
                5 => 6,
                6 | 7 => 8,
                n if n >= 12 => ((n - 12) / 2) as usize,
                _ => return None,
            };
            let v = b.get(at..at.checked_add(len)?)?;
            at += len;
            out.push(match t {
                0 => Value::Null,
                8 => Value::Int(0),
                9 => Value::Int(1),
                7 => Value::Real(f64::from_be_bytes(v.try_into().ok()?)),
                1..=6 => {
                    let neg = v[0] & 0x80 != 0;
                    Value::Int(v.iter().fold(if neg { -1i64 } else { 0 }, |a, x| (a << 8) | i64::from(*x)))
                }
                n if n % 2 == 0 => Value::Blob(v.to_vec()),
                _ => Value::Text(self.string(v)),
            });
        }
        Some(out)
    }

    /// Every row of the table tree at `root`: `(rowid, values)`.
    fn rows(&self, root: u32) -> Result<Vec<(i64, Vec<Value>)>, SourceError> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let mut todo = vec![root];
        while let Some(n) = todo.pop() {
            if !seen.insert(n) {
                return Err(bad("page used twice"));
            }
            let p = self.page_at(n).ok_or_else(|| bad("page out of range"))?;
            let h = if n == 1 { 100 } else { 0 };
            let cells = be16(p, h + 3).unwrap_or(0);
            let leaf = match p[h] {
                0x0d => true,
                0x05 => false,
                _ => return Err(bad("not a table page")),
            };
            let first = h + if leaf { 8 } else { 12 };
            let mut children = Vec::new();
            for i in 0..cells {
                let mut at = be16(p, first + i * 2).ok_or_else(|| bad("cell"))?;
                if leaf {
                    let row = (|| {
                        let len = usize::try_from(varint(p, &mut at)?).ok()?;
                        let id = varint(p, &mut at)?;
                        Some((id, self.record(&self.payload(p, at, len)?)?))
                    })();
                    out.push(row.ok_or_else(|| bad("row"))?);
                } else {
                    children.push(be32(p, at).ok_or_else(|| bad("cell"))?);
                }
            }
            if !leaf {
                children.push(be32(p, h + 8).ok_or_else(|| bad("cell"))?);
            }
            todo.extend(children.into_iter().rev());
        }
        Ok(out)
    }

    /// The columns `want` of every row of `table`; a column the table does not have (another version of the launcher) is null.
    /// `Err` when there is no such table.
    pub fn table(&self, table: &str, want: &[&str]) -> Result<Vec<Vec<Value>>, SourceError> {
        let schema = self.rows(1)?;
        let def = schema
            .iter()
            .map(|(_, r)| r)
            .find(|r| r.first() == Some(&Value::Text("table".into())) && matches!(r.get(1), Some(Value::Text(n)) if n.eq_ignore_ascii_case(table)))
            .ok_or_else(|| bad(&format!("no table {table}")))?;
        let root = def.get(3).and_then(Value::int).and_then(|n| u32::try_from(n).ok()).ok_or_else(|| bad("root page"))?;
        let (cols, rowid) = columns(&def.get(4).and_then(Value::text).unwrap_or_default());
        let at: Vec<Option<usize>> = want.iter().map(|w| cols.iter().position(|c| c.eq_ignore_ascii_case(w))).collect();
        for (w, _) in want.iter().zip(&at).filter(|(_, a)| a.is_none()) {
            report::problem(&format!("database table {table}"), format!("no column {w}"));
        }
        let rows = self.rows(root)?.into_iter().map(|(id, mut r)| {
            at.iter()
                .map(|i| match i {
                    // an INTEGER PRIMARY KEY is stored as the row id, the record holds a null
                    Some(i) if Some(*i) == rowid => Value::Int(id),
                    Some(i) => r.get_mut(*i).map(std::mem::take).unwrap_or_default(),
                    None => Value::Null,
                })
                .collect()
        });
        Ok(rows.collect())
    }
}

/// Column names of a `CREATE TABLE` statement, and which one is the row id (`INTEGER PRIMARY KEY`).
fn columns(sql: &str) -> (Vec<String>, Option<usize>) {
    // words and quoted names per definition; anything in inner parentheses belongs to its definition
    let mut defs: Vec<Vec<(String, bool)>> = vec![Vec::new()];
    let mut depth = 0;
    let mut it = sql.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            ',' if depth == 1 => defs.push(Vec::new()),
            '-' if it.peek() == Some(&'-') => while it.next().is_some_and(|c| c != '\n') {},
            '"' | '`' | '\'' | '[' => {
                let close = if c == '[' { ']' } else { c };
                let mut s = String::new();
                while let Some(x) = it.next() {
                    if x == close {
                        if c != '[' && it.peek() == Some(&close) {
                            it.next();
                        } else {
                            break;
                        }
                    }
                    s.push(x);
                }
                if depth > 0 {
                    defs.last_mut().expect("never empty").push((s, true));
                }
            }
            c if c.is_alphanumeric() || c == '_' => {
                let mut s = String::from(c);
                while let Some(x) = it.next_if(|x| x.is_alphanumeric() || matches!(x, '_' | '$')) {
                    s.push(x);
                }
                if depth > 0 {
                    defs.last_mut().expect("never empty").push((s, false));
                }
            }
            _ => {}
        }
    }
    let is = |w: Option<&(String, bool)>, k: &str| w.is_some_and(|(s, q)| !q && s.eq_ignore_ascii_case(k));
    let (mut names, mut ints, mut key) = (Vec::new(), Vec::new(), None);
    for d in &defs {
        let Some(first) = d.first() else { continue };
        if ["PRIMARY", "UNIQUE", "CHECK", "FOREIGN", "CONSTRAINT"].iter().any(|k| is(Some(first), k)) {
            if let Some(i) = d.iter().position(|w| is(Some(w), "PRIMARY")) {
                if let [_, _, (one, _)] = &d[i..] {
                    key = Some(one.clone());
                }
            }
            continue;
        }
        ints.push(is(d.get(1), "INTEGER"));
        if d.windows(2).any(|w| is(w.first(), "PRIMARY") && is(w.get(1), "KEY")) {
            key = Some(first.0.clone());
        }
        names.push(first.0.clone());
    }
    let rowid = key.and_then(|k| names.iter().position(|n| n.eq_ignore_ascii_case(&k))).filter(|i| ints[*i]);
    (names, rowid)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join(name)
    }

    #[test]
    fn column_lists() {
        let c = columns(r#"CREATE TABLE "caves" ("id" TEXT NOT NULL, "game_id" INTEGER, [odd, name] NUMERIC(1,2), PRIMARY KEY ("id"))"#);
        assert_eq!(c, (vec!["id".into(), "game_id".into(), "odd, name".into()], None));
        assert_eq!(columns("CREATE TABLE g (id INTEGER NOT NULL, t TEXT, PRIMARY KEY (id))").1, Some(0));
        assert_eq!(columns("CREATE TABLE g (t TEXT, id INTEGER PRIMARY KEY AUTOINCREMENT)").1, Some(1));
        assert_eq!(columns("CREATE TABLE g (id INTEGER, b INTEGER, PRIMARY KEY (id, b))").1, None);
    }

    /// `sqlite-pages.db`: 512-byte pages, so 300 rows make an inner page and long texts an overflow chain.
    #[test]
    fn inner_and_overflow_pages() {
        let db = Db::open(&fixture("sqlite-pages.db")).unwrap();
        let rows = db.table("T", &["id", "txt", "num", "nope"]).unwrap();
        assert_eq!(rows.len(), 300);
        assert_eq!(rows[299][0], Value::Int(300));
        assert_eq!(rows[6][1], Value::Text(format!("7-{}", "ж".repeat(2000))));
        assert_eq!((&rows[0][2], &rows[1][2], &rows[2][2]), (&Value::Int(-1), &Value::Real(2.5), &Value::Int(1 << 40)));
        assert_eq!(rows[0][3], Value::Null);
        assert!(db.table("missing", &["id"]).is_err());
    }

    /// Every truncation and many damaged bytes: an error or fewer rows, never a panic or an endless loop.
    #[test]
    fn damaged_files_do_not_panic() {
        let good = std::fs::read(fixture("sqlite-pages.db")).unwrap();
        for i in (0..good.len()).step_by(61) {
            let mut b = good.clone();
            b[i] ^= 0xff;
            let _ = Db::from_bytes(b, Vec::new()).and_then(|d| d.table("t", &["id", "txt"]));
            let _ = Db::from_bytes(good[..i].to_vec(), Vec::new()).and_then(|d| d.table("t", &["id"]));
        }
        assert!(Db::from_bytes(b"hello".to_vec(), Vec::new()).is_err());
    }
}
