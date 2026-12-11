//! Decides what the sign-in window may do with each navigation. Pure, no Tauri: the app wires `decide` into `on_navigation`.
use crate::hosts::login_host_allowed;
use crate::util::urlencode;
use hex_core::Source;
use url::Url;

/// Fake host the page-side helper scripts navigate to in order to hand a value to Rust. The navigation is always cancelled,
/// nothing is ever requested from it.
pub const BRIDGE_HOST: &str = "hex.invalid";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Capture {
    /// OAuth authorization code (Epic, GOG). Never log it.
    Code(String),
    /// Bearer token sniffed on the page (EA).
    Token(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NavDecision {
    /// Let the window load it.
    Allow,
    /// Cancel the navigation and finish the sign-in with this value.
    Capture(Capture),
    /// Cancel the navigation and open the URL in the default browser (not a store host).
    External,
    /// Cancel and ignore (unsafe scheme, unparsable).
    Block,
}

pub fn decide(store: Source, url: &str) -> NavDecision {
    if url == "about:blank" {
        return NavDecision::Allow;
    }
    let Ok(u) = Url::parse(url) else { return NavDecision::Block };
    let host = u.host_str().unwrap_or("").to_ascii_lowercase();
    let pair = |k: &str| u.query_pairs().find(|(a, _)| a == k).map(|(_, v)| v.into_owned()).filter(|v| !v.is_empty());

    // page helper -> Rust channel
    if host == BRIDGE_HOST {
        return match (u.path(), pair("kind").as_deref()) {
            ("/capture", Some("epic")) if store == Source::Epic => pair("code").map_or(NavDecision::Block, |c| NavDecision::Capture(Capture::Code(c))),
            ("/capture", Some("ea")) if store == Source::Ea => pair("token").map_or(NavDecision::Block, |t| NavDecision::Capture(Capture::Token(t))),
            _ => NavDecision::Block,
        };
    }
    // redirect targets that carry the OAuth code
    match store {
        Source::Epic if host == "localhost" && u.path() == "/launcher/authorized" => {
            return pair("code").map_or(NavDecision::Block, |c| NavDecision::Capture(Capture::Code(c)));
        }
        Source::Gog if host == "embed.gog.com" && u.path() == "/on_login_success" => {
            return match pair("code") {
                Some(c) => NavDecision::Capture(Capture::Code(c)),
                None => NavDecision::Block,
            };
        }
        _ => {}
    }
    if host == "localhost" || host.is_empty() {
        return NavDecision::Block;
    }
    match u.scheme() {
        "https" if login_host_allowed(store, &host) => NavDecision::Allow,
        "https" => NavDecision::External,
        _ => NavDecision::Block,
    }
}

/// Text for the window title: the real host and whether the connection is HTTPS.
pub fn host_line(url: &str) -> Option<(String, bool)> {
    let u = Url::parse(url).ok()?;
    let host = u.host_str()?.to_string();
    (host != BRIDGE_HOST).then(|| (host, u.scheme() == "https"))
}

/// The page the sign-in window opens first.
pub fn login_url(store: Source) -> Option<String> {
    Some(match store {
        Source::Steam => "https://store.steampowered.com/login/".into(),
        Source::Epic => "https://www.epicgames.com/id/login?responseType=code".into(),
        Source::Gog => format!(
            "https://auth.gog.com/auth?client_id={}&redirect_uri={}&response_type=code&layout=galaxy",
            crate::gog::CLIENT_ID,
            urlencode(crate::gog::REDIRECT_URI)
        ),
        Source::Ea => "https://myaccount.ea.com/".into(),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_pages_load_inside() {
        assert_eq!(decide(Source::Steam, "https://store.steampowered.com/login/"), NavDecision::Allow);
        assert_eq!(decide(Source::Steam, "https://login.steampowered.com/jwt/refresh?redir=x"), NavDecision::Allow);
        assert_eq!(decide(Source::Gog, "https://login.gog.com/auth?x=1"), NavDecision::Allow);
        assert_eq!(decide(Source::Ea, "https://signin.ea.com/p/juno/login?execution=e1s1"), NavDecision::Allow);
        assert_eq!(decide(Source::Epic, "about:blank"), NavDecision::Allow);
    }

    #[test]
    fn foreign_hosts_open_in_the_browser() {
        assert_eq!(decide(Source::Steam, "https://example.com/"), NavDecision::External);
        assert_eq!(decide(Source::Steam, "https://store.steampowered.com.evil.io/login"), NavDecision::External);
        assert_eq!(decide(Source::Epic, "https://accounts.google.com/o/oauth2/auth"), NavDecision::External);
        assert_eq!(decide(Source::Steam, "https://api.steampowered.com@evil.io/"), NavDecision::External);
    }

    #[test]
    fn unsafe_schemes_are_blocked() {
        for u in ["http://store.steampowered.com/", "file:///C:/Windows/win.ini", "javascript:alert(1)", "steam://open/main", "ftp://store.steampowered.com/x", "not a url", "data:text/html,hi"] {
            assert_eq!(decide(Source::Steam, u), NavDecision::Block, "{u}");
        }
    }

    #[test]
    fn epic_and_gog_codes_are_captured_not_loaded() {
        assert_eq!(
            decide(Source::Epic, "https://localhost/launcher/authorized?code=abc123DEF"),
            NavDecision::Capture(Capture::Code("abc123DEF".into()))
        );
        assert_eq!(decide(Source::Epic, "https://localhost/launcher/authorized"), NavDecision::Block);
        assert_eq!(decide(Source::Epic, "https://localhost/other?code=x"), NavDecision::Block);
        assert_eq!(
            decide(Source::Gog, "https://embed.gog.com/on_login_success?origin=client&code=GOGCODE9"),
            NavDecision::Capture(Capture::Code("GOGCODE9".into()))
        );
        // the capture URLs of another store are not captures here
        assert_eq!(decide(Source::Steam, "https://localhost/launcher/authorized?code=abc"), NavDecision::Block);
    }

    #[test]
    fn bridge_is_per_store() {
        assert_eq!(
            decide(Source::Ea, "https://hex.invalid/capture?kind=ea&token=T0K"),
            NavDecision::Capture(Capture::Token("T0K".into()))
        );
        assert_eq!(decide(Source::Epic, "https://hex.invalid/capture?kind=ea&token=T0K"), NavDecision::Block);
        assert_eq!(
            decide(Source::Epic, "https://hex.invalid/capture?kind=epic&code=C0DE"),
            NavDecision::Capture(Capture::Code("C0DE".into()))
        );
        assert_eq!(decide(Source::Ea, "https://hex.invalid/capture?kind=ea"), NavDecision::Block);
    }

    #[test]
    fn host_line_and_login_urls() {
        assert_eq!(host_line("https://login.gog.com/x?y"), Some(("login.gog.com".into(), true)));
        assert_eq!(host_line("http://a.b/"), Some(("a.b".into(), false)));
        assert_eq!(host_line("https://hex.invalid/capture"), None);
        for s in [Source::Steam, Source::Epic, Source::Gog, Source::Ea] {
            let u = login_url(s).unwrap();
            assert_eq!(decide(s, &u), NavDecision::Allow, "{s:?} login url must load in its own window");
        }
        assert!(login_url(Source::Riot).is_none());
    }
}
