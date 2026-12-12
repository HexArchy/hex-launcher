//! Small hand-kept list of games whose automatic art choice is known to be wrong. Keyed by Steam app id and / or normalised title.
//!
//! - `composed_square`: the home tile uses the composed square (`art-sq-c1`, key art + logo) and never the Xbox box art
//!   (the Xbox picture is an event banner, e.g. The Outlast Trials shows its 'PROJECT CERBERUS' banner).
//! - `base_cover`: the library cover is composed from hero + logo instead of Steam's `library_600x900`, which follows the
//!   latest update art (Valheim shows 'Bog Witch'). The base cover uses the store page background (`page_bg_raw`) and the logo without its subtitle.

struct Entry {
    appid: u32,
    /// Normalised title (see `normalize_title`), for copies from other launchers.
    title: &'static str,
    composed_square: bool,
    base_cover: bool,
    /// Share of the trimmed Steam logo kept from the top: the current logo can carry the update subtitle ("The Bog Witch").
    logo_keep: f32,
}

const LIST: &[Entry] = &[
    Entry { appid: 1304930, title: "the outlast trials", composed_square: true, base_cover: false, logo_keep: 1.0 },
    Entry { appid: 892970, title: "valheim", composed_square: false, base_cover: true, logo_keep: 0.74 },
];

fn find(appid: Option<u32>, title: &str) -> Option<&'static Entry> {
    let t = crate::normalize_title(title);
    LIST.iter().find(|e| appid == Some(e.appid) || (!t.is_empty() && crate::normalize_title(e.title) == t))
}

/// Ids look like `steam:892970`; the first Steam one decides.
pub fn appid_of(ids: &[String]) -> Option<u32> {
    ids.iter().find_map(|i| i.strip_prefix("steam:").and_then(|n| n.parse().ok()))
}

pub fn composed_square_only(appid: Option<u32>, title: &str) -> bool {
    find(appid, title).is_some_and(|e| e.composed_square)
}

pub fn logo_keep(appid: u32, title: &str) -> f32 {
    find(Some(appid), title).map_or(1.0, |e| e.logo_keep)
}

pub fn base_cover(appid: u32, title: &str) -> bool {
    find(Some(appid), title).is_some_and(|e| e.base_cover)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_by_appid_or_title() {
        assert!(composed_square_only(Some(1304930), "whatever"));
        assert!(composed_square_only(None, "The Outlast Trials™"));
        assert!(!composed_square_only(Some(1), "Hades"));
        assert!(base_cover(892970, ""));
        assert!(logo_keep(892970, "") < 1.0 && logo_keep(1, "Hades") == 1.0);
        assert!(!base_cover(1, "Hades"));
        assert_eq!(appid_of(&["epic:x".into(), "steam:5".into()]), Some(5));
    }
}
