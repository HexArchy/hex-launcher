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

/// `decide_n` without a window nonce (tests, probes).
pub fn decide(store: Source, url: &str) -> NavDecision {
    decide_n(store, url, None)
}

/// `nonce`: the secret of this very sign-in window. The page helpers append it to their bridge URL (`n=`), and the GOG
/// sign-in URL carries it as `state`. A navigation that lacks it (a script of some other page on an allowed host) is not
/// a capture. Only https is accepted for captures.
pub fn decide_n(store: Source, url: &str, nonce: Option<&str>) -> NavDecision {
    if url == "about:blank" {
        return NavDecision::Allow;
    }
    let Ok(u) = Url::parse(url) else { return NavDecision::Block };
    let host = u.host_str().unwrap_or("").to_ascii_lowercase();
    let pair = |k: &str| u.query_pairs().find(|(a, _)| a == k).map(|(_, v)| v.into_owned()).filter(|v| !v.is_empty());

    let nonce_ok = |key: &str| nonce.is_none_or(|n| pair(key).as_deref() == Some(n));
    // page helper -> Rust channel
    if host == BRIDGE_HOST {
        if u.scheme() != "https" || !nonce_ok("n") {
            return NavDecision::Block;
        }
        return match (u.path(), pair("kind").as_deref()) {
            ("/capture", Some("epic")) if store == Source::Epic => pair("code").map_or(NavDecision::Block, |c| NavDecision::Capture(Capture::Code(c))),
            ("/capture", Some("ea")) if store == Source::Ea => pair("token").map_or(NavDecision::Block, |t| NavDecision::Capture(Capture::Token(t))),
            _ => NavDecision::Block,
        };
    }
    // redirect targets that carry the OAuth code
    match store {
        Source::Epic if host == "localhost" && u.scheme() == "https" && u.path() == "/launcher/authorized" => {
            // with a window nonce the code can only come through the page helper (which carries the nonce)
            if nonce.is_some() {
                return NavDecision::Block;
            }
            return pair("code").map_or(NavDecision::Block, |c| NavDecision::Capture(Capture::Code(c)));
        }
        Source::Gog if host == "embed.gog.com" && u.scheme() == "https" && u.path() == "/on_login_success" => {
            // GOG echoes `state` back: a different value is somebody else's code. (A missing value is let through: not verified that GOG always echoes it.)
            if nonce.is_some() && pair("state").is_some_and(|s| Some(s.as_str()) != nonce) {
                return NavDecision::Block;
            }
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

/// Page helper script with this window's nonce filled in.
pub fn with_nonce(script: &str, nonce: &str) -> String {
    script.replace("__HEXN__", nonce)
}

/// The page the sign-in window opens first.
pub fn login_url(store: Source) -> Option<String> {
    login_url_n(store, "")
}

/// `state`: the window nonce (GOG).
pub fn login_url_n(store: Source, state: &str) -> Option<String> {
    Some(match store {
        Source::Steam => "https://store.steampowered.com/login/".into(),
        // Same as Legendary: after sign-in Epic shows /id/api/redirect with JSON {authorizationCode}; CODE_PAGE_SCRIPT takes it.
        Source::Epic => format!(
            "https://www.epicgames.com/id/login?redirectUrl={}",
            urlencode(&format!("https://www.epicgames.com/id/api/redirect?clientId={}&responseType=code", crate::epic::CLIENT_ID))
        ),
        Source::Gog => format!(
            "https://auth.gog.com/auth?client_id={}&redirect_uri={}&response_type=code&layout=galaxy{}",
            crate::gog::CLIENT_ID,
            urlencode(crate::gog::REDIRECT_URI),
            if state.is_empty() { String::new() } else { format!("&state={}", urlencode(state)) }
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
        assert_eq!(decide(Source::Epic, "https://accounts.google.com/o/oauth2/auth"), NavDecision::Allow, "sign-in with Google");
        assert_eq!(decide(Source::Epic, "http://accounts.google.com/o/oauth2/auth"), NavDecision::Block);
        assert_eq!(decide(Source::Epic, "https://example.com/"), NavDecision::External);
        assert_eq!(decide(Source::Steam, "https://api.steampowered.com@evil.io/"), NavDecision::External);
    }

    #[test]
    fn unsafe_schemes_are_blocked() {
        for u in [
            "http://store.steampowered.com/",
            "file:///C:/Windows/win.ini",
            "javascript:alert(1)",
            "steam://open/main",
            "ftp://store.steampowered.com/x",
            "not a url",
            "data:text/html,hi",
        ] {
            assert_eq!(decide(Source::Steam, u), NavDecision::Block, "{u}");
        }
    }

    #[test]
    fn epic_and_gog_codes_are_captured_not_loaded() {
        assert_eq!(decide(Source::Epic, "https://localhost/launcher/authorized?code=abc123DEF"), NavDecision::Capture(Capture::Code("abc123DEF".into())));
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
        assert_eq!(decide(Source::Ea, "https://hex.invalid/capture?kind=ea&token=T0K"), NavDecision::Capture(Capture::Token("T0K".into())));
        assert_eq!(decide(Source::Epic, "https://hex.invalid/capture?kind=ea&token=T0K"), NavDecision::Block);
        assert_eq!(decide(Source::Epic, "https://hex.invalid/capture?kind=epic&code=C0DE"), NavDecision::Capture(Capture::Code("C0DE".into())));
        assert_eq!(decide(Source::Ea, "https://hex.invalid/capture?kind=ea"), NavDecision::Block);
    }

    #[test]
    fn captures_need_this_windows_nonce_and_https() {
        let n = Some("N0NCE");
        // a script of another page on an allowed host does not know the nonce
        assert_eq!(decide_n(Source::Epic, "https://hex.invalid/capture?kind=epic&code=X", n), NavDecision::Block);
        assert_eq!(decide_n(Source::Epic, "https://hex.invalid/capture?kind=epic&code=X&n=wrong", n), NavDecision::Block);
        assert_eq!(decide_n(Source::Epic, "http://hex.invalid/capture?kind=epic&code=X&n=N0NCE", n), NavDecision::Block);
        assert_eq!(decide_n(Source::Epic, "https://hex.invalid/capture?kind=epic&code=X&n=N0NCE", n), NavDecision::Capture(Capture::Code("X".into())));
        assert_eq!(decide_n(Source::Ea, "https://hex.invalid/capture?kind=ea&token=T&n=N0NCE", n), NavDecision::Capture(Capture::Token("T".into())));
        // with a nonce the Epic localhost redirect is not a capture
        assert_eq!(decide_n(Source::Epic, "https://localhost/launcher/authorized?code=abc", n), NavDecision::Block);
        // GOG: another sign-in's state is refused, ours passes
        assert_eq!(decide_n(Source::Gog, "https://embed.gog.com/on_login_success?code=C&state=other", n), NavDecision::Block);
        assert_eq!(decide_n(Source::Gog, "https://embed.gog.com/on_login_success?code=C&state=N0NCE", n), NavDecision::Capture(Capture::Code("C".into())));
        // helper scripts get the nonce, the GOG url carries it as state
        assert!(with_nonce(crate::epic::CODE_PAGE_SCRIPT, "N0NCE").contains("&n=N0NCE"));
        assert!(!with_nonce(crate::ea::TOKEN_SNIFFER_SCRIPT, "N0NCE").contains("__HEXN__"));
        assert!(login_url_n(Source::Gog, "N0NCE").unwrap().ends_with("&state=N0NCE"));
        assert_eq!(decide_n(Source::Gog, &login_url_n(Source::Gog, "N0NCE").unwrap(), n), NavDecision::Allow);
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
