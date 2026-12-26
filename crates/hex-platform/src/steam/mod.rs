//! The Steam client as a program: is it up, what does it run, close it politely, start it again. One adapter per OS, because each
//! client leaves other traces: Windows has a registry key, the Mac client only its log and its processes, a Linux client may live
//! in Flatpak or Snap and count its own process ids.
//!
//! Nothing here touches a game's process: Steam is asked to close by its own request, and only its process list entry is read.

pub mod collections;
pub mod compat;
pub mod edit;
pub mod registry_vdf;
pub mod traces;

use crate::error::Result;
use std::path::{Path, PathBuf};

/// Why Steam must not be closed at this moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaysUp {
    /// It runs the session (SteamOS Game Mode) or started Hex itself. That does not change while Hex runs: do not offer it.
    Session,
    /// It runs this game.
    Game(u32),
}

/// `root` is the Steam folder Hex found (the one with `steamapps`); with two installations it says which one is meant.
/// Every answer is fresh; `running_app` may be asked several times a second.
pub trait SteamClient: Send + Sync {
    /// Process id of the running client.
    fn pid(&self, root: &Path) -> Option<u32>;
    fn running(&self, root: &Path) -> bool {
        self.pid(root).is_some()
    }
    /// It was started with `-silent` (no window).
    fn started_silent(&self, root: &Path) -> bool;
    /// The game Steam runs now, however it was started.
    fn running_app(&self) -> Option<u32>;
    /// Steam holds the session Hex lives in. Constant for one run of Hex.
    fn is_our_host(&self) -> bool {
        false
    }
    fn stays_up(&self) -> Option<StaysUp> {
        if self.is_our_host() {
            Some(StaysUp::Session)
        } else {
            self.running_app().map(StaysUp::Game)
        }
    }
    /// Asks Steam to close by itself and returns at once; [`SteamClient::running`] says when it is gone. Refused by an adapter
    /// where [`SteamClient::is_our_host`] holds. The caller looks at [`SteamClient::stays_up`] for games.
    fn shutdown(&self, root: &Path) -> Result<()>;
    /// Starts it, `silent`: in the background without a window.
    fn start(&self, root: &Path, silent: bool) -> Result<()>;

    /// Where this Steam looks for versions of Proton that are not Valve's ([`compat`]). `None`: it plays no Windows games through Proton
    /// on this system.
    fn compat_folders(&self, _root: &Path) -> Option<Vec<PathBuf>> {
        None
    }

    /// Account id that is signed in (0: nobody).
    fn active_user(&self, root: &Path) -> u32;
    /// The account the client signs in with when it starts.
    fn auto_login(&self, root: &Path) -> Option<String>;
    /// Only while Steam is closed: it writes its own value when it ends.
    fn set_auto_login(&self, root: &Path, account: &str) -> Result<()>;
}

/// `registry.vdf`, where Steam has no Windows registry.
#[cfg(unix)]
pub(crate) mod vdf_file {
    use super::registry_vdf::{candidates, parse, with_auto_login, RegistryState};
    use crate::error::{PlatformError, Result};
    use std::path::{Path, PathBuf};

    fn path(root: &Path) -> Option<PathBuf> {
        let home = std::env::var_os("HOME").filter(|h| !h.is_empty()).map(PathBuf::from)?;
        candidates(root, &home, cfg!(target_os = "macos")).into_iter().find(|p| p.is_file())
    }

    pub fn read(root: &Path) -> RegistryState {
        path(root).and_then(|p| std::fs::read_to_string(p).ok()).map(|t| parse(&t)).unwrap_or_default()
    }

    pub fn write_login(root: &Path, account: &str) -> Result<()> {
        let path = path(root).ok_or_else(|| PlatformError::NotFound("registry.vdf".into()))?;
        let text = std::fs::read_to_string(&path)?;
        let edited = with_auto_login(&text, account).ok_or_else(|| PlatformError::Other("registry.vdf has no Steam key".into()))?;
        let bak = path.with_extension("vdf.hex-bak");
        if !bak.exists() {
            std::fs::write(&bak, &text)?;
        }
        Ok(crate::files::replace(&path, edited.as_bytes())?)
    }
}

/// A Steam for tests: closes and starts at once, and remembers what it was asked.
#[derive(Default)]
pub struct FakeSteam {
    state: std::sync::Mutex<FakeState>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FakeState {
    pub up: bool,
    pub silent: bool,
    pub game: Option<u32>,
    pub host: bool,
    pub user: u32,
    pub login: Option<String>,
    /// `shutdown`, `start`, `start -silent`
    pub asked: Vec<&'static str>,
}

impl FakeSteam {
    pub fn new(s: FakeState) -> FakeSteam {
        FakeSteam { state: s.into() }
    }
    pub fn state(&self) -> std::sync::MutexGuard<'_, FakeState> {
        self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl SteamClient for FakeSteam {
    fn pid(&self, _: &Path) -> Option<u32> {
        self.state().up.then_some(4242)
    }
    fn started_silent(&self, _: &Path) -> bool {
        let s = self.state();
        s.up && s.silent
    }
    fn running_app(&self) -> Option<u32> {
        self.state().game
    }
    fn is_our_host(&self) -> bool {
        self.state().host
    }
    fn shutdown(&self, _: &Path) -> Result<()> {
        let mut s = self.state();
        s.asked.push("shutdown");
        s.up = false;
        Ok(())
    }
    fn start(&self, _: &Path, silent: bool) -> Result<()> {
        let mut s = self.state();
        s.asked.push(if silent { "start -silent" } else { "start" });
        (s.up, s.silent) = (true, silent);
        Ok(())
    }
    fn active_user(&self, _: &Path) -> u32 {
        self.state().user
    }
    fn auto_login(&self, _: &Path) -> Option<String> {
        self.state().login.clone()
    }
    fn set_auto_login(&self, _: &Path, account: &str) -> Result<()> {
        self.state().login = Some(account.into());
        Ok(())
    }
}

/// The files of Steam's app list: one `appcache/appinfo.vdf`, or since December 2026 the parts in `appcache/appinfo`. An older file
/// that Steam left beside the parts is not read.
pub fn app_info_files(root: &Path) -> Vec<PathBuf> {
    let cache = root.join("appcache");
    let part = |p: &PathBuf| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("appinfo_")) && p.extension().is_some_and(|e| e == "vdf");
    let mut v: Vec<PathBuf> = std::fs::read_dir(cache.join("appinfo")).map(|d| d.flatten().map(|e| e.path()).filter(part).collect()).unwrap_or_default();
    v.sort();
    if v.is_empty() {
        v.push(cache.join("appinfo.vdf"));
    }
    v
}

/// What Steam knows about one app (`common`, `config`, `depots`).
pub fn app_info(root: &Path, appid: u32) -> Option<crate::vdf::Vdf> {
    app_info_files(root).into_iter().find_map(|p| crate::vdf::appinfo_entry(&std::fs::read(p).ok()?, appid))
}

/// Whether Valve's protection against cheating guards servers of this app: no file in the folder of the game tells. None: Steam's list
/// does not know the app.
pub fn has_vac(root: &Path, appid: u32) -> Option<bool> {
    app_info(root, appid).map(|i| is_vac(&i))
}

fn is_vac(info: &crate::vdf::Vdf) -> bool {
    info.path(&["common", "category", "category_8"]).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valves_protection_is_a_category() {
        let app =
            |c: &str| crate::vdf::parse_text(&format!("\"appinfo\" {{ \"common\" {{ \"category\" {{ \"category_2\" \"1\" \"{c}\" \"1\" }} }} }}")).unwrap();
        let is = |c: &str| is_vac(app(c).get("appinfo").unwrap());
        assert!(is("category_8") && !is("category_18"));
    }

    #[test]
    fn a_game_keeps_steam_up_for_now_and_a_session_for_good() {
        let (s, root) = (FakeSteam::new(FakeState { up: true, silent: true, ..Default::default() }), Path::new("/s"));
        assert!(s.running(root) && s.started_silent(root) && s.stays_up().is_none());
        s.state().game = Some(570);
        assert_eq!(s.stays_up(), Some(StaysUp::Game(570)));
        s.state().host = true;
        assert_eq!(s.stays_up(), Some(StaysUp::Session));
        s.shutdown(root).unwrap();
        assert!(!s.running(root));
        s.start(root, true).unwrap();
        assert_eq!(s.state().asked, ["shutdown", "start -silent"]);
    }
}
