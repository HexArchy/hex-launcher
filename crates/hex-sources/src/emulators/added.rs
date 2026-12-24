//! Emulators in folders the user pointed at ("Folder of games"): a portable copy that no installer and no shortcut tells about.
//! The programs are kept in `gamefolders.json`, which the app writes; here they are only read.

use super::find;
use hex_platform::Os;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const DEPTH: usize = 3;
const MAX_DIRS: usize = 3000;
const MAX_FOUND: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Portable {
    /// `PCSX2`.
    pub name: &'static str,
    /// The program, the AppImage or the `.app`.
    pub program: PathBuf,
}

/// Is this file (by its name alone) an emulator Hex can read?
pub fn is_emulator(program: &Path) -> bool {
    find::kind(Os::current(), program).is_some()
}

/// Emulators below `root`, the folder itself included. Links are not followed and nothing is run.
pub fn in_folder(root: &Path, stop: &AtomicBool) -> Vec<Portable> {
    look(Os::current(), root, stop)
}

pub(super) fn look(os: Os, root: &Path, stop: &AtomicBool) -> Vec<Portable> {
    let mut out: Vec<Portable> = Vec::new();
    let mut todo = std::collections::VecDeque::from([(root.to_path_buf(), 0usize)]);
    let mut seen = 0;
    while let Some((dir, depth)) = todo.pop_front() {
        seen += 1;
        if seen > MAX_DIRS || out.len() >= MAX_FOUND || stop.load(Ordering::Relaxed) {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut here: Vec<(PathBuf, bool)> =
            rd.flatten().take(6000).filter_map(|e| Some((e.path(), e.file_type().ok()?))).map(|(p, t)| (p, t.is_dir())).collect();
        here.sort();
        let mut found: Vec<Portable> = Vec::new();
        for (p, folder) in &here {
            let app = os == Os::Macos && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("app"));
            if *folder && !app {
                continue;
            }
            // on a Mac the bundle is the program; elsewhere a file is
            if *folder != (os == Os::Macos) {
                continue;
            }
            // several builds in one folder (AVX2, SSE4) are one emulator
            if let Some(e) = find::kind(os, p).filter(|e| !found.iter().any(|f| f.name == e.name())) {
                found.push(Portable { name: e.name(), program: p.clone() });
            }
        }
        // below an emulator lie its own files
        if found.is_empty() && depth < DEPTH {
            todo.extend(here.into_iter().filter(|(p, d)| *d && !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("app"))).map(|(p, _)| (p, depth + 1)));
        }
        out.append(&mut found);
    }
    out.truncate(MAX_FOUND);
    out
}

/// The programs in `gamefolders.json`: `{"folders":[{"path":"…","emulators":["…"]}]}`.
pub(super) fn read(file: &Path) -> Vec<PathBuf> {
    let small = std::fs::metadata(file).is_ok_and(|m| m.len() < 32 << 20);
    let v = small.then(|| std::fs::read(file).ok()).flatten().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()).unwrap_or_default();
    let folders = v.get("folders").and_then(|f| f.as_array()).into_iter().flatten();
    folders
        .filter_map(|f| f.get("emulators")?.as_array())
        .flatten()
        .filter_map(|p| p.as_str())
        .filter(|p| !p.starts_with(r"\\") && !p.starts_with("//"))
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .take(100)
        .collect()
}
