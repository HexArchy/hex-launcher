//! hex-core: pure data types and contracts shared by every Hex Launcher crate.
//!
//! No IO lives here. Sources, store and app all depend on this crate; it depends on nothing but serde.
//! All wire types serialize to camelCase JSON (see `docs/ARCHITECTURE.md`).

mod accounts;
mod art;
mod game;
mod ipc;
mod launch;
mod settings;
mod source;

pub use accounts::{AccountInfo, AccountState};
pub use art::{ComponentInfo, ComponentState, HeroArt};
pub use game::{Game, GameId, ScannedGame, Session, UserState, STATUSES};
pub use ipc::{
    summarize_launchers, Environment, GameRunState, GameStateEvent, LauncherDetection, LauncherSummary, LibraryPayload, PlayniteImportReport,
    PlayniteInfo, PreparePhase, PrepareState, EVENT_PREPARE_PROGRESS,
    EVENT_ACCOUNT_CHANGED, EVENT_COMPONENT_PROGRESS, EVENT_GAME_STATE, EVENT_LIBRARY_CHANGED,
};
pub use launch::LaunchCmd;
pub use settings::{Segment, Settings, SortKey, View};
pub use source::{LauncherInfo, LibrarySource, Source, SourceError};

/// Bumped when the on-disk schema or the IPC contract changes incompatibly.
pub const SCHEMA_VERSION: u32 = 1;
