//! Background-art candidates of a game: which files exist next to its cache folder, how big they are, and which is best.
//!
//! Files in `covers/<game>/` (the Steam art pass and the enhancer write them, the Playnite import copies `hero.*`):
//! `art-hero.*` Steam library hero (key art), `art-hero-ai.jpg` AI-enlarged key art, `art-hero-lz.jpg` smoothly enlarged key art,
//! `art-hero-x.*` / `art-hero-p.*` wide Xbox / PlayStation store art (only for games without a hero of their own),
//! `art-bg.*` Steam store background, `art-shot-N.*` Steam screenshots, `hero.*` Playnite import.
//! Order: wide-enough key art first (widest first), then the other key art, screenshots last. The UI receives the whole list and
//! picks what needs the least enlargement for its window; `hero` is simply the first entry.

use crate::store::ArtSet;
use hex_core::HeroArt;
use std::path::{Path, PathBuf};

/// A background is "good" when it is at least this wide, or at least `GOOD_H` tall.
pub const GOOD_W: u32 = 2560;
pub const GOOD_H: u32 = 1080;
/// Key art under this width AND this height is enlarged by the enhancer.
pub const ENHANCE_H: u32 = 1240;
pub const KIND_HERO: &str = "hero";
pub const KIND_AI: &str = "upscaled";
pub const KIND_LANCZOS: &str = "lanczos";
pub const KIND_BG: &str = "background";
pub const KIND_PLAYNITE: &str = "playnite";
pub const KIND_SHOT: &str = "screenshot";
/// Wide art of the Xbox / PlayStation store, fetched for games whose own launcher has none (`art-hero-x.jpg`, `art-hero-p.jpg`).
pub const KIND_STORE: &str = "storehero";
pub const STORE_HERO_FILES: [&str; 2] = ["art-hero-x", "art-hero-p"];

pub fn is_good(w: u32, h: u32) -> bool {
    w >= GOOD_W || h >= GOOD_H
}

pub fn needs_enhance(w: u32, h: u32) -> bool {
    w < GOOD_W && h < ENHANCE_H
}

/// Key art (as opposed to gameplay screenshots) that is an original, not derived by us.
pub fn is_original_key_art(kind: &str) -> bool {
    matches!(kind, KIND_HERO | KIND_BG | KIND_PLAYNITE | KIND_STORE)
}

fn find_file(dir: &Path, stem: &str) -> Option<PathBuf> {
    ["jpg", "jpeg", "png"].iter().map(|e| dir.join(format!("{stem}.{e}"))).find(|p| p.is_file())
}

fn entry(path: PathBuf, kind: &str) -> Option<HeroArt> {
    let (w, h) = image::image_dimensions(&path).ok()?;
    // a wordmark / cut-out logo is no background, whichever launcher it came from (see `logo`); Steam's own key art is trusted
    if kind == KIND_PLAYNITE && crate::logo::is_logo_file(&path) {
        return None;
    }
    (w >= 16 && h >= 16).then(|| HeroArt { path, width: w, height: h, kind: kind.to_string() })
}

/// Sort best first (see module doc).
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

/// Everything usable in `dir`, plus `extra` (a picture outside the cache, e.g. the one a launcher scan supplied). Best first.
pub fn inventory(dir: &Path, extra: Option<&Path>) -> Vec<HeroArt> {
    let mut v: Vec<HeroArt> = Vec::new();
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
    // An AI result supersedes the smooth one.
    if v.iter().any(|h| h.kind == KIND_AI) {
        v.retain(|h| h.kind != KIND_LANCZOS);
    }
    rank(&mut v);
    v
}

/// Fill `art.heroes` and `art.hero` from the inventory (an empty inventory leaves `hero` untouched).
pub fn apply(art: &mut ArtSet, dir: &Path, extra: Option<&Path>) {
    let list = inventory(dir, extra);
    if let Some(first) = list.first() {
        art.hero = Some(first.path.clone());
    }
    art.heroes = list;
}

/// Widest original key art in the list (the enhancer's input).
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
