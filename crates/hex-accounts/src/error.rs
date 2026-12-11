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
    /// The account was signed out while this ran: nothing may be stored.
    #[error("signed out meanwhile")]
    Cancelled,
}

impl AccError {
    /// Short stable code for the card (the UI maps it to one plain sentence). No secrets.
    pub fn code(&self) -> &str {
        match self {
            AccError::Network(_) => "network",
            AccError::RateLimited => "rate-limited",
            AccError::Parse(m) if m.starts_with(crate::ea::CHANGED_MESSAGE) => "ea-site-changed",
            AccError::Parse(_) => "sync-failed",
            AccError::Auth(_) | AccError::NeedsSession => "session-expired",
            AccError::Io(_) => "io",
            _ => "sync-failed",
        }
    }
}

pub type Result<T> = std::result::Result<T, AccError>;
