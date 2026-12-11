use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// One background-art candidate of a game (absolute local file, its pixel size and where it came from).
/// `kind`: `hero` (Steam library hero, key art), `upscaled` (AI-enlarged key art), `lanczos` (smoothly enlarged key art),
/// `background` (Steam store background), `playnite` (picture imported from Playnite), `screenshot` (gameplay).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeroArt {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub kind: String,
}

/// State of an optional downloadable component.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ComponentState {
    Absent,
    Downloading,
    Ready,
    Failed,
}

/// Wire form of a component (command results and the `component-progress` event).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentInfo {
    pub id: String,
    pub version: String,
    pub state: ComponentState,
    /// 0.0..=1.0 while downloading or unpacking, 1.0 when ready.
    pub progress: f32,
    /// English diagnostic text of the last failure (the UI shows its own message).
    pub error: Option<String>,
    /// Download size in bytes when known.
    pub size_bytes: Option<u64>,
}
