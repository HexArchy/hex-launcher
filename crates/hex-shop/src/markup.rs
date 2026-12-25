//! The text of a store post (Steam BBCode, older posts with HTML in it, the HTML of Riot's sites) turned into a small list of plain blocks.
//!
//! The input is untrusted. No markup of it survives: a block holds plain text the UI puts in with `textContent`, or the address of a
//! picture on the own hosts of whoever wrote it. Unknown tags stay as the text they are, links keep only their words. One pass, no recursion, and
//! every size is capped.

use serde::{Deserialize, Serialize};

const MAX_INPUT: usize = 2 * 1024 * 1024;
const MAX_BLOCKS: usize = 400;
const MAX_TEXT: usize = 60_000;
const MAX_PIECE: usize = 4_000;
const MAX_PICTURES: usize = 12;
const MAX_ROWS: usize = 80;
const MAX_CELLS: usize = 6;
const MAX_CELL: usize = 300;
const MAX_DEPTH: usize = 12;
/// A bold line of its own this long at most is a heading in all but name.
const HEADING_LEN: usize = 90;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "k", rename_all = "lowercase")]
pub enum Block {
    /// `l` 1 = a part of the post, 2 = a heading inside it.
    H {
        l: u8,
        t: String,
    },
    P {
        t: String,
    },
    Q {
        t: String,
    },
    /// A list line: `d` = how deep (0..=2), `n` = its number in a numbered list.
    Li {
        d: u8,
        n: Option<u32>,
        t: String,
    },
    Img {
        src: String,
    },
    /// `head`: the first row names the columns.
    Table {
        head: bool,
        rows: Vec<Vec<String>>,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Text {
    pub blocks: Vec<Block>,
    /// Longer than what is kept: the rest is on the store's page.
    pub cut: bool,
}

/// Invisible characters that can reorder or hide text. The joiner of emoji (U+200D) stays.
fn unwanted(c: char) -> bool {
    (c.is_control() && !c.is_whitespace())
        || matches!(c, '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}')
}

/// One line of plain text: spaces collapsed, unwanted characters gone, at most `max` characters.
pub fn plain_line(s: &str, max: usize) -> String {
    let mut out = String::new();
    let (mut n, mut gap) = (0, false);
    for c in s.chars().filter(|c| !unwanted(*c)) {
        if c.is_whitespace() {
            gap = n > 0;
            continue;
        }
        if n + 1 >= max {
            out.push('\u{2026}');
            break;
        }
        if gap {
            out.push(' ');
            n += 1;
            gap = false;
        }
        out.push(c);
        n += 1;
    }
    out
}

fn entity(s: &str) -> Option<(char, usize)> {
    let end = s.bytes().take(12).position(|b| b == b';')?;
    let name = &s[1..end];
    let c = match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        "mdash" => '\u{2014}',
        "ndash" => '\u{2013}',
        "hellip" => '\u{2026}',
        "bull" => '\u{2022}',
        "laquo" => '\u{ab}',
        "raquo" => '\u{bb}',
        n => {
            let n = n.strip_prefix('#')?;
            let v = match n.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => n.parse().ok()?,
            };
            char::from_u32(v)?
        }
    };
    Some((c, end + 1))
}

/// A picture of the post, only when it is on Steam's own hosts. No query: nothing in the address can tell one reader from another.
fn picture(raw: &str) -> Option<String> {
    let raw = raw.trim().trim_matches(['"', '\'']);
    let url = match raw.strip_prefix("{STEAM_CLAN_IMAGE}/").or_else(|| raw.strip_prefix("{STEAM_CLAN_LOC_IMAGE}/")) {
        Some(p) => format!("https://clan.akamai.steamstatic.com/images/{p}"),
        None => raw.to_string(),
    };
    let rest = url.strip_prefix("https://")?;
    let (host, path) = rest.split_once('/')?;
    let clean = |s: &str| s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/'));
    let lower = path.to_ascii_lowercase();
    // no GIF: it cannot be stopped for people who asked for less motion
    let kind = [".png", ".jpg", ".jpeg", ".webp"].iter().any(|e| lower.ends_with(e));
    (url.len() <= 400 && host.ends_with(".steamstatic.com") && clean(host) && !host.contains('/') && clean(path) && !path.contains("..") && kind).then_some(url)
}

/// Whose pictures a post may show.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Pictures {
    #[default]
    Steam,
    Riot,
}

const RIOT_IMAGES: &str = "https://cmsassets.rgpub.io/sanity/images/";
/// Narrower ones are icons and portraits beside a line of text; alone in a row they say nothing.
const RIOT_WIDTH: u32 = 900;

/// A picture of Riot's sites, only a large one: its size is the end of its name (`...-1920x1080.png`). Without its query, as with [`picture`].
fn riot_picture(raw: &str) -> Option<String> {
    let url = raw.trim().split(['?', '#']).next()?;
    let (name, kind) = url.strip_prefix(RIOT_IMAGES)?.rsplit_once('.')?;
    let clean = name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'/'));
    let (width, height) = name.rsplit_once('-')?.1.split_once('x')?;
    let wide = height.parse::<u32>().is_ok() && width.parse::<u32>().is_ok_and(|w| w >= RIOT_WIDTH);
    (url.len() <= 400 && clean && wide && matches!(kind, "png" | "jpg" | "webp")).then(|| url.to_string())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tag {
    Head(u8),
    Para,
    Break,
    Bold,
    Quote,
    List,
    Numbered,
    Item,
    Picture,
    Table,
    Row,
    Cell,
    HeadCell,
    /// The tag goes, its words stay.
    Bare,
    /// The tag and everything up to its end go.
    Drop,
}

fn tag(name: &str, html: bool) -> Option<Tag> {
    Some(match name {
        "h1" | "h2" => Tag::Head(1),
        "h3" | "h4" | "h5" | "h6" => Tag::Head(2),
        "p" => Tag::Para,
        "br" | "hr" => Tag::Break,
        "b" | "strong" => Tag::Bold,
        "quote" | "blockquote" => Tag::Quote,
        "list" | "ul" => Tag::List,
        "olist" | "ol" => Tag::Numbered,
        "*" | "li" => Tag::Item,
        "img" => Tag::Picture,
        "table" => Tag::Table,
        "tr" => Tag::Row,
        "td" => Tag::Cell,
        "th" => Tag::HeadCell,
        "div" | "section" | "article" | "header" | "footer" | "figure" if html => Tag::Break,
        "span" | "a" | "em" | "small" | "font" | "tbody" | "thead" | "center" | "sub" | "sup" | "del" if html => Tag::Bare,
        "script" | "style" | "iframe" | "object" | "svg" | "template" | "noscript" | "form" | "head" | "title" if html => Tag::Drop,
        "expand" | "carousel" | "code" if !html => Tag::Break,
        "i" | "u" | "s" | "strike" | "spoiler" | "url" | "dynamiclink" | "noparse" | "c" | "color" | "size" | "user" | "center" if !html => Tag::Bare,
        "i" | "u" | "s" | "strike" | "code" => Tag::Bare,
        "previewyoutube" | "youtube" | "video" | "media" | "emoticon" | "sticker" | "price_view" if !html => Tag::Drop,
        "video" | "audio" | "button" | "select" | "textarea" | "input" | "link" | "meta" if html => Tag::Bare,
        _ => return None,
    })
}

struct Grid {
    head: bool,
    rows: Vec<Vec<String>>,
}

#[derive(Default)]
struct Builder {
    out: Text,
    chars: usize,
    pictures: usize,
    buf: String,
    /// Letters of the running line, and how many of them are bold.
    letters: usize,
    bold_letters: usize,
    bold: usize,
    head: Option<u8>,
    quote: usize,
    /// Open lists: numbered or not, and the last number given.
    lists: Vec<(bool, u32)>,
    /// The next text is the start of a list line.
    item: Option<(u8, Option<u32>)>,
    in_item: bool,
    grid: Option<Grid>,
    from: Pictures,
}

impl Builder {
    fn full(&self) -> bool {
        self.out.cut
    }

    fn push_char(&mut self, c: char) {
        if !c.is_whitespace() {
            self.letters += 1;
            self.bold_letters += usize::from(self.bold > 0);
        }
        // a piece is cut later; the buffer itself only has to stay small
        if self.letters <= MAX_PIECE + 1 {
            self.buf.push(c);
        }
    }

    fn add(&mut self, b: Block, chars: usize) {
        if self.full() {
            return;
        }
        if self.out.blocks.len() >= MAX_BLOCKS || self.chars + chars > MAX_TEXT {
            self.out.cut = true;
            return;
        }
        self.chars += chars;
        self.out.blocks.push(b);
    }

    /// Ends the running line.
    fn flush(&mut self) {
        let (letters, bold) = (std::mem::take(&mut self.letters), std::mem::take(&mut self.bold_letters));
        if let Some(g) = &mut self.grid {
            // inside a cell a new line is only a space
            if letters > 0 && !self.buf.ends_with(' ') {
                self.buf.push(' ');
            }
            if g.rows.is_empty() && letters > 0 && self.buf.len() > 8 * MAX_PIECE {
                self.buf.clear();
            }
            return;
        }
        let t = plain_line(&std::mem::take(&mut self.buf), MAX_PIECE);
        if !t.chars().any(|c| !c.is_whitespace()) {
            return;
        }
        let n = t.chars().count();
        if let Some(l) = self.head {
            return self.add(Block::H { l, t }, n);
        }
        if let Some((d, number)) = self.item.take() {
            return self.add(Block::Li { d, n: number, t }, n);
        }
        if self.quote > 0 {
            return self.add(Block::Q { t }, n);
        }
        // posts written as plain text: "* a change", "- a change", "[ MAPS ]"
        if !self.in_item {
            if let Some(rest) =
                ["* ", "- ", "\u{2022} ", "\u{2022}", "\u{2013} ", "\u{2014} "].iter().find_map(|m| t.strip_prefix(m)).map(str::trim).filter(|r| !r.is_empty())
            {
                return self.add(Block::Li { d: 0, n: None, t: rest.to_string() }, n);
            }
            if let Some(inner) = t.strip_prefix('[').and_then(|s| s.strip_suffix(']')).map(str::trim).filter(|s| !s.is_empty() && !s.contains(['[', ']'])) {
                if n <= HEADING_LEN {
                    return self.add(Block::H { l: 2, t: inner.to_string() }, n);
                }
            }
            if letters > 0 && bold == letters && n <= HEADING_LEN && !t.ends_with(['.', '!', ',']) {
                return self.add(Block::H { l: 2, t: t.trim_end_matches(':').to_string() }, n);
            }
        }
        self.add(Block::P { t }, n);
    }

    fn end_cell(&mut self) {
        let t = plain_line(&std::mem::take(&mut self.buf), MAX_CELL);
        self.letters = 0;
        self.bold_letters = 0;
        let Some(row) = self.grid.as_mut().and_then(|g| g.rows.last_mut()) else { return };
        if let Some(cell) = row.last_mut() {
            if cell.is_empty() {
                *cell = t;
            }
        }
    }

    fn end_table(&mut self) {
        self.end_cell();
        let Some(g) = self.grid.take() else { return };
        self.buf.clear();
        let mut rows: Vec<Vec<String>> = g.rows.into_iter().filter(|r| r.iter().any(|c| !c.is_empty())).collect();
        let long = rows.len() > MAX_ROWS;
        rows.truncate(MAX_ROWS);
        let width = rows.iter().map(Vec::len).max().unwrap_or(0);
        if width == 0 {
            return;
        }
        for r in &mut rows {
            r.resize(width, String::new());
        }
        let n = rows.iter().flatten().map(|c| c.chars().count()).sum();
        if width == 1 {
            // one column is a layout trick, not a table
            for t in rows.into_iter().flatten() {
                let n = t.chars().count();
                self.add(Block::P { t }, n);
            }
        } else {
            self.add(Block::Table { head: g.head, rows }, n);
        }
        self.out.cut |= long;
    }

    fn open(&mut self, t: Tag) {
        if self.grid.is_some() {
            match t {
                Tag::Row => {
                    self.end_cell();
                    if let Some(g) = &mut self.grid {
                        // rows past the limit are read over: the last one kept only marks that there were more
                        if g.rows.len() <= MAX_ROWS {
                            g.rows.push(Vec::new());
                        } else if let Some(last) = g.rows.last_mut() {
                            last.clear();
                        }
                    }
                }
                Tag::Cell | Tag::HeadCell => {
                    self.end_cell();
                    self.buf.clear();
                    if let Some(g) = &mut self.grid {
                        if g.rows.is_empty() {
                            g.rows.push(Vec::new());
                        }
                        g.head |= t == Tag::HeadCell && g.rows.len() == 1;
                        if let Some(row) = g.rows.last_mut().filter(|r| r.len() < MAX_CELLS) {
                            row.push(String::new());
                        }
                    }
                }
                Tag::Bold | Tag::Bare | Tag::Picture | Tag::Table | Tag::Drop => {}
                _ => self.flush(),
            }
            return;
        }
        match t {
            Tag::Bold => self.bold += 1,
            Tag::Bare | Tag::Picture | Tag::Drop | Tag::Row | Tag::Cell | Tag::HeadCell => {}
            Tag::Head(l) => {
                self.flush();
                self.head = Some(l);
            }
            Tag::Para | Tag::Break => self.flush(),
            Tag::Quote => {
                self.flush();
                self.quote += 1;
            }
            Tag::List | Tag::Numbered => {
                self.flush();
                self.head = None;
                if self.lists.len() < MAX_DEPTH {
                    self.lists.push((t == Tag::Numbered, 0));
                }
            }
            Tag::Item => {
                self.flush();
                let d = self.lists.len().clamp(1, 3) as u8 - 1;
                let n = self.lists.last_mut().filter(|l| l.0).map(|l| {
                    l.1 = l.1.saturating_add(1);
                    l.1
                });
                self.item = Some((d, n));
                self.in_item = true;
            }
            Tag::Table => {
                self.flush();
                self.grid = Some(Grid { head: false, rows: Vec::new() });
            }
        }
    }

    fn close(&mut self, t: Tag) {
        if self.grid.is_some() {
            match t {
                Tag::Table => self.end_table(),
                Tag::Cell | Tag::HeadCell | Tag::Row => self.end_cell(),
                Tag::Bold | Tag::Bare | Tag::Picture | Tag::Drop => {}
                _ => self.flush(),
            }
            return;
        }
        match t {
            Tag::Bold => self.bold = self.bold.saturating_sub(1),
            Tag::Bare | Tag::Picture | Tag::Drop | Tag::Row | Tag::Cell | Tag::HeadCell | Tag::Table => {}
            Tag::Head(_) => {
                self.flush();
                self.head = None;
            }
            Tag::Para | Tag::Break => self.flush(),
            Tag::Quote => {
                self.flush();
                self.quote = self.quote.saturating_sub(1);
            }
            Tag::List | Tag::Numbered => {
                self.flush();
                self.lists.pop();
                self.item = None;
                self.in_item = !self.lists.is_empty();
            }
            Tag::Item => {
                self.flush();
                self.item = None;
                self.in_item = false;
            }
        }
    }

    fn picture(&mut self, raw: &str) {
        if self.grid.is_some() {
            return;
        }
        let Some(src) = (if self.from == Pictures::Riot { riot_picture(raw) } else { picture(raw) }) else { return };
        self.flush();
        if self.pictures < MAX_PICTURES {
            self.pictures += 1;
            self.add(Block::Img { src }, 0);
        }
    }
}

/// Byte offset right after the closing tag `name` in `s`, and of its start.
fn find_close(s: &str, open: u8, name: &str) -> Option<(usize, usize)> {
    let b = s.as_bytes();
    let mut i = 0;
    while let Some(p) = b[i..].iter().position(|c| *c == open).map(|p| p + i) {
        let tail = &b[p + 1..];
        if tail.first() == Some(&b'/') && tail.len() > name.len() && tail[1..=name.len()].eq_ignore_ascii_case(name.as_bytes()) {
            let end = b[p..].iter().position(|c| *c == if open == b'[' { b']' } else { b'>' }).map_or(b.len(), |e| p + e + 1);
            return Some((p, end));
        }
        i = p + 1;
    }
    None
}

/// The tag at the start of `s` (`[` or `<`): its kind, name, whether it closes, its attributes and its length in bytes.
fn read_tag(s: &str) -> Option<(Tag, &str, bool, &str, usize)> {
    let b = s.as_bytes();
    let html = b[0] == b'<';
    let shut = if html { b'>' } else { b']' };
    let closing = b.get(1) == Some(&b'/');
    let from = 1 + usize::from(closing);
    let len = match b.get(from) {
        Some(b'*') if !html => 1,
        _ => b[from..].iter().take(16).position(|c| !(c.is_ascii_alphanumeric() || *c == b'_'))?,
    };
    if len == 0 || !matches!(b.get(from + len)?, b' ' | b'=' | b'/' | b'\t' | b'\n' | b'\r' | b']' | b'>') {
        return None;
    }
    let name = &s[from..from + len];
    let kind = tag(&name.to_ascii_lowercase(), html)?;
    // a tag ends before the next one starts, so a row of openings without an end costs one step each
    let end = b[from + len..].iter().position(|c| *c == shut || *c == b[0]).map(|p| p + from + len).filter(|e| b[*e] == shut)?;
    Some((kind, name, closing, &s[from + len..end], end + 1))
}

fn attribute<'a>(attrs: &'a str, name: &str) -> Option<&'a str> {
    let at = attrs.to_ascii_lowercase().find(name)? + name.len();
    let v = attrs[at..].trim_start().strip_prefix('=')?.trim_start();
    let quote = v.chars().next().filter(|c| matches!(c, '"' | '\''));
    match quote {
        Some(q) => v[1..].split(q).next(),
        None => v.split_whitespace().next(),
    }
}

fn floor(s: &str, mut i: usize) -> usize {
    i = i.min(s.len());
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

pub fn parse(input: &str) -> Text {
    parse_with(input, Pictures::Steam)
}

pub fn parse_with(input: &str, from: Pictures) -> Text {
    let s = &input[..floor(input, MAX_INPUT)];
    let mut b = Builder { from, ..Builder::default() };
    let mut i = 0;
    while i < s.len() && !b.full() {
        let rest = &s[i..];
        let c = rest.chars().next().unwrap_or(' ');
        match c {
            '\\' if rest[1..].starts_with(['[', ']', '\\']) => {
                b.push_char(rest.as_bytes()[1] as char);
                i += 2;
            }
            '\n' => {
                b.flush();
                i += 1;
            }
            '&' => {
                let (c, n) = entity(rest).unwrap_or(('&', 1));
                b.push_char(c);
                i += n;
            }
            '[' | '<' => {
                if let Some(after) = rest.strip_prefix("<!--") {
                    i += 4 + after.find("-->").map_or(after.len(), |e| e + 3);
                    continue;
                }
                let Some((kind, name, closing, attrs, len)) = read_tag(rest) else {
                    b.push_char(c);
                    i += 1;
                    continue;
                };
                i += len;
                if closing {
                    b.close(kind);
                    continue;
                }
                match kind {
                    // a video tag holds an address at most; looking for its end no further also keeps a row of them cheap
                    Tag::Drop if !attrs.ends_with('/') => match find_close(if c == '<' { &s[i..] } else { &s[i..floor(s, i + 500)] }, c as u8, name) {
                        Some((_, end)) => i += end,
                        // a script without an end hides the rest; a video tag without one is only itself
                        None if c == '<' => i = s.len(),
                        None => {}
                    },
                    Tag::Picture => match attribute(attrs, "src") {
                        Some(src) => b.picture(src),
                        None if c == '[' => {
                            let window = &s[i..floor(s, i + 500)];
                            if let Some((at, end)) = find_close(window, b'[', "img") {
                                b.picture(&window[..at]);
                                i += end;
                            }
                        }
                        None => {}
                    },
                    k => b.open(k),
                }
            }
            c => {
                b.push_char(c);
                i += c.len_utf8();
            }
        }
    }
    if b.grid.is_some() {
        b.end_table();
    }
    b.flush();
    b.out.cut |= input.len() > s.len();
    b.out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn of_riots_pictures_only_the_large_ones_of_its_own_host_stay() {
        let at = |name: &str| format!("https://cmsassets.rgpub.io/sanity/images/p/news_live/{name}");
        let imgs = [
            at("aa-1920x1080.png?accountingTag=LoL"),
            at("bb-143x148.png"),
            at("cc-1280x720.gif"),
            at("dd.png"),
            at("ee-1920x.png"),
            at("../../x-1920x1080.png"),
            "https://am-a.akamaihd.net/image?f=https://cmsassets.rgpub.io/sanity/images/a-1920x1080.png".into(),
            "https://cmsassets.rgpub.io.evil.example/sanity/images/a-1920x1080.png".into(),
            "https://clan.akamai.steamstatic.com/images/7/a.png".into(),
        ];
        let html: String = imgs.iter().map(|u| format!("<p>x <img src=\"{u}\" width=\"1920\"></p>")).collect();
        let pictures = |t: Text| t.blocks.into_iter().filter_map(|b| if let Block::Img { src } = b { Some(src) } else { None }).collect::<Vec<_>>();
        assert_eq!(pictures(parse_with(&html, Pictures::Riot)), [at("aa-1920x1080.png")]);
        assert_eq!(pictures(parse(&html)), [imgs[8].as_str()], "and a post of Steam shows none of them");
    }

    fn p(t: &str) -> Block {
        Block::P { t: t.into() }
    }
    fn h(l: u8, t: &str) -> Block {
        Block::H { l, t: t.into() }
    }
    fn li(d: u8, t: &str) -> Block {
        Block::Li { d, n: None, t: t.into() }
    }

    #[test]
    fn the_new_editor_of_steam() {
        let t = parse(
            "[p]\\[ MAPS ][/p][p]Mirage[/p][list][*][p]Fixed a [b]gap[/b] in Bombsite A[/p][/*][*][p]One[/p][p]more line[/p][/*][/list][p][/p][p]Bye[/p]",
        );
        assert_eq!(t.blocks, vec![h(2, "MAPS"), p("Mirage"), li(0, "Fixed a gap in Bombsite A"), li(0, "One"), p("more line"), p("Bye")]);
        assert!(!t.cut);
    }

    #[test]
    fn plain_text_posts() {
        let t = parse("Time for a patch!\n\n[b]Tweaks: [/b]\n* Faster\n- Better\n[b]Read this now![/b]\r\nEnd");
        assert_eq!(t.blocks, vec![p("Time for a patch!"), h(2, "Tweaks"), li(0, "Faster"), li(0, "Better"), p("Read this now!"), p("End")]);
    }

    #[test]
    fn nested_and_numbered_lists() {
        let t = parse("[list][*]a[list][*]b[olist][*]c[*]d[/olist][/list][*]e[/list][*]loose");
        let n = |d, n, t: &str| Block::Li { d, n: Some(n), t: t.into() };
        assert_eq!(t.blocks, vec![li(0, "a"), li(1, "b"), n(2, 1, "c"), n(2, 2, "d"), li(0, "e"), li(0, "loose")]);
        let deep = parse(&"[list][*]x".repeat(500));
        assert!(deep.blocks.iter().all(|b| matches!(b, Block::Li { d: 0..=2, .. })));
    }

    #[test]
    fn tables() {
        let t = parse("[table][tr][th]Gun[/th][th]Damage[/th][/tr][tr][td][p]AK[/p][p]47[/p][/td][td][b]36[/b][/td][/tr][tr][td]Lone[/td][/tr][/table]after");
        let r = |a: &str, b: &str| vec![a.to_string(), b.to_string()];
        assert_eq!(t.blocks, vec![Block::Table { head: true, rows: vec![r("Gun", "Damage"), r("AK 47", "36"), r("Lone", "")] }, p("after")]);
        let long = parse(&format!("[table]{}[/table]", "[tr][td]a[/td][td]b[/td][/tr]".repeat(5000)));
        assert!(long.cut && matches!(&long.blocks[0], Block::Table { rows, .. } if rows.len() == MAX_ROWS));
        assert_eq!(parse("[table][tr][td]only[/td][/tr][/table]").blocks, vec![p("only")]);
        assert_eq!(parse("[table][tr][td]a[/td][td]b").blocks.len(), 1, "never closed");
    }

    #[test]
    fn pictures_only_from_steam() {
        let src = |s: &str| parse(s).blocks;
        let img = |u: &str| vec![Block::Img { src: u.into() }];
        assert_eq!(src("[img]{STEAM_CLAN_IMAGE}/1/ab.png[/img]"), img("https://clan.akamai.steamstatic.com/images/1/ab.png"));
        assert_eq!(src("[p][img src=\"{STEAM_CLAN_IMAGE}/1/ab.jpg\"][/img][/p]"), img("https://clan.akamai.steamstatic.com/images/1/ab.jpg"));
        assert_eq!(src("<img alt='x' src='https://shared.akamai.steamstatic.com/a.jpg'>"), img("https://shared.akamai.steamstatic.com/a.jpg"));
        for bad in [
            "[img]https://i.imgur.com/a.png[/img]",
            "[img]http://clan.akamai.steamstatic.com/a.png[/img]",
            "[img]https://clan.steamstatic.com@evil.com/a.png[/img]",
            "[img]https://evil.com/x.steamstatic.com/a.png[/img]",
            "[img]https://clan.steamstatic.com/a.png?u=1[/img]",
            "[img]{STEAM_CLAN_IMAGE}/../../a.png[/img]",
            "[img]{STEAM_CLAN_IMAGE}/a.gif[/img]",
            "[img]javascript:alert(1).png[/img]",
            "[img]\"onerror=alert(1) x=.png[/img]",
        ] {
            assert_eq!(src(bad), vec![], "{bad}");
        }
        assert_eq!(parse(&"[img]{STEAM_CLAN_IMAGE}/1/a.png[/img]".repeat(50)).blocks.len(), MAX_PICTURES);
    }

    #[test]
    fn nothing_foreign_survives() {
        let t = parse("a<script>alert('x')</script>b <b onclick=\"x()\">c</b> [url=\"javascript:alert(1)\"]link[/url] <iframe src=//evil></iframe><!-- gone -->d[previewyoutube=abc;full][/previewyoutube]");
        assert_eq!(t.blocks, vec![p("ab c link d")]);
        assert_eq!(parse("x<ScRiPt>never closed").blocks, vec![p("x")]);
        assert_eq!(parse("Press <Enter> or [Space], 1 < 2 & 3 > 2, I <3 you").blocks, vec![p("Press <Enter> or [Space], 1 < 2 & 3 > 2, I <3 you")]);
        assert_eq!(parse("&lt;script&gt; &#1055;&#x43f; &bogus; &#xffffffff;").blocks, vec![p("<script> \u{41f}\u{43f} &bogus; &#xffffffff;")]);
        assert_eq!(parse("a\u{202e}b\u{0}c\u{200b}d").blocks, vec![p("abcd")], "no reordering of text");
    }

    #[test]
    fn cyrillic_emoji_and_broken_tags() {
        let t = parse("[h1]Обновление 1.2 🎉[/h1][list][*]Исправлен вылет 👨‍👩‍👧[/list][b]не закрыт[h2]Дальше[/h1] [/i][/zzz] [ [url=");
        assert_eq!(t.blocks[0], h(1, "Обновление 1.2 🎉"));
        assert_eq!(t.blocks[1], li(0, "Исправлен вылет 👨‍👩‍👧"));
        assert_eq!(t.blocks[2], h(2, "не закрыт"));
        assert_eq!(t.blocks[3], h(1, "Дальше"));
        assert_eq!(t.blocks[4], h(2, "[/zzz] [ [url=").clone());
    }

    #[test]
    fn a_megabyte_is_cut_and_quick() {
        let began = std::time::Instant::now();
        for s in [
            "word ",
            "[",
            "[b",
            "<",
            "[p",
            "[img",
            "[img]",
            "[table]",
            "[list]",
            "[*]",
            "&",
            "\\",
            "<script",
            "[previewyoutube]",
            "<!--",
            "[td]",
            "[tr]",
            "\n",
            "Ж",
            "[quote]",
            "[img src=\"",
        ] {
            let t = parse(&s.repeat(1024 * 1024 / s.len()));
            assert!(t.blocks.len() <= MAX_BLOCKS);
        }
        assert!(began.elapsed().as_secs() < 20, "{:?}", began.elapsed());
        let t = parse(&"One change in the game.\n".repeat(50_000));
        assert!(t.cut && t.blocks.len() == MAX_BLOCKS);
    }

    /// Random strings made of the pieces that matter; a fixed seed, so a failure repeats.
    #[test]
    fn fuzz() {
        const BITS: [&str; 44] = [
            "[",
            "]",
            "[/",
            "<",
            ">",
            "</",
            "\\",
            "\"",
            "'",
            "=",
            "&",
            ";",
            "#x",
            "\n",
            " ",
            "[b]",
            "[/b]",
            "[p]",
            "[/p]",
            "[list]",
            "[/list]",
            "[olist]",
            "[*]",
            "[/*]",
            "[table]",
            "[/table]",
            "[tr]",
            "[td]",
            "[/td]",
            "[th]",
            "[h1]",
            "[/h1]",
            "[img]",
            "[/img]",
            "{STEAM_CLAN_IMAGE}/1/a.png",
            "[quote]",
            "[/quote]",
            "<script>",
            "</script>",
            "<!--",
            "-->",
            "Привет",
            "🎮",
            "text",
        ];
        let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut next = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        for _ in 0..40_000 {
            let s: String = (0..next(40)).map(|_| BITS[next(BITS.len())]).collect();
            let t = parse(&s);
            for b in &t.blocks {
                match b {
                    Block::Img { src } => assert_eq!(src, "https://clan.akamai.steamstatic.com/images/1/a.png", "{s}"),
                    Block::H { t, .. } | Block::P { t } | Block::Q { t } | Block::Li { t, .. } => assert!(!t.trim().is_empty() && !t.contains('\n'), "{s}"),
                    Block::Table { rows, .. } => assert!(rows.iter().all(|r| r.len() == rows[0].len() && (2..=MAX_CELLS).contains(&r.len())), "{s}"),
                }
            }
            assert_eq!(serde_json::from_str::<Text>(&serde_json::to_string(&t).unwrap()).unwrap(), t);
        }
    }

    /// Longer by hand: `HEX_FUZZ_SECS=300`.
    #[test]
    fn fuzz_posts() {
        use std::time::{Duration, Instant};
        let time = std::env::var("HEX_FUZZ_SECS").ok().and_then(|s| s.parse().ok()).map_or(Duration::from_millis(300), Duration::from_secs);
        let mut x = 0x2545_f491_4f6c_dd1du64;
        let mut roll = |n: usize| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x % n as u64) as usize
        };
        const BITS: &str = "[p]|[/p]|[b]|[/b]|[list]|[olist]|[*]|[/*]|[/list]|[table]|[tr]|[td]|[th]|[/td]|[/table]|[h1]|[/h1]|[quote]|[/quote]|[img]|[/img]|[img src=\"|{STEAM_CLAN_IMAGE}/1/a.png|https://x.steamstatic.com/|\"]|[previewyoutube=|[/previewyoutube]|<script>|</script>|<img src='|'>|<!--|-->|&#x202e;|&amp;|&#|;|\\[|\\|\n|\u{202e}|\u{444}|\u{1f600}\u{200d}| a. |@evil.example/|..|?";
        let bits: Vec<&str> = BITS.split('|').collect();
        let (end, mut n) = (Instant::now() + time, 0u64);
        while Instant::now() < end {
            let mut s = String::new();
            for _ in 0..roll(60) {
                let b = bits[roll(bits.len())];
                // also half a tag
                let to = if roll(6) == 0 { floor(b, roll(b.len() + 1)) } else { b.len() };
                s.push_str(&b[..to]);
            }
            let t = parse(&s);
            n += 1;
            let (mut pictures, mut texts) = (0, Vec::new());
            for b in &t.blocks {
                match b {
                    Block::H { t, .. } | Block::P { t } | Block::Q { t } | Block::Li { t, .. } => texts.push(t),
                    Block::Table { rows, .. } => texts.extend(rows.iter().flatten()),
                    Block::Img { src } => {
                        pictures += 1;
                        let u = src.strip_prefix("https://").and_then(|r| r.split_once('/')).unwrap();
                        assert!(u.0.ends_with(".steamstatic.com") && !src.contains(['"', '\'', '?', '#', '@', '<', ' ']), "{src} of {s:?}");
                    }
                }
            }
            assert!(pictures <= MAX_PICTURES && t.blocks.len() <= MAX_BLOCKS);
            assert!(texts.iter().all(|t| !t.chars().any(unwanted) && t.chars().count() <= MAX_PIECE), "{s:?}");
        }
        println!("{n} posts");
    }

    /// Texts made to be slow, as long as a post may be.
    #[test]
    fn no_post_takes_long() {
        let bits =
            "[img]|[video]|[|<|<a |[b |<a [b |[table]|[tr]|[td]|[table][tr][td]a\n|[list]|[*]|[quote]|\\[|&|&#1;|<!-|<video>|[/img]| |a\n|[img src=|<img src";
        for bit in bits.split('|') {
            let s = bit.repeat(MAX_INPUT / bit.len());
            let at = std::time::Instant::now();
            parse(&s);
            let ms = at.elapsed().as_millis();
            println!("{ms:6} ms  {bit:?}");
            assert!(ms < 20_000, "{bit:?}: {ms} ms"); // a debug build on a busy machine
        }
    }
}
