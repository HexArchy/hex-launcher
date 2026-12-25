//! One error type for every capability. `Unsupported` is the one the UI cares about: it means "hide this feature".

use serde::Serialize;

pub type Result<T> = std::result::Result<T, PlatformError>;

/// Everything the platform layer can do. Wire names are camelCase (`"displayControl"`), for the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Capability {
    SecretStore,
    Paths,
    ProcessLauncher,
    DisplayControl,
    Gamepad,
    Notifier,
    Autostart,
    Tray,
    Elevation,
    SystemInfo,
    StoreLocator,
    StreamingHost,
    StreamClient,
    Audio,
    Power,
    SystemStatus,
    UserFolders,
    CloudFolders,
    Dialogs,
    Clipboard,
    Trash,
    HdrPictures,
    ClientWindows,
    PadReader,
    Pointer,
    Lan,
    BluetoothPage,
    KeepAwake,
    Shortcuts,
    VendorSetups,
    Frames,
    Overlay,
}

impl Capability {
    pub const ALL: [Capability; 32] = [
        Capability::SecretStore,
        Capability::Paths,
        Capability::ProcessLauncher,
        Capability::DisplayControl,
        Capability::Gamepad,
        Capability::Notifier,
        Capability::Autostart,
        Capability::Tray,
        Capability::Elevation,
        Capability::SystemInfo,
        Capability::StoreLocator,
        Capability::StreamingHost,
        Capability::StreamClient,
        Capability::Audio,
        Capability::Power,
        Capability::SystemStatus,
        Capability::UserFolders,
        Capability::CloudFolders,
        Capability::Dialogs,
        Capability::Clipboard,
        Capability::Trash,
        Capability::HdrPictures,
        Capability::ClientWindows,
        Capability::PadReader,
        Capability::Pointer,
        Capability::Lan,
        Capability::BluetoothPage,
        Capability::KeepAwake,
        Capability::Shortcuts,
        Capability::VendorSetups,
        Capability::Frames,
        Capability::Overlay,
    ];
}

/// Why a capability is missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    /// The OS has no such thing (DisplayConfig HDR on macOS, UAC on Linux...). Hide the feature for good.
    NotOnThisOs,
    /// Possible on this OS but not written yet (see the support matrix in docs/platform.md).
    NotImplemented,
    /// A required program or service is missing (no Secret Service daemon, no `notify-send`, launcher not installed).
    MissingDependency,
}

impl std::fmt::Display for Reason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Reason::NotOnThisOs => "not available on this operating system",
            Reason::NotImplemented => "not implemented on this operating system yet",
            Reason::MissingDependency => "a required program or service is missing",
        })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum PlatformError {
    #[error("{capability:?}: {reason}")]
    Unsupported { capability: Capability, reason: Reason },
    #[error("not found: {0}")]
    NotFound(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    /// Keyring / DPAPI / sealing failures. Never carries secret material.
    #[error("secret store: {0}")]
    Secret(String),
    #[error("invalid input: {0}")]
    Invalid(String),
    #[error("{0}")]
    Other(String),
}

impl PlatformError {
    pub fn unsupported(capability: Capability, reason: Reason) -> Self {
        PlatformError::Unsupported { capability, reason }
    }

    pub fn is_unsupported(&self) -> bool {
        matches!(self, PlatformError::Unsupported { .. })
    }
}
