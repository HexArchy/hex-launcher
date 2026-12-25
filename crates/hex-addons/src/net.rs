//! Network rules for `hex.net.fetch`: https only, only hosts the manifest declared (`net:host` permissions), never the local network.
//! The actual request is made by the app (no redirects, size and time limits); these are the checks it must pass first.

use std::net::IpAddr;
use url::{Host, Url};

pub const MAX_URL: usize = 1024;
pub const MAX_BODY_OUT: usize = 16 * 1024;
pub const MAX_BODY_IN: usize = 512 * 1024;

/// `example.com`, `api.example.com`, `*.example.com`: a DNS name (at least one dot), no IP literal, no `localhost`-like names.
pub fn valid_host_rule(rule: &str) -> bool {
    let name = rule.strip_prefix("*.").unwrap_or(rule);
    if name.len() > 120 || !name.contains('.') || name.starts_with('.') || name.ends_with('.') {
        return false;
    }
    let labels_ok = name
        .split('.')
        .all(|l| !l.is_empty() && l.len() <= 63 && !l.starts_with('-') && !l.ends_with('-') && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
    if !labels_ok {
        return false;
    }
    let lower = name.to_ascii_lowercase();
    // all-numeric last label = an IP address in disguise
    let tld = lower.rsplit('.').next().unwrap_or("");
    if tld.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    !is_local_name(&lower)
}

fn is_local_name(host: &str) -> bool {
    host == "localhost" || ["localhost", "local", "localdomain", "internal", "lan", "home", "corp", "intranet"].iter().any(|s| host.ends_with(&format!(".{s}")))
}

/// Does the host (lower case) match a permission's rule?
pub fn host_matches(rule: &str, host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    match rule.strip_prefix("*.") {
        Some(base) => host.len() > base.len() + 1 && host.ends_with(base) && host.as_bytes()[host.len() - base.len() - 1] == b'.',
        None => host == rule,
    }
}

/// True for addresses an addon must never reach (loopback, private, link-local, unique-local, unspecified, multicast, CGNAT).
pub fn is_private_ip(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let o = v.octets();
            v.is_loopback()
                || v.is_private()
                || v.is_link_local()
                || v.is_unspecified()
                || v.is_multicast()
                || v.is_broadcast()
                || (o[0] == 100 && (64..128).contains(&o[1]))
                || o[0] == 0
                || o[0] >= 240
                || (o[0] == 192 && o[1] == 0 && (o[2] == 0 || o[2] == 2))
                || (o[0] == 198 && (o[1] == 18 || o[1] == 19 || (o[1] == 51 && o[2] == 100)))
                || (o[0] == 203 && o[1] == 0 && o[2] == 113)
        }
        IpAddr::V6(v) => {
            if let Some(m) = v.to_ipv4_mapped() {
                return is_private_ip(&IpAddr::V4(m));
            }
            let s = v.segments();
            let v4 = |a: u16, b: u16| is_private_ip(&IpAddr::V4((u32::from(a) << 16 | u32::from(b)).into()));
            // addresses that carry an IPv4 address inside: NAT64 (64:ff9b::/96), 6to4 (2002::/16), the old ::a.b.c.d
            if s[..6] == [0x64, 0xff9b, 0, 0, 0, 0] || (s[..6] == [0; 6] && s[6] != 0) {
                return v4(s[6], s[7]);
            }
            if s[0] == 0x2002 {
                return v4(s[1], s[2]);
            }
            // Teredo, the local-use NAT64 range and the documentation range lead nowhere public
            if (s[0] == 0x2001 && (s[1] == 0 || s[1] == 0x0db8)) || (s[0] == 0x64 && s[1] == 0xff9b) {
                return true;
            }
            v.is_loopback() || v.is_unspecified() || v.is_multicast() || (s[0] & 0xfe00) == 0xfc00 || (s[0] & 0xff80) == 0xfe80
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub url: String,
    pub host: String,
}

/// Validates the url of one fetch against the granted `net:` rules. Returns the normalised url and its host.
pub fn check_url(raw: &str, rules: &[String]) -> Result<Checked, String> {
    if raw.len() > MAX_URL || raw.chars().any(|c| c.is_control() || c == ' ') {
        return Err(format!("the url has spaces, control characters, or more than {MAX_URL} characters: put values into it with encodeURIComponent"));
    }
    let u = Url::parse(raw).map_err(|_| "this is not a url: write the whole address, https://...".to_string())?;
    if u.scheme() != "https" {
        return Err("only https: the url has to start with https://".into());
    }
    if !u.username().is_empty() || u.password().is_some() {
        return Err("no login in the url: send it as the header Authorization".into());
    }
    if u.port().is_some_and(|p| p != 443) {
        return Err("only port 443".into());
    }
    let host = match u.host() {
        Some(Host::Domain(d)) => d.to_ascii_lowercase(),
        _ => return Err("the host must be a name, not an address".into()),
    };
    if host.ends_with('.') || !valid_host_rule(&host) {
        return Err(format!("{host} is a local name, and add-ons do not reach the user's own network"));
    }
    if !rules.iter().any(|r| host_matches(r, &host)) {
        return Err(format!("{host} is not declared or not allowed by the user: add \"net:{host}\" to \"permissions\" of hexaddon.json"));
    }
    Ok(Checked { url: u.to_string(), host })
}

/// The resolver ureq connects through: the answer is used as it is (no second lookup) and any private address in it fails the request.
struct PublicOnly;

impl ureq::Resolver for PublicOnly {
    fn resolve(&self, netloc: &str) -> std::io::Result<Vec<std::net::SocketAddr>> {
        use std::net::ToSocketAddrs;
        let addrs: Vec<_> = netloc.to_socket_addrs()?.collect();
        if addrs.is_empty() || addrs.iter().any(|a| is_private_ip(&a.ip())) {
            return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "host not allowed"));
        }
        Ok(addrs)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct FetchResponse {
    pub status: u16,
    pub ok: bool,
    pub text: String,
    pub truncated: bool,
}

/// Says that it speaks HTTP/1.1, as `hex_sources::tls` does (this crate stands alone): without that Cloudflare answers 403.
fn tls() -> Result<native_tls::TlsConnector, native_tls::Error> {
    native_tls::TlsConnector::builder().request_alpns(&["http/1.1"]).build()
}

/// Carries out a request that [`crate::AddonHost::call`] approved: the host name must resolve to public addresses only, redirects are not
/// followed (a redirect could leave the declared hosts), the answer is cut at 512 KB, and the whole thing may take 12 seconds.
pub fn execute(req: &crate::host::FetchRequest) -> Result<FetchResponse, String> {
    use std::io::Read;
    use std::net::ToSocketAddrs;
    let addrs: Vec<_> = (req.host.as_str(), 443u16).to_socket_addrs().map_err(|_| "host not found".to_string())?.collect();
    if addrs.is_empty() || addrs.iter().any(|a| is_private_ip(&a.ip())) {
        return Err("host not allowed".into());
    }
    let tls = tls().map_err(|e| e.to_string())?;
    let agent = ureq::AgentBuilder::new()
        .resolver(PublicOnly)   // the connect itself resolves again: a rebinding answer cannot slip a private address in
        .tls_connector(std::sync::Arc::new(tls))
        .redirects(0)
        .timeout_connect(std::time::Duration::from_secs(8))
        .timeout(std::time::Duration::from_secs(12))
        .user_agent("HexLauncher-Addon/1")
        .build();
    let mut r = agent.request(&req.method, &req.url);
    for (k, v) in &req.headers {
        r = r.set(k, v);
    }
    let resp = match &req.body {
        Some(b) => r.send_string(b),
        None => r.call(),
    };
    let resp = match resp {
        Ok(r) => r,
        Err(ureq::Error::Status(_, r)) => r,
        Err(e) => return Err(format!("request failed: {}", e.to_string().chars().take(120).collect::<String>())),
    };
    let status = resp.status();
    let mut buf = Vec::new();
    match resp.into_reader().take(MAX_BODY_IN as u64 + 1).read_to_end(&mut buf) {
        // an empty answer that says it is packed; one that broke off carries ureq's own words in the error
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof && buf.is_empty() && e.get_ref().is_none() => {}
        r => _ = r.map_err(|e| e.to_string())?,
    }
    let truncated = buf.len() > MAX_BODY_IN;
    buf.truncate(MAX_BODY_IN);
    Ok(FetchResponse { status, ok: (200..300).contains(&status), text: String::from_utf8_lossy(&buf).into_owned(), truncated })
}

/// Where a redirect of `from` leads, when Hex follows it: to the same host only, and by the same rules as the address before.
pub(crate) fn redirect_target(from: &str, location: &str) -> Result<String, String> {
    let to = Url::parse(from).and_then(|u| u.join(location)).map_err(|_| "a redirect to nowhere".to_string())?.to_string();
    let host = crate::registry::web_host(from)?;
    if crate::registry::web_host(&to).as_deref() != Ok(host.as_str()) {
        return Err("it redirects to another address".into());
    }
    Ok(to)
}

/// Reads an update file, a catalogue or a package: https and public addresses only, at most three redirects and all on the same host, at most
/// `max` bytes. The request carries nothing but the address: no cookies, no id, no version of anything.
pub fn http_get(url: &str, max: u64) -> Result<Vec<u8>, String> {
    use std::io::Read;
    crate::registry::web_host(url)?;
    let tls = tls().map_err(|e| e.to_string())?;
    let agent = ureq::AgentBuilder::new()
        .resolver(PublicOnly)
        .tls_connector(std::sync::Arc::new(tls))
        .redirects(0)
        .timeout_connect(std::time::Duration::from_secs(10))
        .timeout(std::time::Duration::from_secs(if max > 1024 * 1024 { 120 } else { 20 }))
        .user_agent("HexLauncher")
        .build();
    let mut at = url.to_string();
    for _ in 0..4 {
        let resp = agent.get(&at).call().map_err(|e| match e {
            ureq::Error::Status(code, _) => format!("http {code}"),
            e => e.to_string().chars().take(160).collect(),
        })?;
        match resp.status() {
            200 => {
                let mut buf = Vec::new();
                resp.into_reader().take(max + 1).read_to_end(&mut buf).map_err(|e| e.to_string())?;
                return if buf.len() as u64 > max { Err("too large".into()) } else { Ok(buf) };
            }
            301 | 302 | 303 | 307 | 308 => at = redirect_target(&at, resp.header("location").unwrap_or(""))?,
            code => return Err(format!("http {code}")),
        }
    }
    Err("too many redirects".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn host_rules() {
        assert!(valid_host_rule("example.com"));
        assert!(valid_host_rule("*.example.com"));
        assert!(!valid_host_rule("localhost"));
        assert!(!valid_host_rule("a.localhost"));
        assert!(!valid_host_rule("printer.local"));
        assert!(!valid_host_rule("10.0.0.1"));
        assert!(!valid_host_rule("*.com."));
        assert!(!valid_host_rule("exa_mple.com"));
        assert!(!valid_host_rule("-a.example.com"));
        assert!(!valid_host_rule("*"));
    }

    #[test]
    fn wildcard_matching() {
        assert!(host_matches("*.example.com", "a.example.com"));
        assert!(host_matches("*.example.com", "a.b.example.com"));
        assert!(!host_matches("*.example.com", "example.com"));
        assert!(!host_matches("*.example.com", "badexample.com"));
        assert!(host_matches("example.com", "EXAMPLE.com"));
        assert!(!host_matches("example.com", "www.example.com"));
    }

    #[test]
    fn url_checks() {
        let r = rules(&["api.example.com", "*.cdn.example.org"]);
        assert_eq!(check_url("https://api.example.com/v1/x?a=1", &r).unwrap().host, "api.example.com");
        assert!(check_url("https://x.cdn.example.org/a", &r).is_ok());
        assert!(check_url("http://api.example.com/", &r).is_err());
        assert!(check_url("https://evil.com/", &r).is_err());
        assert!(check_url("https://api.example.com.evil.com/", &r).is_err());
        assert!(check_url("https://user:pw@api.example.com/", &r).is_err());
        assert!(check_url("https://api.example.com:8443/", &r).is_err());
        assert!(check_url("https://api.example.com:443/", &r).is_ok());
        assert!(check_url("https://127.0.0.1/", &rules(&["127.0.0.1"])).is_err());
        assert!(check_url("https://[::1]/", &r).is_err());
        assert!(check_url("file:///c:/x", &r).is_err());
        assert!(check_url("https://api.example.com/a b", &r).is_err());
        assert!(check_url(&format!("https://api.example.com/{}", "a".repeat(2000)), &r).is_err());
    }

    #[test]
    fn redirects_stay_on_the_host() {
        let from = "https://a.example.com/x/update.json";
        assert_eq!(redirect_target(from, "/y/update.json").unwrap(), "https://a.example.com/y/update.json");
        assert_eq!(redirect_target(from, "v2.json").unwrap(), "https://a.example.com/x/v2.json");
        for bad in
            ["https://b.example.com/", "//b.example.com/", "http://a.example.com/", "https://a.example.com:81/", "https://127.0.0.1/", "/u?id=7", "file:///x"]
        {
            assert!(redirect_target(from, bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn private_addresses() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.0.9",
            "172.16.0.1",
            "169.254.1.1",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fc00::1",
            "fe80::1",
            "::ffff:10.0.0.1",
            "240.0.0.1",
            "198.18.0.1",
            "192.0.0.1",
            "203.0.113.9",
            "64:ff9b::a00:1",
            "2002:7f00:1::",
            "::7f00:1",
            "64:ff9b:1::1",
            "2001:db8::1",
            "2001::1",
            "fec0::1",
        ] {
            assert!(is_private_ip(&ip.parse().unwrap()), "{ip}");
        }
        for ip in ["8.8.8.8", "1.1.1.1", "192.0.66.2", "2606:4700::1111", "2001:4860:4860::8888", "64:ff9b::808:808"] {
            assert!(!is_private_ip(&ip.parse().unwrap()), "{ip}");
        }
    }
}
