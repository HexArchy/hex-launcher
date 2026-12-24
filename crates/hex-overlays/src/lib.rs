//! The overlay a launcher draws into its games: when it may be switched off for one of them, and how.
//!
//! Only Steam has a switch per game that lies in a file. [`rules`] decides whether to offer it at all, [`steam`] knows the text of the
//! file, [`change`] writes it with a way back. No game and no process is touched.

pub mod change;
pub mod rules;
pub mod steam;
