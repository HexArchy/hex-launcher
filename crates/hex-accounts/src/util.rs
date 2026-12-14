use base64::Engine;

/// A steamid64 is this plus the 32-bit account id.
pub(crate) const STEAM64_BASE: u64 = 76_561_197_960_265_728;

pub fn now_unix() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// `exp` claim (unix seconds) of a JWT, without verifying anything. None when it is not a JWT.
pub fn jwt_exp(jwt: &str) -> Option<i64> {
    let mid = jwt.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(mid.trim_end_matches('=')).ok()?;
    let v: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    v.get("exp")?.as_i64()
}

/// Minimal percent-decoding for cookie values (`%7C` -> `|`).
pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Percent-encode everything but unreserved characters (for query values we build ourselves).
pub fn urlencode(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

/// Query string and fragment are dropped: safe for logs and error text.
pub fn redact_url(url: &str) -> String {
    url.split(['?', '#']).next().unwrap_or("").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jwt_exp_reads_claim() {
        // header {"alg":"none"} . payload {"exp":1900000000,"sub":"x"} . sig
        let p = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(br#"{"exp":1900000000,"sub":"x"}"#);
        assert_eq!(jwt_exp(&format!("eyJhbGciOiJub25lIn0.{p}.sig")), Some(1_900_000_000));
        assert_eq!(jwt_exp("not-a-jwt"), None);
    }

    #[test]
    fn decode_and_encode() {
        assert_eq!(percent_decode("7656%7C%7Cabc"), "7656||abc");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(urlencode("a b&c"), "a%20b%26c");
        assert_eq!(redact_url("https://x.y/p?token=secret#f"), "https://x.y/p");
    }

    #[test]
    fn urls_with_secrets_are_redacted() {
        for u in [
            "https://auth.gog.com/token?client_id=1&client_secret=SECRET&grant_type=refresh_token&refresh_token=RT",
            "https://api.steampowered.com/IPlayerService/GetOwnedGames/v1/?key=SECRET&steamid=1",
            "https://x.y/cb#access_token=SECRET",
        ] {
            let r = redact_url(u);
            assert!(!r.contains("SECRET") && !r.contains("RT") && !r.contains('?') && !r.contains('#'), "{r}");
        }
    }

    /// Logging a whole URL would put keys and tokens in the log (audit L7): `diag::step` lines must not interpolate one.
    #[test]
    fn no_log_line_prints_a_raw_url() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../hex-app/src");
        for e in std::fs::read_dir(root).unwrap().flatten() {
            let text = std::fs::read_to_string(e.path()).unwrap_or_default();
            for (i, l) in text.lines().enumerate() {
                let logs = l.contains("diag::step(") || l.contains("eprintln!(");
                assert!(!(logs && (l.contains("{url}") || l.contains("{uri}") || l.contains("{url:"))), "{}:{}: {}", e.path().display(), i + 1, l.trim());
            }
        }
    }
}

/// What a store's owned-games fetch produced. `complete=false` means some part was missing or degraded (a 429 fallback,
/// failed catalog chunks, an early end of paging, an empty answer): the library then only ADDS games and never removes any.
#[derive(Debug, Clone, Default)]
pub struct Owned {
    pub games: Vec<hex_core::ScannedGame>,
    pub complete: bool,
}

impl Owned {
    pub fn full(games: Vec<hex_core::ScannedGame>) -> Self {
        Owned { games, complete: true }
    }
    pub fn partial(games: Vec<hex_core::ScannedGame>) -> Self {
        Owned { games, complete: false }
    }
}

impl std::ops::Deref for Owned {
    type Target = Vec<hex_core::ScannedGame>;
    fn deref(&self) -> &Self::Target {
        &self.games
    }
}
