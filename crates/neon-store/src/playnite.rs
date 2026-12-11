//! Playnite import. STUB: to be implemented. Reads a COPY of Playnite's library files; never writes
//! to or starts Playnite.

use crate::{Store, StoreError};
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportReport {
    /// Games whose favourite/hidden/playtime/last-played state was imported.
    pub matched: u32,
    /// Playnite games with no counterpart in the current library.
    pub unmatched: u32,
}

/// Import user state (favourites, hidden, playtime, last played) from a Playnite data directory
/// (default `%APPDATA%\Playnite`), matching by source + native id.
pub fn import_playnite(_store: &mut Store, _playnite_dir: &Path) -> Result<ImportReport, StoreError> {
    Err(StoreError::Other("Playnite import is not implemented yet".into()))
}
