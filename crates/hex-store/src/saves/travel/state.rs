//! `state.json`: what a PC says about its saves of one game, and every check it has to pass before anything is done with it.

use super::line::{Line, MAX_PAST};
use super::{MAX_BYTES, MAX_FILES};
use crate::saves::guard::safe_rel;
use crate::saves::FileRec;
use crate::sealed;
use hex_platform::{files, Os};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map};
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

pub const MAX_HEAD: u64 = 4 << 20;
const FORMAT: u64 = 1;
const KIND: &str = "hex-saves";
const MAX_PLACES: usize = 16;
const MAX_PATH: usize = 400;

/// A place in the words of the wiki, see `spots`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaceRec {
    pub key: String,
    /// Single files, not a folder with everything in it.
    #[serde(default)]
    pub file: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub line: Line,
    /// When the game last wrote to them, unix seconds. Shown, never compared.
    pub at: i64,
    pub places: Vec<PlaceRec>,
    /// `loc` counts in `places`.
    pub files: Vec<FileRec>,
    #[serde(skip)]
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Head {
    pub device: String,
    pub label: String,
    pub state: State,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bad {
    Damaged,
    Newer,
    TooBig,
    /// It may be honest, but it does not go here: names this system cannot write, a program among the files.
    Names,
    Program,
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

/// The name a game has in the shared folder.
pub fn game_key(id: &str) -> String {
    hex(&Sha256::digest(format!("hex-saves|{id}"))[..12])
}

pub fn is_sum(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_uid(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Checksum over places, names and contents. Times are not in it, and neither is a place without files.
pub fn content(places: &[PlaceRec], list: &[FileRec]) -> String {
    let mut rows: Vec<String> =
        list.iter().map(|f| format!("{}\0{}\0{}\0{}\n", places.get(f.loc).map_or("", |p| p.key.as_str()), files::nfc(&f.path), f.size, f.sha256)).collect();
    rows.sort();
    let mut h = Sha256::new();
    rows.iter().for_each(|r| h.update(r.as_bytes()));
    hex(&h.finalize())
}

/// Things that run when they are opened or merely lie in the right folder.
const PROGRAMS: [&str; 63] = [
    "exe",
    "dll",
    "com",
    "bat",
    "cmd",
    "scr",
    "pif",
    "cpl",
    "msi",
    "msp",
    "sys",
    "drv",
    "ocx",
    "ps1",
    "psm1",
    "psd1",
    "vbs",
    "vbe",
    "js",
    "jse",
    "wsf",
    "wsh",
    "hta",
    "jar",
    "lnk",
    "url",
    "scf",
    "reg",
    "inf",
    "chm",
    "application",
    "gadget",
    "so",
    "dylib",
    "sh",
    "bash",
    "zsh",
    "command",
    "app",
    "desktop",
    "appimage",
    "workflow",
    "py",
    "pyw",
    "asi",
    "ps1xml",
    "vb",
    "ws",
    "msc",
    "mst",
    "xll",
    "appref-ms",
    "settingcontent-ms",
    "library-ms",
    "search-ms",
    "website",
    "ksh",
    "csh",
    "fish",
    "scpt",
    "applescript",
    "terminal",
    "pyc",
];

pub fn is_program_name(path: &str) -> bool {
    path.split('/').any(|s| {
        let s = s.to_lowercase();
        s == "desktop.ini" || s.contains(".so.") || s.rsplit_once('.').is_some_and(|(_, x)| PROGRAMS.contains(&x))
    })
}

/// The beginning of a program, whatever the file's name is.
pub fn is_program(p: &Path) -> io::Result<bool> {
    let mut f = fs::File::open(p)?;
    let mut head = Vec::new();
    f.by_ref().take(64).read_to_end(&mut head)?;
    if head.starts_with(b"MZ") && head.len() == 64 {
        // two letters alone would also be in every 65,536th compressed save. Where the rest begins is the file's own choice, so it is
        // looked for there and not only near the start
        let mut sign = Vec::new();
        f.seek(SeekFrom::Start(u32::from_le_bytes([head[60], head[61], head[62], head[63]]).into()))?;
        f.take(4).read_to_end(&mut sign)?;
        return Ok(sign == b"PE\0\0");
    }
    let script = head.strip_prefix(b"#!").is_some_and(|r| r.trim_ascii_start().starts_with(b"/"));
    // Mach-O, and several of them in one file
    let mac: [[u8; 4]; 7] = [
        [0xfe, 0xed, 0xfa, 0xce],
        [0xfe, 0xed, 0xfa, 0xcf],
        [0xce, 0xfa, 0xed, 0xfe],
        [0xcf, 0xfa, 0xed, 0xfe],
        [0xca, 0xfe, 0xba, 0xbe],
        [0xbe, 0xba, 0xfe, 0xca],
        [0xca, 0xfe, 0xba, 0xbf],
    ];
    Ok(script || head.starts_with(b"\x7fELF") || mac.iter().any(|m| head.starts_with(m)))
}

/// Names and sizes that every system can take. The same rules for what goes out and what comes in.
pub fn check(places: &[PlaceRec], list: &[FileRec]) -> Result<u64, Bad> {
    if list.len() > MAX_FILES {
        return Err(Bad::TooBig);
    }
    let bytes = list.iter().try_fold(0u64, |n, f| n.checked_add(f.size)).filter(|n| *n <= MAX_BYTES).ok_or(Bad::TooBig)?;
    let (mut names, mut dirs) = (HashSet::new(), BTreeSet::new());
    for f in list {
        let p = places.get(f.loc).ok_or(Bad::Damaged)?;
        let portable = f.path.split('/').all(|s| files::safe_name(Os::Windows, s) && !s.starts_with(super::super::WORK_PREFIX));
        if !safe_rel(&f.path) || !portable || f.path.len() > MAX_PATH || f.path.split('/').count() > 24 || p.file && f.path.contains('/') {
            return Err(Bad::Names);
        }
        if is_program_name(&f.path) {
            return Err(Bad::Program);
        }
        let low = files::nfc(&f.path).to_lowercase();
        for (i, _) in low.match_indices('/') {
            dirs.insert((f.loc, low[..i].to_string()));
        }
        if !names.insert((f.loc, low)) {
            return Err(Bad::Names);
        }
    }
    if dirs.iter().any(|d| names.contains(d)) {
        return Err(Bad::Names);
    }
    Ok(bytes)
}

pub fn write(game: &str, h: &Head) -> Result<Vec<u8>, crate::StoreError> {
    let mut o = Map::new();
    for (k, v) in [("kind", json!(KIND)), ("format", json!(FORMAT)), ("minFormat", json!(1)), ("game", json!(game_key(game)))] {
        o.insert(k.into(), v);
    }
    for (k, v) in [("device", json!(h.device)), ("label", json!(h.label)), ("state", serde_json::to_value(&h.state)?)] {
        o.insert(k.into(), v);
    }
    sealed::seal(o)
}

pub fn read(game: &str, device: &str, bytes: &[u8]) -> Result<Head, Bad> {
    read_key(&game_key(game), device, bytes)
}

/// `key`: the [`game_key`].
pub fn read_key(key: &str, device: &str, bytes: &[u8]) -> Result<Head, Bad> {
    if bytes.len() as u64 > MAX_HEAD {
        return Err(Bad::TooBig);
    }
    let (mut o, sealed) = sealed::unseal(bytes).map_err(|_| Bad::Damaged)?;
    let text = |o: &Map<String, serde_json::Value>, k: &str| o.get(k).and_then(|v| v.as_str()).unwrap_or_default().to_string();
    if !sealed || text(&o, "kind") != KIND || text(&o, "game") != key || text(&o, "device") != device {
        return Err(Bad::Damaged);
    }
    if o.get("minFormat").and_then(|v| v.as_u64()).unwrap_or(u64::MAX) > FORMAT {
        return Err(Bad::Newer);
    }
    let label = text(&o, "label").chars().filter(|c| !c.is_control()).take(40).collect();
    let mut state: State = serde_json::from_value(o.remove("state").unwrap_or_default()).map_err(|_| Bad::Damaged)?;
    let l = &state.line;
    let ids = is_uid(&l.uid) && l.past.len() <= MAX_PAST && l.past.iter().all(|s| is_uid(&s.0)) && l.over.len() <= 32 && l.over.iter().all(|s| is_sum(s));
    let keys: HashSet<&str> = state.places.iter().map(|p| p.key.as_str()).collect();
    let places = state.places.len() <= MAX_PLACES && keys.len() == state.places.len() && keys.iter().all(|k| k.len() <= MAX_PATH);
    if !ids || !places || state.files.is_empty() || !state.files.iter().all(|f| is_sum(&f.sha256)) {
        return Err(Bad::Damaged);
    }
    state.bytes = check(&state.places, &state.files)?;
    if content(&state.places, &state.files) != state.line.hash {
        return Err(Bad::Damaged);
    }
    Ok(Head { device: device.into(), label, state })
}
