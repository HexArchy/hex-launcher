//! Data types and contracts shared by every Hex Launcher crate. No IO here.
//! Wire types serialize to camelCase JSON (see `docs/ARCHITECTURE.md`).

mod accounts;
mod art;
mod downloads;
mod game;
mod ipc;
pub mod lang;
mod launch;
mod settings;
mod source;
mod thirdparty;

pub use accounts::{AccountInfo, AccountState};
pub use art::{ComponentInfo, ComponentState, HeroArt};
pub use downloads::{
    ActionRoute, ActionSupport, BackendInfo, BackendStep, ControlLevel, DownloadAction, DownloadBackend, DownloadIssue, DownloadItem, DownloadKind,
    DownloadPlan, DownloadRequest, DownloadState, DownloadTarget, DownloadVariant, DownloadWait, DownloadsView, FileEdit, InstalledMark, ObservedDownload,
    EVENT_DOWNLOADS_CHANGED,
};
pub use game::{trophy_id_ok, CopyRef, Game, GameId, Hours, PlayedFrom, ScannedGame, Session, UserState};
pub use game::{NOTE_MAX, PLAY_NEXT_LIMIT, PLAY_NEXT_MAX, RATING_MAX, STATUSES, TROPHY_PINS_MAX};
pub use ipc::{
    summarize_launchers, Environment, GameRunState, GameStateEvent, LauncherDetection, LauncherSummary, LibraryPayload, PlayniteImportReport, PlayniteInfo,
    PreparePhase, PrepareState, SmartCollection, EVENT_ACCOUNT_CHANGED, EVENT_COMPONENT_PROGRESS, EVENT_DETAILS_UPDATED, EVENT_GAME_STATE,
    EVENT_LIBRARY_CHANGED, EVENT_PREPARE_PROGRESS,
};
pub use lang::Lang;
pub use launch::LaunchCmd;
pub use settings::{DisplayName, Segment, Settings, SortKey, View};
pub use source::{LauncherInfo, LibrarySource, Source, SourceError};
pub use thirdparty::{GroupLauncher, LauncherGroup};

/// A stored timestamp may lie a little in the future (clock skew between runs); more than this and the clock was set back.
pub const CLOCK_SKEW_SECS: i64 = 300;

/// Seconds since `then`. A timestamp from the future counts as infinitely old, so after the clock was set back caches
/// refresh and back-offs end instead of waiting for the clock to catch up.
pub fn age_secs(now: i64, then: i64) -> i64 {
    if then > now.saturating_add(CLOCK_SKEW_SECS) {
        i64::MAX
    } else {
        now.saturating_sub(then).max(0)
    }
}

/// The name Hex gives itself in every request of its own: the real version, and the public page of the project (Wikimedia answers nameless
/// programs with 429). Only the requests of and about add-ons say less (`hex-addons/src/net.rs`): no version leaves with them.
pub const USER_AGENT: &str = concat!("HexLauncher/", env!("CARGO_PKG_VERSION"), " (+https://github.com/HexArchy/hex-launcher)");

/// Bumped when the on-disk schema or the IPC contract changes incompatibly.
pub const SCHEMA_VERSION: u32 = 1;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn age_of_timestamps_with_a_wrong_clock() {
        assert_eq!(age_secs(1000, 400), 600);
        assert_eq!(age_secs(1000, 1000), 0);
        assert_eq!(age_secs(1000, 1000 + CLOCK_SKEW_SECS), 0, "a little skew is fine");
        assert_eq!(age_secs(1000, 1000 + CLOCK_SKEW_SECS + 1), i64::MAX, "from the future: infinitely old");
    }
}
