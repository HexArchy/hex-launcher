//! Can two people play a game together when they have it on different platforms? Pure rules over what PCGamingWiki says; what it
//! does not say stays "unknown".
//!
//! How the wiki's fields are read (its editing guide, "Network"): `crossplay` is about device families, so
//! - `true` / `always on`: every PC version plays with the platforms listed. A limit to one store or mode has to be entered as
//!   `limited`, so all PC versions share one pool of players then.
//! - `limited`: the note says which version or mode. Only the plain "<Store> version only" is understood; else the note is shown.
//! - `false`: not with consoles. It says nothing about two PC stores.
//!
//! Not used: Steam's "Cross-Platform Multiplayer" mark. It is set for Windows with Linux as well (Counter-Strike 2) and missing on
//! games with crossplay (HELLDIVERS 2). Shared progress between platforms is another thing and is not looked at.

use crate::extras::{fields, split_top, templates};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Cross {
    On,
    Limited,
    Off,
    #[default]
    Unknown,
}

/// Multiplayer facts of one wiki page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Net {
    pub online: Option<bool>,
    pub cross: Cross,
    /// Crossplay with an Xbox console is named.
    pub xbox: bool,
    /// Platform the crossplay is limited to.
    pub only: Option<String>,
    /// The wiki's note, as plain text (English).
    pub note: Option<String>,
    /// PC stores that sell it (Hex's platform ids).
    pub stores: Vec<String>,
    /// Platform -> account its version needs; empty text: some account, no name given. `*`: for crossplay.
    pub accounts: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Together,
    /// Only when both have it on `store`.
    SameStore,
    /// Not with a console; the friend's Xbox account may still be used on a PC.
    NoConsole,
    /// Some modes or versions only, see `note`.
    Limited,
    NoOnline,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Verdict {
    pub kind: Kind,
    pub store: Option<String>,
    pub account: Option<String>,
    pub note: Option<String>,
}

fn store_id(name: &str) -> Option<&'static str> {
    Some(match name.trim().to_lowercase().as_str() {
        "steam" => "steam",
        "epic" | "epic games store" => "epic",
        "microsoft store" | "xbox" | "windows store" => "xbox",
        "ea app" | "ea" | "origin" => "ea",
        "gog" | "gog.com" => "gog",
        "ubisoft store" | "ubisoft" | "ubisoft connect" | "uplay" => "ubisoft",
        "battle.net" => "battlenet",
        _ => return None,
    })
}

/// Longer notes are cut: 220 characters of one are shown, and anybody can edit the page.
const NOTE_MAX: usize = 4000;

/// Wiki markup -> plain text: no references, templates or tags; links keep their words.
fn plain(raw: &str) -> String {
    let mut s = String::new();
    let mut rest = raw.char_indices().nth(NOTE_MAX).map_or(raw, |(at, _)| &raw[..at]);
    while !rest.is_empty() {
        if rest.get(..4).is_some_and(|t| t.eq_ignore_ascii_case("<ref")) {
            let tag = rest.find('>').map_or(rest.len(), |i| i + 1);
            let end = if rest[..tag].ends_with("/>") { tag } else { rest.to_ascii_lowercase().find("</ref>").map_or(rest.len(), |i| i + 6) };
            rest = &rest[end..];
        } else if rest.starts_with('<') {
            s.push(' ');
            rest = &rest[rest.find('>').map_or(rest.len(), |i| i + 1)..];
        } else if rest.starts_with("{{") {
            let (mut depth, mut i) = (0usize, 0usize);
            loop {
                if rest[i..].starts_with("{{") {
                    depth += 1;
                    i += 2;
                } else if rest[i..].starts_with("}}") {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else if let Some(c) = rest[i..].chars().next() {
                    i += c.len_utf8();
                } else {
                    break;
                }
            }
            rest = &rest[i..];
        } else if rest.starts_with("[[") {
            let end = rest.find("]]").unwrap_or(rest.len());
            s.push_str(rest[2..end].rsplit('|').next().unwrap_or(""));
            rest = &rest[(end + 2).min(rest.len())..];
        } else if let Some(r) = rest.strip_prefix("''") {
            rest = r.trim_start_matches('\'');
        } else {
            let c = rest.chars().next().unwrap_or(' ');
            s.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// "Requires a SHiFT account." -> "SHiFT". Only a sentence that says the account is needed, only a name in capitals.
fn account_name(text: &str) -> Option<String> {
    let t = plain(text);
    for sentence in t.split(". ") {
        let low = sentence.to_lowercase();
        if !(low.contains("requir") || low.contains("needed") || low.contains("must "))
            || ["not requir", "no longer", "optional"].iter().any(|n| low.contains(n))
        {
            continue;
        }
        let words: Vec<&str> = sentence.split_whitespace().collect();
        for at in words.iter().enumerate().filter(|(_, w)| w.trim_matches(|c: char| !c.is_alphanumeric()) == "account").map(|(i, _)| i) {
            let name = words[..at].iter().rev().take_while(|w| w.chars().any(char::is_uppercase) && !w.ends_with([',', ';'])).copied().collect::<Vec<_>>();
            let mut name: Vec<&str> = name.into_iter().rev().collect();
            while name.first().is_some_and(|w| matches!(w.to_lowercase().as_str(), "a" | "an" | "the" | "your" | "requires" | "require")) {
                name.remove(0);
            }
            let name = name.join(" ");
            if !name.is_empty() && name.len() <= 40 {
                return Some(name);
            }
        }
    }
    None
}

/// "Available in the Microsoft Store version only" -> xbox.
fn only_store(note: &str) -> Option<String> {
    let low = note.to_lowercase();
    let t = low.trim().trim_end_matches('.');
    let t = t.strip_prefix("available ").unwrap_or(t);
    let t = t.strip_prefix("in ").or_else(|| t.strip_prefix("for ")).or_else(|| t.strip_prefix("on ")).unwrap_or(t);
    let t = t.strip_prefix("the ").unwrap_or(t);
    let name = t.strip_suffix(" only")?;
    store_id(name.strip_suffix(" version").unwrap_or(name)).map(str::to_string)
}

pub fn parse(wt: &str) -> Net {
    let f = fields(wt);
    let get = |k: &str| f.get(k).map(|v| v.trim().to_lowercase()).unwrap_or_default();
    let modes = templates(wt, "Infobox game/row/taxonomy/modes").first().and_then(|t| split_top(t).get(1).map(|m| m.trim().to_lowercase()));
    let online = match get("online play").as_str() {
        "true" | "limited" => Some(true),
        "false" => Some(false),
        // no multiplayer table at all, and the page's own summary says it is a game for one
        "" if modes.as_deref() == Some("singleplayer") => Some(false),
        _ => None,
    };
    let cross = match get("crossplay").as_str() {
        "true" | "always on" => Cross::On,
        "limited" => Cross::Limited,
        "false" => Cross::Off,
        _ => Cross::Unknown,
    };
    let note = f.get("crossplay notes").map(|n| plain(n)).filter(|n| !n.is_empty());
    let mut net = Net { online, cross, xbox: get("crossplay platforms").contains("xbox"), ..Net::default() };
    if cross == Cross::Limited {
        net.only = note.as_deref().and_then(only_store);
    }
    if let Some(a) = note.as_deref().and_then(account_name) {
        net.accounts.insert("*".into(), a);
    }
    for t in templates(wt, "Availability/row") {
        let p = split_top(t);
        let Some(id) = p.get(1).and_then(|s| store_id(s)) else { continue };
        if !net.stores.iter().any(|s| s == id) {
            net.stores.push(id.to_string());
        }
        if p.get(3).is_some_and(|d| d.split(',').any(|x| x.trim().eq_ignore_ascii_case("account"))) {
            let name = p.get(4).and_then(|n| account_name(n)).unwrap_or_default();
            net.accounts.entry(id.to_string()).or_insert(name);
        }
    }
    net.note = note.map(|n| if n.chars().count() > 220 { n.chars().take(219).collect::<String>() + "…" } else { n });
    net
}

/// My copy on `mine`, the friend's account on `friend` (platform ids; `xbox` is a console or a PC, nobody says which).
pub fn judge(mine: &str, friend: &str, net: Option<&Net>) -> Verdict {
    let v = |kind| Verdict { kind, store: None, account: None, note: None };
    let on_store = |s: &str| Verdict { store: Some(s.to_string()), ..v(Kind::SameStore) };
    let Some(n) = net else { return v(Kind::Unknown) };
    let together = || Verdict {
        // what the note about crossplay asks for is not needed inside one store
        account: ["*", mine, friend].iter().filter(|k| **k != "*" || mine != friend).find_map(|k| n.accounts.get(*k)).cloned(),
        ..v(Kind::Together)
    };
    if n.online == Some(false) {
        return v(Kind::NoOnline);
    }
    if mine == friend && mine != "xbox" {
        return if n.online == Some(true) { together() } else { v(Kind::Unknown) };
    }
    // the friend's store does not sell the game for PC
    if friend != "xbox" && n.stores.iter().any(|s| s == mine) && !n.stores.iter().any(|s| s == friend) {
        return on_store(mine);
    }
    match n.cross {
        // the note may take something back ("online will follow"), so it is shown
        Cross::On if friend != "xbox" || n.xbox => Verdict { note: n.note.clone(), ..together() },
        Cross::Limited => match n.only.as_deref() {
            Some(s) if s == mine && s == friend => together(),
            Some(s) if s == friend => on_store(s),
            Some(s) if s == mine => on_store(friend),
            Some(_) => v(Kind::Unknown),
            None => Verdict { note: n.note.clone(), ..v(Kind::Limited) },
        },
        Cross::Off if friend == "xbox" => v(Kind::NoConsole),
        _ => v(Kind::Unknown),
    }
}

/// Which pair to offer: the surest first.
pub fn rank(v: &Verdict, same: bool) -> i32 {
    let base = match v.kind {
        Kind::Together => 60,
        Kind::Limited => 40,
        Kind::Unknown => 30,
        Kind::SameStore => 20,
        Kind::NoConsole => 10,
        Kind::NoOnline => 0,
    };
    base + if same { 5 } else { 0 } - i32::from(v.account.is_some()) * 2
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(net: &str, stores: &[(&str, &str, &str)]) -> Net {
        let rows: String = stores.iter().map(|(s, drm, note)| format!("{{{{Availability/row| {s} | 1 | {drm} | {note} | | Windows }}}}\n")).collect();
        parse(&format!("{{{{Availability|\n{rows}}}}}\n{{{{Network/Multiplayer\n{net}\n}}}}\n"))
    }
    fn kind(mine: &str, friend: &str, n: &Net) -> Kind {
        judge(mine, friend, Some(n)).kind
    }

    /// Everybody can edit the wiki: a note without an end costs no more than a normal one.
    #[test]
    fn a_huge_note_is_read_only_as_far_as_it_is_shown() {
        let huge = format!("Requires a SHiFT account. {}", "x".repeat(150_000));
        let from = hex_platform::cputime::this_thread();
        let n = page(&format!("|crossplay = true\n|crossplay notes = {huge}"), &[("Steam", "Account", &huge)]);
        let took = hex_platform::cputime::this_thread() - from;
        assert!(took.as_secs() < 2, "{took:?}");
        assert_eq!(n.accounts.get("steam").map(String::as_str), Some("SHiFT"));
        assert_eq!(n.note.map(|t| t.chars().count()), Some(220));
    }

    #[test]
    fn crossplay_of_one_store_only() {
        // Deep Rock Galactic
        let n = page(
            "|online play = true\n|crossplay            = limited\n|crossplay platforms  = xbox one, xbox series\n|crossplay notes      = Available in the [[Microsoft Store]] version only.<ref>{{Refurl|url=https://x|title=Crossplay Info|date=2024}}</ref>",
            &[("Steam", "Steam", ""), ("Microsoft Store", "Microsoft Store", "")],
        );
        assert_eq!(n.only.as_deref(), Some("xbox"));
        assert_eq!(kind("steam", "steam", &n), Kind::Together);
        assert_eq!(judge("steam", "xbox", Some(&n)).store.as_deref(), Some("xbox"));
        assert_eq!(kind("xbox", "xbox", &n), Kind::Together);
        assert_eq!(judge("xbox", "steam", Some(&n)).store.as_deref(), Some("steam"));
        // the store that does not have it
        assert_eq!(judge("steam", "epic", Some(&n)).store.as_deref(), Some("steam"));
        let n = page("|online play = true\n|crossplay = limited\n|crossplay notes = '''Microsoft Store''' version only.", &[]);
        assert_eq!(n.only.as_deref(), Some("xbox"));
    }

    #[test]
    fn crossplay_everywhere_with_an_account() {
        // Rocket League
        let n = page(
            "|online play = true\n|crossplay = true\n|crossplay platforms = Nintendo Switch, PlayStation 4, Xbox One\n|crossplay notes = <ref>x</ref>",
            &[
                ("Epic Games Store", "drm-free", ""),
                ("Steam", "Steam, Account", "[[Store:Epic Games Store|Epic Games]] account is required since September 16, 2020.<ref>{{Refurl|url=u}}</ref>"),
            ],
        );
        for f in ["steam", "epic", "xbox"] {
            let v = judge("steam", f, Some(&n));
            assert_eq!((v.kind, v.account.as_deref()), (Kind::Together, Some("Epic Games")), "{f}");
        }
        assert_eq!(judge("epic", "xbox", Some(&n)).account, None);
        let n = page("|online play = true\n|crossplay = true\n|crossplay platforms = Xbox One\n|crossplay notes = Requires a SHiFT account.", &[]);
        assert_eq!(judge("steam", "epic", Some(&n)).account.as_deref(), Some("SHiFT"));
        assert_eq!(judge("steam", "steam", Some(&n)).account, None);
        // phones only: nothing about an Xbox
        let n = page("|online play = true\n|crossplay = true\n|crossplay platforms = android, ios", &[]);
        assert_eq!((kind("steam", "xbox", &n), kind("steam", "gog", &n)), (Kind::Unknown, Kind::Together));
    }

    #[test]
    fn no_is_about_consoles_and_silence_is_unknown() {
        // Grand Theft Auto V: no consoles, two PC stores are not mentioned
        let n = page("|online play = true\n|crossplay = false", &[("Steam", "", ""), ("Epic Games Store", "", "")]);
        assert_eq!((kind("steam", "xbox", &n), kind("steam", "epic", &n), kind("epic", "epic", &n)), (Kind::NoConsole, Kind::Unknown, Kind::Together));
        assert_eq!(kind("xbox", "xbox", &n), Kind::NoConsole);
        // Valheim: no crossplay row
        let n = page("|online play = true", &[("Steam", "", ""), ("Microsoft Store", "", "")]);
        assert_eq!((kind("steam", "xbox", &n), kind("steam", "steam", &n), kind("xbox", "steam", &n)), (Kind::Unknown, Kind::Together, Kind::Unknown));
        // ARK: some modes
        let n = page("|online play = true\n|crossplay = limited\n|crossplay notes = Dedicated servers only.", &[]);
        assert_eq!(judge("steam", "xbox", Some(&n)).note.as_deref(), Some("Dedicated servers only."));
        assert_eq!(judge("steam", "steam", None).kind, Kind::Unknown);
        assert_eq!(kind("steam", "steam", &page("|online play = hackable", &[])), Kind::Unknown);
    }

    #[test]
    fn games_for_one() {
        let one = parse("{{Infobox game/row/taxonomy/modes             | Singleplayer }}\n");
        assert_eq!(kind("steam", "steam", &one), Kind::NoOnline);
        assert_eq!(parse("{{Infobox game/row/taxonomy/modes | Singleplayer, Multiplayer }}\n").online, None);
        assert_eq!(kind("steam", "epic", &page("|online play = false\n|crossplay = true", &[])), Kind::NoOnline);
    }

    #[test]
    fn text_from_the_wiki_is_plain_and_accounts_are_not_made_up() {
        assert_eq!(plain("A [[Glossary:X|b]] ''c''<br/>d <ref name=\"q\"/>e{{note|{{x}} y}}<ref>z"), "A b c d e");
        assert_eq!(plain("{{open [[x"), "");
        assert_eq!(account_name("The latter requires integration with a Larian account.").as_deref(), Some("Larian"));
        assert_eq!(account_name("A Microsoft account is no longer required."), None);
        assert_eq!(account_name("An account is required."), None);
        assert_eq!(account_name("Linking an EA account is optional."), None);
        // the store row says "account" without a name
        let n = page("|online play = true", &[("Steam", "Steam, account, online", "")]);
        assert_eq!(judge("steam", "steam", Some(&n)).account.as_deref(), Some(""));
    }

    #[test]
    fn the_surest_pair_wins() {
        let v = |k| Verdict { kind: k, store: None, account: None, note: None };
        let with = Verdict { account: Some("X".into()), ..v(Kind::Together) };
        assert!(rank(&v(Kind::Together), true) > rank(&with, true) && rank(&with, false) > rank(&v(Kind::Limited), true));
        assert!(rank(&v(Kind::Unknown), true) > rank(&v(Kind::SameStore), true) && rank(&v(Kind::NoConsole), true) > rank(&v(Kind::NoOnline), true));
    }

    /// Coverage over saved wiki pages: `HEX_WIKI_DIR=<folder of .txt> cargo test -p hex-app coverage -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs saved pages"]
    fn coverage() {
        let dir = std::env::var("HEX_WIKI_DIR").expect("HEX_WIKI_DIR");
        let mut n = [[0u32; 3]; 4];
        for e in std::fs::read_dir(dir).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "txt") && e.file_name() != "all.txt") {
            let net = parse(&std::fs::read_to_string(e.path()).unwrap());
            let pairs = [("steam", "steam"), ("steam", "epic"), ("steam", "xbox"), ("epic", "epic")];
            println!("{:45} {}", e.file_name().to_string_lossy(), pairs.map(|(a, b)| format!("{:?}", judge(a, b, Some(&net)))).join(" | "));
            for (i, (a, b)) in pairs.iter().enumerate() {
                if net.stores.iter().any(|s| s == a) {
                    n[i][if judge(a, b, Some(&net)).kind == Kind::Unknown { 1 } else { 0 }] += 1;
                    n[i][2] += 1;
                }
            }
        }
        println!("answered / unknown / games: steam-steam {:?}, steam-epic {:?}, steam-xbox {:?}, epic-epic {:?}", n[0], n[1], n[2], n[3]);
    }
}
