//! Title normalisation that folds the same game owned on several launchers into one tile.

/// Merge key of a title: lowercase, no trademark signs, punctuation collapsed, leading "the" and trailing
/// "... edition" dropped. An empty key (no letters or digits) is never merged with anything. Wraps the shared
/// `hex_sources::normalize_title` so adapters and store agree.
pub fn normalize_title(title: &str) -> String {
    // apostrophes vanish instead of splitting words ("Clancy's" == "Clancys")
    hex_sources::normalize_title(&title.replace(['\'', '\u{2019}', '`'], ""))
}

/// A console game is never the same tile as a PC game of its name, nor as the version for another console.
pub fn own_tile(id: &str) -> bool {
    id.starts_with("emulators:")
}

#[cfg(test)]
mod tests {
    use super::normalize_title as n;

    #[test]
    fn folds_punctuation_case_and_marks() {
        assert_eq!(n("Tom Clancy's Rainbow Six® Siege"), n("tom clancys rainbow six siege"));
        assert_eq!(n("Half-Life 2"), n("Half Life 2"));
        assert_eq!(n("The Witcher 3: Wild Hunt"), n("Witcher 3 - Wild Hunt"));
        assert_eq!(n("Dungeons & Dragons"), n("Dungeons and Dragons"));
        assert_eq!(n("Cyberpunk 2077™"), n("CYBERPUNK 2077"));
        assert_eq!(n("Метро: Исход"), n("метро исход"));
    }

    #[test]
    fn keeps_distinct_titles_apart() {
        assert_ne!(n("Doom"), n("Doom Eternal"));
        assert_ne!(n("Portal"), n("Portal 2"));
        assert_eq!(n("™®"), "");
    }
}
