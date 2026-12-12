//! Hex Launcher's MCP server for AI assistants (Claude Desktop, Claude Code, ...).
//!
//! * Protocol: Model Context Protocol 2026-07-28 through the official Rust SDK (`rmcp` 3.x), which also answers older clients
//!   (2025-11-25 and earlier) in their own revision.
//! * Transport: a local named pipe in the running app, reached through `hex-launcher.exe --mcp` (stdio for the client).
//!   No TCP port is ever opened. See `docs/mcp.md` for the security model.
//! * The app plugs in through [`backend::Backend`]; this crate knows nothing about Tauri or the library format.

#[cfg(windows)]
mod acl;
pub mod args;
pub mod audit;
pub mod auth;
pub mod backend;
pub mod limits;
#[cfg(windows)]
pub mod pipe;
pub mod server;

pub use audit::{AuditEntry, AuditLog};
pub use auth::TokenStore;
pub use backend::{Backend, Decision};
pub use limits::Limits;
pub use server::{UserServer, PROTOCOL_VERSION};

/// Name of the pipe of one data root: the same on both ends, different for every data folder (tests, portable copies).
pub fn pipe_name(root: &std::path::Path) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in root.to_string_lossy().to_lowercase().replace('/', "\\").trim_end_matches('\\').bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!(r"\\.\pipe\hex-launcher-mcp-{h:016x}")
}
