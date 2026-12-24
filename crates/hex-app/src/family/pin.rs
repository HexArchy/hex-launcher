//! PINs of profiles: `<base>/pins.json`, outside every profile, so no backup, restore or sync ever carries or drops one.
//! Only a salted Argon2id hash is kept. Four to six digits can be tried out by a program all the same: a PIN keeps people away from the
//! screen, not from the files, and the UI says so.

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use hex_store::persist;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Memory in KiB and passes. A new PIN gets these; an old one keeps what it was made with.
#[cfg(not(test))]
const COST: (u32, u32) = (64 * 1024, 3);
#[cfg(test)]
const COST: (u32, u32) = (64, 1);
/// Wrong tries before a pause.
const FREE_TRIES: u32 = 5;
const FIRST_WAIT: u64 = 30;
const MAX_WAIT: u64 = 15 * 60;
/// Wrong tries that a child's own PIN makes forgotten. After that many only a grown-up's does: else a child tries four, gives its own
/// PIN, tries four more, and never waits.
const FORGIVEN: u32 = 40;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pin {
    salt: String,
    hash: String,
    mem: u32,
    passes: u32,
    /// Asked when the profile is opened.
    #[serde(default = "yes")]
    pub enter: bool,
    /// Asked before hidden games are shown.
    #[serde(default = "yes")]
    pub hidden: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct PinFile {
    pins: BTreeMap<String, Pin>,
    /// Wrong tries in a row, of any PIN. They outlive a restart, so closing Hex is no way around the pause.
    fails: u32,
    /// Wrong tries since a grown-up's PIN was given.
    wrong: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum No {
    /// Not the PIN; seconds until the next try.
    Wrong(u64),
    /// Too early to try again.
    Wait(u64),
    /// The file is there but cannot be read: nobody gets in until it is removed.
    Broken,
}

pub fn valid(pin: &str) -> bool {
    (4..=6).contains(&pin.len()) && pin.bytes().all(|b| b.is_ascii_digit())
}

fn wait_after(fails: u32) -> u64 {
    match fails.checked_sub(FREE_TRIES) {
        None => 0,
        Some(n) => (FIRST_WAIT << n.min(10)).min(MAX_WAIT),
    }
}

fn hash(pin: &str, salt: &[u8], (mem, passes): (u32, u32)) -> Option<[u8; 32]> {
    let params = argon2::Params::new(mem.min(1024 * 1024), passes.min(20), 1, Some(32)).ok()?;
    let mut out = [0u8; 32];
    argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params).hash_password_into(pin.as_bytes(), salt, &mut out).ok()?;
    Some(out)
}

impl Pin {
    fn new(pin: &str) -> Option<Pin> {
        let mut salt = [0u8; 16];
        getrandom::fill(&mut salt).ok()?;
        Some(Pin { hash: B64.encode(hash(pin, &salt, COST)?), salt: B64.encode(salt), mem: COST.0, passes: COST.1, enter: true, hidden: true })
    }
    fn fits(&self, pin: &str) -> bool {
        let (Ok(salt), Ok(want)) = (B64.decode(&self.salt), B64.decode(&self.hash)) else { return false };
        let Some(got) = hash(pin, &salt, (self.mem, self.passes)) else { return false };
        want.len() == got.len() && want.iter().zip(got).fold(0, |d, (a, b)| d | (a ^ b)) == 0
    }
}

pub struct Pins {
    path: PathBuf,
    file: PinFile,
    pub broken: bool,
    /// No try before this moment. Counted on the steady clock and started anew after a restart: setting the clock changes nothing.
    until: Option<Instant>,
}

/// A file that must not be taken for "nothing set" when it is damaged: the previous version, else an error. `Ok(None)`: no such file.
pub(super) fn read_strict<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Option<T>, String> {
    match persist::read_json::<T>(path) {
        Err(hex_store::StoreError::Json(e)) => match persist::read_json::<T>(&persist::backup_path(path)) {
            Ok(Some(v)) => Ok(Some(v)),
            _ => Err(e.to_string()),
        },
        r => r.map_err(|e| e.to_string()),
    }
}

impl Pins {
    /// The second value: there is no file. Someone who removes it has reset the PINs, so the previous version goes too.
    pub fn open(base: &Path, now: Instant) -> (Pins, bool) {
        let path = base.join("pins.json");
        let (file, broken, missing) = match read_strict::<PinFile>(&path) {
            Ok(Some(f)) => (f, false, false),
            Ok(None) => {
                let _ = std::fs::remove_file(persist::backup_path(&path));
                (PinFile::default(), false, true)
            }
            Err(e) => {
                crate::diag::step(&format!("the PINs could not be read, profiles stay locked: {e}"));
                (PinFile::default(), true, false)
            }
        };
        let pause = wait_after(file.fails);
        (Pins { path, file, broken, until: (pause > 0).then(|| now + Duration::from_secs(pause)) }, missing)
    }

    fn save(&self) -> Result<(), String> {
        if self.broken {
            return Err("family:broken".into());
        }
        persist::write_json_atomic(&self.path, &self.file).map_err(|e| e.to_string())
    }

    pub fn get(&self, id: &str) -> Option<&Pin> {
        self.file.pins.get(id)
    }
    pub fn ids(&self) -> impl Iterator<Item = &String> {
        self.file.pins.keys()
    }
    /// Seconds until the next try.
    pub fn wait(&self, now: Instant) -> u64 {
        self.until.map_or(0, |t| t.saturating_duration_since(now).as_millis().div_ceil(1000) as u64)
    }

    /// Whose PIN of these it is. The try is written down before it is looked at: ending the program does not take it back.
    /// `grown`: the profiles that are no child's.
    pub fn check(&mut self, of: &[String], grown: &[String], pin: &str, now: Instant) -> Result<String, No> {
        if self.broken {
            return Err(No::Broken);
        }
        let wait = self.wait(now);
        if wait > 0 {
            return Err(No::Wait(wait));
        }
        self.file.fails = self.file.fails.saturating_add(1);
        self.file.wrong = self.file.wrong.saturating_add(1);
        let _ = self.save();
        let hit = valid(pin).then(|| of.iter().find(|id| self.file.pins.get(*id).is_some_and(|p| p.fits(pin)))).flatten().cloned();
        match hit {
            Some(id) => {
                self.file.wrong = if grown.contains(&id) { 0 } else { self.file.wrong - 1 };
                // one more wrong try is a pause again
                self.file.fails = if self.file.wrong < FORGIVEN { 0 } else { FREE_TRIES - 1 };
                self.until = None;
                let _ = self.save();
                Ok(id)
            }
            None => {
                let pause = wait_after(self.file.fails);
                self.until = (pause > 0).then(|| now + Duration::from_secs(pause));
                Err(No::Wrong(pause))
            }
        }
    }

    pub fn set(&mut self, id: &str, pin: Option<&str>) -> Result<(), String> {
        let before = self.file.pins.clone();
        match pin {
            None => drop(self.file.pins.remove(id)),
            Some(p) if valid(p) => {
                let mut new = Pin::new(p).ok_or("no random numbers")?;
                if let Some(old) = before.get(id) {
                    (new.enter, new.hidden) = (old.enter, old.hidden);
                }
                self.file.pins.insert(id.to_string(), new);
            }
            Some(_) => return Err("family:digits".into()),
        }
        self.save().inspect_err(|_| self.file.pins = before)
    }

    pub fn set_asks(&mut self, id: &str, enter: bool, hidden: bool) -> Result<(), String> {
        let before = self.file.pins.clone();
        let p = self.file.pins.get_mut(id).ok_or("no PIN")?;
        (p.enter, p.hidden) = (enter, hidden);
        self.save().inspect_err(|_| self.file.pins = before)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-test-pins-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn me() -> Vec<String> {
        vec!["default".into()]
    }

    #[test]
    fn only_a_salted_hash_is_on_the_disk() {
        let d = tmp("hash");
        let now = Instant::now();
        let (mut p, missing) = Pins::open(&d, now);
        assert!(missing);
        for bad in ["", "123", "1234567", "12a4", "١٢٣٤"] {
            assert!(p.set("default", Some(bad)).is_err(), "{bad}");
        }
        p.set("default", Some("482913")).unwrap();
        p.set("b", Some("482913")).unwrap();
        let text = std::fs::read_to_string(d.join("pins.json")).unwrap();
        assert!(!text.contains("482913"));
        assert_ne!(p.get("default").unwrap().hash, p.get("b").unwrap().hash, "the same digits, another salt");
        assert_eq!(p.check(&me(), &me(), "482913", now), Ok("default".into()));
        assert_eq!(p.check(&me(), &me(), "482914", now), Err(No::Wrong(0)));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_pause_grows_and_a_restart_does_not_shorten_it() {
        let d = tmp("pause");
        let mut now = Instant::now();
        let (mut p, _) = Pins::open(&d, now);
        p.set("default", Some("1234")).unwrap();
        for _ in 0..4 {
            assert_eq!(p.check(&me(), &me(), "0000", now), Err(No::Wrong(0)));
        }
        assert_eq!(p.check(&me(), &me(), "0000", now), Err(No::Wrong(30)));
        assert_eq!(p.check(&me(), &me(), "1234", now), Err(No::Wait(30)), "the right one has to wait too");
        now += Duration::from_secs(29);
        let (mut p, _) = Pins::open(&d, now);
        assert_eq!(p.check(&me(), &me(), "1234", now), Err(No::Wait(30)), "a restart starts the pause again");
        let mut waits = Vec::new();
        for _ in 0..7 {
            now += Duration::from_secs(MAX_WAIT);
            let Err(No::Wrong(w)) = p.check(&me(), &me(), "0000", now) else { panic!() };
            waits.push(w);
        }
        assert_eq!(waits, [60, 120, 240, 480, 900, 900, 900]);
        now += Duration::from_secs(900);
        assert!(p.check(&me(), &me(), "1234", now).is_ok());
        assert_eq!(p.check(&me(), &me(), "0000", now), Err(No::Wrong(0)), "the right PIN forgets the wrong ones");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_damaged_file_keeps_the_lock_and_a_removed_one_opens_it() {
        let d = tmp("damaged");
        let now = Instant::now();
        let (mut p, _) = Pins::open(&d, now);
        p.set("default", Some("1234")).unwrap();
        std::fs::write(d.join("pins.json"), "{ half").unwrap();
        for _ in 0..2 {
            let (mut p, missing) = Pins::open(&d, now);
            assert!(p.broken && !missing);
            assert_eq!(p.check(&me(), &me(), "1234", now), Err(No::Broken));
            assert!(p.set("default", Some("9999")).is_err());
        }
        std::fs::remove_file(d.join("pins.json")).unwrap();
        let (p, missing) = Pins::open(&d, now);
        assert!(missing && !p.broken && p.ids().next().is_none());
        // the previous version is used for a damaged file, never for a removed one
        let (mut p, _) = Pins::open(&d, now);
        p.set("default", Some("1234")).unwrap();
        p.set("b", Some("1234")).unwrap();
        assert!(d.join("pins.json.bak").exists());
        std::fs::write(d.join("pins.json"), "").unwrap();
        assert!(!Pins::open(&d, now).0.broken);
        std::fs::remove_file(d.join("pins.json")).unwrap();
        assert!(Pins::open(&d, now).0.ids().next().is_none() && !d.join("pins.json.bak").exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
