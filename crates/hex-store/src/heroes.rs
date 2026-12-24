//! Background (hero) candidates of a game: which files exist in its cache folder, how big they are, and which is best.
//!
//! Files in `covers/<game>/`: `art-hero.*` Steam hero, `art-hero-ai.jpg` AI-enlarged hero, `art-hero-lz.jpg` smoothly enlarged
//! hero, `art-hero-x.*` / `art-hero-p.*` Xbox / PlayStation store art (only for games without a hero), `art-bg.*` Steam store
//! background, `art-shot-N.*` screenshots, `hero.*` Playnite import.
//! Order: wide-enough key art first (widest first), then other key art, screenshots last. The UI picks from the list what needs
//! the least enlargement; `hero` is the first entry.

use crate::store::ArtSet;
use hex_core::HeroArt;
use std::path::{Path, PathBuf};

/// A background is "good" when at least `GOOD_W` wide or `GOOD_H` tall.
pub const GOOD_W: u32 = 2560;
pub const GOOD_H: u32 = 1080;
/// Key art under `GOOD_W` wide and this tall is enlarged by the enhancer.
pub const ENHANCE_H: u32 = 1240;
pub const KIND_HERO: &str = "hero";
pub const KIND_AI: &str = "upscaled";
pub const KIND_LANCZOS: &str = "lanczos";
pub const KIND_BG: &str = "background";
pub const KIND_PLAYNITE: &str = "playnite";
pub const KIND_SHOT: &str = "screenshot";
/// Wide Xbox / PlayStation store art, fetched for games whose launcher has none.
pub const KIND_STORE: &str = "storehero";
pub const STORE_HERO_FILES: [&str; 2] = ["art-hero-x", "art-hero-p"];

pub fn is_good(w: u32, h: u32) -> bool {
    w >= GOOD_W || h >= GOOD_H
}

pub fn needs_enhance(w: u32, h: u32) -> bool {
    w < GOOD_W && h < ENHANCE_H
}

/// Up to here the page shows an original and passes by its enlarged copies, which look smeared (`pickHero` in `ui/js/parts/art.js`).
const MAX_ENLARGED: f64 = 2.5;

/// Whether an original fills every one of these screens (in pixels) well enough, so that nobody would see an enlarged copy.
/// Without a known screen: no.
pub fn fills(list: &[HeroArt], screens: &[(u32, u32)]) -> bool {
    let up = |h: &HeroArt, (w, t): (u32, u32)| (f64::from(w) / f64::from(h.width.max(1))).max(f64::from(t) / f64::from(h.height.max(1)));
    !screens.is_empty() && screens.iter().all(|s| list.iter().any(|h| is_original_key_art(&h.kind) && up(h, *s) <= MAX_ENLARGED))
}

/// Key art that is an original, not a screenshot or something we derived.
pub fn is_original_key_art(kind: &str) -> bool {
    matches!(kind, KIND_HERO | KIND_BG | KIND_PLAYNITE | KIND_STORE)
}

/// Names of the files in `dir`, read once: asking for each of the 33 possible names costs far more than one listing.
fn file_names(dir: &Path) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    rd.flatten().filter(hex_sources::util::entry_is_file).map(|e| e.file_name().to_string_lossy().into_owned()).collect()
}

fn find_file(dir: &Path, names: &[String], stem: &str) -> Option<PathBuf> {
    // as the file system would answer: Windows and macOS ignore the case
    let same = |a: &str, b: &str| a == b || hex_platform::files::ignores_case(hex_platform::Os::current()) && a.eq_ignore_ascii_case(b);
    ["jpg", "jpeg", "png"].iter().map(|e| format!("{stem}.{e}")).find(|f| names.iter().any(|n| same(n, f))).map(|f| dir.join(f))
}

fn entry(path: PathBuf, kind: &str) -> Option<HeroArt> {
    let (w, h) = image::image_dimensions(&path).ok()?;
    // Only Playnite imports are checked: Steam's own key art is trusted.
    if kind == KIND_PLAYNITE && crate::logo::is_logo_file(&path) {
        return None;
    }
    (w >= 16 && h >= 16).then(|| HeroArt { path, width: w, height: h, kind: kind.to_string() })
}

/// Sorts best first (see the module doc).
pub fn rank(list: &mut [HeroArt]) {
    let tier = |h: &HeroArt| -> u8 {
        if h.kind == KIND_SHOT {
            2
        } else if h.width >= GOOD_W || h.height >= GOOD_H {
            0
        } else {
            1
        }
    };
    list.sort_by(|a, b| tier(a).cmp(&tier(b)).then(b.width.cmp(&a.width)).then(b.height.cmp(&a.height)).then(a.path.cmp(&b.path)));
}

/// Everything usable in `dir`, plus `extra` (a picture outside the cache, e.g. from a launcher scan). Best first.
pub fn inventory(dir: &Path, extra: Option<&Path>) -> Vec<HeroArt> {
    let mut v: Vec<HeroArt> = Vec::new();
    let names = file_names(dir);
    let find_file = |dir: &Path, stem: &str| find_file(dir, &names, stem);
    let mut push = |h: Option<HeroArt>| {
        if let Some(h) = h {
            if !v.iter().any(|x| x.path == h.path) {
                v.push(h);
            }
        }
    };
    push(find_file(dir, "art-hero").and_then(|p| entry(p, KIND_HERO)));
    push(find_file(dir, "art-hero-ai").and_then(|p| entry(p, KIND_AI)));
    push(find_file(dir, "art-hero-lz").and_then(|p| entry(p, KIND_LANCZOS)));
    push(find_file(dir, "art-bg").and_then(|p| entry(p, KIND_BG)));
    for stem in STORE_HERO_FILES {
        push(find_file(dir, stem).and_then(|p| entry(p, KIND_STORE)));
    }
    for n in 1..=4 {
        push(find_file(dir, &format!("art-shot-{n}")).and_then(|p| entry(p, KIND_SHOT)));
    }
    push(find_file(dir, "hero").and_then(|p| entry(p, KIND_PLAYNITE)));
    if let Some(p) = extra {
        push(entry(p.to_path_buf(), KIND_PLAYNITE));
    }
    // the AI result supersedes the smooth one
    if v.iter().any(|h| h.kind == KIND_AI) {
        v.retain(|h| h.kind != KIND_LANCZOS);
    }
    rank(&mut v);
    v
}

/// Fills `art.heroes` and `art.hero` from the inventory (an empty inventory leaves `hero` as it is).
pub fn apply(art: &mut ArtSet, dir: &Path, extra: Option<&Path>) {
    let list = inventory(dir, extra);
    if let Some(first) = list.first() {
        art.hero = Some(first.path.clone());
    }
    art.heroes = list;
}

/// Widest original key art, the enhancer's input.
pub fn best_key_art(list: &[HeroArt]) -> Option<&HeroArt> {
    list.iter().filter(|h| is_original_key_art(&h.kind)).max_by_key(|h| (h.width, h.height))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-test-heroes-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn put(d: &Path, name: &str, w: u32, h: u32) {
        image::RgbImage::from_pixel(w, h, image::Rgb([90, 120, 150])).save(d.join(name)).unwrap();
    }

    #[test]
    fn ranking_prefers_wide_key_art_then_other_key_art_then_screenshots() {
        let d = tmp("rank");
        put(&d, "art-hero.jpg", 1920, 620);
        put(&d, "art-shot-1.jpg", 1920, 1080);
        put(&d, "hero.jpg", 1438, 810);
        let l = inventory(&d, None);
        let kinds: Vec<_> = l.iter().map(|h| h.kind.as_str()).collect();
        // screenshots are always last, even when their size is "good"
        assert_eq!(kinds, ["hero", "playnite", "screenshot"]);
        put(&d, "art-hero-lz.jpg", 3840, 1240);
        let l = inventory(&d, None);
        assert_eq!(l[0].kind, "lanczos");
        put(&d, "art-hero-ai.jpg", 5120, 1653);
        let l = inventory(&d, None);
        assert_eq!(l[0].kind, "upscaled");
        assert!(!l.iter().any(|h| h.kind == "lanczos"), "AI result supersedes the smooth one");
        let mut art = ArtSet::default();
        apply(&mut art, &d, None);
        assert_eq!(art.hero.as_deref(), Some(d.join("art-hero-ai.jpg").as_path()));
        assert_eq!(art.heroes.len(), l.len());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn enlarged_copies_are_for_screens_an_original_does_not_fill() {
        let art = |w, h, kind: &str| HeroArt { path: PathBuf::from(kind), width: w, height: h, kind: kind.into() };
        let steam = [art(1920, 620, KIND_HERO), art(1920, 1080, KIND_SHOT)];
        assert!(fills(&steam, &[(1920, 1080)]) && fills(&steam, &[(2560, 1440), (3440, 1440)]));
        assert!(!fills(&steam, &[(3840, 2160)]) && !fills(&steam, &[(1920, 1080), (3840, 2160)]), "the largest one counts");
        assert!(!fills(&steam, &[(1440, 2560)]), "a screen on its side");
        assert!(!fills(&[art(1920, 1080, KIND_SHOT), art(3840, 1240, KIND_LANCZOS)], &[(1280, 800)]), "neither a screenshot nor a copy is an original");
        assert!(!fills(&steam, &[]));
    }

    #[test]
    fn extra_outside_cache_is_listed_once() {
        let d = tmp("extra");
        let o = tmp("extra-out");
        put(&o, "bg.jpg", 1438, 810);
        let l = inventory(&d, Some(&o.join("bg.jpg")));
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].kind, "playnite");
        assert_eq!(best_key_art(&l).unwrap().width, 1438);
        assert!(needs_enhance(1438, 810) && needs_enhance(1920, 620) && !needs_enhance(3840, 1240) && !needs_enhance(2560, 800));
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_dir_all(&o);
    }
}
