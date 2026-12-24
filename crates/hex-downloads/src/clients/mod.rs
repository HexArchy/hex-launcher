//! The launchers themselves: getting the program of a store that is not on this computer, once the person asks for it.
//!
//! Hex downloads the company's own setup from an address in [`table`], makes sure that the company signed it, and opens its window.
//! From there on everything (licence, permission, folder) is between the person and that window. One at a time.

mod service;
pub mod table;

pub use service::{Clients, Hands, Issue, Phase, View};
pub use table::{client, Client, Download};
