//! The overlays other programs draw into games: which of them Hex can switch off, and the way back.
//!
//! [`steam`] knows the text of Steam's file, [`change`] writes it while Steam is closed and keeps what was there before, [`others`] names
//! the programs that only their own settings can quiet. No game and no process is touched.

pub mod change;
pub mod others;
pub mod steam;
