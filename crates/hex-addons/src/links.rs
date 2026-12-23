//! Links an addon may have opened. Three things a user tells apart are kept apart here:
//!
//! * looking at something: a web page, or a page inside a store's own client. Any addon that may show a tile may point at one;
//! * starting a game the user already has, through its launcher. An addon names the game of the library (`game`, `play`) and Hex starts
//!   it. The launchers' own start links pass only for the addon the user switched that very integration to (`overrides`);
//! * starting a program: not a link at all, see [`crate::programs`].
//!
//! Store links are a list of allowed forms, not a list of bad ones: a link is taken apart, compared, and written again from the known
//! parts. What installs, uninstalls, buys, opens settings or carries a command line has no form here, so no spelling of it can pass.

use url::{Host, Url};

/// Schemes of the stores' clients. A link with one of these that is not an allowed form is [`LinkError::Refused`], anything else `Bad`.
pub const STORE_SCHEMES: [&str; 5] = ["steam", "com.epicgames.launcher", "goggalaxy", "uplay", "battlenet"];
pub const MAX_LINK: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkError {
    /// Not a link Hex knows.
    Bad,
    /// A store's link that does more than show a page.
    Refused,
}

/// What a link must not be, in words for the addon's author.
pub const REFUSED: &str = "this store link does more than show a page. To start a game of the library, name it: { game: \"steam:730\" } on a tile or \
     { play: \"steam:730\" } as an answer (needs games.read). Links that install, uninstall, buy or open settings are never opened";

fn number(s: &str) -> bool {
    !s.is_empty() && s.len() <= 10 && s.bytes().all(|b| b.is_ascii_digit()) && s.parse::<u64>().is_ok_and(|n| n <= u64::from(u32::MAX))
}

fn slug(s: &str) -> bool {
    !s.is_empty() && s.len() <= 120 && !s.starts_with('-') && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// `ru`, `en-US`.
fn locale(s: &str) -> bool {
    let (a, b) = s.split_once('-').map_or((s, None), |(a, b)| (a, Some(b)));
    let word = |x: &str| x.len() == 2 && x.bytes().all(|c| c.is_ascii_alphabetic());
    word(a) && b.is_none_or(word)
}

/// A page inside a store's client, written again from its known parts.
fn page(scheme: &str, path: &[&str]) -> Option<String> {
    let low: Vec<String> = path.iter().map(|s| s.to_ascii_lowercase()).collect();
    let low: Vec<&str> = low.iter().map(String::as_str).collect();
    Some(match (scheme, low.as_slice()) {
        ("steam", ["store"]) => "steam://store".into(),
        ("steam", ["store", n]) if number(n) => format!("steam://store/{n}"),
        ("steam", ["nav", x @ ("games" | "library" | "downloads" | "media")]) => format!("steam://nav/{x}"),
        ("steam", ["nav", "games", x @ ("grid" | "list" | "details")]) => format!("steam://nav/games/{x}"),
        ("steam", ["nav", "games", "details", n]) if number(n) => format!("steam://nav/games/details/{n}"),
        ("steam", ["nav", "library", "app", n]) if number(n) => format!("steam://nav/library/app/{n}"),
        ("com.epicgames.launcher", ["store", rest @ ..]) => {
            let (lang, rest) = match rest {
                [l, more @ ..] if locale(l) => (format!("/{}", path[1]), more),
                more => (String::new(), more),
            };
            let tail = match rest {
                [] => String::new(),
                ["p", s] if slug(s) => format!("/p/{s}"),
                ["product", s] if slug(s) => format!("/product/{s}"),
                ["product", s, "home"] if slug(s) => format!("/product/{s}/home"),
                _ => return None,
            };
            format!("com.epicgames.launcher://store{lang}{tail}")
        }
        ("goggalaxy", ["opengameview", n]) if number(n) => format!("goggalaxy://openGameView/{n}"),
        _ => return None,
    })
}

/// A start link of the integration `builtin`, written again from its known parts. `None` for everything else.
fn start(scheme: &str, rest: &str, builtin: &str) -> Option<String> {
    let low = rest.to_ascii_lowercase();
    match (builtin, scheme) {
        // a number above 32 bits would be one of the user's own shortcuts, that is any program
        ("steam", "steam") => {
            let n = low.strip_prefix("rungameid/").or_else(|| low.strip_prefix("run/"))?;
            number(n).then(|| format!("steam://rungameid/{n}"))
        }
        ("epic", "com.epicgames.launcher") => {
            let quiet = low.ends_with("?action=launch&silent=true");
            let cut = if quiet { "?action=launch&silent=true" } else { "?action=launch" };
            let app = low.strip_suffix(cut)?.strip_prefix("apps/").map(|a| &rest[5..5 + a.len()])?;
            let parts: Vec<String> = app.replace("%3a", ":").replace("%3A", ":").split(':').map(str::to_string).collect();
            let ok = parts.len() <= 3
                && parts.iter().all(|p| !p.is_empty() && p.len() <= 64 && p.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')));
            ok.then(|| format!("com.epicgames.launcher://apps/{}?action=launch{}", parts.join("%3A"), if quiet { "&silent=true" } else { "" }))
        }
        ("ubisoft", "uplay") => {
            let n = low.strip_prefix("launch/")?;
            let n = n.strip_suffix("/0").unwrap_or(n);
            number(n).then(|| format!("uplay://launch/{n}/0"))
        }
        ("battlenet", "battlenet") => {
            let code = rest.trim_end_matches('/');
            (!code.is_empty() && code.len() <= 16 && code.bytes().all(|b| b.is_ascii_alphanumeric())).then(|| format!("battlenet://{code}"))
        }
        _ => None,
    }
}

/// Checks a link and returns the one to open. `answers_for`: the integrations this addon answers for right now.
pub fn check(raw: &str, answers_for: &[String]) -> Result<String, LinkError> {
    if raw.len() > MAX_LINK || raw.chars().any(|c| c.is_control() || c.is_whitespace() || matches!(c, '"' | '\\') || crate::content::is_invisible(c)) {
        return Err(LinkError::Bad);
    }
    let (scheme, rest) = raw.split_once(':').ok_or(LinkError::Bad)?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme == "https" || scheme == "http" {
        let u = Url::parse(raw).map_err(|_| LinkError::Bad)?;
        let named = matches!(u.host(), Some(Host::Domain(d)) if crate::net::valid_host_rule(&d.to_ascii_lowercase()));
        return if named && u.username().is_empty() && u.password().is_none() { Ok(u.to_string()) } else { Err(LinkError::Bad) };
    }
    if !STORE_SCHEMES.contains(&scheme.as_str()) {
        return Err(LinkError::Bad);
    }
    let rest = rest.strip_prefix("//").ok_or(LinkError::Refused)?;
    if let Some(l) = answers_for.iter().find_map(|b| start(&scheme, rest, b)) {
        return Ok(l);
    }
    let path: Vec<&str> = rest.strip_suffix('/').unwrap_or(rest).split('/').collect();
    page(&scheme, &path).ok_or(LinkError::Refused)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(u: &str) -> Result<String, LinkError> {
        check(u, &[])
    }

    #[test]
    fn pages_pass_and_are_written_again() {
        for (given, opened) in [
            ("https://example.com/play?x=1#a", "https://example.com/play?x=1#a"),
            ("steam://store/730", "steam://store/730"),
            ("STEAM://Store/730/", "steam://store/730"),
            ("steam://nav/games", "steam://nav/games"),
            ("steam://nav/games/details/440", "steam://nav/games/details/440"),
            ("com.epicgames.launcher://store/p/hades", "com.epicgames.launcher://store/p/hades"),
            ("com.epicgames.launcher://store/en-US/p/hades-2", "com.epicgames.launcher://store/en-US/p/hades-2"),
            ("goggalaxy://openGameView/1207658924", "goggalaxy://openGameView/1207658924"),
        ] {
            assert_eq!(open(given).as_deref(), Ok(opened), "{given}");
        }
    }

    /// Every form of the stores' clients that does something, plain, in capitals and with each letter or sign written as %XX.
    #[test]
    fn links_that_do_something_never_pass() {
        let bad = [
            "steam://run/730",
            "steam://run/730//-console/",
            "steam://rungameid/730",
            "steam://rungameid/13148236216374591488",
            "steam://runsafe/730",
            "steam://launch/730/dialog",
            "steam://install/730",
            "steam://uninstall/730",
            "steam://validate/730",
            "steam://backup/730",
            "steam://defrag/730",
            "steam://purchase/730",
            "steam://subscriptioninstall/1",
            "steam://installaddon/x",
            "steam://removeaddon/x",
            "steam://open/settings",
            "steam://open/console",
            "steam://settings/account",
            "steam://nav/console",
            "steam://nav/settings",
            "steam://close/friends",
            "steam://exitsteam",
            "steam://flushconfig",
            "steam://forceinputappid/1",
            "steam://controllerconfig/1",
            "steam://connect/1.2.3.4:27015/pw",
            "steam://joinlobby/730/1/2",
            "steam://friends/add/1",
            "steam://openurl/https://example.com",
            "steam://openurl_external/https://example.com",
            "steam://url/StoreAppPage/1",
            "steam://AddNonSteamGame",
            "steam://remoteplay/connect/1.2.3.4",
            "steam://store/730//-applaunch",
            "steam://store/730/../../run/730",
            "steam://store/../run/730",
            "steam://store/730?x=1",
            "steam://store/730#a",
            "steam:run/730",
            "steam:/run/730",
            "steam:///run/730",
            "steam://user@run/730",
            "com.epicgames.launcher://apps/Sugar?action=launch&silent=true",
            "com.epicgames.launcher://apps/Sugar?action=launch",
            "com.epicgames.launcher://apps/Sugar?action=install",
            "com.epicgames.launcher://apps/Sugar?action=uninstall",
            "com.epicgames.launcher://apps/Sugar",
            "com.epicgames.launcher://store/purchase?offers=1-a-b",
            "com.epicgames.launcher://store/purchase",
            "com.epicgames.launcher://store/p/hades?action=install",
            "com.epicgames.launcher://settings",
            "goggalaxy://launchGame/1",
            "goggalaxy://runGame/1",
            "goggalaxy://installGame/1",
            "goggalaxy://openGameView/1/install",
            "goggalaxy://openStoreUrl/www.gog.com/checkout",
            "uplay://launch/1/0",
            "uplay://launch/1/0/-x",
            "uplay://install/1",
            "uplay://uninstall/1",
            "uplay://open/settings",
            "battlenet://Pro",
            "battlenet://install/Pro",
            "battlenet://",
        ];
        for b in bad {
            assert_eq!(open(b), Err(LinkError::Refused), "{b}");
            assert_eq!(open(&b.to_ascii_uppercase()), Err(LinkError::Refused), "{b} in capitals");
            let (scheme, rest) = b.split_once(':').unwrap();
            // the whole rest encoded, encoded twice, and every single position
            let all: String = rest.trim_start_matches('/').bytes().map(|c| format!("%{c:02x}")).collect();
            for enc in [format!("{scheme}://{all}"), format!("{scheme}://{}", all.replace('%', "%25"))] {
                assert!(open(&enc).is_err() || rest == "//", "{enc}");
            }
            for (i, c) in rest.char_indices() {
                let one = format!("{scheme}:{}%{:02X}{}", &rest[..i], c as u32, &rest[i + 1..]);
                assert!(open(&one).is_err(), "{one}");
            }
        }
    }

    #[test]
    fn other_schemes_and_odd_web_addresses_are_not_links() {
        for b in [
            "javascript:alert(1)",
            "file:///c:/Windows/System32/calc.exe",
            "ms-settings:",
            "itch://install?game_id=1",
            "origin2://game/launch/?offerIds=1",
            "heroic://launch/x",
            "http://127.0.0.1/x",
            "https://localhost/",
            "https://u:p@example.com/",
            "ftp://example.com/",
            "steam://store/1 --x",
            "steam://store/1\u{202e}",
            "steam://store\\1",
            "cmd.exe",
            "",
        ] {
            assert_eq!(open(b), Err(LinkError::Bad), "{b}");
        }
        assert_eq!(open(&format!("https://example.com/{}", "a".repeat(600))), Err(LinkError::Bad));
    }

    #[test]
    fn an_integration_an_addon_answers_for_may_start_its_own_games_only() {
        let by = |b: &str, u: &str| check(u, &[b.to_string()]);
        assert_eq!(by("steam", "steam://run/730").unwrap(), "steam://rungameid/730");
        assert_eq!(
            by("epic", "com.epicgames.launcher://apps/Sugar?action=launch&silent=true").unwrap(),
            "com.epicgames.launcher://apps/Sugar?action=launch&silent=true"
        );
        assert_eq!(
            by("epic", "com.epicgames.launcher://apps/ns%3Aitem%3aApp?action=launch").unwrap(),
            "com.epicgames.launcher://apps/ns%3Aitem%3AApp?action=launch"
        );
        assert_eq!(by("ubisoft", "uplay://launch/57/0").unwrap(), "uplay://launch/57/0");
        assert_eq!(by("battlenet", "battlenet://Pro").unwrap(), "battlenet://Pro");
        for (b, u) in [
            ("epic", "steam://run/730"),
            ("steam", "steam://run/730//-console"),
            ("steam", "steam://rungameid/13148236216374591488"),
            ("steam", "steam://install/730"),
            ("epic", "com.epicgames.launcher://apps/Sugar?action=install"),
            ("epic", "com.epicgames.launcher://apps/a%2Fb?action=launch"),
            ("epic", "com.epicgames.launcher://apps/Sugar?action=uninstall&x=?action=launch"),
            ("ubisoft", "uplay://uninstall/57"),
            ("ubisoft", "uplay://launch/57/0/-x"),
            ("battlenet", "battlenet://install/Pro"),
        ] {
            assert_eq!(by(b, u), Err(LinkError::Refused), "{b} {u}");
        }
        assert_eq!(by("steam", "steam://store/1").unwrap(), "steam://store/1", "pages stay pages");
    }
}
