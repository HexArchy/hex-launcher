//! Host allow-lists. Two separate lists per store: pages the login window may show, and API hosts Hex may call.
//! A token is only ever sent to a host of the second list.
use hex_core::Source;

fn matches(host: &str, exact: &[&str], suffixes: &[&str]) -> bool {
    let host = host.to_ascii_lowercase();
    exact.contains(&host.as_str()) || suffixes.iter().any(|s| host == s[1..] || host.ends_with(s))
}

/// Accounts a store's own sign-in page lets you sign in with ("Continue with Google" ...). Their sign-in pages open inside that
/// store's sign-in window (or its pop-up) and send the user back to the store, which hands out its code as usual.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    Google,
    Apple,
    Facebook,
    /// Microsoft account (the "Xbox" button)
    Xbox,
    PlayStation,
    Nintendo,
    Steam,
    Discord,
    Lego,
    /// VK ID (Epic shows it to visitors from Russia and nearby countries)
    Vk,
}

impl Provider {
    pub fn name(self) -> &'static str {
        match self {
            Provider::Google => "Google",
            Provider::Apple => "Apple",
            Provider::Facebook => "Facebook",
            Provider::Xbox => "Xbox",
            Provider::PlayStation => "PlayStation",
            Provider::Nintendo => "Nintendo",
            Provider::Steam => "Steam",
            Provider::Discord => "Discord",
            Provider::Lego => "LEGO",
            Provider::Vk => "VK",
        }
    }

    /// The provider's sign-in pages, with the hops each one makes on the way (consent and two-step pages, account recovery).
    /// Exact host names only.
    fn hosts(self) -> &'static [&'static str] {
        match self {
            Provider::Google => &["accounts.google.com", "accounts.youtube.com", "consent.google.com", "gds.google.com", "myaccount.google.com"],
            // account.apple.com is the newer name of appleid.apple.com
            Provider::Apple => &["appleid.apple.com", "account.apple.com", "idmsa.apple.com", "iforgot.apple.com"],
            Provider::Facebook => &["www.facebook.com", "m.facebook.com", "web.facebook.com", "mbasic.facebook.com"],
            Provider::Xbox => &[
                "login.live.com",
                "account.live.com",
                "signup.live.com",
                "login.microsoftonline.com",
                "login.microsoft.com",
                "account.microsoft.com",
                "sisu.xboxlive.com",
            ],
            Provider::PlayStation => &[
                "my.account.sony.com",
                "ca.account.sony.com",
                "id.sonyentertainmentnetwork.com",
                "auth.api.sonyentertainmentnetwork.com",
                "account.sonyentertainmentnetwork.com",
            ],
            Provider::Nintendo => &["accounts.nintendo.com", "api.accounts.nintendo.com"],
            Provider::Steam => &["steamcommunity.com", "store.steampowered.com", "login.steampowered.com", "help.steampowered.com"],
            Provider::Discord => &["discord.com"],
            Provider::Lego => &["identity.lego.com"],
            Provider::Vk => &["id.vk.com", "oauth.vk.com", "login.vk.com"],
        }
    }

    /// Sign-ins of these providers hop through the visitor's country domain (accounts.google.co.uz, www.facebook.co.uk,
    /// appleid.apple.com.cn, my.account.sony.de); the others never do, so a look-alike country domain of theirs is refused.
    fn country_domains(self) -> bool {
        matches!(self, Provider::Google | Provider::Apple | Provider::Facebook | Provider::PlayStation)
    }

    pub fn owns(self, host: &str) -> bool {
        let host = host.to_ascii_lowercase();
        let list = self.hosts();
        list.contains(&host.as_str()) || (self.country_domains() && list.contains(&as_dot_com(&host).as_str()))
    }
}

/// The providers each store's sign-in page offers, as seen on the pages themselves (December 2026). Steam has none (QR code
/// and password only). Ubisoft, Battle.net and Riot have no sign-in window in Hex.
pub fn social_providers(store: Source) -> &'static [Provider] {
    use Provider::*;
    match store {
        Source::Epic => &[Google, Apple, Facebook, Xbox, PlayStation, Nintendo, Steam, Lego, Vk],
        Source::Gog => &[Google, Steam, Discord, Xbox],
        Source::Ea => &[Google, Facebook, Apple, Steam, Xbox, PlayStation],
        _ => &[],
    }
}

/// Which of the store's providers a host belongs to (None: the store's own page or a foreign one).
pub fn provider_of(store: Source, host: &str) -> Option<Provider> {
    social_providers(store).iter().copied().find(|p| p.owns(host))
}

/// The store's own sign-in pages.
fn store_host(store: Source, host: &str) -> bool {
    match store {
        Source::Steam => matches(host, &[], &[".steampowered.com", ".steamcommunity.com", ".steamstatic.com"]),
        Source::Epic => matches(host, &[], &[".epicgames.com", ".unrealengine.com"]),
        Source::Gog => matches(host, &[], &[".gog.com", ".gog-statics.com"]),
        Source::Ea => matches(host, &[], &[".ea.com"]),
        _ => false,
    }
}

/// Hosts the sign-in window may navigate to: the store's own pages and the sign-in pages of the accounts it offers.
pub fn login_host_allowed(store: Source, host: &str) -> bool {
    store_host(store, host) || provider_of(store, host).is_some()
}

/// The same host on a country domain, written as its `.com` name: `<name>.<cc>`, `<name>.co.<cc>` and `<name>.com.<cc>` become
/// `<name>.com`; any other host is returned as is.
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
        assert!(!login_host_allowed(Source::Steam, "accounts.google.com"), "Steam offers no other accounts");
        assert!(login_host_allowed(Source::Epic, "www.epicgames.com"));
        assert!(login_host_allowed(Source::Epic, "accounts.google.com"), "sign-in with Google");
        assert!(login_host_allowed(Source::Epic, "appleid.apple.com"));
        assert!(!login_host_allowed(Source::Epic, "evil.google.com.example"));
        assert!(!login_host_allowed(Source::Epic, "mail.google.com"));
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
            "auth.api.sonyentertainmentnetwork.com",
            "accounts.nintendo.com",
            "api.accounts.nintendo.com",
            "steamcommunity.com",
            "login.steampowered.com",
            "identity.lego.com",
        ] {
            assert!(login_host_allowed(Source::Epic, h), "{h}: Epic's sign-in with other accounts");
        }
        for h in [
            "apple.com",
            "www.apple.com",
            "facebook.com.evil.io",
            "sony.com",
            "evilaccount.sony.com",
            "x.my.account.sony.com",
            "live.com.evil",
            "nintendo.com",
            "evil.accounts.nintendo.com",
            "x.sonyentertainmentnetwork.com",
        ] {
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
    fn gog_offers_google_steam_discord_and_xbox() {
        for h in [
            "external-accounts.gog.com",
            "accounts.google.com",
            "accounts.google.co.uz",
            "consent.google.com",
            "steamcommunity.com",
            "login.steampowered.com",
            "discord.com",
            "login.live.com",
            "account.live.com",
            "login.microsoftonline.com",
        ] {
            assert!(login_host_allowed(Source::Gog, h), "{h}");
        }
        assert_eq!(provider_of(Source::Gog, "discord.com"), Some(Provider::Discord));
        assert_eq!(provider_of(Source::Gog, "steamcommunity.com"), Some(Provider::Steam));
        assert_eq!(provider_of(Source::Gog, "login.gog.com"), None, "the store's own page is no provider");
        // providers GOG does not offer stay outside its window
        for h in ["appleid.apple.com", "www.facebook.com", "my.account.sony.com", "accounts.nintendo.com", "identity.lego.com"] {
            assert!(!login_host_allowed(Source::Gog, h), "{h}");
        }
        // exact names only: look-alikes, sub-domains and country domains of hosts that never use them
        for h in [
            "discord.com.evil.io",
            "evildiscord.com",
            "cdn.discord.com",
            "discord.gg",
            "discord.co.uk",
            "discord.ru",
            "steamcommunity.ru",
            "steamcommunity.co.uk",
            "login.live.ru",
            "login.live.com.evil",
            "x.login.live.com",
            "accounts.google.com.evil.io",
            "gog.com.evil.io",
        ] {
            assert!(!login_host_allowed(Source::Gog, h), "{h}");
        }
        assert!(!api_host_allowed(Source::Gog, "discord.com") && !api_host_allowed(Source::Gog, "accounts.google.com"), "a token never goes there");
    }

    #[test]
    fn ea_offers_its_providers_and_steam_none() {
        for h in ["accounts.google.com", "www.facebook.com", "appleid.apple.com", "steamcommunity.com", "login.live.com", "my.account.sony.com"] {
            assert!(login_host_allowed(Source::Ea, h), "{h}");
        }
        assert!(!login_host_allowed(Source::Ea, "discord.com"));
        assert!(!login_host_allowed(Source::Ea, "identity.lego.com"));
        assert!(social_providers(Source::Steam).is_empty());
        for s in [Source::Ubisoft, Source::BattleNet, Source::Riot] {
            assert!(social_providers(s).is_empty() && !login_host_allowed(s, "accounts.google.com"), "{s:?}");
        }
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
