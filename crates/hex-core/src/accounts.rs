use crate::Source;
use serde::{Deserialize, Serialize};

/// State of one store account card (wire: camelCase string).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AccountState {
    SignedOut,
    SigningIn,
    SignedIn,
    Syncing,
    /// The stored key no longer works: the card says "нужно войти снова", owned games stay in the library.
    Expired,
    /// No public library API: the card only offers "open launcher" / "download".
    Unsupported,
}

/// One account card. Payload of `get_accounts` (array) and of the `account-changed` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountInfo {
    pub source: Source,
    pub name: String,
    pub launcher_installed: bool,
    pub can_sign_in: bool,
    pub beta: bool,
    pub state: AccountState,
    pub display_name: Option<String>,
    pub owned_count: Option<u32>,
    pub last_sync: Option<i64>,
    /// Steam only: PersonaName of the Steam client's most recent local account (no sign-in involved).
    pub local_name: Option<String>,
    /// Short English diagnostic of the last failed sign-in or sync.
    pub error: Option<String>,
}
