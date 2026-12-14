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
    /// Cancel the navigation and show a hint in the window (an https page of another site; never opened in a browser).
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
            // GOG carries `state` through login.gog.com and back: a different or missing value is somebody else's code (another
            // page of the window navigating here with a code of its own account)
            if nonce.is_some() && pair("state").as_deref() != nonce {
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
        // only the default port: the allowed sites serve their sign-in pages nowhere else
        "https" if u.port().is_some() => NavDecision::Block,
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

/// The store pages a page helper is meant for (exact host names): the Epic page that shows the authorization code, the EA page
/// whose requests carry the bearer token.
fn helper_hosts(store: Source) -> &'static [&'static str] {
    match store {
        Source::Epic => &["www.epicgames.com"],
        Source::Ea => &["www.ea.com", "ea.com"],
        _ => &[],
    }
}

fn helper_script(store: Source) -> Option<&'static str> {
    match store {
        Source::Epic => Some(crate::epic::CODE_PAGE_SCRIPT),
        Source::Ea => Some(crate::ea::TOKEN_SNIFFER_SCRIPT),
        _ => None,
    }
}

/// Whether the page helper may run on this page: top frame, https, host exactly one of the store's helper hosts.
pub fn helper_runs_on(store: Source, url: &str) -> bool {
    Url::parse(url).is_ok_and(|u| {
        u.scheme() == "https" && u.port().is_none() && u.host_str().is_some_and(|h| helper_hosts(store).contains(&h.to_ascii_lowercase().as_str()))
    })
}

/// The init script of a store's sign-in window (None: the store needs none). WebView2 runs init scripts in every document of
/// the window, every frame and every host, including the sign-in pages of Google, Steam, Discord and the rest. So the helper
/// is wrapped: unless the document is the top frame of an https page on one of the store's helper hosts, the wrapper returns
/// before the helper (and the nonce inside it) is evaluated. Nothing is stored on `window`: a provider page cannot reach it.
pub fn page_script(store: Source, nonce: &str) -> Option<String> {
    let script = helper_script(store)?;
    let hosts = serde_json::to_string(helper_hosts(store)).ok()?;
    Some(format!(
        "(function(){{try{{if(window.top!==window.self||location.protocol!=='https:'||location.port!==''||{hosts}.indexOf(location.hostname)<0)return;}}catch(e){{return;}}{}}})();",
        with_nonce(script, nonce)
    ))
}

/// Google's own refusal of the embedded window: "This browser or app may not be secure" (`/v3/signin/rejected`,
/// `/signin/v2/deniedsigninrejected`) or "Error 403: disallowed_useragent" (`/signin/oauth/error` with that `authError`).
pub fn google_refused(url: &str) -> bool {
    let Ok(u) = Url::parse(url) else { return false };
    let host = u.host_str().unwrap_or("").to_ascii_lowercase();
    if u.scheme() != "https" || !crate::hosts::Provider::Google.owns(&host) {
        return false;
    }
    let path = u.path().to_ascii_lowercase();
    if path.contains("rejected") {
        return true;
    }
    if !path.starts_with("/signin/oauth/error") {
        return false;
    }
    let ua = |s: &str| s.to_ascii_lowercase().contains("disallowed_useragent");
    u.query_pairs().any(|(k, v)| {
        ua(&v)
            || (k == "authError" && {
                use base64::Engine as _;
                let t = v.trim_end_matches('=');
                base64::engine::general_purpose::URL_SAFE_NO_PAD
                    .decode(t)
                    .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(t))
                    .is_ok_and(|b| ua(&String::from_utf8_lossy(&b)))
            })
    })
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
    fn foreign_hosts_are_cancelled_with_a_hint() {
        assert_eq!(decide(Source::Steam, "https://example.com/"), NavDecision::External);
        assert_eq!(decide(Source::Epic, "https://accounts.google.com:8443/o/oauth2/auth"), NavDecision::Block, "another port");
        assert_eq!(decide(Source::Epic, "https://accounts.google.com:443/o/oauth2/auth"), NavDecision::Allow, "the default port written out");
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
        // GOG: another sign-in's state, or none, is refused; ours passes
        assert_eq!(decide_n(Source::Gog, "https://embed.gog.com/on_login_success?code=C", n), NavDecision::Block);
        assert_eq!(decide_n(Source::Gog, "https://embed.gog.com/on_login_success?code=C&state=", n), NavDecision::Block);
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

    #[test]
    fn social_sign_in_pages_load_per_store() {
        // GOG's buttons: its own hop, then the provider (the real first hosts of each flow)
        for u in [
            "https://external-accounts.gog.com/login/providers/google/init",
            "https://accounts.google.com/o/oauth2/v2/auth?client_id=x",
            "https://steamcommunity.com/openid/login?openid.mode=checkid_setup",
            "https://discord.com/oauth2/authorize?client_id=x",
            "https://discord.com/login?redirect_to=%2Foauth2%2Fauthorize",
            "https://login.live.com/oauth20_authorize.srf?client_id=x",
        ] {
            assert_eq!(decide(Source::Gog, u), NavDecision::Allow, "{u}");
        }
        assert_eq!(decide(Source::Gog, "http://discord.com/login"), NavDecision::Block, "https only");
        assert_eq!(decide(Source::Gog, "https://discord.com.evil.io/login"), NavDecision::External);
        assert_eq!(decide(Source::Gog, "https://appleid.apple.com/auth/authorize"), NavDecision::External, "GOG offers no Apple sign-in");
        assert_eq!(decide(Source::Steam, "https://accounts.google.com/o/oauth2/v2/auth"), NavDecision::External, "Steam offers none");
        assert_eq!(decide(Source::Ea, "https://discord.com/oauth2/authorize"), NavDecision::External, "only the store's own providers");
        // a provider page can never fake a capture: the bridge needs the nonce, the code pages are the stores' own
        let n = Some("N0NCE");
        assert_eq!(decide_n(Source::Gog, "https://hex.invalid/capture?kind=epic&code=X&n=N0NCE", n), NavDecision::Block);
        assert_eq!(decide_n(Source::Gog, "https://discord.com/on_login_success?code=C&state=N0NCE", n), NavDecision::Allow);
    }

    #[test]
    fn helpers_run_only_on_the_stores_own_pages() {
        let epic = page_script(Source::Epic, "N0NCE").unwrap();
        let ea = page_script(Source::Ea, "N0NCE").unwrap();
        assert!(page_script(Source::Gog, "N0NCE").is_none() && page_script(Source::Steam, "N0NCE").is_none());
        for (s, js) in [(Source::Epic, &epic), (Source::Ea, &ea)] {
            // the gate comes first, the nonce only after it
            let gate = js.find("return;").unwrap();
            let nonce = js.find("N0NCE").unwrap();
            assert!(gate < nonce, "{s:?}: nonce before the host gate");
            assert!(js.starts_with("(function(){try{if(window.top!==window.self||location.protocol!=='https:'||location.port!==''||"), "{s:?}");
            assert!(!js.contains("__HEXN__"));
            assert!(!js.contains("window.__") && !js.contains("window.hex"), "{s:?}: nothing is left on window");
            assert!(js.contains(&serde_json::to_string(helper_hosts(s)).unwrap()), "{s:?}: the gate lists exactly the helper hosts");
            // never on a provider page, another store page or http
            for u in [
                "https://accounts.google.com/",
                "https://steamcommunity.com/openid/login",
                "https://discord.com/login",
                "https://login.live.com/",
                "https://appleid.apple.com/",
                "https://my.account.sony.com/",
                "https://www.facebook.com/",
                "https://signin.ea.com/p/juno/login",
                "https://www.epicgames.com.evil.io/id/api/redirect",
                "http://www.epicgames.com/id/api/redirect",
                "http://www.ea.com/",
            ] {
                assert!(!helper_runs_on(s, u), "{s:?} {u}");
            }
        }
        assert!(helper_runs_on(Source::Epic, "https://www.epicgames.com/id/api/redirect?x"));
        assert!(helper_runs_on(Source::Ea, "https://www.ea.com/sales/deals"));
        assert!(!helper_runs_on(Source::Epic, "https://www.epicgames.com:444/id/api/redirect?x"), "another port");
        assert!(!helper_runs_on(Source::Ea, "https://www.epicgames.com/"));
        // the provider hosts of every store are disjoint from its helper hosts
        for s in [Source::Epic, Source::Ea, Source::Gog] {
            for h in helper_hosts(s) {
                assert!(crate::hosts::provider_of(s, h).is_none(), "{s:?} {h}");
            }
        }
    }

    #[test]
    fn google_refusals_are_recognised() {
        assert!(google_refused("https://accounts.google.com/v3/signin/rejected?continue=x"));
        assert!(google_refused("https://accounts.google.com/signin/v2/deniedsigninrejected?x=1"));
        assert!(google_refused("https://accounts.google.co.uz/v3/signin/rejected"));
        // "Error 403: disallowed_useragent": the reason is base64 in authError
        let reason = {
            use base64::Engine as _;
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode("\n\x13disallowed_useragent\x12...")
        };
        assert!(google_refused(&format!("https://accounts.google.com/signin/oauth/error?authError={reason}&client_id=x")));
        assert!(google_refused("https://accounts.google.com/signin/oauth/error/v2?error=disallowed_useragent"));
        // other pages and other errors are not this refusal
        assert!(!google_refused("https://accounts.google.com/o/oauth2/v2/auth?client_id=x"));
        assert!(!google_refused("https://accounts.google.com/v3/signin/identifier?flowName=GlifWebSignIn"));
        assert!(!google_refused("https://accounts.google.com/signin/oauth/error?authError=aW52YWxpZF9jbGllbnQ"));
        assert!(!google_refused("https://evil.example/v3/signin/rejected"));
        assert!(!google_refused("http://accounts.google.com/v3/signin/rejected"));
        assert!(!google_refused("not a url"));
    }
}
