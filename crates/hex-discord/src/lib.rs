//! The voice call of the Discord that runs on this PC: who is in it, who speaks, and the microphone. Over the local connection Discord
//! offers other programs (<https://docs.discord.com/developers/topics/rpc.md>), never through Discord's files, its windows or its overlay.
//!
//! Discord gives this to an application's owner and its testers (up to 50), and to everybody once Discord has approved it. So Hex comes with
//! an application of its own ([`OURS`]), and whom Discord turns away there can use one they made themselves. The person says yes in Discord's
//! own window. There is no secret, the sign-in is protected by PKCE.
//!
//! [`talk::Talk`] is the whole conversation without a system: messages in, messages out. [`run`] carries it over the pipe. It sleeps until
//! Discord or Hex says something; who speaks is asked for only while somebody looks.

pub mod auth;
mod link;
pub mod talk;
mod wire;

pub use link::{is_there, run, Hears, Order};

/// The number of Hex's own application at Discord; it is public. Empty: there is none, and each person needs one of their own.
pub const OURS: &str = "";
/// What Hex may ask Discord for: the call and the microphone. Neither messages nor servers.
pub const SCOPES: [&str; 3] = ["rpc", "rpc.voice.read", "rpc.voice.write"];
/// What has to stand under "Redirects" of the application. Nothing is ever opened there: Discord wants the word when the code is changed
/// for a key.
pub const REDIRECT: &str = "http://127.0.0.1";

/// The number of an application: digits only, so nothing else ever reaches an address.
pub fn is_id(s: &str) -> bool {
    (17..=20).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
}
