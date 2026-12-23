//! Which folders hold captures here. Where the capture programs of this OS write is known to hex-platform.

use super::scan::{Kind, Root};
use hex_platform::files::plain;
use hex_platform::CaptureFolders;
use std::path::{Path, PathBuf};

/// The capture folders that exist here. `HEX_MEDIA_HOME=<dir>` (test builds only) stands in for the user's profile. An off-screen
/// test run without it finds nothing: tests never look at real pictures.
pub fn known(steam: impl Fn() -> Option<PathBuf>) -> Vec<Root> {
    let (videos, own, steam) = match crate::devenv::var("HEX_MEDIA_HOME").map(PathBuf::from) {
        Some(home) => (Some(home.join("Videos")), CaptureFolders { in_videos: true, ..Default::default() }, Some(home.join("Steam"))),
        None if crate::devenv::is_set("HEX_WINDOW") => return Vec::new(),
        None => {
            let f = crate::platform::get().folders();
            (f.known().videos, f.captures(), steam())
        }
    };
    places(videos, own, steam).into_iter().filter_map(|(kind, p)| Some(Root { kind, path: local_dir(&p)? })).collect()
}

fn places(videos: Option<PathBuf>, own: CaptureFolders, steam: Option<PathBuf>) -> Vec<(Kind, PathBuf)> {
    let v = videos.filter(|_| own.in_videos);
    let all = [
        (Kind::Steam, steam.map(|s| s.join("userdata"))),
        (Kind::Gamebar, own.gamebar.or_else(|| v.as_ref().map(|v| v.join("Captures")))),
        (Kind::Amd, v.as_ref().map(|v| v.join("Radeon ReLive"))),
        (Kind::Nvidia, own.nvidia.or(v)),
    ];
    all.into_iter().filter_map(|(kind, p)| Some((kind, p?))).collect()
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
        assert_eq!(places(Some("/home/u/Videos".into()), CaptureFolders::default(), steam()), [(Kind::Steam, Path::new("/s").join("userdata"))]);
        let own = CaptureFolders { in_videos: true, gamebar: Some("/g".into()), nvidia: None };
        let p = places(Some("/v".into()), own, None);
        assert_eq!(p, [(Kind::Gamebar, "/g".into()), (Kind::Amd, Path::new("/v").join("Radeon ReLive")), (Kind::Nvidia, "/v".into())]);
    }
}
