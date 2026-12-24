//! The name and the pictures a user gave a game, kept beside what the launchers report.
//!
//! An edit belongs to the tile and is written on its copies: it stays when another copy starts, when one leaves, and it follows a
//! copy that is shown on its own. In a joined tile the game the join was started from decides, and a field it leaves alone comes
//! from the other games; those keep edits of their own, so undoing the join brings them back.
//!
//! Grouping, lookups and art passes keep working with the launchers' titles; an edit is laid over a tile only where it is shown
//! ([`Store::library`], [`Store::shown_titles`]). Pictures are copied into `useart/`; the records hold file names, so a backup can
//! be restored on another PC. Nothing here writes to a launcher's files.

use super::{custom_title, make_tile, now_unix, Store};
use crate::images::{dir_name, Limited};
use crate::StoreError;
use hex_core::{Game, HeroArt, Source};
use image::{imageops::FilterType, DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

/// The largest picture file read.
pub const MAX_FILE: u64 = 40 * 1024 * 1024;
/// The most `useart/` may hold.
const MAX_TOTAL: u64 = 1024 * 1024 * 1024;
const MIN_SIDE: u32 = 16;
pub const KIND_USER: &str = "user";

/// What of a game can be edited.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EditField {
    Title,
    Cover,
    Hero,
    Logo,
    Icon,
}

impl EditField {
    pub const ALL: [EditField; 5] = [EditField::Title, EditField::Cover, EditField::Hero, EditField::Logo, EditField::Icon];

    pub fn as_str(self) -> &'static str {
        match self {
            EditField::Title => "title",
            EditField::Cover => "cover",
            EditField::Hero => "hero",
            EditField::Logo => "logo",
            EditField::Icon => "icon",
        }
    }

    fn max_size(self) -> (u32, u32) {
        match self {
            EditField::Title => (0, 0),
            EditField::Cover => (1200, 1800),
            EditField::Hero => (3840, 2160),
            EditField::Logo => (1600, 900),
            EditField::Icon => (256, 256),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Picture {
    /// A name inside `useart/`.
    file: String,
    #[serde(default)]
    width: u32,
    #[serde(default)]
    height: u32,
    /// SHA-256 of the file: its name for other PCs (see `syncmore`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sha: Option<String>,
}

pub fn sha_of(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Is this a picture as Hex writes them itself: a JPEG or PNG that can be decoded and has no more pixels than any use of it needs?
/// For files another PC put into the shared folder. Returns its size.
pub fn check_picture(bytes: &[u8], png: bool) -> Option<(u32, u32)> {
    let want = if png { ImageFormat::Png } else { ImageFormat::Jpeg };
    if bytes.len() as u64 > MAX_FILE || image::guess_format(bytes).ok()? != want {
        return None;
    }
    let img = decode(bytes).ok()?;
    // backgrounds taken over from older versions were kept as they are
    (img.width() >= MIN_SIDE && img.height() >= MIN_SIDE && img.width() <= 7680 && img.height() <= 7680).then(|| (img.width(), img.height()))
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct UserEdit {
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cover: Option<Picture>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hero: Option<Picture>,
    #[serde(skip_serializing_if = "Option::is_none")]
    logo: Option<Picture>,
    #[serde(skip_serializing_if = "Option::is_none")]
    icon: Option<Picture>,
    /// Copies with the same number carry the same edit; among the copies of one title the highest is shown.
    n: u64,
}

pub(super) type UserEdits = BTreeMap<String, UserEdit>;

impl UserEdit {
    fn slot(&mut self, f: EditField) -> Option<&mut Option<Picture>> {
        match f {
            EditField::Title => None,
            EditField::Cover => Some(&mut self.cover),
            EditField::Hero => Some(&mut self.hero),
            EditField::Logo => Some(&mut self.logo),
            EditField::Icon => Some(&mut self.icon),
        }
    }

    fn pictures(&self) -> impl Iterator<Item = &Picture> {
        [&self.cover, &self.hero, &self.logo, &self.icon].into_iter().flatten()
    }

    fn is_blank(&self) -> bool {
        self.title.is_none() && self.pictures().next().is_none()
    }

    fn clear(&mut self, f: EditField) {
        match self.slot(f) {
            Some(s) => *s = None,
            None => self.title = None,
        }
    }

    fn fill_from(&mut self, o: &UserEdit) {
        self.title = self.title.take().or_else(|| o.title.clone());
        self.cover = self.cover.take().or_else(|| o.cover.clone());
        self.hero = self.hero.take().or_else(|| o.hero.clone());
        self.logo = self.logo.take().or_else(|| o.logo.clone());
        self.icon = self.icon.take().or_else(|| o.icon.clone());
    }
}

/// Only a bare file name: a record can never point outside `useart/`.
fn is_bare(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// A damaged entry costs only itself.
pub(super) fn lenient<'de, D: Deserializer<'de>>(d: D) -> Result<UserEdits, D::Error> {
    let raw = serde_json::Value::deserialize(d)?;
    let serde_json::Value::Object(m) = raw else { return Ok(UserEdits::new()) };
    Ok(m.into_iter()
        .filter_map(|(k, v)| Some((k, serde_json::from_value::<UserEdit>(v).ok()?)))
        .filter(|(_, e)| !e.is_blank() && e.pictures().all(|p| is_bare(&p.file)))
        .collect())
}

/// A checked picture, decoded, scaled down and encoded again: nothing of the picked file but its pixels is kept.
#[derive(Debug)]
pub struct Prepared {
    bytes: Vec<u8>,
    ext: &'static str,
    width: u32,
    height: u32,
}

/// Reads a picture file the user picked. Errors are codes the UI words: `network`, `too-big`, `not-image`, `too-small`, `io`.
pub fn read_picture(path: &Path) -> Result<Vec<u8>, StoreError> {
    if crate::is_unc(path) {
        return Err(code("network"));
    }
    // before opening: Windows refuses to open a folder, the others do it, and a pipe would never answer
    if !std::fs::metadata(path).map_err(|_| code("io"))?.is_file() {
        return Err(code("not-image"));
    }
    let f = std::fs::File::open(path).map_err(|_| code("io"))?;
    let mut b = Vec::new();
    f.take(MAX_FILE + 1).read_to_end(&mut b).map_err(|_| code("io"))?;
    if b.len() as u64 > MAX_FILE {
        return Err(code("too-big"));
    }
    Ok(b)
}

fn code(c: &str) -> StoreError {
    StoreError::Other(c.into())
}

/// The largest PNG inside a macOS `.icns`. Entries of older formats are passed over.
fn png_of_icns(b: &[u8]) -> Option<&[u8]> {
    let mut rest = b.strip_prefix(b"icns")?.get(4..)?;
    let mut best: Option<&[u8]> = None;
    while let Some(len) = rest.get(4..8) {
        let len = u32::from_be_bytes(len.try_into().ok()?) as usize;
        let data = rest.get(8..len)?;
        if data.starts_with(b"\x89PNG") && best.is_none_or(|x| data.len() > x.len()) {
            best = Some(data);
        }
        rest = &rest[len..];
    }
    best
}

/// PNG, JPEG, and the icon files of Windows and macOS: whichever system they were made on.
fn decode(bytes: &[u8]) -> Result<DynamicImage, StoreError> {
    let bytes = if bytes.starts_with(b"icns") { png_of_icns(bytes).ok_or_else(|| code("not-image"))? } else { bytes };
    let r = ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|_| code("not-image"))?;
    if !matches!(r.format(), Some(ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Ico)) {
        return Err(code("not-image"));
    }
    let bad = |e: image::ImageError| code(if matches!(e, image::ImageError::Limits(_)) { "too-big" } else { "not-image" });
    let mut dec = r.lim().into_decoder().map_err(bad)?;
    let mut limits = crate::images::limits();
    limits.check_dimensions(dec.dimensions().0, dec.dimensions().1).map_err(bad)?;
    limits.reserve(dec.total_bytes()).map_err(bad)?;
    dec.set_limits(limits).map_err(bad)?;
    let turn = dec.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(dec).map_err(bad)?;
    img.apply_orientation(turn);
    Ok(img)
}

/// Checks and shrinks a picture for one use. Slow for a big one: call it without the store lock.
pub fn prepare_picture(field: EditField, bytes: &[u8]) -> Result<Prepared, StoreError> {
    let (mw, mh) = field.max_size();
    if mw == 0 {
        return Err(code("not-image"));
    }
    if bytes.len() as u64 > MAX_FILE {
        return Err(code("too-big"));
    }
    encode(field, decode(bytes)?, (mw, mh))
}

/// A square out of the upper part of a portrait cover, where the art is.
pub fn prepare_icon_from_cover(bytes: &[u8]) -> Result<Prepared, StoreError> {
    let img = decode(bytes)?;
    let side = img.width().min(img.height());
    let img = img.crop_imm((img.width() - side) / 2, (img.height() - side) * 3 / 10, side, side);
    encode(EditField::Icon, img, EditField::Icon.max_size())
}

fn encode(field: EditField, mut img: DynamicImage, (mw, mh): (u32, u32)) -> Result<Prepared, StoreError> {
    if img.width() < MIN_SIDE || img.height() < MIN_SIDE {
        return Err(code("too-small"));
    }
    if img.width() > mw || img.height() > mh {
        img = img.resize(mw, mh, FilterType::CatmullRom);
    }
    let (width, height) = (img.width(), img.height());
    let mut out = Vec::new();
    let png = matches!(field, EditField::Logo | EditField::Icon);
    if png {
        DynamicImage::ImageRgba8(img.into_rgba8()).write_to(Cursor::new(&mut out), ImageFormat::Png)
    } else {
        // a cover or background is opaque: see-through parts become the dark of the page
        let rgb = if img.color().has_alpha() {
            let src = img.into_rgba8();
            image::RgbImage::from_fn(width, height, |x, y| {
                let [r, g, b, a] = src.get_pixel(x, y).0;
                image::Rgb([r, g, b].map(|c| ((u32::from(c) * u32::from(a) + 16 * (255 - u32::from(a))) / 255) as u8))
            })
        } else {
            img.into_rgb8()
        };
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92).encode_image(&rgb)
    }
    .map_err(|_| code("io"))?;
    Ok(Prepared { bytes: out, ext: if png { "png" } else { "jpg" }, width, height })
}

impl Store {
    fn user_art(&self) -> PathBuf {
        self.paths.user_art()
    }

    /// The copies of the tile `id` is in as sets that share an edit, the deciding one first.
    fn edit_sets(&self, ids: &[String]) -> Vec<Vec<String>> {
        let mut sets = self.lib.copy_rules.sides_of(ids);
        let rest: Vec<String> = ids.iter().filter(|i| !sets.iter().any(|s| s.contains(i))).cloned().collect();
        if !rest.is_empty() {
            sets.push(rest);
        }
        sets
    }

    fn top_edit(&self, set: &[String]) -> Option<&UserEdit> {
        set.iter().filter_map(|i| self.lib.user_edits.get(i)).max_by_key(|e| e.n)
    }

    fn edit_of(&self, ids: &[String]) -> UserEdit {
        let mut out = UserEdit::default();
        for s in self.edit_sets(ids) {
            if let Some(e) = self.top_edit(&s) {
                out.fill_from(e);
            }
        }
        out
    }

    fn put_edit(&mut self, ids: impl IntoIterator<Item = String>, mut e: UserEdit) {
        e.n = self.lib.user_edits.values().map(|e| e.n).max().unwrap_or(0) + 1;
        for i in ids {
            if e.is_blank() {
                self.lib.user_edits.remove(&i);
            } else {
                self.lib.user_edits.insert(i, e.clone());
            }
        }
    }

    /// Changes the edit of one set, on absent copies that carry the same one too: they must not bring the old one back.
    fn change_set(&mut self, set: &[String], f: impl FnOnce(&mut UserEdit)) {
        let mut e = self.top_edit(set).cloned().unwrap_or_default();
        let mut ids: BTreeSet<String> = set.iter().cloned().collect();
        ids.extend(self.lib.user_edits.iter().filter(|(_, o)| o.n == e.n).map(|(i, _)| i.clone()));
        f(&mut e);
        self.put_edit(ids, e);
    }

    fn tile_ids(&self, id: &str) -> Result<Vec<String>, StoreError> {
        let ids = self.group_ids(id)?;
        Ok(if ids.iter().any(|i| i == id) { ids } else { vec![id.to_string()] })
    }

    /// Runs a change and saves it; a failed save leaves everything as it was.
    fn edit_and_save(&mut self, f: impl FnOnce(&mut Self)) -> Result<(), StoreError> {
        let before = self.lib.user_edits.clone();
        f(self);
        if let Err(e) = self.save_library() {
            self.lib.user_edits = before;
            return Err(e);
        }
        self.note_unused(&before);
        Ok(())
    }

    /// A picture no edit names any more is not deleted here: an automatic backup may only name it, and the store knows no backups.
    pub(super) fn note_unused(&self, before: &UserEdits) {
        let names = |e: &UserEdits| e.values().flat_map(UserEdit::pictures).map(|p| p.file.clone()).collect::<BTreeSet<_>>();
        if !names(before).is_subset(&names(&self.lib.user_edits)) {
            self.unused_art.store(true, Ordering::SeqCst);
            self.bell.ring();
        }
    }

    /// Pictures went out of use since the last call: time for [`Store::sweep_user_art`].
    pub fn take_unused_art(&self) -> bool {
        self.unused_art.swap(false, Ordering::SeqCst)
    }

    /// Shows the game `id` is in under another name; `None`, an empty name or the launcher's own one brings the original back.
    pub fn set_user_title(&mut self, id: &str, title: Option<&str>) -> Result<(), StoreError> {
        let ids = self.tile_ids(id)?;
        let title = title.filter(|t| !t.trim().is_empty()).map(custom_title).transpose()?;
        let own = self.title_of(&ids[0]);
        let Some(title) = title.filter(|t| Some(t) != own.as_ref()) else { return self.reset_user_edit(id, Some(EditField::Title)) };
        let sets = self.edit_sets(&ids);
        self.edit_and_save(|s| s.change_set(&sets[0], |e| e.title = Some(title)))
    }

    /// Shows this picture for the game `id` is in.
    pub fn set_user_picture(&mut self, id: &str, field: EditField, pic: &Prepared) -> Result<(), StoreError> {
        let ids = self.tile_ids(id)?;
        let p = self.write_picture(id, field, &pic.bytes, pic.ext, (pic.width, pic.height))?;
        self.use_picture(&ids, field, p)
    }

    fn use_picture(&mut self, ids: &[String], field: EditField, p: Picture) -> Result<(), StoreError> {
        let (file, sets) = (self.user_art().join(&p.file), self.edit_sets(ids));
        let r = self.edit_and_save(|s| {
            s.change_set(&sets[0], |e| {
                if let Some(slot) = e.slot(field) {
                    *slot = Some(p);
                }
            });
        });
        if r.is_err() {
            let _ = std::fs::remove_file(file);
        }
        r
    }

    fn write_picture(&self, id: &str, field: EditField, bytes: &[u8], ext: &str, (width, height): (u32, u32)) -> Result<Picture, StoreError> {
        let dir = self.user_art();
        std::fs::create_dir_all(&dir)?;
        let used: u64 = std::fs::read_dir(&dir)?.flatten().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum();
        if used + bytes.len() as u64 > MAX_TOTAL {
            return Err(code("full"));
        }
        let stem: String = dir_name(id).chars().take(60).collect();
        // a new name every time: the page caches pictures by address
        let mut n = now_unix();
        let file = loop {
            let f = format!("{stem}-{}-{n:x}.{ext}", field.as_str());
            if !dir.join(&f).exists() {
                break f;
            }
            n += 1;
        };
        let dest = dir.join(&file);
        if let Err(e) = std::fs::write(&dest, bytes) {
            let _ = std::fs::remove_file(&dest);
            return Err(e.into());
        }
        Ok(Picture { file, width, height, sha: Some(sha_of(bytes)) })
    }

    /// The pictures of the edits by checksum, for sync. Older records have none: it is made up for them.
    pub fn picture_files(&mut self) -> Result<crate::syncmore::Pictures, StoreError> {
        let dir = self.user_art();
        let mut known: HashMap<String, Option<String>> = HashMap::new();
        let mut new = false;
        for e in self.lib.user_edits.values_mut() {
            for p in [&mut e.cover, &mut e.hero, &mut e.logo, &mut e.icon].into_iter().flatten().filter(|p| p.sha.is_none()) {
                p.sha = known.entry(p.file.clone()).or_insert_with(|| std::fs::read(dir.join(&p.file)).ok().map(|b| sha_of(&b))).clone();
                new |= p.sha.is_some();
            }
        }
        if new {
            self.save_library()?;
        }
        let all = self.lib.user_edits.values().flat_map(UserEdit::pictures);
        Ok(all.filter(|p| dir.join(&p.file).is_file()).filter_map(|p| Some((p.sha.clone()?, (p.file.clone(), p.width, p.height)))).collect())
    }

    /// Keeps a picture that came from another PC, checked by [`check_picture`]. No edit names it yet.
    pub fn keep_picture(&self, bytes: &[u8], png: bool) -> Result<String, StoreError> {
        let dir = self.user_art();
        std::fs::create_dir_all(&dir)?;
        let file = format!("{}.{}", sha_of(bytes), if png { "png" } else { "jpg" });
        if !dir.join(&file).is_file() {
            let used: u64 = std::fs::read_dir(&dir)?.flatten().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum();
            if used + bytes.len() as u64 > MAX_TOTAL {
                return Err(code("full"));
            }
            crate::sealed::write_atomic(&dir.join(&file), bytes)?;
        }
        Ok(file)
    }

    /// Brings back what the launchers say: one field, or all of them (`None`). In a joined tile this clears every game of it, else
    /// the edit of another one would show up instead of the original.
    pub fn reset_user_edit(&mut self, id: &str, field: Option<EditField>) -> Result<(), StoreError> {
        let ids = self.tile_ids(id)?;
        let sets: Vec<Vec<String>> = self.edit_sets(&ids).into_iter().filter(|s| self.top_edit(s).is_some()).collect();
        if sets.is_empty() {
            return Ok(());
        }
        self.edit_and_save(|s| {
            for set in &sets {
                s.change_set(set, |e| match field {
                    Some(f) => e.clear(f),
                    None => EditField::ALL.into_iter().for_each(|f| e.clear(f)),
                });
            }
        })
    }

    /// Takes over a background picture chosen before backgrounds were part of the edits. The file is copied as it is.
    pub fn adopt_background(&mut self, id: &str, file: &Path) -> Result<(), StoreError> {
        let ids = self.tile_ids(id).unwrap_or_else(|_| vec![id.to_string()]);
        if self.edit_of(&ids).hero.is_some() {
            return Ok(());
        }
        let bytes = read_picture(file)?;
        let r = ImageReader::new(Cursor::new(&bytes)).with_guessed_format()?;
        let ext = match r.format() {
            Some(ImageFormat::Png) => "png",
            Some(ImageFormat::Jpeg) => "jpg",
            _ => return Err(code("not-image")),
        };
        let size = r.into_dimensions().map_err(|_| code("not-image"))?;
        let p = self.write_picture(id, EditField::Hero, &bytes, ext, size)?;
        self.use_picture(&ids, EditField::Hero, p)
    }

    /// The edits for a backup, as JSON by copy id, and the picture files they name.
    pub fn export_edits(&self) -> Result<(serde_json::Value, BTreeMap<String, PathBuf>), StoreError> {
        let dir = self.user_art();
        let files = self.lib.user_edits.values().flat_map(UserEdit::pictures).map(|p| (p.file.clone(), dir.join(&p.file))).collect();
        Ok((serde_json::to_value(&self.lib.user_edits)?, files))
    }

    /// Is this one of the user's pictures here?
    pub fn has_user_picture(&self, file: &str) -> bool {
        is_bare(file) && self.user_art().join(file).is_file()
    }

    /// Puts edits of a backup back. Adding keeps every field that is set here; replacing leaves a field alone only when its picture
    /// is neither in `useart/` nor in the backup (`data`, by file name). Files no edit names any more stay, because an automatic
    /// backup only names them: see [`Store::sweep_user_art`].
    pub fn restore_edits(&mut self, edits: &serde_json::Value, replace: bool, data: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<(), StoreError> {
        let old = self.lib.user_edits.clone();
        let mut here: HashMap<String, Option<Picture>> = HashMap::new();
        let mut new = UserEdits::new();
        for (id, mut e) in lenient(edits)?.into_iter().filter(|(id, _)| crate::libdata::good_id(id)) {
            e.title = e.title.and_then(|t| custom_title(&t).ok());
            for f in EditField::ALL {
                let Some(slot) = e.slot(f) else { continue };
                let Some(p) = slot.take() else { continue };
                // several copies name one file: it is written once
                *slot = here
                    .entry(p.file.clone())
                    .or_insert_with(|| {
                        if self.has_user_picture(&p.file) {
                            return Some(Picture { sha: None, ..p }); // what the file says about it may be wrong
                        }
                        let pic = prepare_picture(f, &data(&p.file)?).ok()?;
                        self.write_picture(&id, f, &pic.bytes, pic.ext, (pic.width, pic.height)).ok()
                    })
                    .clone();
                if replace && slot.is_none() {
                    *slot = old.get(&id).cloned().and_then(|mut o| o.slot(f)?.take());
                }
            }
            if !e.is_blank() {
                new.insert(id, e);
            }
        }
        if !replace {
            // what is here is newer than all of the file; copies that share an edit go on sharing it
            let top = new.values().map(|e| e.n).max().unwrap_or(0);
            let mut sets: BTreeMap<u64, UserEdit> = BTreeMap::new();
            for (id, e) in &old {
                let s = sets.entry(e.n).or_insert_with(|| e.clone());
                if let Some(o) = new.get(id) {
                    s.fill_from(o);
                }
            }
            for (id, e) in &old {
                let mut s = sets[&e.n].clone();
                s.n = e.n.saturating_add(top);
                new.insert(id.clone(), s);
            }
        }
        self.lib.user_edits = new;
        self.rev += 1;
        if let Err(e) = self.save_library() {
            self.lib.user_edits = old;
            return Err(e);
        }
        Ok(())
    }

    /// Removes pictures that neither an edit nor `keep` names: what edits and restores left behind.
    pub fn sweep_user_art(&self, keep: &BTreeSet<String>) {
        let used: BTreeSet<&String> = self.lib.user_edits.values().flat_map(UserEdit::pictures).map(|p| &p.file).collect();
        for f in std::fs::read_dir(self.user_art()).into_iter().flatten().flatten() {
            let name = f.file_name().to_string_lossy().into_owned();
            if is_bare(&name) && !used.contains(&name) && !keep.contains(&name) {
                let _ = std::fs::remove_file(f.path());
            }
        }
    }

    /// The tile as it is shown: [`make_tile`] with the user's name and pictures over it.
    pub(super) fn shown_tile(&self, members: &[Game]) -> Game {
        let mut g = make_tile(members);
        if self.lib.user_edits.is_empty() {
            return g;
        }
        let ids: Vec<String> = members.iter().map(|m| m.id.clone()).collect();
        let e = self.edit_of(&ids);
        let dir = self.user_art();
        // a picture that is gone (deleted by hand, a backup without pictures) gives way to the original
        let find = |p: &Option<Picture>| p.as_ref().map(|p| (dir.join(&p.file), p.width, p.height)).filter(|(f, _, _)| f.is_file());
        let mut mark = |f: EditField| g.edited.push(f.as_str().to_string());
        if let Some(t) = e.title.filter(|t| *t != g.title) {
            g.original_title = Some(std::mem::replace(&mut g.title, t));
            mark(EditField::Title);
        }
        if let Some((f, _, _)) = find(&e.cover) {
            g.cover = Some(f);
            g.square = None;
            mark(EditField::Cover);
        }
        if let Some((f, width, height)) = find(&e.hero) {
            g.heroes = vec![HeroArt { path: f.clone(), width, height, kind: KIND_USER.into() }];
            g.hero = Some(f);
            mark(EditField::Hero);
        }
        if let Some((f, _, _)) = find(&e.logo) {
            g.logo = Some(f);
            mark(EditField::Logo);
        }
        if let Some((f, _, _)) = find(&e.icon) {
            g.icon = Some(f);
            mark(EditField::Icon);
        }
        g
    }

    /// The names the user gave, by the id of every copy they apply to. Copies without one are left out.
    pub fn shown_titles(&self) -> HashMap<String, String> {
        let mut out: HashMap<String, String> = HashMap::new();
        if self.lib.user_edits.values().all(|e| e.title.is_none()) {
            return out;
        }
        out.extend(self.lib.user_edits.iter().filter_map(|(i, e)| Some((i.clone(), e.title.clone()?))));
        for m in self.groups() {
            let ids: Vec<String> = m.iter().map(|g| g.id.clone()).collect();
            let t = self.edit_of(&ids).title;
            for i in ids {
                match &t {
                    Some(t) => drop(out.insert(i, t.clone())),
                    None => drop(out.remove(&i)),
                }
            }
        }
        out
    }

    /// The name the user gave the tile made of these copies.
    pub(super) fn given_title(&self, ids: &[String]) -> Option<String> {
        self.edit_of(ids).title
    }

    /// The name a copy is shown under.
    pub fn shown_title(&self, id: &str) -> Option<String> {
        self.shown_titles().remove(id).or_else(|| self.title_of(id))
    }

    /// The name to look a game up by. For a game added by hand the user's name is the better one: its own is guessed from a file.
    pub(super) fn lookup_title(&self, g: &Game) -> Option<String> {
        (g.source == Source::Custom && self.lib.user_edits.contains_key(&g.id)).then(|| self.edit_of(std::slice::from_ref(&g.id)).title)?
    }

    /// A copy that joins others of the same title takes over their edit, so it stays when the older ones leave.
    pub(super) fn spread_edits(&mut self) {
        if self.lib.user_edits.is_empty() {
            return;
        }
        for m in self.groups() {
            let ids: Vec<String> = m.into_iter().map(|g| g.id).collect();
            for set in self.edit_sets(&ids) {
                let Some(e) = self.top_edit(&set).cloned() else { continue };
                for i in set {
                    self.lib.user_edits.entry(i).or_insert_with(|| e.clone());
                }
            }
        }
    }

    /// Before `id` leaves the copies it shares a title with: both parts keep the look, each as an edit of its own from now on.
    pub(super) fn split_edit(&mut self, id: &str, tile: &[Game]) {
        let ids: Vec<String> = tile.iter().map(|g| g.id.clone()).collect();
        let Some(set) = self.edit_sets(&ids).into_iter().find(|s| s.iter().any(|i| i == id)) else { return };
        if let Some(e) = self.top_edit(&set).cloned() {
            self.change_set(&set, |_| ());
            self.put_edit([id.to_string()], e);
        }
    }

    /// Two games became one because a split was taken back: the first one's edits win, what it lacks comes from the other.
    pub(super) fn merge_edits(&mut self, a: &[Game], b: &[Game]) {
        let ids = |g: &[Game]| g.iter().map(|g| g.id.clone()).collect::<Vec<_>>();
        let (a, b) = (ids(a), ids(b));
        let mut e = self.edit_of(&a);
        e.fill_from(&self.edit_of(&b));
        if !e.is_blank() {
            self.put_edit(a.into_iter().chain(b), e);
        }
    }
}

#[cfg(test)]
#[path = "useredits_tests.rs"]
mod tests;
