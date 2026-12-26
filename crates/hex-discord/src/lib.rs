//! The voice call of the Discord that runs on this PC: who is in it, who speaks, and the microphone. Over the local connection Discord
//! offers other programs (<https://docs.discord.com/developers/topics/rpc.md>), never through Discord's files, its windows or its overlay.
//!
//! Discord gives this to an application of the person's own only: they make one at Discord, give Hex its number (which is public) and say
//! yes in Discord's own window. There is no secret, the sign-in is protected by PKCE.
//!
//! [`talk::Talk`] is the whole conversation without a system: messages in, messages out. [`run`] carries it over the pipe. It sleeps until
//! Discord or Hex says something; who speaks is asked for only while somebody looks.

pub mod auth;
mod link;
pub mod talk;
mod wire;

pub use link::{is_there, run, Hears, Order};

/// What Hex may ask Discord for: the call and the microphone. Neither messages nor servers.
pub const SCOPES: [&str; 3] = ["rpc", "rpc.voice.read", "rpc.voice.write"];
/// What has to stand under "Redirects" of the application. Nothing is ever opened there: Discord wants the word when the code is changed
/// for a key.
pub const REDIRECT: &str = "http://127.0.0.1";

/// The number of an application: digits only, so nothing else ever reaches an address.
pub fn is_id(s: &str) -> bool {
    (17..=20).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
}
