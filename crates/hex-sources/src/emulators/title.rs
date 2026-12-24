//! File names of game dumps -> titles: `Legend of Zelda, The - Ocarina of Time (USA) (Rev 1) [!]` -> `The Legend of Zelda: Ocarina of Time`.

/// What the tags said, for choosing one file among several of the same game.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Named {
    pub title: String,
    /// Number of the disc (tape, side) when the file is only a part of the game.
    pub disc: Option<u32>,
    /// A test version, a demo, a hack.
    pub unfinished: bool,
    /// Sold only in Japan, Korea or China: a version for the rest of the world comes first.
    pub asia_only: bool,
    /// A system file (`[BIOS] ...`), never a game.
    pub bios: bool,
}

const WORLD: &[&str] = &[
    "usa",
    "europe",
    "world",
    "australia",
    "brazil",
    "canada",
    "france",
    "germany",
    "italy",
    "spain",
    "russia",
    "sweden",
    "netherlands",
    "denmark",
    "norway",
    "finland",
    "portugal",
    "poland",
    "greece",
    "uk",
    "united kingdom",
    "scandinavia",
    "latin america",
    "pal",
    "ntsc",
    "ntsc-u",
    "rus",
    "eur",
    "us",
    "eu",
    "u",
    "e",
    "w",
    "ue",
    "ju",
    "jue",
];
const ASIA: &[&str] = &["japan", "korea", "china", "taiwan", "hong kong", "asia", "jpn", "jp", "j", "ntsc-j", "kor", "chn"];
const LANGS: &[&str] = &[
    "en", "fr", "de", "es", "it", "nl", "pt", "sv", "no", "da", "fi", "ja", "ko", "zh", "ru", "pl", "cs", "hu", "tr", "el", "ar", "he", "ca", "hr", "ro", "sk",
    "sl", "uk", "en-us", "en-gb", "pt-br", "zh-hans", "zh-hant", "es-xl", "fr-ca",
];
const UNFINISHED: &[&str] =
    &["beta", "proto", "prototype", "demo", "sample", "kiosk", "pirate", "hack", "debug", "trial", "preview", "possible proto", "taikenban"];
const OTHER: &[&str] = &[
    "unl",
    "unlicensed",
    "alt",
    "aftermarket",
    "homebrew",
    "virtual console",
    "switch online",
    "reprint",
    "bonus",
    "made in",
    "track",
    "patched",
    "no intro",
    "decrypted",
    "encrypted",
];

/// `disc 2`, `cd2`, `disk 1 of 3`, `side b` -> the number.
fn disc_no(tag: &str) -> Option<u32> {
    let t = tag.trim().to_lowercase();
    let rest = ["disc", "disk", "cd", "dvd", "side", "tape", "диск"].iter().find_map(|p| t.strip_prefix(p))?.trim_start_matches([' ', '-', '_', '.']);
    let word = rest.split([' ', ',', '/']).next()?;
    match word.as_bytes() {
        [c @ b'a'..=b'h'] => Some(u32::from(c - b'a') + 1),
        _ => word.parse().ok().filter(|n| (1..=99).contains(n)),
    }
}

/// `v1.02`, `rev 1`, `rev a`, `1.0.3`.
fn version(t: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit() || c == '.');
    t.strip_prefix('v').is_some_and(digits) || t.strip_prefix("rev").is_some_and(|r| r.trim().chars().count() <= 3) || (t.contains('.') && digits(t))
}

/// Reads one tag into `n`; false when it is none that dumps use, so a title may really contain it.
fn tag(t: &str, n: &mut Named, places: &mut (bool, bool)) -> bool {
    let low = t.trim().to_lowercase();
    if let Some(d) = disc_no(&low) {
        n.disc = Some(d);
        return true;
    }
    let mut known = true;
    for part in low.split([',', '+']).map(str::trim) {
        if WORLD.contains(&part) {
            places.0 = true;
        } else if ASIA.contains(&part) {
            places.1 = true;
        } else if UNFINISHED.iter().any(|u| part == *u || part.strip_prefix(u).is_some_and(|r| r.starts_with(' '))) {
            n.unfinished = true;
        } else if !(LANGS.contains(&part) || version(part) || OTHER.iter().any(|o| part.starts_with(o))) {
            known = false;
        }
    }
    known
}

/// `SLUS-20312`, `SCES_500.09`, `BLUS30443`: the length of a disc's product code at the start of `s`.
fn code_len(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    if b.len() < 9 || !b[..4].iter().all(u8::is_ascii_uppercase) {
        return None;
    }
    let mut i = 4 + usize::from(matches!(b[4], b'-' | b'_' | b' '));
    let mut digits = 0;
    while let Some(c) = b.get(i) {
        match c {
            b'0'..=b'9' if digits < 5 => digits += 1,
            b'.' if digits == 3 => {}
            _ => break,
        }
        i += 1;
    }
    (digits == 5 && b.get(i).is_none_or(|c| !c.is_ascii_alphanumeric())).then_some(i)
}

/// `Zelda, The - Ocarina` -> `The Zelda - Ocarina`.
fn article_first(s: &str) -> String {
    for a in ["The", "A", "An", "Le", "La", "Les", "Die", "Der", "Das", "El", "Los", "Il"] {
        let pat = format!(", {a}");
        let Some(i) = s.find(&pat) else { continue };
        let rest = &s[i + pat.len()..];
        if rest.is_empty() || rest.starts_with(" - ") || rest.starts_with(':') {
            return format!("{a} {}{rest}", &s[..i]);
        }
    }
    s.to_string()
}

/// `dump`: the text is a file name, or a name a dump database gave, so everything in brackets is a tag. A name a person or a scraper wrote
/// keeps brackets that are no known tag.
pub fn read(raw: &str, dump: bool) -> Named {
    let mut n = Named::default();
    let mut places = (false, false);
    let raw: String = raw.chars().filter(|c| !c.is_control()).take(300).collect();
    let src = if dump && !raw.contains(' ') { raw.replace('_', " ") } else { raw.clone() };
    let mut out = String::new();
    let mut rest = src.as_str();
    while let Some(i) = rest.find(['(', '[']) {
        let close = if rest.as_bytes()[i] == b'(' { ')' } else { ']' };
        out.push_str(&rest[..i]);
        let Some(j) = rest[i..].find(close) else {
            out.push_str(&rest[i..]);
            rest = "";
            break;
        };
        let inner = &rest[i + 1..i + j];
        n.bios |= close == ']' && inner.trim().eq_ignore_ascii_case("bios");
        let known = tag(inner, &mut n, &mut places);
        if !(known || dump || close == ']') {
            out.push_str(&rest[i..=i + j]);
        }
        rest = &rest[i + j + 1..];
    }
    out.push_str(rest);
    let mut t = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if dump {
        // `0123 - Title` of numbered sets
        if let Some((a, b)) = t.split_once(" - ") {
            if (3..=4).contains(&a.len()) && a.bytes().all(|c| c.is_ascii_digit()) && !b.trim().is_empty() {
                t = b.trim().to_string();
            }
        }
        if let Some(b) = code_len(&t).map(|l| t[l..].trim_start_matches([' ', '-', '_', '.']).to_string()).filter(|b| !b.is_empty()) {
            t = b;
        }
        // a code at the end: `Title SLUS-20312`, `Title - SLUS-20312`
        if let Some((a, b)) = t.rsplit_once(' ').filter(|(a, b)| code_len(b) == Some(b.len()) && !a.is_empty()) {
            let _ = b;
            t = a.trim_end_matches([' ', '-']).to_string();
        }
    }
    // `Title Disc 2`, `Title - CD2`
    let words: Vec<&str> = t.split(' ').collect();
    for take in [2, 1] {
        if n.disc.is_none() && words.len() > take {
            let tail = words[words.len() - take..].join(" ");
            let head = words[..words.len() - take].join(" ").trim_end_matches([' ', '-', ',', ':']).to_string();
            // "Side A" and "Tape 1" may be a real ending; discs are not
            let l = tail.to_lowercase();
            if ["disc", "disk", "cd", "dvd", "диск"].iter().any(|p| l.starts_with(p)) && !head.is_empty() {
                if let Some(d) = disc_no(&tail) {
                    n.disc = Some(d);
                    t = head;
                    break;
                }
            }
        }
    }
    t = article_first(&t);
    if dump {
        // dump names write ": " as " - ", because a file name cannot hold a colon
        t = t.replacen(" - ", ": ", 1);
    }
    let t = t.trim_matches([' ', '-', '_', ',']).to_string();
    n.asia_only = places.1 && !places.0;
    n.title = if t.is_empty() { raw.trim().to_string() } else { t };
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> String {
        read(s, true).title
    }

    #[test]
    fn dump_names() {
        assert_eq!(d("Legend of Zelda, The - Ocarina of Time (USA) (Rev 1) [!]"), "The Legend of Zelda: Ocarina of Time");
        assert_eq!(d("Shadow of the Colossus (Europe) (En,Fr,De,Es,It)"), "Shadow of the Colossus");
        assert_eq!(d("Super_Mario_World_(U)_[!]"), "Super Mario World");
        assert_eq!(d("SLUS_203.12.Final Fantasy X"), "Final Fantasy X");
        assert_eq!(d("Final Fantasy X [SLUS-20312]"), "Final Fantasy X");
        assert_eq!(d("Final Fantasy X - SLUS-20312"), "Final Fantasy X");
        assert_eq!(d("0123 - Advance Wars (USA)"), "Advance Wars");
        assert_eq!(d("1942 (Japan, USA) (En)"), "1942");
        assert_eq!(d("Ведьмак (Rus)"), "Ведьмак");
        assert_eq!(d("ポケモン (Japan)"), "ポケモン");
        assert_eq!(d("Mario & Luigi - Superstar Saga (USA, Australia)"), "Mario & Luigi: Superstar Saga");
        assert_eq!(d("Bug's Life, A (USA)"), "A Bug's Life");
        assert_eq!(d("Sonic CD (USA)"), "Sonic CD");
        assert_eq!(d("R-Type III - The Third Lightning (USA)"), "R-Type III: The Third Lightning");
    }

    #[test]
    fn odd_names_never_become_empty_or_panic() {
        for s in [
            "(USA)",
            "[!]",
            "(",
            ")",
            "[",
            "((((",
            "]]",
            "",
            " ",
            "-",
            "Disc 1",
            "CD1",
            "((a)",
            "SLUS-20312",
            "🎮 (USA",
            "Ж(",
            "\u{0}\u{7}",
            "a, The - ",
            "，(（",
        ] {
            let t = read(s, true).title;
            assert!(!t.is_empty() || s.chars().all(|c| c.is_control() || c == ' '), "{s:?}");
            read(s, false);
        }
        assert!(read(&"x(".repeat(100_000), true).title.chars().count() <= 300);
    }

    #[test]
    fn written_names_keep_their_brackets() {
        assert_eq!(read("Tetris (Tengen)", false).title, "Tetris (Tengen)");
        assert_eq!(read("Tetris (USA)", false).title, "Tetris");
        assert_eq!(read("Spider-Man - The Movie", false).title, "Spider-Man - The Movie");
    }

    #[test]
    fn parts_and_versions() {
        let r = |s| read(s, true);
        for (s, n) in
            [("FF VII (USA) (Disc 2)", 2), ("FF VII (Disk 1 of 3)", 1), ("FF VII CD3", 3), ("FF VII - Disc 2", 2), ("FF VII (Side B)", 2), ("FF VII [CD1]", 1)]
        {
            assert_eq!((r(s).disc, r(s).title.as_str()), (Some(n), "FF VII"), "{s}");
        }
        assert_eq!(r("Sonic CD").disc, None);
        assert!(r("Halo (USA) (Beta 2)").unfinished && !r("Betatron (USA)").unfinished);
        assert!(r("X (Japan)").asia_only && !r("X (Japan, USA)").asia_only && !r("X").asia_only);
        assert!(r("[BIOS] PS2 (USA)").bios && !r("Bios Fear (USA)").bios);
    }
}
