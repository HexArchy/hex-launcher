//! Windows shortcuts (`.lnk`), read as data on any system.

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Lnk {
    pub target: Option<String>,
    pub relative: Option<String>,
    pub working_dir: Option<String>,
    pub arguments: Option<String>,
}

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}
fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}
fn cstr(b: &[u8], i: usize, wide: bool) -> Option<String> {
    let s = b.get(i..)?;
    if wide {
        let units: Vec<u16> = s.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|u| *u != 0).collect();
        String::from_utf16(&units).ok()
    } else {
        let end = s.iter().position(|c| *c == 0).unwrap_or(s.len());
        Some(s[..end].iter().map(|&c| c as char).collect())
    }
}

/// Reads the parts of an MS-SHLLINK file we need: header, optional ID list, LinkInfo (local base path), string data.
pub fn parse_lnk(b: &[u8]) -> Option<Lnk> {
    if u32_at(b, 0)? != 0x4C || b.len() < 0x4C {
        return None;
    }
    let flags = u32_at(b, 0x14)?;
    let unicode = flags & 0x80 != 0;
    let mut pos = 0x4C;
    if flags & 0x1 != 0 {
        pos += 2 + u16_at(b, pos)? as usize;
    }
    let mut out = Lnk::default();
    if flags & 0x2 != 0 {
        let info = pos;
        let size = u32_at(b, info)? as usize;
        let header = u32_at(b, info + 4)? as usize;
        let lflags = u32_at(b, info + 8)?;
        if lflags & 1 != 0 {
            let base_off = u32_at(b, info + 16)? as usize;
            let suffix_off = u32_at(b, info + 24)? as usize;
            let (base, suffix) = if header >= 0x24 && u32_at(b, info + 28)? != 0 {
                (cstr(b, info + u32_at(b, info + 28)? as usize, true), cstr(b, info + u32_at(b, info + 32)? as usize, true))
            } else {
                (cstr(b, info + base_off, false), cstr(b, info + suffix_off, false))
            };
            let base = base?;
            let suffix = suffix.unwrap_or_default();
            out.target = Some(if suffix.is_empty() { base } else { format!("{}\\{}", base.trim_end_matches('\\'), suffix.trim_start_matches('\\')) });
        }
        pos = info + size;
    }
    let string = |present: bool, pos: &mut usize| -> Option<Option<String>> {
        if !present {
            return Some(None);
        }
        let n = u16_at(b, *pos)? as usize;
        *pos += 2;
        let (bytes, wide) = if unicode { (n * 2, true) } else { (n, false) };
        let raw = b.get(*pos..*pos + bytes)?;
        *pos += bytes;
        Some(Some(if wide {
            String::from_utf16(&raw.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()).ok()?
        } else {
            raw.iter().map(|&c| c as char).collect()
        }))
    };
    let _name = string(flags & 0x4 != 0, &mut pos)?;
    out.relative = string(flags & 0x8 != 0, &mut pos)?;
    out.working_dir = string(flags & 0x10 != 0, &mut pos)?;
    out.arguments = string(flags & 0x20 != 0, &mut pos)?;
    Some(out)
}
