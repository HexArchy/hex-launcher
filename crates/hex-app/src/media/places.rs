//! Which folders hold captures here. Where the capture programs of this OS write is known to hex-platform.

use super::scan::{Kind, Root};
use hex_platform::files::plain;
use hex_platform::CaptureFolders;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// Folders that take a search to find: OBS profiles and the emulators. Looked for with every walk, remembered in between.
#[derive(Clone, Default)]
struct Searched {
    obs: Vec<PathBuf>,
    emulators: Vec<PathBuf>,
}

static SEARCHED: Mutex<Option<Searched>> = Mutex::new(None);

/// [`known`] after looking for programs that were installed since.
pub fn fresh(steam: impl Fn() -> Option<PathBuf>) -> Vec<Root> {
    *SEARCHED.lock().unwrap_or_else(PoisonError::into_inner) = None;
    known(steam)
}

fn searched(config: Option<PathBuf>, windows: bool) -> Searched {
    let mut s = SEARCHED.lock().unwrap_or_else(PoisonError::into_inner);
    // elsewhere OBS writes into the home folder or a folder macOS guards with a question
    s.get_or_insert_with(|| Searched {
        obs: config.filter(|_| windows).map(|c| obs_folders(&c)).unwrap_or_default(),
        emulators: hex_sources::emulators::screenshot_folders(),
    })
    .clone()
}

/// Where the profiles of OBS record to (`basic.ini`); its usual place is the videos folder, which it does not write down.
fn obs_folders(config: &Path) -> Vec<PathBuf> {
    let profiles = config.join("obs-studio").join("basic").join("profiles");
    let mut out: Vec<PathBuf> = Vec::new();
    for d in std::fs::read_dir(profiles).into_iter().flatten().flatten().take(50) {
        let f = d.path().join("basic.ini");
        let Some(text) = std::fs::metadata(&f).ok().filter(|m| m.len() < 1 << 20).and_then(|_| std::fs::read(&f).ok()) else { continue };
        out.extend(obs_paths(&String::from_utf8_lossy(&text)));
    }
    out.sort();
    out.dedup();
    out
}

fn obs_paths(ini: &str) -> Vec<PathBuf> {
    let mut section = "";
    let mut out = Vec::new();
    for l in ini.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if let Some(s) = l.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = s;
        } else if let Some((k, v)) = l.split_once('=') {
            if matches!((section, k.trim()), ("SimpleOutput", "FilePath") | ("AdvOut", "RecFilePath")) {
                // Qt writes `C:/Users` or `C:\\\\Users`
                let p = PathBuf::from(v.trim().replace("\\\\", "\\"));
                if p.is_absolute() && !hex_store::is_unc(&p) {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// The capture folders that exist here. `HEX_MEDIA_HOME=<dir>` (test builds only) stands in for the user's profile. An off-screen
/// test run without it finds nothing: tests never look at real pictures.
pub fn known(steam: impl Fn() -> Option<PathBuf>) -> Vec<Root> {
    let (videos, own, steam, more) = match crate::devenv::var("HEX_MEDIA_HOME").map(PathBuf::from) {
        Some(home) => {
            let k = hex_platform::folders::usual(hex_platform::Os::Windows, &home);
            let own = hex_platform::folders::windows_captures(&k, &home, None);
            (k.videos, own, Some(home.join("Steam")), Searched { obs: obs_folders(&home), emulators: vec![home.join("Emulator")] })
        }
        None if crate::devenv::is_set("HEX_WINDOW") => return Vec::new(),
        None => {
            let f = crate::platform::get().folders();
            let (k, own) = (f.known(), f.captures());
            let more = searched(k.config, own.in_videos);
            (k.videos, own, steam(), more)
        }
    };
    places(videos, own, steam, more).into_iter().filter_map(|(kind, p)| Some(Root { kind, path: local_dir(&p)? })).collect()
}

fn places(videos: Option<PathBuf>, own: CaptureFolders, steam: Option<PathBuf>, more: Searched) -> Vec<(Kind, PathBuf)> {
    let v = videos.filter(|_| own.in_videos);
    let mut all = vec![
        (Kind::Steam, steam.map(|s| s.join("userdata"))),
        (Kind::Gamebar, own.gamebar.or_else(|| v.as_ref().map(|v| v.join("Captures")))),
        (Kind::Amd, v.as_ref().map(|v| v.join("Radeon ReLive"))),
        (Kind::Nvidia, own.nvidia.or_else(|| v.clone())),
        (Kind::Gog, own.gog),
    ];
    all.extend(own.ubisoft.into_iter().map(|p| (Kind::Ubisoft, Some(p))));
    all.extend(own.medal.into_iter().map(|p| (Kind::Medal, Some(p))));
    all.extend(more.emulators.into_iter().map(|p| (Kind::Emulator, Some(p))));
    all.extend(more.obs.into_iter().chain(v).map(|p| (Kind::Obs, Some(p))));
    all.push((Kind::System, own.screenshots));
    let mut out: Vec<(Kind, PathBuf)> = Vec::new();
    for (kind, p) in all {
        if let Some(p) = p.filter(|p| !out.iter().any(|o| o.0 == kind && o.1 == *p)) {
            out.push((kind, p));
        }
    }
    out
}

/// The real path of an existing local folder, without the `\\?\` prefix. None for network places.
pub fn local_dir(p: &Path) -> Option<PathBuf> {
    if hex_store::is_unc(p) {
        return None;
    }
    let real = std::fs::canonicalize(p).ok()?;
    if hex_store::is_unc(&real) || !real.is_dir() {
        return None;
    }
    Some(plain(&real))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn films_of_the_user_are_not_captures() {
        let steam = || Some(PathBuf::from("/s"));
        assert_eq!(
            places(Some("/home/u/Videos".into()), CaptureFolders::default(), steam(), Searched::default()),
            [(Kind::Steam, Path::new("/s").join("userdata"))]
        );
        let own = CaptureFolders { in_videos: true, gamebar: Some("/g".into()), ..Default::default() };
        let more = Searched { obs: vec!["/v".into(), "/rec".into()], emulators: vec!["/e".into()] };
        let p = places(Some("/v".into()), own, None, more);
        let want: [(Kind, PathBuf); 6] = [
            (Kind::Gamebar, "/g".into()),
            (Kind::Amd, Path::new("/v").join("Radeon ReLive")),
            (Kind::Nvidia, "/v".into()),
            (Kind::Emulator, "/e".into()),
            (Kind::Obs, "/v".into()),
            (Kind::Obs, "/rec".into()),
        ];
        assert_eq!(p, want);
    }

    #[test]
    fn obs_says_where_it_records() {
        let root = if cfg!(windows) { "D:/" } else { "/d/" };
        let ini = format!("\u{feff}[General]\nName=x\nFilePath=/no\n[SimpleOutput]\nFilePath={root}Rec\n[AdvOut]\nRecFilePath=rel/x\nFFFilePath={root}ff\n");
        assert_eq!(obs_paths(&ini), [PathBuf::from(format!("{root}Rec"))]);
        assert!(obs_paths("[SimpleOutput]\nFilePath=\\\\\\\\nas\\\\x\n").is_empty(), "no network share");
    }
}
