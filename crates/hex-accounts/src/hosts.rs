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

/// Sign-in pages of the accounts Epic lets you sign in with. Only the window may show them; no token is ever sent there.
fn epic_social_host(host: &str) -> bool {
    matches(
        host,
        &[
            "accounts.google.com",
            "accounts.youtube.com",
            "appleid.apple.com",
            "idmsa.apple.com",
            "www.facebook.com",
            "m.facebook.com",
            "login.live.com",
            "account.live.com",
            "login.microsoftonline.com",
            "my.account.sony.com",
            "ca.account.sony.com",
            "accounts.nintendo.com",
            "steamcommunity.com",
            "store.steampowered.com",
            "identity.lego.com",
        ],
        &[],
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
