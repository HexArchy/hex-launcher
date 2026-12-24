//! What somebody at the PC sent to one phone: a picture or a clip, kept until that phone has taken it. The phone cannot ask for anything
//! else: it names an item by the number it was told, and only its own items have one.
use crate::crypto::random;
use serde::Serialize;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

/// One answer: a Wi-Fi that is still usable carries it well within [`crate::Limits::answer`].
pub const PIECE: usize = 1024 * 1024;
/// A phone keeps the whole clip in memory while it is on the page.
pub const MAX_CLIP: u64 = 200 * 1024 * 1024;
pub const MAX_PICTURE: usize = 8 * 1024 * 1024;
const PER_DEVICE: usize = 10;
const LIFE: Duration = Duration::from_secs(600);

#[derive(Debug, Clone)]
pub enum Data {
    Bytes(Arc<Vec<u8>>),
    /// Read piece by piece; a file that changed since is gone.
    File {
        path: PathBuf,
        size: u64,
        modified: Option<SystemTime>,
    },
}

impl Data {
    /// `None`: not a file, empty or too big.
    pub fn file(path: PathBuf) -> Option<Data> {
        let m = std::fs::metadata(&path).ok().filter(|m| m.is_file() && (1..=MAX_CLIP).contains(&m.len()))?;
        Some(Data::File { path, size: m.len(), modified: m.modified().ok() })
    }
    fn size(&self) -> u64 {
        match self {
            Data::Bytes(b) => b.len() as u64,
            Data::File { size, .. } => *size,
        }
    }
    fn piece(&self, part: u32) -> Option<Vec<u8>> {
        let at = u64::from(part) * PIECE as u64;
        let n = PIECE.min(usize::try_from(self.size().checked_sub(at).filter(|n| *n > 0)?).unwrap_or(PIECE));
        match self {
            Data::Bytes(b) => b.get(at as usize..at as usize + n).map(<[u8]>::to_vec),
            Data::File { path, size, modified } => {
                let mut f = std::fs::File::open(path).ok()?;
                let m = f.metadata().ok()?;
                if m.len() != *size || m.modified().ok() != *modified {
                    return None;
                }
                f.seek(SeekFrom::Start(at)).ok()?;
                let mut v = vec![0; n];
                f.read_exact(&mut v).ok()?;
                Some(v)
            }
        }
    }
}

/// What the page is told. No folder and no path: only what the file will be called on the phone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Card {
    pub n: u32,
    /// Empty: a game whose name stays on the PC.
    pub title: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub size: u64,
}

#[derive(Debug)]
struct Item {
    device: String,
    card: Card,
    data: Data,
    at: Instant,
}

#[derive(Debug, Default)]
pub struct Outbox(Vec<Item>);

impl Outbox {
    pub fn add(&mut self, device: &str, title: &str, name: &str, kind: &'static str, data: Data, now: Instant) -> bool {
        self.sweep(now);
        let size = data.size();
        let Some(n) = random::<4>().map(u32::from_be_bytes).filter(|n| !self.0.iter().any(|i| i.card.n == *n)) else { return false };
        if size == 0 || matches!(data, Data::Bytes(_)) && size > MAX_PICTURE as u64 {
            return false;
        }
        // the oldest makes room
        if self.0.iter().filter(|i| i.device == device).count() >= PER_DEVICE {
            if let Some(old) = self.0.iter().position(|i| i.device == device) {
                self.0.remove(old);
            }
        }
        self.0.push(Item { device: device.into(), card: Card { n, title: title.into(), name: name.into(), kind, size }, data, at: now });
        true
    }

    fn sweep(&mut self, now: Instant) {
        self.0.retain(|i| now.saturating_duration_since(i.at) < LIFE);
    }

    pub fn list(&mut self, device: &str, now: Instant) -> Vec<Card> {
        self.sweep(now);
        self.0.iter().filter(|i| i.device == device).map(|i| i.card.clone()).collect()
    }

    /// The item for reading outside the lock. Taking a piece keeps it alive: a long clip on a slow Wi-Fi.
    pub fn data(&mut self, device: &str, n: u32, now: Instant) -> Option<Data> {
        self.sweep(now);
        let i = self.0.iter_mut().find(|i| i.card.n == n && i.device == device)?;
        i.at = now;
        Some(i.data.clone())
    }

    /// The phone has it, or does not want it.
    pub fn done(&mut self, device: &str, n: u32) -> bool {
        let had = self.0.len();
        self.0.retain(|i| i.card.n != n || i.device != device);
        self.0.len() < had
    }

    pub fn forget(&mut self, device: &str) {
        self.0.retain(|i| i.device != device);
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

pub fn piece(d: &Data, part: u32) -> Option<Vec<u8>> {
    d.piece(part)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phone_gets_its_own_items_piece_by_piece() {
        let (t, mut o) = (Instant::now(), Outbox::default());
        let bytes = Data::Bytes(Arc::new((0..PIECE + 5).map(|i| i as u8).collect()));
        assert!(o.add("a", "Hades", "x.jpg", "image/jpeg", bytes, t));
        let c = o.list("a", t).remove(0);
        assert_eq!(c.size, PIECE as u64 + 5);
        let d = o.data("a", c.n, t).unwrap();
        assert_eq!((piece(&d, 0).unwrap().len(), piece(&d, 1).unwrap().len()), (PIECE, 5));
        assert!(piece(&d, 2).is_none() && piece(&d, u32::MAX).is_none());
        // another phone neither sees nor gets nor removes it, a guessed number finds nothing
        assert!(o.list("b", t).is_empty() && o.data("b", c.n, t).is_none() && !o.done("b", c.n) && o.data("a", c.n ^ 1, t).is_none());
        assert!(o.done("a", c.n) && o.data("a", c.n, t).is_none());
    }

    #[test]
    fn nothing_stays_for_long() {
        let (t, mut o) = (Instant::now(), Outbox::default());
        let one = || Data::Bytes(Arc::new(vec![1]));
        for _ in 0..PER_DEVICE + 3 {
            assert!(o.add("a", "", "x.jpg", "image/jpeg", one(), t));
        }
        assert_eq!(o.list("a", t).len(), PER_DEVICE);
        assert!(!o.add("a", "", "x.jpg", "image/jpeg", Data::Bytes(Arc::new(vec![0; MAX_PICTURE + 1])), t), "too big");
        assert!(o.list("a", t + LIFE).is_empty());
        o.add("a", "", "x.jpg", "image/jpeg", one(), t);
        o.add("b", "", "x.jpg", "image/jpeg", one(), t);
        o.forget("a");
        assert_eq!((o.list("a", t).len(), o.list("b", t).len()), (0, 1));
    }

    #[test]
    fn a_clip_that_changed_is_gone() {
        let f = std::env::temp_dir().join(format!("hex-phone-sent-{}.mp4", std::process::id()));
        std::fs::write(&f, vec![7; 100]).unwrap();
        let d = Data::file(f.clone()).unwrap();
        assert_eq!(piece(&d, 0), Some(vec![7; 100]));
        std::fs::write(&f, vec![8; 90]).unwrap();
        assert!(piece(&d, 0).is_none());
        std::fs::write(&f, []).unwrap();
        assert!(Data::file(f.clone()).is_none() && Data::file(std::env::temp_dir()).is_none());
        let _ = std::fs::remove_file(f);
        assert!(piece(&d, 0).is_none());
    }
}
