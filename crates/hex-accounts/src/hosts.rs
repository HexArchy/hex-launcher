//! Host allow-lists. Two separate lists per store: pages the login window may show, and API hosts Hex may call.
//! A token is only ever sent to a host of the second list.
use hex_core::Source;

fn matches(host: &str, exact: &[&str], suffixes: &[&str]) -> bool {
    let host = host.to_ascii_lowercase();
    exact.contains(&host.as_str()) || suffixes.iter().any(|s| host == s[1..] || host.ends_with(s))
}

/// Hosts the sign-in window may navigate to (the store's own pages only).
pub fn login_host_allowed(store: Source, host: &str) -> bool {
    match store {
        Source::Steam => matches(host, &[], &[".steampowered.com", ".steamcommunity.com", ".steamstatic.com"]),
        // Epic also offers sign-in through other accounts (Google, Apple, Xbox, PlayStation...): those providers' own sign-in pages
        // are shown in the same window and send the user back to epicgames.com, where the code is taken as usual
        Source::Epic => matches(host, &[], &[".epicgames.com", ".unrealengine.com"]) || epic_social_host(host),
        Source::Gog => matches(host, &[], &[".gog.com", ".gog-statics.com"]),
        Source::Ea => matches(host, &[], &[".ea.com"]),
        _ => false,
    }
}

/// The same provider host on a country domain, written as its `.com` name: sign-ins hop through the visitor's country domain
/// (accounts.google.co.uz, accounts.google.ru, www.facebook.co.uk, appleid.apple.com.cn, accounts.google.com.tr ...).
/// `<name>.<cc>`, `<name>.co.<cc>` and `<name>.com.<cc>` become `<name>.com`; any other host is returned as is.
fn as_dot_com(host: &str) -> String {
    let cc = |s: &str| s.len() == 2 && s.bytes().all(|b| b.is_ascii_lowercase());
    let parts: Vec<&str> = host.split('.').collect();
    let n = parts.len();
    let cut = match parts.as_slice() {
        [.., a, b, c] if matches!(*b, "co" | "com") && cc(c) && !a.is_empty() && n >= 4 => n - 2,
        [.., a, c] if cc(c) && !a.is_empty() && n >= 3 => n - 1,
        _ => return host.to_string(),
    };
    format!("{}.com", parts[..cut].join("."))
}

/// Sign-in pages of the accounts Epic lets you sign in with (Google, Apple, Facebook, Xbox / Microsoft, PlayStation, Nintendo,
/// Steam, LEGO), with the hops each one makes on the way: consent and two-step pages, country domains, account-recovery pages.
/// Only the window may show them; no token is ever sent there.
fn epic_social_host(host: &str) -> bool {
    let host = as_dot_com(&host.to_ascii_lowercase());
    matches(
        &host,
        &[
            // Google
            "accounts.google.com",
            "accounts.youtube.com",
            "consent.google.com",
            "gds.google.com",
            "myaccount.google.com",
            // Apple (account.apple.com is the newer name of appleid.apple.com)
            "appleid.apple.com",
            "account.apple.com",
            "idmsa.apple.com",
            "iforgot.apple.com",
            // Facebook
            "www.facebook.com",
            "m.facebook.com",
            "web.facebook.com",
            "mbasic.facebook.com",
            // Xbox / Microsoft account
            "login.live.com",
            "account.live.com",
            "signup.live.com",
            "login.microsoftonline.com",
            "login.microsoft.com",
            "account.microsoft.com",
            "sisu.xboxlive.com",
            // Nintendo
            "accounts.nintendo.com",
            // Steam
            "steamcommunity.com",
            "store.steampowered.com",
            "login.steampowered.com",
            "help.steampowered.com",
            // LEGO
            "identity.lego.com",
        ],
        // PlayStation: my.account.sony.com, ca.account.sony.com, id/auth.api.sonyentertainmentnetwork.com; Nintendo's api host
        &[".account.sony.com", ".sonyentertainmentnetwork.com", ".accounts.nintendo.com"],
    )
}

/// Hosts Hex may call with that store's token (HTTPS only, checked again in `http`).
pub fn api_host_allowed(store: Source, host: &str) -> bool {
    match store {
        Source::Steam => matches(host, &["api.steampowered.com", "store.steampowered.com", "steamcommunity.com"], &[]),
        Source::Epic => matches(
            host,
            &[
                "account-public-service-prod03.ol.epicgames.com",
                "library-service.live.use1a.on.epicgames.com",
                "catalog-public-service-prod06.ol.epicgames.com",
                "friends-public-service-prod.ol.epicgames.com",
            ],
            &[],
        ),
        Source::Gog => matches(host, &["auth.gog.com", "galaxy-library.gog.com", "api.gog.com", "users.gog.com", "embed.gog.com"], &[]),
        Source::Ea => matches(host, &["service-aggregation-layer.juno.ea.com"], &[]),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_lists() {
        assert!(login_host_allowed(Source::Steam, "store.steampowered.com"));
        assert!(login_host_allowed(Source::Steam, "login.steampowered.com"));
        assert!(login_host_allowed(Source::Steam, "steamcommunity.com"));
        assert!(!login_host_allowed(Source::Steam, "evilsteampowered.com"));
        assert!(!login_host_allowed(Source::Steam, "steampowered.com.evil.io"));
        assert!(login_host_allowed(Source::Epic, "www.epicgames.com"));
        assert!(login_host_allowed(Source::Epic, "accounts.google.com"), "sign-in with Google");
        assert!(login_host_allowed(Source::Epic, "appleid.apple.com"));
        assert!(!login_host_allowed(Source::Epic, "evil.google.com.example"));
        assert!(!login_host_allowed(Source::Epic, "mail.google.com"));
        assert!(!login_host_allowed(Source::Gog, "accounts.google.com"), "only Epic shows other providers");
        for h in [
            "accounts.google.co.uz",
            "accounts.google.ru",
            "accounts.google.com.tr",
            "ACCOUNTS.GOOGLE.KZ",
            "accounts.google.co.uk",
            "www.facebook.co.uk",
            "appleid.apple.com.cn",
            "my.account.sony.de",
        ] {
            assert!(login_host_allowed(Source::Epic, h), "{h}: Google's country hop");
        }
        for h in [
            "accounts.google.evil.com",
            "accounts.google.co.uz.evil.com",
            "accounts.google.com.evil",
            "accounts.google.xyz",
            "accounts.google.co.u1",
            "xaccounts.google.co.uz",
            "google.uz",
            "accounts.google.org.uz",
        ] {
            assert!(!login_host_allowed(Source::Epic, h), "{h}");
        }
        assert!(!api_host_allowed(Source::Epic, "accounts.google.co.uz"));
        for h in [
            "appleid.apple.com",
            "account.apple.com",
            "web.facebook.com",
            "login.live.com",
            "account.live.com",
            "login.microsoftonline.com",
            "my.account.sony.com",
            "ca.account.sony.com",
            "id.sonyentertainmentnetwork.com",
            "accounts.nintendo.com",
            "api.accounts.nintendo.com",
            "steamcommunity.com",
            "login.steampowered.com",
            "identity.lego.com",
        ] {
            assert!(login_host_allowed(Source::Epic, h), "{h}: Epic's sign-in with other accounts");
            assert!(!login_host_allowed(Source::Gog, h) || h.contains("steam"), "{h}: only Epic");
        }
        for h in ["apple.com", "www.apple.com", "facebook.com.evil.io", "sony.com", "evilaccount.sony.com", "live.com.evil", "nintendo.com"] {
            assert!(!login_host_allowed(Source::Epic, h), "{h}");
        }
        assert!(!api_host_allowed(Source::Epic, "accounts.google.com"), "a token never goes there");
        assert!(login_host_allowed(Source::Gog, "login.gog.com"));
        assert!(login_host_allowed(Source::Ea, "signin.ea.com"));
        assert!(login_host_allowed(Source::Ea, "myaccount.ea.com"));
        assert!(!login_host_allowed(Source::Ea, "ea.com.phish.net"));
        assert!(!login_host_allowed(Source::Riot, "auth.riotgames.com"));
    }

    #[test]
    fn api_lists_are_narrow() {
        assert!(api_host_allowed(Source::Epic, "library-service.live.use1a.on.epicgames.com"));
        assert!(!api_host_allowed(Source::Epic, "www.epicgames.com"));
        assert!(!api_host_allowed(Source::Gog, "gog.com.evil.io"));
        assert!(!api_host_allowed(Source::Steam, "example.com"));
        assert!(!api_host_allowed(Source::Ubisoft, "public-ubiservices.ubi.com"));
    }
}
