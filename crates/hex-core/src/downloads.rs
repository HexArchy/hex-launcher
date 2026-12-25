//! Downloads: what a store client is installing, updating or moving, and what Hex may do about it. Shared by the download service
//! (`hex-downloads`), the UI and the addon API. Types only; see "Downloads" in docs/ARCHITECTURE.md.

use crate::{LaunchCmd, Source, SourceError};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DownloadState {
    /// In Hex's queue or in the store's (`DownloadItem::wait` says what it waits for).
    Queued,
    Preparing,
    Downloading,
    Paused,
    Verifying,
    Installing,
    Done,
    Failed,
}

impl DownloadState {
    /// Finished one way or the other: belongs to the "recent" list.
    pub fn is_over(self) -> bool {
        matches!(self, DownloadState::Done | DownloadState::Failed)
    }
    /// Work is going on right now (disk or network).
    pub fn is_busy(self) -> bool {
        matches!(self, DownloadState::Preparing | DownloadState::Downloading | DownloadState::Verifying | DownloadState::Installing)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DownloadKind {
    Install,
    Update,
    Move,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DownloadAction {
    Install,
    Update,
    Pause,
    Resume,
    Cancel,
    Move,
    /// Show this download in the store's own window.
    OpenClient,
}

/// What the user sees of the store client while an action runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ActionRoute {
    /// Nothing.
    Quiet,
    /// The client is closed through its own exit and comes back in the tray.
    ClientRestart,
    /// Nothing, but the client must not be running: Hex cannot close it, the user does.
    ClientClosed,
    /// The client is closed through its own exit and stays closed until the download is resumed.
    ClientStops,
    /// The client shows its own window or dialog.
    ClientWindow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionSupport {
    pub action: DownloadAction,
    pub route: ActionRoute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ControlLevel {
    /// Everything is done in Hex.
    Full,
    /// Hex starts it and shows progress; some steps happen in the store's window.
    StartAndWatch,
    /// Hex can open the store and see the result.
    WatchOnly,
}

/// What one store supports on this PC, declared by its backend. Actions that are not listed do not exist for the store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackendInfo {
    pub source: Source,
    pub level: ControlLevel,
    pub actions: Vec<ActionSupport>,
    /// The drive can be chosen in Hex.
    pub drive_choice: bool,
    /// Downloads started outside Hex are noticed.
    pub watches: bool,
    pub shows_progress: bool,
    pub shows_speed: bool,
    pub installed: bool,
}

impl BackendInfo {
    pub fn route(&self, a: DownloadAction) -> Option<ActionRoute> {
        self.actions.iter().find(|x| x.action == a).map(|x| x.route)
    }
}

/// Why a queued item has not started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DownloadWait {
    GameRunning,
    /// The store is downloading something; Hex does not interrupt it.
    OtherDownload,
    /// The user has to quit the store client first (Hex cannot do it).
    CloseClient,
    /// In the store's own queue.
    StoreQueue,
    /// A pause: the client was asked to exit and is on its way out.
    ClosingClient,
    /// The store shows a question (an agreement, a folder, a sign-in) and goes on when the user has answered it there.
    YourAnswer,
    /// The store has no connection and tries again by itself.
    NoConnection,
}

/// Why something failed. Codes, not text: the UI has the words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DownloadIssue {
    ClientMissing,
    /// The client did not exit in time. Nothing was changed.
    ClientDidNotClose,
    /// A file of the store looks different from what Hex knows. Nothing was changed.
    UnknownFormat,
    NoSpace,
    /// The folder is already there and is not empty.
    FolderTaken,
    /// Writing failed; the previous files were put back.
    WriteFailed,
    /// Copying to the other drive failed; the game stays where it was.
    MoveFailed,
    /// Hex was closed in the middle.
    Interrupted,
    /// The store reports an error of its own.
    StoreError,
    StartFailed,
    /// The client must not be closed at this moment (a game or something else is running). Nothing was changed.
    NotNow,
    /// There is no newer version.
    UpToDate,
    /// The store wants the user to sign in again.
    SignIn,
    /// The store's own tool that Hex drives could not be fetched, checked or started.
    ToolFailed,
    /// The store cannot write or read files on the drive.
    DiskError,
    /// The store has no rights in the game's folder.
    NoAccess,
    /// Another program holds a file of the game.
    FileLocked,
    /// The store does not hand this game out now (not released, region, parental control, purchase pending).
    NotAvailable,
}

/// One row of the Downloads screen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadItem {
    /// Same as the game's id (`steam:570`): a game has one download at a time.
    pub id: String,
    pub source: Source,
    pub title: String,
    pub kind: DownloadKind,
    pub state: DownloadState,
    pub wait: Option<DownloadWait>,
    pub issue: Option<DownloadIssue>,
    pub bytes_done: Option<u64>,
    pub bytes_total: Option<u64>,
    /// `bytes_done` is worked out from the speed the store logs, not reported by it.
    pub estimated: bool,
    /// Smoothed, bytes per second.
    pub speed_bps: Option<u64>,
    pub eta_secs: Option<u64>,
    /// Library or folder it goes to.
    pub folder: Option<PathBuf>,
    /// `D:` on Windows, the mount or folder elsewhere.
    pub drive: Option<String>,
    /// Started in the store, not in Hex.
    pub external: bool,
    /// What can be done with this item now.
    pub actions: Vec<ActionSupport>,
    /// Unix seconds.
    pub started_at: i64,
    pub finished_at: Option<i64>,
    /// When the store will start it by itself (Unix seconds). Only for one in the store's own queue, and only when the store says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_at: Option<i64>,
    /// With `DownloadWait::GameRunning`: the name of what has to be closed, when it is not a game Hex shows as running.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait_for: Option<String>,
}

/// A place a store can install to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadTarget {
    pub path: PathBuf,
    /// Name of the drive (`D:`), from the same drive list as the disk space screen. Filled in by the service.
    pub drive: String,
    pub free_bytes: Option<u64>,
    /// `None`: the size of the game or the free space is not known.
    #[serde(default)]
    pub fits: Option<bool>,
    /// The store's own default.
    pub is_default: bool,
}

/// Everything the UI and addons read. `active` is in display order.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadsView {
    pub active: Vec<DownloadItem>,
    /// Newest first.
    pub recent: Vec<DownloadItem>,
    pub speed_bps: u64,
}

/// One of several things a store offers for a game (the game, a demo, another build). Only for stores Hex drives itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadVariant {
    pub id: String,
    pub name: String,
    pub size_bytes: Option<u64>,
}

/// What the user can choose for one game: sent before a sheet is shown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadPlan {
    pub id: String,
    pub action: DownloadAction,
    pub route: ActionRoute,
    /// Empty: the store asks for the folder itself, or there is nothing to choose.
    pub targets: Vec<DownloadTarget>,
    /// Index of the target to offer first: the one with the most free space, of equal ones the store's default.
    #[serde(default)]
    pub preferred: usize,
    /// Bytes needed, when known.
    pub size_bytes: Option<u64>,
    /// More than one: the user picks first, and the plan is asked for again with that choice.
    #[serde(default)]
    pub variants: Vec<DownloadVariant>,
}

/// A wish of the user, kept in Hex's queue until the store can take it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadRequest {
    pub id: String,
    pub source: Source,
    pub native_id: String,
    pub title: String,
    pub action: DownloadAction,
    #[serde(default)]
    pub target: Option<PathBuf>,
    /// The account signed in to Hex owns it or may play it through its Steam family, or it is installed. Without that Hex leaves the install to the store's dialog.
    #[serde(default)]
    pub owned: bool,
    #[serde(default)]
    pub install_dir: Option<PathBuf>,
    #[serde(default)]
    pub size_bytes: Option<u64>,
    /// `DownloadVariant::id` the user picked.
    #[serde(default)]
    pub variant: Option<String>,
    #[serde(default)]
    pub at: i64,
}

/// What a backend sees in the store's own files right now.
#[derive(Debug, Clone, PartialEq)]
pub struct ObservedDownload {
    pub native_id: String,
    pub title: Option<String>,
    pub kind: DownloadKind,
    pub state: DownloadState,
    pub issue: Option<DownloadIssue>,
    pub bytes_done: Option<u64>,
    pub bytes_total: Option<u64>,
    pub estimated: bool,
    /// Why a queued one waits. `None`: it is in the store's own queue.
    pub wait: Option<DownloadWait>,
    /// Bytes per second as the store reports it. `None`: the service works it out from `bytes_done`.
    pub speed_bps: Option<u64>,
    pub folder: Option<PathBuf>,
}

/// How a backend answers a request.
#[derive(Debug, Clone, PartialEq)]
pub enum BackendStep {
    /// Hand this to the store; it goes on by itself.
    Open(LaunchCmd),
    /// Change these files while the client is closed, then start it in the tray.
    Edit(Vec<FileEdit>),
    /// Close the client and leave it closed: the store has no other pause that can be reached from outside.
    Close,
    /// Copy these folders (from, to) while the client may still run, close it, change the files, then delete the old folders.
    Relocate { folders: Vec<(PathBuf, PathBuf)>, edits: Vec<FileEdit> },
}

/// One change to a file of another launcher. `before` is what the backend read and understood: if the file differs by the time
/// it is written, nothing is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEdit {
    pub path: PathBuf,
    /// `None`: the file must not exist.
    pub before: Option<Vec<u8>>,
    /// `None`: delete it.
    pub after: Option<Vec<u8>>,
}

/// Per library folder the native ids of the games that are completely installed there.
pub type InstalledMark = BTreeMap<PathBuf, BTreeSet<String>>;

/// One store. Reads the client's local files; never executes or writes anything itself: it answers with data
/// (`BackendStep`) and the download service carries it out, with the same safety steps for every store.
pub trait DownloadBackend: Send + Sync {
    fn source(&self) -> Source;
    fn info(&self) -> BackendInfo;
    /// Downloads in the store now. Called every few seconds, so it must be cheap. `client_running` tells a stopped download from a live one.
    fn watch(&self, client_running: bool) -> Result<Vec<ObservedDownload>, SourceError>;
    /// What is installed, as of the last `watch` and without another look at the disk, to notice what the store installs or removes by
    /// itself. `None`: this store does not tell, or something could not be read this time.
    fn installed_mark(&self) -> Option<InstalledMark> {
        None
    }
    /// When the store will start this queued download by itself (Unix seconds), as of the last `watch`. Called under the service's lock.
    fn due_at(&self, _native_id: &str) -> Option<i64> {
        None
    }
    /// The store is busy with something that is not a download of its own (workshop items): it must not be closed now.
    fn busy_elsewhere(&self) -> bool {
        false
    }
    /// After a download is gone from `watch`: did it finish (the game is there), or was it cancelled?
    fn is_installed(&self, native_id: &str) -> bool;
    /// Folders the user can choose from.
    fn targets(&self) -> Vec<DownloadTarget> {
        Vec::new()
    }
    /// How this request would be done now. Also used to tell the user what will happen, so it must not depend on the client's state.
    fn route(&self, req: &DownloadRequest) -> Result<ActionRoute, DownloadIssue>;
    /// The step itself, worked out from the files as they are at this moment.
    fn step(&self, req: &DownloadRequest) -> Result<BackendStep, DownloadIssue>;

    /// Can a journal of an interrupted step for this game be true: are these the files the store keeps about it, and folders its games
    /// lie in? Asked before any of them is put back or deleted.
    fn may_recover(&self, _native_id: &str, _files: &[&Path], _folders: &[(PathBuf, PathBuf)]) -> bool {
        false
    }

    // ---- only for a store whose own command-line tool Hex drives (itch.io with butler): there the backend does the work itself

    /// Requests with the route `Quiet` go to [`DownloadBackend::act`], and there is no store client that has a queue of its own.
    fn drives(&self) -> bool {
        false
    }
    /// The same for one game, where another program downloads for the store as well (Heroic).
    fn drives_game(&self, _native_id: &str) -> bool {
        self.drives()
    }
    /// What the store offers for this game and how much room it takes. May ask the network.
    fn offer(&self, _req: &DownloadRequest) -> Result<(Vec<DownloadVariant>, Option<u64>), DownloadIssue> {
        Ok((Vec::new(), None))
    }
    fn act(&self, _req: &DownloadRequest) -> Result<(), DownloadIssue> {
        Err(DownloadIssue::StartFailed)
    }
    /// Unfinished work, running or not: the service then looks for running games more thoroughly.
    fn has_work(&self) -> bool {
        false
    }
    /// Called on every look, also while a game runs: go on, hold still, or end an idle tool.
    fn keep(&self, _game_running: bool) {}
}

impl<T: DownloadBackend + ?Sized> DownloadBackend for std::sync::Arc<T> {
    fn source(&self) -> Source {
        (**self).source()
    }
    fn info(&self) -> BackendInfo {
        (**self).info()
    }
    fn watch(&self, client_running: bool) -> Result<Vec<ObservedDownload>, SourceError> {
        (**self).watch(client_running)
    }
    fn installed_mark(&self) -> Option<InstalledMark> {
        (**self).installed_mark()
    }
    fn due_at(&self, native_id: &str) -> Option<i64> {
        (**self).due_at(native_id)
    }
    fn busy_elsewhere(&self) -> bool {
        (**self).busy_elsewhere()
    }
    fn is_installed(&self, native_id: &str) -> bool {
        (**self).is_installed(native_id)
    }
    fn targets(&self) -> Vec<DownloadTarget> {
        (**self).targets()
    }
    fn route(&self, req: &DownloadRequest) -> Result<ActionRoute, DownloadIssue> {
        (**self).route(req)
    }
    fn step(&self, req: &DownloadRequest) -> Result<BackendStep, DownloadIssue> {
        (**self).step(req)
    }
    fn may_recover(&self, native_id: &str, files: &[&Path], folders: &[(PathBuf, PathBuf)]) -> bool {
        (**self).may_recover(native_id, files, folders)
    }
    fn drives(&self) -> bool {
        (**self).drives()
    }
    fn drives_game(&self, native_id: &str) -> bool {
        (**self).drives_game(native_id)
    }
    fn offer(&self, req: &DownloadRequest) -> Result<(Vec<DownloadVariant>, Option<u64>), DownloadIssue> {
        (**self).offer(req)
    }
    fn act(&self, req: &DownloadRequest) -> Result<(), DownloadIssue> {
        (**self).act(req)
    }
    fn has_work(&self) -> bool {
        (**self).has_work()
    }
    fn keep(&self, game_running: bool) {
        (**self).keep(game_running);
    }
}

pub const EVENT_DOWNLOADS_CHANGED: &str = "downloads-changed";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_names() {
        assert_eq!(serde_json::to_value(DownloadState::Downloading).unwrap(), "downloading");
        assert_eq!(serde_json::to_value(DownloadAction::OpenClient).unwrap(), "openClient");
        assert_eq!(serde_json::to_value(ActionRoute::ClientRestart).unwrap(), "clientRestart");
        assert_eq!(serde_json::to_value(DownloadIssue::NoSpace).unwrap(), "noSpace");
        assert_eq!(serde_json::to_value(DownloadsView::default()).unwrap(), serde_json::json!({"active":[],"recent":[],"speedBps":0}));
    }
}
