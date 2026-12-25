//! Hand-kept list of games whose automatic art choice is known to be wrong, keyed by Steam app id or normalised title.
//!
//! - `composed_square`: the home tile uses the composed square (`art-sq-c3`, key art + logo), never the Xbox box art
//!   (for The Outlast Trials that is an event banner).
//! - `base_cover`: the library cover is composed from the store page background and the logo (without its subtitle)
//!   instead of Steam's cover, for a game that has only one with the art of an update. No game needs that at the moment.

struct Entry {
    appid: u32,
    /// Normalised title, for copies from other launchers.
    title: &'static str,
    composed_square: bool,
    base_cover: bool,
    /// Share of the trimmed Steam logo kept from the top, to cut off an update subtitle ("The Bog Witch").
    logo_keep: f32,
}

const LIST: &[Entry] = &[
    Entry { appid: 1304930, title: "the outlast trials", composed_square: true, base_cover: false, logo_keep: 1.0 },
    #[cfg(test)]
    Entry { appid: BASE_COVER_GAME, title: "a game with a composed cover", composed_square: false, base_cover: true, logo_keep: 0.74 },
];

#[cfg(test)]
pub const BASE_COVER_GAME: u32 = 4_000_000_000;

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
        assert!(base_cover(BASE_COVER_GAME, ""));
        assert!(logo_keep(BASE_COVER_GAME, "") < 1.0 && logo_keep(1, "Hades") == 1.0);
        assert!(!base_cover(1, "Hades"));
        assert_eq!(appid_of(&["epic:x".into(), "steam:5".into()]), Some(5));
    }
}
