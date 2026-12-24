//! What the MCP server needs from the app. The app implements it over its own state; tests use a fake.
//! Everything returns plain JSON that is already limited to what an assistant may see (no tokens, no file paths, no art).
use serde_json::Value;

/// The user's answer to "let this assistant start a game?".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Once,
    /// Once, and this client may start games without asking from now on (until access is revoked).
    Always,
    Deny,
    /// Nobody answered in time.
    Timeout,
}

pub trait Backend: Send + Sync + 'static {
    /// Why no tool may answer now (the profile waits for its PIN, a child plays); asked before every call.
    fn closed(&self) -> Option<&'static str> {
        None
    }
    fn list_games(&self, q: &crate::args::ListGames) -> Result<Value, String>;
    fn game_info(&self, id: &str) -> Result<Value, String>;
    fn recently_played(&self, limit: usize) -> Result<Value, String>;
    fn not_played_for(&self, days: u32, limit: usize, installed_only: bool) -> Result<Value, String>;
    fn stats(&self, year: Option<i32>, tz_offset_min: i32) -> Result<Value, String>;
    fn wishlist_deals(&self) -> Result<Value, String>;
    fn search_store(&self, term: &str, limit: usize) -> Result<Value, String>;
    /// Whether the Friends panel is switched on in Hex (the tool is listed and answers only then).
    fn friends_enabled(&self) -> bool;
    fn friends_online(&self) -> Result<Value, String>;

    /// Title of a game id, `None` when there is no such game (hidden games count as absent).
    fn game_title(&self, id: &str) -> Option<String>;
    /// "Always allow this client" stored earlier.
    fn client_trusted(&self, client: &str) -> bool;
    fn trust_client(&self, client: &str);
    /// Blocks until the user answers in the app (or the app gives up). Called off the async threads.
    fn confirm_launch(&self, client: &str, id: &str, title: &str) -> Decision;
    fn launch(&self, id: &str) -> Result<(), String>;
}
