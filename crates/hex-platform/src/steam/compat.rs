//! Which Proton Steam uses for one game: `CompatToolMapping` in `config/config.vdf`, and the versions that are installed.
//!
//! ```text
//! "InstallConfigStore" { "Software" { "Valve" { "Steam" {
//!     "CompatToolMapping"
//!     {
//!         "0"        { "name" "proton_experimental"  "config" ""  "priority" "75" }    for all games
//!         "1145360"  { "name" "GE-Proton9-20"        "config" ""  "priority" "250" }   for this one
//! ```
//! No entry for a game: Steam decides. The file holds much more than that, a sign-in among it, so nothing else of it is looked at and
//! every other byte stays as it is. Pure text in, text out; `installed` only reads.

use crate::vdf::{self, Vdf};
use std::cmp::Ordering;
use std::path::{Path, PathBuf};

const PATH: [&str; 5] = ["InstallConfigStore", "Software", "Valve", "Steam", "CompatToolMapping"];
/// The app whose facts name Valve's own versions ("Steam Play 2.0 Manifests").
const PLAY: u32 = 891_390;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tool {
    /// As Steam writes it into its settings.
    pub name: String,
    pub label: String,
}

// ------------------------------------------------------------------ the setting

/// The version chosen for a game; an empty name is none.
pub fn chosen(text: &str, appid: u32) -> Option<String> {
    let v = vdf::parse_text(text).ok()?;
    let name = v.path(&PATH)?.get(&appid.to_string())?.get_str("name")?.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// One key of a block: where its lines start and end, and the inside of its own block.
struct Item<'a> {
    key: &'a str,
    start: usize,
    end: usize,
    inside: Option<(usize, usize)>,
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
fn items(text: &str, from: usize, to: usize) -> Option<Vec<Item<'_>>> {
    let b = &text.as_bytes()[..to];
    let mut out = Vec::new();
    let mut i = from;
    while b[i..].iter().any(|c| !c.is_ascii_whitespace()) {
        let (Tok::Str(ks, ke), start, next) = token(b, i)? else { return None };
        let (value, at, mut end) = token(b, next)?;
        let inside = match value {
            Tok::Str(..) => None,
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
        out.push(Item { key: &text[ks..ke], start, end, inside });
        i = end;
    }
    Some(out)
}

fn block(text: &str, at: (usize, usize), key: &str) -> Option<(usize, usize)> {
    items(text, at.0, at.1)?.into_iter().find(|i| i.key.eq_ignore_ascii_case(key))?.inside
}

/// The start of the line `i` is on, when only blanks stand before it there.
fn line_start(text: &str, i: usize) -> usize {
    let from = text[..i].rfind('\n').map_or(0, |n| n + 1);
    if text[from..i].trim().is_empty() {
        from
    } else {
        i
    }
}

fn entry(appid: u32, tool: &str, eol: &str) -> String {
    let t = "\t".repeat(PATH.len());
    [format!("\"{appid}\""), "{".into(), format!("\t\"name\"\t\t\"{tool}\""), "\t\"config\"\t\t\"\"".into(), "\t\"priority\"\t\t\"250\"".into(), "}".into()]
        .iter()
        .map(|l| format!("{t}{l}{eol}"))
        .collect()
}

/// Letters, digits and what the names of the known versions hold. They come from files anybody can put there.
fn valid(tool: &str) -> bool {
    !tool.is_empty() && tool.len() <= 100 && tool.chars().all(|c| c.is_alphanumeric() || " .-_+()".contains(c))
}

/// The text with this version for this game, `None`: as Steam decides. Everything else is kept byte for byte. No answer when the file is
/// not what it should be: then it must stay as it is.
pub fn with_choice(text: &str, appid: u32, tool: Option<&str>) -> Option<String> {
    if tool.is_some_and(|t| !valid(t)) || appid == 0 {
        return None;
    }
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let from = if text.starts_with('\u{feff}') { 3 } else { 0 };
    let steam = PATH[..4].iter().try_fold((from, text.len()), |at, k| block(text, at, k))?;
    let (id, mut out) = (appid.to_string(), text.to_string());
    // an entry with its line end
    let lines = |i: &Item| (line_start(text, i.start), i.end + if text[i.end..].starts_with(eol) { eol.len() } else { 0 });
    if let Some(map) = block(text, steam, PATH[4]) {
        let old: Vec<(usize, usize)> = items(text, map.0, map.1)?.iter().filter(|i| i.key == id).map(lines).collect();
        for (a, b) in old.iter().rev() {
            out.replace_range(*a..*b, "");
        }
        if let Some(t) = tool {
            let at = old.first().map_or_else(|| line_start(text, map.1), |o| o.0);
            out.insert_str(at, &entry(appid, t, eol));
        }
    } else if let Some(t) = tool {
        let tabs = "\t".repeat(PATH.len() - 1);
        let new = format!("{tabs}\"{}\"{eol}{tabs}{{{eol}{}{tabs}}}{eol}", PATH[4], entry(appid, t, eol));
        out.insert_str(line_start(text, steam.1), &new);
    }
    // the edit is read again as Steam would read it: this game has what was asked for, and nothing else is different
    let rest = |t: &str| vdf::parse_text(t).ok().map(|v| without(&v, &PATH, &id));
    (chosen(&out, appid).as_deref() == tool && rest(&out)? == rest(text)?).then_some(out)
}

/// The tree without the entry of this game (and without a list that is empty then).
fn without(v: &Vdf, path: &[&str], id: &str) -> Vdf {
    let Vdf::Obj(kids) = v else { return v.clone() };
    let Some((first, more)) = path.split_first() else { return Vdf::Obj(kids.iter().filter(|(k, _)| k != id).cloned().collect()) };
    let mut seen = false;
    let cut = kids.iter().map(|(k, x)| {
        let on_path = !seen && k.eq_ignore_ascii_case(first);
        seen |= on_path;
        (k.clone(), if on_path { without(x, more, id) } else { x.clone() })
    });
    Vdf::Obj(cut.collect::<Vec<_>>().into_iter().filter(|(k, x)| !(more.is_empty() && k.eq_ignore_ascii_case(first) && x.children().is_empty())).collect())
}

// ------------------------------------------------------------------ what is installed

fn small(p: &Path) -> Option<String> {
    std::fs::metadata(p).ok().filter(|m| m.is_file() && m.len() < 1 << 20)?;
    Some(String::from_utf8_lossy(&std::fs::read(p).ok()?).into_owned())
}

fn for_windows_games(t: &Vdf) -> bool {
    t.get_str("from_oslist").is_some_and(|o| o.split(',').any(|o| o.trim() == "windows"))
}

/// Valve's versions out of the facts about [`PLAY`]: app number and tool.
fn valves(play: &Vdf) -> Vec<(u32, Tool)> {
    let tools = play.path(&["extended", "compat_tools"]).map(Vdf::children).unwrap_or_default();
    let one = |(name, t): &(String, Vdf)| {
        let id = t.get_u64("appid").and_then(|n| u32::try_from(n).ok())?;
        (for_windows_games(t) && valid(name)).then(|| (id, Tool { name: name.clone(), label: t.get_str("display_name").unwrap_or(name).to_string() }))
    };
    tools.iter().filter_map(one).collect()
}

/// `steamapps` of every library of this Steam.
fn libraries(root: &Path) -> Vec<PathBuf> {
    let mut out = vec![root.join("steamapps")];
    let list = small(&root.join("steamapps/libraryfolders.vdf")).and_then(|t| vdf::parse_text(&t).ok());
    for (_, l) in list.as_ref().and_then(|v| v.get("libraryfolders")).map(Vdf::children).unwrap_or_default() {
        out.extend(l.get_str("path").or(l.as_str()).map(|p| Path::new(p).join("steamapps")));
    }
    out
}

/// A version of Valve's is an app of Steam with a start script in its folder.
fn is_here(libs: &[PathBuf], appid: u32) -> bool {
    libs.iter().any(|l| {
        let dir = small(&l.join(format!("appmanifest_{appid}.acf")))
            .and_then(|t| vdf::parse_text(&t).ok()?.get("AppState")?.get_str("installdir").map(str::to_string));
        dir.is_some_and(|d| l.join("common").join(d).join("proton").is_file())
    })
}

/// Versions of others: a folder each, with a `compatibilitytool.vdf`.
fn others(dir: &Path) -> Vec<Tool> {
    let mut out = Vec::new();
    for d in std::fs::read_dir(dir).into_iter().flatten().flatten().take(200) {
        let Some(v) = small(&d.path().join("compatibilitytool.vdf")).and_then(|t| vdf::parse_text(&t).ok()) else { continue };
        for (name, t) in v.path(&["compatibilitytools", "compat_tools"]).map(Vdf::children).unwrap_or_default() {
            if for_windows_games(t) && valid(name) {
                out.push(Tool { name: name.clone(), label: t.get_str("display_name").filter(|l| !l.trim().is_empty()).unwrap_or(name).to_string() });
            }
        }
    }
    out
}

/// "Proton 10.0" is newer than "Proton 9.0": numbers count as numbers.
fn by_version(a: &str, b: &str) -> Ordering {
    let key = |s: &str| {
        let mut k: Vec<(u64, String)> = Vec::new();
        for c in s.to_lowercase().chars() {
            match (c.to_digit(10), k.last_mut()) {
                (Some(d), Some((n, w))) if w.is_empty() => *n = n.saturating_mul(10).saturating_add(d.into()),
                (Some(d), _) => k.push((d.into(), String::new())),
                (None, Some((_, w))) if !w.is_empty() => w.push(c),
                (None, _) => k.push((0, c.into())),
            }
        }
        k
    };
    key(a).cmp(&key(b))
}

/// The versions Steam can start Windows games with, as it names them: Valve's, then those of others, the newest first. `folders`: where
/// Steam looks for the latter.
pub fn installed(root: &Path, folders: &[PathBuf]) -> Vec<Tool> {
    let libs = libraries(root);
    let mut own = super::app_info(root, PLAY).map(|p| valves(&p)).unwrap_or_default();
    own.retain(|(id, _)| is_here(&libs, *id));
    let mut own: Vec<Tool> = own.into_iter().map(|(_, t)| t).collect();
    let mut more: Vec<Tool> = folders.iter().flat_map(|d| others(d)).collect();
    own.sort_by(|a, b| by_version(&b.label, &a.label));
    more.sort_by(|a, b| by_version(&b.label, &a.label));
    let mut out: Vec<Tool> = Vec::new();
    for t in own.into_iter().chain(more) {
        if !out.iter().any(|o| o.name == t.name) {
            out.push(t);
        }
    }
    out
}

/// Steam plays the Windows version of an installed game: it was asked to, has done so already, or there is no other. `steamapps`: where
/// the game is.
pub fn plays_windows(root: &Path, steamapps: &Path, appid: u32) -> bool {
    if steamapps.join("compatdata").join(appid.to_string()).is_dir() {
        return true;
    }
    super::app_info(root, appid)
        .is_some_and(|i| i.path(&["common", "oslist"]).and_then(Vdf::as_str).is_some_and(|l| !l.split(',').any(|o| o.trim() == "linux")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "\"InstallConfigStore\"\n{\n\t\"Software\"\n\t{\n\t\t\"valve\"\n\t\t{\n\t\t\t\"Steam\"\n\t\t\t{\n\t\t\t\t\"AutoUpdateWindowEnabled\"\t\t\"0\"\n\t\t\t\t\"CompatToolMapping\"\n\t\t\t\t{\n\t\t\t\t\t\"0\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"name\"\t\t\"proton_experimental\"\n\t\t\t\t\t\t\"config\"\t\t\"\"\n\t\t\t\t\t\t\"priority\"\t\t\"75\"\n\t\t\t\t\t}\n\t\t\t\t\t\"570\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"name\"\t\t\"proton_9\"\n\t\t\t\t\t\t\"config\"\t\t\"noesync\"\n\t\t\t\t\t\t\"priority\"\t\t\"250\"\n\t\t\t\t\t\t\"later\"\t\t\"x\"\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t\t\"odd \\\"key\\\" }\"\t\t\"C:\\\\a { b\"\n\t\t\t}\n\t\t}\n\t}\n\t\"Music\"\n\t{\n\t}\n}\n";

    #[test]
    fn a_choice_is_set_changed_and_taken_back_without_a_trace() {
        assert_eq!((chosen(FILE, 570).as_deref(), chosen(FILE, 57)), (Some("proton_9"), None));
        let on = with_choice(FILE, 1145360, Some("GE-Proton9-20")).unwrap();
        assert_eq!(chosen(&on, 1145360).as_deref(), Some("GE-Proton9-20"));
        assert_eq!(chosen(&on, 570).as_deref(), Some("proton_9"));
        assert!(on.contains("\t\t\t\t\t\"1145360\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"name\"\t\t\"GE-Proton9-20\"\n\t\t\t\t\t\t\"config\"\t\t\"\"\n\t\t\t\t\t\t\"priority\"\t\t\"250\"\n\t\t\t\t\t}\n\t\t\t\t}\n"));
        assert_eq!(with_choice(&on, 1145360, None).as_deref(), Some(FILE), "byte for byte");
        let other = with_choice(&on, 1145360, Some("proton_9")).unwrap();
        assert_eq!(other, on.replace("GE-Proton9-20", "proton_9"));
        let gone = with_choice(FILE, 570, None).unwrap();
        assert!(chosen(&gone, 570).is_none() && gone.contains("proton_experimental") && gone.contains("odd \\\"key\\\" }"));
        assert_eq!(with_choice(FILE, 57, None).as_deref(), Some(FILE));
    }

    #[test]
    fn line_ends_and_a_missing_list() {
        let dos = FILE.replace('\n', "\r\n");
        let on = with_choice(&dos, 7, Some("proton_9")).unwrap();
        assert!(!on.replace("\r\n", "").contains('\n'));
        assert_eq!(with_choice(&on, 7, None).unwrap(), dos);
        let bare =
            "\"InstallConfigStore\"\n{\n\t\"Software\"\n\t{\n\t\t\"Valve\"\n\t\t{\n\t\t\t\"Steam\"\n\t\t\t{\n\t\t\t\t\"a\"\t\t\"1\"\n\t\t\t}\n\t\t}\n\t}\n}\n";
        let on = with_choice(bare, 7, Some("proton_9")).unwrap();
        assert_eq!(chosen(&on, 7).as_deref(), Some("proton_9"));
        assert!(on.contains("\t\t\t\t\"CompatToolMapping\"\n\t\t\t\t{\n\t\t\t\t\t\"7\"\n"));
        assert_eq!(with_choice(bare, 7, None).as_deref(), Some(bare));
        let line = "\"InstallConfigStore\" { \"Software\" { \"Valve\" { \"Steam\" { \"CompatToolMapping\" { \"7\" { \"name\" \"a\" } } } } } }";
        assert_eq!(chosen(&with_choice(line, 8, Some("b")).unwrap(), 8).as_deref(), Some("b"), "all in one line");
    }

    #[test]
    fn a_file_that_is_not_what_it_should_be_is_not_edited() {
        for bad in ["", "\"InstallConfigStore\"", "{}", "\"InstallConfigStore\" { \"Software\" { } }", "junk", &FILE[..FILE.len() - 3], &FILE[..300]] {
            assert_eq!(with_choice(bad, 7, Some("proton_9")), None, "{bad:?}");
        }
        for name in ["", "a\"b", "a\\b", "a\nb", "{"] {
            assert_eq!(with_choice(FILE, 7, Some(name)), None, "{name:?}");
        }
        for i in (0..FILE.len()).step_by(7) {
            let _ = with_choice(&FILE[..i], 570, None);
        }
    }

    #[test]
    fn versions_that_are_there() {
        let d = std::env::temp_dir().join(format!("hexplat-compat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let put = |p: &str, t: &str| {
            let p = d.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        };
        let tool = |n: &str, l: &str, from: &str| {
            format!("\"compatibilitytools\" {{ \"compat_tools\" {{ \"{n}\" {{ \"install_path\" \".\" \"display_name\" \"{l}\" \"from_oslist\" \"{from}\" \"to_oslist\" \"linux\" }} }} }}")
        };
        put("c/a/compatibilitytool.vdf", &tool("GE-Proton9-20", "GE-Proton9-20", "windows"));
        put("c/b/compatibilitytool.vdf", &tool("GE-Proton10-3", "", "windows"));
        put("c/n/compatibilitytool.vdf", &tool("native", "Native", "linux"));
        put("c/x/compatibilitytool.vdf", "\"compat");
        put("c/readme.txt", "x");
        let names = |v: Vec<Tool>| v.into_iter().map(|t| t.label).collect::<Vec<_>>();
        assert_eq!(names(installed(&d, &[d.join("c"), d.join("none")])), ["GE-Proton10-3", "GE-Proton9-20"]);

        let play = vdf::parse_text("\"extended\" { \"compat_tools\" { \"proton_9\" { \"appid\" \"2805730\" \"display_name\" \"Proton 9.0-4\" \"from_oslist\" \"windows\" } \"sniper\" { \"appid\" \"1628350\" \"from_oslist\" \"linux\" } } }").unwrap();
        assert_eq!(valves(&play), [(2805730, Tool { name: "proton_9".into(), label: "Proton 9.0-4".into() })]);
        put("steamapps/appmanifest_2805730.acf", "\"AppState\" { \"appid\" \"2805730\" \"installdir\" \"Proton 9.0\" }");
        assert!(!is_here(&libraries(&d), 2805730), "only its entry");
        put("steamapps/common/Proton 9.0/proton", "#!");
        assert!(is_here(&libraries(&d), 2805730));
        assert!(!plays_windows(&d, &d.join("steamapps"), 7));
        std::fs::create_dir_all(d.join("steamapps/compatdata/7")).unwrap();
        assert!(plays_windows(&d, &d.join("steamapps"), 7));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_newest_version_comes_first() {
        let mut v = ["Proton 9.0-4", "Proton 10.0-2", "Proton Experimental", "Proton 8.0-5"];
        v.sort_by(|a, b| by_version(b, a));
        assert_eq!(v, ["Proton Experimental", "Proton 10.0-2", "Proton 9.0-4", "Proton 8.0-5"]);
    }
}
