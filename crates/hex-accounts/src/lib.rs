//! hex-accounts: sign-in state, keys and owned games of the stores that have an account API.
//!
//! No Tauri and no UI here. The app (`hex-app/src/accounts.rs`) opens the store's own login page in a separate WebView window,
//! asks `nav::decide_n` (with the window's nonce) what each navigation may do, and hands the result (an authorization code, a cookie, a token) to [`Accounts`].
//! Hex never sees a password. Keys are stored with Windows DPAPI (`vault`), sent only to the store's own API hosts (`hosts`, `http`).
//! Contract: docs/ARCHITECTURE.md ("Accounts").

pub mod accounts;
pub mod ea;
pub mod epic;
pub mod error;
pub mod friends;
pub mod gog;
pub mod handover;
pub mod hosts;
pub mod http;
pub mod nav;
pub mod playtimes;
pub use hex_platform::steam::registry_vdf;
pub mod ps3trophy;
pub mod retroach;
pub mod steam;
pub mod steamcompat;
pub mod steamentry;
pub mod steamshortcuts;
pub mod steamstats;
pub mod steamswitch;
pub mod trophies;
pub mod trophypage;
pub mod urls;
pub mod util;
pub mod vault;
pub mod xbox;

pub use accounts::{can_sign_in, card_sources, Accounts, SyncHints, SyncOutcome};
pub use error::{AccError, Result};
pub use http::{Http, UreqHttp};
pub use vault::Credential;
