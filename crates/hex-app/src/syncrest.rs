//! What `sync` carries besides the library file: settings, Home, the wishlist, and the pictures the user gave to games.
//! What travels and what stays is listed in docs/SYNC.md.

use crate::backup::Data;
use crate::syncfolder::{self, within, SharedPicture};
use crate::synckey::{Key, Kind};
use hex_core::Settings;
use hex_shop::share::Shared;
use hex_store::libsync::Doc;
use hex_store::syncmore::{self, More, Pictures, NOT_WANTED, SHOP, WISHES};
use hex_store::{check_picture, Store};
use std::collections::BTreeSet;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// Settings and wishlist as they are now. The wishlist is left out when its file could not be read.
pub struct Rest {
    settings: Settings,
    shop: Option<Shared>,
    pub more: More,
}

pub fn read(d: &Data, st: &Store) -> Rest {
    let mut more = More::default();
    let settings = st.settings();
    syncmore::settings_out(&settings, &mut more);
    if st.settings_doubtful() {
        more.doubtful.extend([syncmore::SETTINGS, syncmore::PINS, syncmore::ROWS].map(String::from));
    }
    let shop = d.shop.shared().map(|(s, unchosen)| {
        for (space, vals) in [(WISHES, &s.wishes), (NOT_WANTED, &s.ignored), (SHOP, &s.settings)] {
            more.spaces.insert(space.into(), vals.clone());
        }
        more.defaults.insert(SHOP.into(), unchosen);
        if d.shop.is_doubtful() {
            more.doubtful.extend([WISHES, NOT_WANTED, SHOP].map(String::from));
        }
        s
    });
    Rest { settings, shop, more }
}

/// What a run changed besides the library.
#[derive(Debug, Default)]
pub struct Changed {
    pub settings: Option<(Settings, Settings)>,
    pub shop: bool,
    pub region: bool,
}

impl Rest {
    fn wanted_shop(&self, want: &More) -> Option<Shared> {
        let seen = self.shop.as_ref()?;
        let of = |space: &str| want.spaces.get(space).cloned().unwrap_or_default();
        // a setting nobody has chosen yet stays as it is
        let settings = seen.settings.iter().map(|(k, v)| (k.clone(), of(SHOP).remove(k).unwrap_or_else(|| v.clone()))).collect();
        Some(Shared { wishes: of(WISHES), ignored: of(NOT_WANTED), settings })
    }

    pub fn would_change(&self, want: &More) -> bool {
        syncmore::settings_in(&self.settings, want) != self.settings || self.wanted_shop(want) != self.shop
    }

    /// What changed, and what is there now. `Ok(None)`: the wishlist changed since [`read`]; read and merge again.
    pub fn apply(&self, d: &Data, st: &mut Store, want: &More) -> Result<Option<(Changed, More)>, String> {
        let mut now = self.shop.clone();
        let mut out = Changed::default();
        if let (Some(seen), Some(want)) = (&self.shop, self.wanted_shop(want)) {
            if *seen != want {
                now = d.shop.take_shared(seen, &want)?;
                if now.is_none() {
                    return Ok(None);
                }
                out.shop = true;
                out.region = seen.settings.get("region") != want.settings.get("region");
            }
        }
        let new = syncmore::settings_in(&self.settings, want);
        if new != self.settings {
            let new = st.set_settings(new).map_err(|e| e.to_string())?;
            out.settings = Some((self.settings.clone(), new));
        }
        let mut after = More::default();
        syncmore::settings_out(&st.settings(), &mut after);
        if let Some(s) = now {
            after.spaces.extend([(WISHES.to_string(), s.wishes), (NOT_WANTED.to_string(), s.ignored), (SHOP.to_string(), s.settings)]);
        }
        Ok(Some((out, after)))
    }
}

/// Changes when something here would travel.
pub fn mark(d: &Data) -> u64 {
    d.store.lock().map_or(0, |st| mark_of(d, &st))
}

pub fn mark_of(d: &Data, st: &Store) -> u64 {
    let more = read(d, st).more;
    let mut h = std::hash::DefaultHasher::new();
    serde_json::to_string(&(&more.spaces, &more.lists)).unwrap_or_default().hash(&mut h);
    h.finish()
}

// ---- pictures

/// Per run, so that a slow folder or a first run with hundreds of pictures does not hold up the rest.
const PER_RUN: usize = 60;
const BUDGET: Duration = Duration::from_secs(45);
const WAIT: u64 = 10;
const MAX_PICTURE: u64 = 40 << 20;
/// A picture no computer names any more is kept this long.
const KEEP: Duration = Duration::from_secs(30 * 86_400);

/// What the folder has, and what was brought here from it.
#[derive(Default)]
pub struct Brought {
    pub list: Vec<SharedPicture>,
    new: Pictures,
    /// Left for the next run. One that is not in the folder yet does not count: its arrival starts a run.
    pub left: usize,
}

/// The name of a picture in the folder.
fn shared_name(key: Option<&Key>, sha: &str, kind: &str) -> String {
    let real = format!("{sha}.{kind}");
    key.map_or_else(|| real.clone(), |k| k.file_name(Kind::Picture, &real))
}

/// Copies the pictures the other computers name into `useart/`. Without the lock on the store while the folder is read.
pub fn bring(d: &Data, folder: &Path, docs: &[&Doc], list: Vec<SharedPicture>, key: Option<&Key>, clouds: &dyn hex_platform::CloudFolders) -> Brought {
    let mut out = Brought { list, ..Default::default() };
    let named = syncmore::pictures_named(docs);
    if named.is_empty() || !folder.is_dir() {
        return out;
    }
    let have = d.store.lock().ok().and_then(|mut s| s.picture_files().ok()).unwrap_or_default();
    let start = Instant::now();
    for (sha, kind) in named.into_iter().filter(|(h, _)| !have.contains_key(h)) {
        let name = shared_name(key, &sha, &kind);
        let there = out.list.iter().filter(|p| p.name.eq_ignore_ascii_case(&name));
        let Some(p) = there.clone().find(|p| !p.away) else {
            there.for_each(|p| clouds.request(&p.path));
            continue;
        };
        if out.new.len() >= PER_RUN || start.elapsed() > BUDGET {
            out.left += 1;
            continue;
        }
        let path = p.path.clone();
        let read = move || std::fs::metadata(&path).ok().filter(|m| m.len() <= MAX_PICTURE).and_then(|_| std::fs::read(&path).ok());
        let open = |b: Vec<u8>| match key {
            Some(k) => k.open(Kind::Picture, &name, &b).map(|x| x.1),
            None => Some(b),
        };
        let bytes = within(WAIT, read).flatten().and_then(open).filter(|b| hex_store::sealed_sha(b) == sha); // else half copied: later
        let size = bytes.as_ref().and_then(|b| check_picture(b, kind == "png"));
        let kept = bytes.zip(size).and_then(|(b, wh)| Some((d.store.lock().ok()?.keep_picture(&b, kind == "png").ok()?, wh)));
        if let Some((file, (w, h))) = kept {
            out.new.insert(sha, (file, w, h));
        }
    }
    out
}

/// The pictures of this computer and those just brought.
pub fn known(st: &mut Store, b: &Brought) -> Pictures {
    let mut p = st.picture_files().unwrap_or_default();
    for (sha, v) in b.new.iter().filter(|(_, v)| st.has_user_picture(&v.0)) {
        p.entry(sha.clone()).or_insert_with(|| v.clone());
    }
    p
}

/// Puts this computer's pictures into the folder. Returns how many are left for the next run.
pub fn send(folder: &Path, own: &Path, doc: &Doc, pics: &Pictures, list: &[SharedPicture], key: Option<&Key>) -> usize {
    let there: BTreeSet<String> = list.iter().map(|p| p.name.to_lowercase()).collect();
    let named = syncmore::pictures_named(&[doc]);
    let todo: Vec<(String, String, PathBuf)> = named
        .iter()
        .filter_map(|(sha, kind)| Some((shared_name(key, sha, kind), format!("{sha}.{kind}"), own.join(&pics.get(sha)?.0))))
        .filter(|(name, ..)| !there.contains(name))
        .collect();
    if todo.is_empty() {
        return 0;
    }
    let (total, folder, start) = (todo.len(), folder.to_path_buf(), Instant::now());
    let dir = within(WAIT, move || syncfolder::pictures_dir(&folder).ok()).flatten();
    let Some(dir) = dir else { return total };
    let mut done = 0;
    for (name, real, from) in todo.into_iter().take(PER_RUN) {
        let (to, key) = (dir.join(&name), key.cloned());
        let copy = move || {
            let b = std::fs::read(&from).ok()?;
            // the file here is not what it was: another picture must not go by its name
            (hex_store::sealed_sha(&b) == real.split('.').next()?).then_some(())?;
            let b = match &key {
                Some(k) => k.seal(Kind::Picture, &real, &b)?,
                None => b,
            };
            hex_store::sealed::write_atomic(&to, &b).ok()
        };
        match within(WAIT, copy) {
            Some(r) => done += r.is_some() as usize,
            None => break,
        }
        if start.elapsed() > BUDGET {
            break;
        }
    }
    total - done
}

/// Removes pictures that no computer names and that are a month old. Only when every file in the folder could be read: one that could
/// not may name them.
pub fn tidy(docs: &[&Doc], list: &[SharedPicture], key: Option<&Key>) {
    let named: BTreeSet<String> = syncmore::pictures_in_use(docs).iter().flat_map(|h| ["jpg", "png"].map(|x| shared_name(key, &h.to_lowercase(), x))).collect();
    for p in list.iter().filter(|p| !p.away && !named.contains(&p.name.to_lowercase())) {
        let path = p.path.clone();
        let _ = within(WAIT, move || {
            let old = std::fs::metadata(&path).ok()?.modified().ok()?;
            (SystemTime::now().duration_since(old).ok()? > KEEP).then(|| std::fs::remove_file(&path).ok())
        });
    }
}
