//! Which folders Hex may move or delete for a store. The paths come from the store's files and from Hex's journal, and either can be
//! damaged: a wrong one would take the user's own files along.

use hex_platform::{drives::path_key, Platform};
use hex_store::saves::{Guard, Loc};
use std::path::{Path, PathBuf};

const USERS: [&str; 10] = ["Desktop", "Documents", "Downloads", "Pictures", "Music", "Videos", "Movies", "OneDrive", "Library", "AppData/Local"];

/// The same place, as this system compares names.
pub fn same(a: &Path, b: &Path) -> bool {
    let os = Platform::shared().os();
    path_key(os, a) == path_key(os, b)
}

/// Can `dir` be the folder of one game: no drive, no network folder, nothing of the system or of Hex, no folder other things live in?
pub fn one_game(dir: &Path) -> bool {
    let paths = Platform::shared().paths();
    let shared: Vec<PathBuf> = paths.home_dir().into_iter().flat_map(|h| USERS.map(|n| h.join(n)).into_iter().chain([h.clone()])).collect();
    let guard = Guard { shared, programs: vec![], forbidden: vec![paths.data_dir()] };
    // the real path decides: a link or a mapped drive may lead elsewhere
    guard.check(&Loc::folder(dir)).is_ok_and(|l| !hex_store::custom::is_system_program(&l.dir.to_string_lossy()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::Dir;

    #[test]
    fn only_a_folder_of_its_own_counts() {
        let d = Dir::new("place");
        d.put("Games/Sugar/g.exe", "x");
        assert!(one_game(&d.0.join("Games").join("Sugar")));
        let home = Platform::shared().paths().home_dir().unwrap();
        let up = d.0.join("Games").join("..").join("Games");
        let mut bad = vec![home.clone(), home.join("Documents"), home.parent().unwrap().to_path_buf(), up, PathBuf::from("Games"), PathBuf::new()];
        bad.push(d.0.ancestors().last().unwrap().to_path_buf());
        bad.push(Platform::shared().paths().data_dir().join("saves"));
        if cfg!(windows) {
            bad.extend([r"\\server\share\Sugar", r"C:\Windows\System32", r"C:\Program Files"].map(PathBuf::from));
        } else {
            bad.extend(["/usr/bin", "/etc"].map(PathBuf::from));
        }
        for b in bad {
            assert!(!one_game(&b), "{}", b.display());
        }
    }
}
