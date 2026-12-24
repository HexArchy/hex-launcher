//! Hex Launcher Setup: the picture and the sound of the installation. The NSIS installer inside does the work; this program shows it.
//! Windows only; on other systems the crate is just its pure half, so its tests run there too.

pub mod anim;
pub mod cli;
pub mod follow;
pub mod host;
/// The same file as in `hex-core`, which this small program does not link.
#[path = "../../hex-core/src/lang.rs"]
pub mod lang;
pub mod mesh;
pub mod payload;
pub mod preview;
pub mod scene;
pub mod show;
pub mod synth;
pub mod text;
#[cfg(windows)]
pub mod win;
pub mod work;
