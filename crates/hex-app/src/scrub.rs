//! Takes everything personal out of free text (log lines, error messages) before it goes into a bug report: game titles and ids,
//! folders and files, people and computers, addresses and keys. What is known (the library, the accounts) is replaced by value,
//! everything else by its shape. In doubt a harmless word goes too: a report with a hole in it still helps, a leaked name cannot be
//! taken back. Only [`crate::bugreport`] uses it.

use hex_core::Source;
use std::collections::HashMap;

/// What this PC knows to be personal.
#[derive(Debug, Default, Clone)]
pub struct Known {
    /// Titles, game folders and program names of the library, hidden games included.
    pub games: Vec<String>,
    /// Ids of the library (`steam:570`): replaced by `steam:#1`, so lines about one game still belong together.
    pub ids: Vec<String>,
    /// The user, accounts, friends, profiles.
    pub people: Vec<String>,
    /// This computer and the others of the library sync.
    pub computers: Vec<String>,
    /// Collections and the sync folder: names the user gave.
    pub names: Vec<String>,
}

struct Word {
    text: Vec<char>,
    with: &'static str,
}

pub struct Scrubber {
    /// By first letter, longest first.
    words: HashMap<char, Vec<Word>>,
    ids: Vec<Vec<char>>,
    alias: HashMap<String, String>,
    count: HashMap<String, usize>,
}

/// Programs that belong to a store or the system: their names help and say nothing about the user.
fn harmless_program(name: &str) -> bool {
    crate::stage::is_known_program(name) || ["hex-launcher", "msedgewebview2", "whoami", "powershell"].contains(&name.trim_end_matches(".exe"))
}

/// Small letters, and one form for the signs every store writes in its own way.
fn lower(c: char) -> char {
    match c {
        '’' | '‘' | 'ʼ' | '`' => '\'',
        '–' | '—' | '‑' => '-',
        '\u{a0}' | '\u{202f}' | '\u{3000}' => ' ',
        'ё' | 'Ё' => 'е',
        _ => c.to_lowercase().next().unwrap_or(c),
    }
}

/// Letters that make one word with the ones beside them. Chinese, Japanese, Korean, Thai and their neighbours write without spaces, or
/// hang endings on a name, so there a name, a path or a key can begin and end anywhere.
fn joins(c: char) -> bool {
    c.is_alphanumeric() && !matches!(c, '\u{e00}'..='\u{eff}' | '\u{1000}'..='\u{109f}' | '\u{1780}'..='\u{17ff}' | '\u{1100}'..='\u{11ff}' | '\u{2e80}'..)
}

fn put(out: &mut Vec<char>, s: &str) {
    out.extend(s.chars());
}

fn starts(line: &[char], at: usize, with: &str) -> bool {
    with.chars().zip(at..).all(|(w, i)| line.get(i).is_some_and(|c| lower(*c) == w))
}

/// `at` does not continue a word that began before it.
fn boundary(line: &[char], at: usize) -> bool {
    at == 0 || at >= line.len() || !joins(line[at - 1]) || !joins(line[at])
}

/// Longer lines are no log lines. What follows is left out; so is the end of the rest, where a name may have been cut in two.
const LONGEST: usize = 4000;
const TORN: usize = 200;

/// What our own log lines say after a path: kept, everything else up to the end of the line may still be the path.
const AFTER_PATH: [&str; 9] =
    [" [exists]", " [missing]", " (os error ", "); result: ", ", no-sandbox ", " cannot be read (", " -> ", " (folder missing", " (kind "];

impl Scrubber {
    pub fn new(known: Known) -> Scrubber {
        let mut s = Scrubber { words: HashMap::new(), ids: Vec::new(), alias: HashMap::new(), count: HashMap::new() };
        for (list, with) in [(&known.people, "<name>"), (&known.computers, "<computer>"), (&known.names, "<name>"), (&known.games, "<game>")] {
            for w in list {
                s.word(w, with);
                // the same title as a folder or a store writes it
                let plain = w.replace(['™', '®', '©'], "");
                s.word(&plain, with);
                s.word(&plain.replace([':', '?', '*', '"', '<', '>', '|', '/', '\\'], ""), with);
            }
        }
        for v in s.words.values_mut() {
            v.sort_by_key(|w| std::cmp::Reverse(w.text.len()));
        }
        s.ids = known.ids.iter().filter(|i| i.contains(':')).map(|i| i.chars().collect()).collect();
        s.ids.sort_by_key(|i: &Vec<char>| std::cmp::Reverse(i.len()));
        s
    }

    fn word(&mut self, w: &str, with: &'static str) {
        let text: Vec<char> = w.trim().chars().map(lower).collect();
        // one letter or a short number identifies nothing and would eat every count in the log
        if text.len() < 2 || text.len() < 4 && text.iter().all(char::is_ascii_digit) {
            return;
        }
        let list = self.words.entry(text[0]).or_default();
        if !list.iter().any(|x| x.text == text) {
            list.push(Word { text, with });
        }
    }

    pub fn text(&mut self, text: &str) -> String {
        text.lines().map(|l| self.line(l)).collect::<Vec<_>>().join("\n")
    }

    pub fn line(&mut self, line: &str) -> String {
        let l: Vec<char> = line.chars().take(LONGEST + 1).collect();
        let long = l.len() > LONGEST;
        let l = self.game_ids(&l);
        let l = links_and_paths(&l);
        let l = processes(&l);
        let l = self.known(&l);
        let l = programs(&l);
        let l = labelled_secrets(&l);
        let mut l = shapes(&l);
        if long {
            l.truncate(l.len().saturating_sub(TORN));
            put(&mut l, " <cut>");
        }
        l.into_iter().collect()
    }

    fn alias(&mut self, id: &str) -> String {
        if let Some(a) = self.alias.get(id) {
            return a.clone();
        }
        let source = id.split(':').next().unwrap_or_default().to_string();
        let n = self.count.entry(source.clone()).or_default();
        *n += 1;
        let a = format!("{source}:#{n}");
        self.alias.insert(id.to_string(), a.clone());
        a
    }

    fn game_ids(&mut self, l: &[char]) -> Vec<char> {
        let mut out = Vec::with_capacity(l.len());
        let mut i = 0;
        while i < l.len() {
            if boundary(l, i) && l[i].is_alphanumeric() {
                let known = self.ids.iter().find(|id| l[i..].starts_with(id) && boundary(l, i + id.len())).cloned();
                if let Some(id) = known.or_else(|| shaped_id(&l[i..])) {
                    let a = self.alias(&id.iter().collect::<String>());
                    put(&mut out, &a);
                    i += id.len();
                    continue;
                }
            }
            out.push(l[i]);
            i += 1;
        }
        out
    }

    fn known(&self, l: &[char]) -> Vec<char> {
        let low: Vec<char> = l.iter().map(|c| lower(*c)).collect();
        let mut out = Vec::with_capacity(l.len());
        let mut i = 0;
        while i < l.len() {
            let at_word = boundary(l, i);
            let hit = if at_word { self.words.get(&low[i]) } else { None }
                .and_then(|v| v.iter().find(|w| low[i..].starts_with(&w.text) && boundary(&low, i + w.text.len())));
            match hit {
                Some(w) => {
                    put(&mut out, w.with);
                    i += w.text.len();
                }
                None => {
                    out.push(l[i]);
                    i += 1;
                }
            }
        }
        out
    }
}

/// An id of a game that is not in the library (any more): `<source>:<id>` with nothing between.
fn shaped_id(l: &[char]) -> Option<Vec<char>> {
    let src = Source::ALL.iter().map(|s| s.as_str()).chain(["addon", "thirdparty"]).find(|s| starts(l, 0, s) && l.get(s.len()) == Some(&':'))?;
    let tail = l[src.len() + 1..].iter().take_while(|c| c.is_alphanumeric() || "_-.:{}!#%".contains(**c)).count();
    let mut end = src.len() + 1 + tail;
    while end > src.len() + 1 && matches!(l[end - 1], ':' | '.') {
        end -= 1;
    }
    (end > src.len() + 1).then(|| l[..end].to_vec())
}

/// A path starts here: a drive, a share, a folder from the root or from here, the home folder, a `%VARIABLE%` or a `$VARIABLE`.
fn path_start(l: &[char], i: usize) -> bool {
    let at = |n: usize| l.get(i + n).copied().unwrap_or(' ');
    let slash = |c: char| c == '\\' || c == '/';
    if at(0).is_ascii_alphabetic() && at(1) == ':' && slash(at(2)) && boundary(l, i) {
        return true;
    }
    let fresh = i == 0 || !(joins(l[i - 1]) || matches!(l[i - 1], '\\' | '/' | '.' | '_' | '<' | '>'));
    if !fresh {
        return false;
    }
    if at(0) == '\\' && at(1) == '\\' && !at(2).is_whitespace() {
        return true;
    }
    // `\Device\HarddiskVolume3\...`, `\??\C:\...`; a lone `\n` in quoted text is none
    if at(0) == '\\' {
        let n = l[i + 1..].iter().take_while(|c| c.is_alphanumeric() || matches!(**c, '_' | '-' | '?' | '.' | '$')).count();
        return n > 0 && at(n + 1) == '\\' && !at(n + 2).is_whitespace();
    }
    if at(0) == '/' && (at(1).is_alphanumeric() || matches!(at(1), '.' | '_' | '~') || at(1) == '/' && at(2).is_alphanumeric()) {
        return true;
    }
    if at(0) == '.' && (slash(at(1)) && !at(2).is_whitespace() || at(1) == '.' && slash(at(2))) {
        return true;
    }
    if at(0) == '$' {
        let n = l[i + 1..].iter().take_while(|c| c.is_ascii_alphanumeric() || matches!(**c, '_' | '{' | '}' | ':')).count();
        return n > 1 && slash(at(n + 1));
    }
    if at(0) == '~' && slash(at(1)) {
        return true;
    }
    if at(0) == '%' {
        let n = l[i + 1..].iter().take_while(|c| c.is_ascii_alphanumeric() || **c == '_').count();
        return n > 1 && at(n + 1) == '%' && slash(at(n + 2));
    }
    false
}

/// `…/lib.rs:34` or `views/grid.js:12:5`: where in our own code, which is the most useful part of an error.
fn code_place(path: &str) -> Option<(String, usize)> {
    let end = [".rs:", ".js:"].iter().filter_map(|e| path.find(e).map(|i| i + e.len())).min()?;
    let name = path[..end].rsplit(['/', '\\']).next()?;
    let nums: String = path[end..].chars().take_while(|c| c.is_ascii_digit() || *c == ':').collect();
    (nums.starts_with(|c: char| c.is_ascii_digit()) && name.chars().all(|c| c.is_ascii_alphanumeric() || "_-.:".contains(c)))
        .then(|| (format!("{name}{nums}"), path[..end + nums.len()].chars().count()))
}

fn links_and_paths(l: &[char]) -> Vec<char> {
    let mut out = Vec::with_capacity(l.len());
    let mut i = 0;
    while i < l.len() {
        // scheme://...
        if l[i].is_ascii_alphabetic() && boundary(l, i) {
            let n = l[i..].iter().take_while(|c| c.is_ascii_alphanumeric() || matches!(**c, '+' | '-' | '.')).count();
            if n > 1 && starts(l, i + n, "://") {
                let scheme: String = l[i..i + n].iter().collect::<String>().to_lowercase();
                let end = i + l[i..].iter().take_while(|c| !c.is_whitespace() && !"\"'<>)]".contains(**c)).count();
                let url: String = l[i..end].iter().collect();
                if scheme == "file" {
                    i = skip_path(l, i, &mut out);
                    continue;
                }
                let ours = ["tauri.localhost/", "tauri://localhost/", "127.0.0.1", "ipc.localhost"].iter().any(|h| url.contains(h));
                match code_place(&url).filter(|_| ours) {
                    Some((place, _)) => put(&mut out, &place),
                    None => put(&mut out, &format!("<{scheme} link>")),
                }
                i = end;
                continue;
            }
        }
        if path_start(l, i) {
            i = skip_path(l, i, &mut out);
            continue;
        }
        out.push(l[i]);
        i += 1;
    }
    out
}

/// Writes `<path>` for the path at `i` and returns where the text goes on. A path in quotes ends with them; any other may hold
/// spaces, commas and brackets, so it takes the rest of the line up to something only our own lines say.
fn skip_path(l: &[char], i: usize, out: &mut Vec<char>) -> usize {
    let quoted = i > 0 && l[i - 1] == '"';
    let end = if quoted {
        i + l[i..].iter().take_while(|c| **c != '"').count()
    } else {
        (i..l.len()).find(|&k| AFTER_PATH.iter().any(|a| starts(l, k, a))).unwrap_or(l.len())
    };
    let path: String = l[i..end].iter().collect();
    match code_place(&path) {
        // the message comes after it
        Some((place, len)) => {
            put(out, &format!("<path>/{place}"));
            i + len
        }
        None => {
            put(out, "<path>");
            end
        }
    }
}

/// Process and window names of the launch screen's lines: only those of store clients and the system stay.
fn processes(l: &[char]) -> Vec<char> {
    let s: String = l.iter().collect();
    let name = |n: &str| {
        if n.trim().is_empty() || n.trim() == "launcher" || n.trim().parse::<u32>().is_ok() || harmless_program(&n.trim().to_lowercase()) {
            n.to_string()
        } else {
            "<program>".to_string()
        }
    };
    if let Some((head, rest)) = s.split_once("game processes: [") {
        let (list, tail) = rest.rsplit_once(']').unwrap_or((rest, ""));
        let list = list.split(", ").map(name).collect::<Vec<_>>().join(", ");
        return format!("{head}game processes: [{list}]{tail}").chars().collect();
    }
    if let Some((head, rest)) = s.split_once(" window in front: ") {
        // "<name> 1920x1080 100% at 5 ms"
        let words: Vec<&str> = rest.split(' ').collect();
        let size = |w: &str| w.split_once('x').is_some_and(|(a, b)| a.parse::<u32>().is_ok() && b.parse::<u32>().is_ok());
        let cut = words.iter().rposition(|w| size(w)).or_else(|| words.iter().rposition(|w| *w == "at")).unwrap_or(words.len());
        return format!("{head} window in front: {} {}", name(&words[..cut].join(" ")), words[cut..].join(" ")).chars().collect();
    }
    if let Some((head, rest)) = s.split_once(" window wants the user (") {
        let (n, tail) = rest.split_once("): ").unwrap_or((rest, ""));
        return format!("{head} window wants the user ({}): {tail}", name(n)).chars().collect();
    }
    l.to_vec()
}

/// `Some Game.exe`: a program's name is mostly its game's. The name may hold spaces, so it reaches back to the last separator.
fn programs(l: &[char]) -> Vec<char> {
    let mut out: Vec<char> = Vec::with_capacity(l.len());
    let mut i = 0;
    while i < l.len() {
        if l[i] == '.' && starts(l, i, ".exe") && l.get(i + 4).is_none_or(|c| !joins(*c)) {
            let from = out.iter().rposition(|c| "[](){}\"'`=,;:<>|".contains(*c)).map_or(0, |p| p + 1);
            let from = from + out[from..].iter().take_while(|c| c.is_whitespace()).count();
            let name: String = out[from..].iter().collect::<String>().to_lowercase() + ".exe";
            // "started steam.exe": a known name at the end of the words
            let known = name.char_indices().filter(|(p, _)| *p == 0 || name.as_bytes()[p - 1] == b' ').any(|(p, _)| harmless_program(&name[p..]));
            if known {
                out.extend(&l[i..i + 4]);
            } else {
                out.truncate(from);
                put(&mut out, "<program>");
            }
            i += 4;
            continue;
        }
        out.push(l[i]);
        i += 1;
    }
    out
}

/// `token=…`, `Bearer …`: whatever it looks like.
fn labelled_secrets(l: &[char]) -> Vec<char> {
    const LABELS: [&str; 24] = [
        "access_token",
        "refresh_token",
        "id_token",
        "token",
        "password",
        "passwd",
        "secret",
        "api_key",
        "apikey",
        "api-key",
        "authorization",
        "cookie",
        "ticket",
        "sessionid",
        "session_id",
        "session",
        "npsso",
        "pwd",
        "пароль",
        "токен",
        "auth",
        "key",
        "ключ",
        "sid",
    ];
    let mut out = Vec::with_capacity(l.len());
    let mut i = 0;
    'line: while i < l.len() {
        // `accessToken` is a label too
        if boundary(l, i) || l[i - 1].is_lowercase() && l[i].is_uppercase() {
            if starts(l, i, "bearer ") || starts(l, i, "basic ") {
                put(&mut out, "<key>");
                i += l[i..].iter().position(|c| *c == ' ').unwrap_or(0) + 1;
                i += l[i..].iter().take_while(|c| !c.is_whitespace() && **c != '"').count();
                continue;
            }
            for label in LABELS {
                if !starts(l, i, label) {
                    continue;
                }
                let mut k = i + label.chars().count();
                let quotes = |c: &&char| matches!(**c, '"' | '\'' | '\\');
                k += l[k..].iter().take_while(quotes).count();
                match l.get(k) {
                    Some('=') => k += 1,
                    // "key: not found" is a sentence, "token: x" is not worth the risk
                    Some(':') if !["key", "auth", "ключ", "session", "sid"].contains(&label) => k += 1,
                    _ => continue,
                }
                k += l[k..].iter().take_while(|c| **c == ' ').count();
                let open = k;
                k += l[k..].iter().take_while(quotes).count();
                let n = if label == "cookie" {
                    // every pair of the header is one
                    l.len() - k
                } else if k > open {
                    // what stands in quotes may hold anything
                    l[k..].iter().take_while(|c| **c != l[k - 1]).count()
                } else {
                    l[k..].iter().take_while(|c| !c.is_whitespace() && !"\"&,;".contains(**c)).count()
                };
                if n > 0 && !starts(l, k, "bearer") && !starts(l, k, "basic") {
                    out.extend(&l[i..k]);
                    put(&mut out, "<key>");
                    i = k + n;
                    continue 'line;
                }
            }
        }
        out.push(l[i]);
        i += 1;
    }
    out
}

/// E-mail addresses, network addresses, account numbers, keys.
fn shapes(l: &[char]) -> Vec<char> {
    let mut out: Vec<char> = Vec::with_capacity(l.len());
    let mut i = 0;
    let word = |c: char| c.is_alphanumeric() || "_-.+=@%:".contains(c);
    while i < l.len() {
        if !word(l[i]) {
            out.push(l[i]);
            i += 1;
            continue;
        }
        let end = i + l[i..].iter().take_while(|c| word(**c)).count();
        let run: String = l[i..end].iter().collect();
        let core = run.trim_end_matches(['.', ':']);
        match shape(core) {
            Some(s) => {
                put(&mut out, s);
                put(&mut out, &run[core.len()..]);
            }
            // a key inside a longer run: "sid:76561198000000000"
            None => {
                let mut rest = core;
                while let Some(p) = rest.find([':', '=', '.']) {
                    put(&mut out, shape(&rest[..p]).unwrap_or(&rest[..p]));
                    put(&mut out, &rest[p..p + 1]);
                    rest = &rest[p + 1..];
                    // "ip=192.168.1.5": whole again without the word before it
                    if shape(rest).is_some() {
                        break;
                    }
                }
                put(&mut out, shape(rest).unwrap_or(rest));
                put(&mut out, &run[core.len()..]);
            }
        }
        i = end;
    }
    out
}

fn shape(s: &str) -> Option<&'static str> {
    if let Some((a, b)) = s.split_once('@') {
        if !a.is_empty() && b.contains('.') {
            return Some("<e-mail>");
        }
    }
    let low = s.to_ascii_lowercase();
    if low.starts_with("s-1-5-21-") {
        return Some("<user id>");
    }
    if s.len() >= 15 && s.bytes().all(|b| b.is_ascii_digit()) {
        return Some("<number>");
    }
    let host = s.split(':').next().unwrap_or(s);
    let v6 = s.split('%').next().unwrap_or(s);
    let colons = v6.matches(':').count();
    if host.split('.').count() == 4 && host.split('.').all(|p| p.parse::<u8>().is_ok())
        || (colons >= 4 || colons >= 2 && v6.contains("::") && v6.len() > 4) && v6.bytes().all(|b| b.is_ascii_hexdigit() || b == b':')
    {
        return Some("<address>");
    }
    if [".local", ".lan", ".home", ".ts.net", ".internal"].iter().any(|e| host.to_ascii_lowercase().ends_with(e)) {
        return Some("<computer>");
    }
    if s.contains([':', '.']) {
        return None;
    }
    // a product key: ABCDE-FGHIJ-12345
    let groups: Vec<&str> = s.split('-').collect();
    if groups.len() >= 3
        && (4..=6).contains(&groups[0].len())
        && groups.iter().all(|g| g.len() == groups[0].len() && g.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()))
    {
        return Some("<key>");
    }
    let digits = s.bytes().any(|b| b.is_ascii_digit());
    let hex = s.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-');
    let mixed = s.bytes().any(|b| b.is_ascii_uppercase()) && s.bytes().any(|b| b.is_ascii_lowercase());
    let key_chars = s.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-+=%".contains(&b));
    (digits && (hex && s.len() >= 16 || key_chars && (s.len() >= 32 || mixed && s.len() >= 20))).then_some("<key>")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known() -> Known {
        let v = |x: &[&str]| x.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        Known {
            games: v(&["DOOM Eternal", "Assassin's Creed® Valhalla", "Моя тайная игра", "NieR:Automata™", "Go", "7", "Baldur's Gate 3"]),
            ids: v(&["steam:782330", "custom:my secret game", "epic:abcDEF"]),
            people: v(&["Ivan", "ivan_the_gamer", "Лена"]),
            computers: v(&["IVAN-PC", "steamdeck"]),
            names: v(&["Стыдное", "FamilyCloud"]),
        }
    }

    /// Nothing in this list may survive. The lines are what the real ones look like, filled with the worst that can be in them.
    const LOG: &str = r#"[     0 ms] Hex Launcher 0.4.9 start; exe Some("C:\\Users\\Ivan\\AppData\\Local\\Hex Launcher\\hex-launcher.exe"); data "D:\\Ivan's data\\hex"
[    10 ms] env user: Ivan S-1-5-21-1111111111-2222222222-333333333-1001 (built-in Administrator: false)
[    11 ms] detect == Steam: launcher found (exe C:\Program Files (x86)\Steam\steam.exe); result: 12 games, 3 installed; entries read 5, dropped 2
[    12 ms] detect   library folder: E:\My Private Games\SteamLibrary [exists]
[    13 ms] detect   manifest: \\NAS\ivan\games, old [missing]
[    14 ms] detect   library folder /run/media/ivan/Games cannot be read (PermissionDenied)
[    15 ms] detect   data: %USERPROFILE%\Saved Games\X, Y [exists]
[    16 ms] play steam:782330: starting DOOM Eternal -> failed: C:\Games\Doom, the best\DOOMEternalx64vk.exe: Access is denied. (os error 5)
[    17 ms] game steam:782330: running
[    18 ms] game epic:notInLibraryAnyMore123: session 40 s recorded
[    19 ms] play custom:my secret game: no launch command: Моя тайная игра
[    20 ms] stage steam:782330: Other window in front: DOOM Eternal Launcher 1920x1080 100% at 900 ms
[    21 ms] stage steam:782330: game processes: [DOOMEternalx64vk.exe, hades.x86_64, steam.exe] at 1000 ms
[    22 ms] stage steam:782330: Pre window wants the user (REDlauncher Ivan.exe): the launch screen goes below it at 5 ms
[    23 ms] sync: ivan-pc.json: cannot write "Z:\\FamilyCloud\\Hex Launcher\\ivan-pc.json"
[    24 ms] sync: folder FamilyCloud on steamdeck.local did not answer (192.168.1.77:445), steamdeck is off
[    25 ms] accounts: signed in as ivan_the_gamer <ivan.petrov+games@example.co.uk>, id 76561198012345678
[    26 ms] account sync epic failed: http (Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U)
[    27 ms] request https://api.example.com/v1/users/ivan?key=ABCDEF0123456789ABCDEF0123456789&token=qwerty failed
[    28 ms] cookie: sessionid=abc; refresh_token=short1, password: hunter2
[    29 ms] ui error: TypeError: x is undefined at http://tauri.localhost/js/views/grid.js:12:5 (Assassin's Creed Valhalla)
[    30 ms] ui error: collection Стыдное: NieRAutomata, Лена, baldur's gate 3
[    31 ms] PANIC in thread main at C:\Users\runner\.cargo\registry\src\x\lib.rs:34:9: boom
[    32 ms] opened file:///C:/Users/Ivan/Desktop/Моя%20тайная%20игра.lnk
[    33 ms] started My Hidden Visual Novel.exe with /home/ivan/.config/x y z"#;

    #[test]
    fn a_log_full_of_personal_things_comes_out_clean() {
        let out = Scrubber::new(known()).text(LOG);
        let low = out.to_lowercase();
        for gone in [
            "ivan",
            "лена",
            "doom",
            "assassin",
            "valhalla",
            "nier",
            "automata",
            "baldur",
            "тайная",
            "стыдное",
            "familycloud",
            "steamdeck",
            "nas",
            "private",
            "saved games",
            "hades",
            "redlauncher",
            "visual novel",
            "notinlibrary",
            "secret game",
            "782330",
            "765611",
            "s-1-5-21",
            "example",
            "@",
            "eyj",
            "dozj",
            "abcdef",
            "qwerty",
            "short1",
            "hunter2",
            "sessionid",
            "192.168",
            "445",
            ":\\",
            "/run",
            "/home",
            "users",
            "the best",
            "desktop",
            "y z",
            ".lnk",
        ] {
            assert!(!low.contains(gone), "{gone:?} is still in:\n{out}");
        }
        assert_eq!(out.lines().count(), LOG.lines().count());
    }

    #[test]
    fn what_helps_to_find_the_fault_stays() {
        let out = Scrubber::new(known()).text(LOG);
        for kept in [
            "Hex Launcher 0.4.9 start",
            "result: 12 games, 3 installed; entries read 5, dropped 2",
            "library folder: <path> [exists]",
            "manifest: <path> [missing]",
            "<path> cannot be read (PermissionDenied)",
            "play steam:#1: starting <game> -> failed: <path> (os error 5)",
            "game steam:#1: running",
            "game epic:#1: session 40 s recorded",
            "play custom:#1: no launch command: <game>",
            "Other window in front: <program> 1920x1080 100% at 900 ms",
            "game processes: [<program>, <program>, steam.exe] at 1000 ms",
            "at grid.js:12:5",
            "at <path>/lib.rs:34:9: boom",
        ] {
            assert!(out.contains(kept), "{kept:?} is missing in:\n{out}");
        }
    }

    #[test]
    fn ordinary_lines_are_left_alone() {
        let mut s = Scrubber::new(known());
        for l in [
            "[   120 ms] WebView2 runtime: 131.0.2903.70",
            "[   121 ms] update available: 0.4.9 -> 0.5.0",
            "[   122 ms] window created, profile <path>, no-sandbox false",
            "[   123 ms] background mode on: low priority, EcoQoS, trimmed memory",
            "[   124 ms] WebView2 bootstrapper exit Some(0), installed version Some(\"131.0.2903.70\")",
            "[   125 ms] detect   key: HKLM\\SOFTWARE\\Valve [not found]",
            "[   126 ms] friends steam: timeout and 7 more",
        ] {
            assert_eq!(s.line(l), l);
        }
    }

    #[test]
    fn nothing_hides_in_other_alphabets_or_other_forms() {
        let mut s = Scrubber::new(Known {
            games: ["原神", "ペルソナ5", "검은사막", "Baldur's Gate 3", "Сёстры", "Half-Life"].map(String::from).to_vec(),
            people: vec!["太郎".into()],
            ids: vec!["steam:570".into()],
            ..Default::default()
        });
        for (line, gone) in [
            ("原神を起動しました", "原神"),
            ("ゲーム「ペルソナ5」を太郎が開始", "ペルソナ"),
            ("起動ペルソナ5失敗", "ペルソナ"),
            ("太郎さんのPC", "太郎"),
            ("검은사막을 시작", "검은사막"),
            ("ゲームsteam:570を起動", "570"),
            (r"ファイルC:\Users\taro\秘密.txtに書けません", "taro"),
            (r"<C:\Users\taro\x>", "taro"),
            ("保存先/home/taro/x", "taro"),
            ("秘密のゲーム.exeを開始", "秘密"),
            ("パスワード password=秘密abc", "秘密"),
            ("Baldur’s Gate 3 started", "gate"),
            ("Сестры: запуск", "сестры"),
            ("HALF–LIFE", "half"),
            ("Baldur's\u{a0}Gate\u{a0}3", "gate"),
            ("ip=192.168.1.5", "192.168"),
            ("peer:192.168.1.5:445 closed", "192.168"),
            ("адрес:10.0.0.7.", "10.0"),
            ("peer fe80::1c2b:3d4e%12 closed", "1c2b"),
            ("listen [2001:db8::1]:47990", "2001"),
            ("$HOME/Games/Secret Game", "secret"),
            (r"$env:USERPROFILE\Games\Secret", "secret"),
            ("//nas/share/Secret", "nas"),
            (r"open \Device\HarddiskVolume3\Users\taro\a b", "taro"),
            (r"open \??\C:\Users\taro\a b", "taro"),
            (r"..\Games\Secret Game", "secret"),
            ("Cookie: a=b; sid2=qq11; c=zz22", "zz22"),
            (r#"{"password":"hunter2 with space","x":1}"#, "space"),
            (r#"body "{\"password\":\"hunter2 with space\"}""#, "hunter2"),
            ("accessToken=short7 refreshToken: short7", "short7"),
            ("sessionid=short7", "short7"),
            ("пароль: hunter2", "hunter2"),
            ("Токен=hunter2", "hunter2"),
            ("redeemed ABCDE-FGHIJ-12345 now", "fghij"),
        ] {
            let out = s.line(line);
            assert!(!out.to_lowercase().contains(gone), "{line:?} -> {out:?}");
        }
        // and what is around it stays
        assert_eq!(s.line("原神を起動しました"), "<game>を起動しました");
        assert_eq!(s.line("ip=192.168.1.5, port 445"), "ip=<address>, port 445");
        for l in [
            "at 12:34:56 on 2026-12-23",
            "std::fs failed: (os error 5)",
            "a \\n b",
            "Half-measures",
            "exit code: 5",
            "1.2.3 -> 1.2.4",
            "key: not found",
            "session: 3 games",
        ] {
            assert_eq!(s.line(l), l);
        }
    }

    /// Pieces of everything above in any order: no panic, no known name gets through, and a long log does not keep the user waiting.
    #[test]
    fn any_mixture_is_survived_and_quick() {
        const PIECES: [&str; 40] = [
            "DOOM Eternal",
            " ",
            "\\",
            "/",
            ":",
            ".exe",
            "steam:",
            "782330",
            "\"",
            "'",
            "=",
            "token",
            "Ivan",
            "原神",
            "C:\\",
            "://",
            "http",
            "%",
            "$",
            "{",
            "[",
            "](",
            "@",
            ".",
            "..",
            "::",
            "a",
            "İ",
            "ß",
            "é",
            "\u{301}",
            "🎮",
            "\t",
            "bearer ",
            "cookie:",
            " window in front: ",
            "game processes: [",
            " window wants the user (",
            "): ",
            "x.rs:1:",
        ];
        let mut k = known();
        k.games.extend((0..3000).map(|i| format!("Some long title of a game number {i}")));
        k.ids.extend((0..3000).map(|i| format!("steam:{}", 1_000_000 + i)));
        let mut s = Scrubber::new(k);
        let mut seed = 7u32;
        let mut next = |n: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as usize % n
        };
        for _ in 0..4000 {
            let line: String = (0..1 + next(14)).map(|_| PIECES[next(PIECES.len())]).collect();
            let out = s.line(&(line.clone() + " | DOOM Eternal | Ivan"));
            assert!(!out.contains("| DOOM") && !out.contains("| Ivan"), "{line:?} -> {out:?}");
        }
        // what is eight times as long takes eight times as long: against eight short ones, as the speed of the PC of the moment is no measure
        let mut time = |part: usize| {
            let began = hex_platform::cputime::this_thread();
            for _ in 0..part {
                for (piece, n) in
                    [("a.", 100_000), ("steam.exe ", 20_000), ("a:", 100_000), ("C:\\x ", 50_000), ("steam:1 ", 20_000), ("Some long title ", 9000)]
                {
                    assert!(s.line(&piece.repeat(n / part)).chars().count() < 10_000);
                }
                let log = "[    16 ms] play steam:1000005: starting Some long title of a game number 5 -> failed: C:\\Games\\x.exe (os error 5)\n";
                assert!(!s.text(&log.repeat(3000 / part)).contains("long title"));
            }
            (hex_platform::cputime::this_thread() - began).as_secs_f32()
        };
        let (short, long) = (time(8), time(1));
        println!("{short} s, {long} s");
        assert!(long < short * 4.0, "{long} s for one, {short} s for its eighths");
        // a name that the end of a long line cut in two
        let torn = "x ".repeat(LONGEST / 2 - 4) + "DOOM Eternal";
        assert!(!s.line(&torn).contains("DOOM"));
    }

    #[test]
    fn strange_input_does_not_panic() {
        let mut s = Scrubber::new(Known::default());
        for l in ["", ":", "\\\\", "%", "%%\\", "steam:", "steam::", ".exe", "=", "@.", "token=", "bearer ", "İ.exe", "a://", "file://", "/", "~"] {
            s.line(l);
        }
        assert_eq!(s.text("a\nb"), "a\nb");
    }
}
