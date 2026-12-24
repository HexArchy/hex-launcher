//! Cuts a line of a requirements text into words and numbers, the way part names need it: "GTX1060Ti" is `gtx 1060 ti`.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    pub s: String,
    /// Stands right after the word before it, without a space or a sign.
    pub glued: bool,
}

impl Word {
    pub fn num(&self) -> Option<u32> {
        self.s.parse().ok()
    }
    /// "2.4" counts too.
    pub fn float(&self) -> Option<f32> {
        self.s.as_bytes().first().filter(|b| b.is_ascii_digit()).and_then(|_| self.s.parse().ok())
    }
}

/// Lower case, no trademark signs, `ё` as `е`, full-width signs as plain ones.
pub fn plain(text: &str) -> String {
    let mut s = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\u{ae}' | '\u{2122}' | '\u{a9}' => s.push(' '),
            '\u{451}' | '\u{401}' => s.push('\u{435}'),
            '\u{ff01}'..='\u{ff5e}' => s.push(char::from_u32(c as u32 - 0xfee0).unwrap_or(c)),
            c => s.extend(c.to_lowercase()),
        }
    }
    s.replace("(r)", " ").replace("(tm)", " ").replace("(c)", " ")
}

/// Kana, Han characters, Hangul.
pub(crate) fn east_asian(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{ac00}'..='\u{d7a3}')
}

/// `text` comes from [`plain`]. A comma or point between digits is a decimal point.
pub fn words(text: &str) -> Vec<Word> {
    let c: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let mut end = usize::MAX;
    while i < c.len() {
        let start = i;
        if c[i].is_ascii_digit() {
            while i < c.len()
                && (c[i].is_ascii_digit()
                    || (matches!(c[i], '.' | ',')
                        && c.get(i + 1).is_some_and(char::is_ascii_digit)
                        && !c[start..i].contains(&'.')
                        && !c[start..i].contains(&',')))
            {
                i += 1;
            }
        } else if c[i].is_alphabetic() {
            // "40 GBの空き容量", "8 GB 이상": the unit ends where the other script begins
            while i < c.len() && c[i].is_alphabetic() && east_asian(c[i]) == east_asian(c[start]) {
                i += 1;
            }
        } else {
            i += 1;
            continue;
        }
        let s: String = c[start..i].iter().collect();
        out.push(Word { s: s.replace(',', "."), glued: start == end });
        end = i;
    }
    out
}

/// Bytes in one unit of memory as the texts write it.
fn unit(s: &str) -> Option<f32> {
    Some(match s {
        "tb" | "\u{442}\u{431}" | "to" => 1024.0,
        "gb" | "\u{433}\u{431}" | "go" | "gib" | "gig" | "gigs" | "gigabyte" | "gigabytes" | "gbytes" => 1.0,
        "mb" | "\u{43c}\u{431}" | "mo" | "mib" | "megabyte" | "megabytes" | "mbytes" => 1.0 / 1024.0,
        _ => return None,
    })
}

/// "8 GB" at word `i`: gigabytes.
pub fn amount_at(w: &[Word], i: usize) -> Option<f32> {
    let n = w.get(i)?.float()?;
    let u = unit(&w.get(i + 1)?.s)?;
    // "1,024 MB": the comma there groups thousands
    let n = if u < 1.0 && n < 10.0 && w[i].s.split_once('.').is_some_and(|(_, f)| f.len() == 3) { n * 1000.0 } else { n };
    let gb = n * u;
    (gb > 0.0 && gb < 4096.0).then_some(gb)
}

/// Every amount of memory in the line, with the index of its number.
pub fn amounts(w: &[Word]) -> Vec<(usize, f32)> {
    (0..w.len()).filter_map(|i| amount_at(w, i).map(|g| (i, g))).collect()
}

/// Drops what the text says does *not* work ("Intel HD graphics are not supported"), so it is not read as what is needed.
/// The flag tells whether something was dropped.
pub fn without_refusals(text: &str) -> (String, bool) {
    const NO: [&str; 24] = [
        "not support",
        "unsupported",
        "not recommended",
        "not work",
        "not compatible",
        "not sufficient",
        "not guarantee",
        "excluding",
        "except",
        "not be supported",
        "\u{43d}\u{435} \u{43f}\u{43e}\u{434}\u{434}\u{435}\u{440}\u{436}",
        "\u{43a}\u{440}\u{43e}\u{43c}\u{435}",
        "nicht unterst",
        "no compatible",
        "no se admite",
        "n\u{e3}o \u{e9} compat",
        "n\u{e3}o compat",
        "non pris",
        "不支持",
        "不兼容",
        "サポートされていません",
        "サポート対象外",
        "지원되지",
        "지원하지",
    ];
    let mut dropped = false;
    let mut out = String::new();
    let c: Vec<char> = text.chars().collect();
    let mut start = 0;
    for i in 0..=c.len() {
        // a point ends a clause only before a space: "2.4 GHz"
        let cut = i == c.len() || matches!(c[i], '(' | ')' | ';' | '\n' | '!' | '*' | '。') || (c[i] == '.' && c.get(i + 1).is_none_or(|n| n.is_whitespace()));
        if !cut {
            continue;
        }
        let part: String = c[start..i].iter().collect();
        if NO.iter().any(|n| part.contains(n)) {
            dropped = true;
        } else {
            out.push_str(&part);
        }
        out.push(' ');
        if let Some(s) = c.get(i) {
            out.push(*s);
        }
        start = i + 1;
    }
    (out, dropped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut(s: &str) -> String {
        words(&plain(s)).iter().map(|w| w.s.as_str()).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn part_names_fall_apart_the_same_way() {
        assert_eq!(cut("NVIDIA\u{ae} GeForce\u{ae} GTX1060Ti/RX-580"), "nvidia geforce gtx 1060 ti rx 580");
        assert_eq!(cut("Intel(R) Core(TM) i5-8400 @ 2,80GHz"), "intel core i 5 8400 2.80 ghz");
        assert_eq!(cut("\u{ff18} GB"), "8 gb");
    }

    #[test]
    fn amounts_of_memory() {
        let a = |s: &str| amounts(&words(&plain(s))).iter().map(|x| x.1).collect::<Vec<_>>();
        assert_eq!(a("8 GB RAM (16GB recommended)"), vec![8.0, 16.0]);
        assert_eq!(a("512 MB"), vec![0.5]);
        assert_eq!(a("1,024 MB"), vec![1.0]);
        assert_eq!(a("4 \u{413}\u{411} \u{41e}\u{417}\u{423}"), vec![4.0]);
        assert_eq!(a("1.5 GB, 2,5 GB"), vec![1.5, 2.5]);
        assert!(a("GTX 1060, 3.0 GHz").is_empty());
    }

    #[test]
    fn what_does_not_work_is_not_a_need() {
        let (t, no) = without_refusals("gtx 960 (intel hd graphics not supported) 2.4 ghz");
        assert!(no && t.contains("gtx 960") && t.contains("2.4") && !t.contains("intel"));
        assert!(!without_refusals("gtx 960 or better").1);
    }
}
