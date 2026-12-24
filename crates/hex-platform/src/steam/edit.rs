//! Where things stand in a text file of Steam's (`.vdf`), so that one of them can be changed and every other byte stays as it is.
//! `crate::vdf` reads such a file; this only finds places in it.

/// One key of a block: where its lines start and end, and the inside of its own block.
pub struct Item<'a> {
    pub key: &'a str,
    pub start: usize,
    pub end: usize,
    /// Between its braces.
    pub inside: Option<(usize, usize)>,
    /// Between the quotes of its value, still escaped.
    pub value: Option<(usize, usize)>,
}

enum Tok {
    /// The text between the quotes, still escaped.
    Str(usize, usize),
    Open,
    Close,
}

/// The next token at or after `i`, and where it ends. Steam puts quotes around everything; a file with anything else is not edited.
fn token(b: &[u8], mut i: usize) -> Option<(Tok, usize, usize)> {
    while b.get(i)?.is_ascii_whitespace() {
        i += 1;
    }
    match b[i] {
        b'{' => Some((Tok::Open, i, i + 1)),
        b'}' => Some((Tok::Close, i, i + 1)),
        b'"' => {
            let mut e = i + 1;
            while *b.get(e)? != b'"' {
                e += if b[e] == b'\\' { 2 } else { 1 };
            }
            Some((Tok::Str(i + 1, e), i, e + 1))
        }
        _ => None,
    }
}

/// The keys between `from` and `to`. `None`: not a file this code knows.
pub fn items(text: &str, from: usize, to: usize) -> Option<Vec<Item<'_>>> {
    let b = &text.as_bytes()[..to];
    let mut out = Vec::new();
    let mut i = from;
    while b[i..].iter().any(|c| !c.is_ascii_whitespace()) {
        let (Tok::Str(ks, ke), start, next) = token(b, i)? else { return None };
        let (value, at, mut end) = token(b, next)?;
        let mut text_at = None;
        let inside = match value {
            Tok::Str(a, b) => {
                text_at = Some((a, b));
                None
            }
            Tok::Close => return None,
            Tok::Open => {
                let mut depth = 1;
                while depth > 0 {
                    let (t, _, e) = token(b, end)?;
                    depth += match t {
                        Tok::Open => 1,
                        Tok::Close => -1,
                        Tok::Str(..) => 0,
                    };
                    end = e;
                }
                Some((at + 1, end - 1))
            }
        };
        out.push(Item { key: &text[ks..ke], start, end, inside, value: text_at });
        i = end;
    }
    Some(out)
}

pub fn block(text: &str, at: (usize, usize), key: &str) -> Option<(usize, usize)> {
    items(text, at.0, at.1)?.into_iter().find(|i| i.key.eq_ignore_ascii_case(key))?.inside
}

/// The start of the line `i` is on, when only blanks stand before it there.
pub fn line_start(text: &str, i: usize) -> usize {
    let from = text[..i].rfind('\n').map_or(0, |n| n + 1);
    if text[from..i].trim().is_empty() {
        from
    } else {
        i
    }
}
