//! The saves in a shared folder with a password: `Hex Launcher/Saves/<32 hex digits>/<32 hex digits>.hex`. Which game or PC a folder
//! belongs to and what a file is can only be told with the key; how files are sealed is in `synckey`.

use crate::synckey::{self, Key, Kind, EXT, NAME};
use hex_store::saves::travel::shelf::{name_real, name_state, Cover};
use std::io::{self, Read, Write};

fn stem_of(n: &str) -> Option<String> {
    n.get(..NAME).map(str::to_ascii_lowercase).filter(|s| s.bytes().all(|b| b.is_ascii_hexdigit()))
}

impl Cover for Key {
    fn folder(&self, game: &str, device: &str) -> String {
        self.stem(Kind::Saves, &format!("folder/{game}/{device}"))
    }
    fn may_be(&self, _: &str, folder: &str) -> Option<Option<String>> {
        stem_of(folder).map(|_| None)
    }
    fn state(&self, game: &str) -> String {
        self.file_name(Kind::Saves, &name_state(game))
    }
    fn is_state(&self, game: &str, name: &str) -> bool {
        synckey::is_sealed_name(name) && stem_of(name) == stem_of(&self.state(game))
    }
    fn content(&self, game: &str, device: &str, sum: &str) -> String {
        self.file_name(Kind::Saves, &name_real(game, device, sum))
    }
    fn is_content(&self, stem: &str) -> bool {
        stem.len() == NAME && stem_of(stem).is_some()
    }
    fn size(&self, plain: u64) -> u64 {
        synckey::sealed_size(plain)
    }
    fn write(&self, _: &str, real: &str, from: &mut dyn Read, to: &mut dyn Write) -> io::Result<()> {
        self.seal_stream(Kind::Saves, real, from, to)
    }
    fn read(&self, name: &str, from: &mut dyn Read, to: &mut dyn Write, max: u64) -> io::Result<()> {
        self.open_stream(Kind::Saves, name, from, to, max).map(drop)
    }
    fn game_of(&self, _: &str, name: &str, beginning: &[u8]) -> Option<String> {
        let ours = name.len() == NAME + 1 + EXT.len();
        self.open_name(Kind::Saves, name, beginning).filter(|_| ours)?.strip_prefix("state/").map(str::to_string)
    }
}
