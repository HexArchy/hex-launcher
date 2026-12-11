/// Every message here is safe to log: it never contains a token, a code, a cookie or a query string.
#[derive(Debug, thiserror::Error)]
pub enum AccError {
    #[error("network: {0}")]
    Network(String),
    /// The server rejected the stored key (HTTP 401/403, invalid_grant): the card says "нужно войти снова".
    #[error("not signed in or key expired: {0}")]
    Auth(String),
    #[error("unexpected response: {0}")]
    Parse(String),
    #[error("host not allowed: {0}")]
    HostNotAllowed(String),
    #[error("rate limited")]
    RateLimited,
    #[error("io: {0}")]
    Io(String),
    #[error("crypto: {0}")]
    Crypto(String),
    #[error("unsupported: {0}")]
    Unsupported(&'static str),
    /// The key is a cache of the WebView profile (Steam, EA): the app must re-read it from the profile and retry.
    #[error("needs a fresh session from the store's web profile")]
    NeedsSession,
}

pub type Result<T> = std::result::Result<T, AccError>;
