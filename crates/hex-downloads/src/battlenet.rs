//! Battle.net, watching only: the Agent keeps every product's state in `%ProgramData%\Battle.net\Agent\product.db` (protobuf).
//! The Agent also has a local HTTP interface that could steer downloads; Blizzard's licence forbids third-party connections to its
//! platform, so Hex does not use it.

use crate::official::Official;
use hex_core::{
    ActionRoute, BackendInfo, BackendStep, ControlLevel, DownloadBackend, DownloadIssue, DownloadKind, DownloadRequest, DownloadState, ObservedDownload,
    Source, SourceError,
};
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

pub struct BattleNetBackend {
    pub db: Option<PathBuf>,
    pub official: Official,
    pub cache: Mutex<Option<(SystemTime, Vec<Product>)>>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Product {
    pub uid: String,
    pub dir: Option<String>,
    pub installed: bool,
    pub playable: bool,
    pub complete: bool,
    pub total: u64,
    pub remaining: u64,
}

enum Field<'a> {
    Num(u64),
    Bytes(&'a [u8]),
}

fn varint(b: &mut &[u8]) -> Option<u64> {
    let mut v = 0u64;
    for i in 0..10 {
        let (c, rest) = b.split_first()?;
        *b = rest;
        v |= u64::from(c & 0x7f) << (7 * i);
        if c & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

/// Numbers and nested parts of one protobuf message; `None` when the bytes are not one.
fn fields(mut b: &[u8]) -> Option<Vec<(u64, Field<'_>)>> {
    let mut out = Vec::new();
    while !b.is_empty() {
        let tag = varint(&mut b)?;
        match tag & 7 {
            0 => out.push((tag >> 3, Field::Num(varint(&mut b)?))),
            1 => b = b.get(8..)?,
            5 => b = b.get(4..)?,
            2 => {
                let n = usize::try_from(varint(&mut b)?).ok()?;
                out.push((tag >> 3, Field::Bytes(b.get(..n)?)));
                b = &b[n..];
            }
            _ => return None,
        }
    }
    Some(out)
}

fn sub<'a>(f: &[(u64, Field<'a>)], n: u64) -> Option<&'a [u8]> {
    f.iter().find_map(|(k, v)| match v {
        Field::Bytes(b) if *k == n => Some(*b),
        _ => None,
    })
}
fn num(f: &[(u64, Field<'_>)], n: u64) -> u64 {
    let hit = f.iter().find_map(|(k, v)| match v {
        Field::Num(x) if *k == n => Some(*x),
        _ => None,
    });
    hit.unwrap_or(0)
}

pub fn parse_product_db(data: &[u8]) -> Option<Vec<Product>> {
    let mut out = Vec::new();
    for (k, v) in fields(data)? {
        let (1, Field::Bytes(b)) = (k, v) else { continue };
        let p = fields(b)?;
        let text = |b: &[u8]| String::from_utf8(b.to_vec()).ok();
        let uid = sub(&p, 1).and_then(text)?;
        let dir = sub(&p, 3).and_then(fields).and_then(|s| sub(&s, 1).and_then(text));
        let Some(cached) = sub(&p, 4).and_then(fields) else { continue };
        let base = sub(&cached, 1).and_then(fields).unwrap_or_default();
        let up = sub(&cached, 4).and_then(fields).unwrap_or_default();
        out.push(Product {
            uid,
            dir,
            installed: num(&base, 1) != 0,
            playable: num(&base, 2) != 0,
            complete: num(&base, 3) != 0,
            total: num(&up, 4),
            remaining: num(&up, 5),
        });
    }
    Some(out)
}

impl BattleNetBackend {
    fn products(&self) -> Vec<Product> {
        let Some(db) = &self.db else { return Vec::new() };
        let Ok(at) = std::fs::metadata(db).and_then(|m| m.modified()) else { return Vec::new() };
        let mut c = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, v)) = c.as_ref().filter(|(t, _)| *t == at) {
            return v.clone();
        }
        let v = std::fs::read(db).ok().and_then(|b| parse_product_db(&b)).unwrap_or_default();
        *c = Some((at, v.clone()));
        v
    }
}

impl DownloadBackend for BattleNetBackend {
    fn source(&self) -> Source {
        Source::BattleNet
    }
    fn info(&self) -> BackendInfo {
        let mut i = self.official.info();
        i.level = ControlLevel::StartAndWatch;
        i.watches = true;
        i.shows_progress = true;
        i.shows_speed = true;
        i
    }
    fn watch(&self, client_running: bool) -> Result<Vec<ObservedDownload>, SourceError> {
        let busy = |p: &Product| !matches!(p.uid.as_str(), "agent" | "battle.net" | "bna") && !p.complete && p.total > 0 && p.remaining > 0;
        Ok(self
            .products()
            .into_iter()
            .filter(busy)
            .map(|p| ObservedDownload {
                native_id: p.uid,
                title: None,
                kind: if p.installed || p.playable { DownloadKind::Update } else { DownloadKind::Install },
                state: if client_running { DownloadState::Downloading } else { DownloadState::Paused },
                issue: None,
                bytes_done: Some(p.total.saturating_sub(p.remaining)),
                bytes_total: Some(p.total),
                estimated: false,
                speed_bps: None,
                wait: None,
                folder: p.dir.map(PathBuf::from),
            })
            .collect())
    }
    fn is_installed(&self, native_id: &str) -> bool {
        self.products().iter().any(|p| p.uid == native_id && (p.complete || p.playable))
    }
    fn route(&self, req: &DownloadRequest) -> Result<ActionRoute, DownloadIssue> {
        self.official.route(req)
    }
    fn step(&self, req: &DownloadRequest) -> Result<BackendStep, DownloadIssue> {
        self.official.step(req)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(n: u8, v: &[u8]) -> Vec<u8> {
        [&[n << 3 | 2, v.len() as u8], v].concat()
    }
    fn n(k: u8, mut v: u64) -> Vec<u8> {
        let mut o = vec![k << 3];
        while v >= 0x80 {
            o.push(v as u8 | 0x80);
            v >>= 7;
        }
        o.push(v as u8);
        o
    }

    #[test]
    fn reads_progress_and_refuses_junk() {
        let base = [n(1, 0), n(2, 0), n(3, 0)].concat();
        let up = [vec![2 << 3 | 1, 0, 0, 0, 0, 0, 0, 0, 0], n(4, 5_000_000_000), n(5, 1_000_000_000)].concat();
        let cached = [b(1, &base), b(4, &up)].concat();
        let p = [b(1, b"prometheus"), b(2, b"pro"), b(3, &b(1, b"D:/OW")), b(4, &cached)].concat();
        let v = parse_product_db(&b(1, &p)).unwrap();
        let want = Product { uid: "prometheus".into(), dir: Some("D:/OW".into()), total: 5_000_000_000, remaining: 1_000_000_000, ..Default::default() };
        assert_eq!(v, vec![want]);
        assert!(parse_product_db(b"\x0a\xff\xff").is_none());
        assert!(parse_product_db(b"").unwrap().is_empty());
    }
}
