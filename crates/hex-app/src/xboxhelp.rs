//! What may be the matter when an Xbox game did not start. Explorer starts it and says nothing about how that went, so the help menu asks
//! here, only when it opens. In doubt there is no answer: a wrong reason is worse than none. Nothing is asked or refused before a start.

use crate::commands::CmdResult;
use crate::state::AppState;
use hex_core::Source;
use hex_platform::{drives, packages};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;
use tauri::{AppHandle, Manager};

const PATIENCE: Duration = Duration::from_secs(3);
const GAMING_SERVICES: &str = "Microsoft.GamingServices_8wekyb3d8bbwe";
/// Gaming Services in the Microsoft Store.
const SERVICES_PAGE: &str = "ms-windows-store://pdp/?ProductId=9MWPM2CQNLHN";

/// `gone`: Windows does not have the game. `services`: it is made with the GDK (it has a `MicrosoftGame.config`), and Gaming Services,
/// which such games need, are not there.
fn trouble(registered: bool, has_config: bool, services: bool) -> Option<&'static str> {
    if !registered {
        return Some("gone");
    }
    (has_config && !services).then_some("services")
}

fn look(family: &str, dir: Option<PathBuf>) -> Option<&'static str> {
    // its drive is what is missing, and the library says so
    if !packages::valid_family(family) || dir.as_deref().is_some_and(drives::is_away) {
        return None;
    }
    let full = packages::registered(family);
    let has = |d: &Path| d.join("MicrosoftGame.config").is_file();
    let has_config = dir.as_deref().is_some_and(has) || full.iter().filter_map(|f| packages::one(f)?.root).any(|r| has(&r));
    trouble(!full.is_empty(), has_config, !packages::registered(GAMING_SERVICES).is_empty())
}

#[tauri::command(async)]
pub fn xbox_trouble(app: AppHandle, id: String) -> Option<&'static str> {
    if hex_platform::Os::current() != hex_platform::Os::Windows {
        return None;
    }
    let game = app.state::<AppState>().store.lock().ok()?.game(&id).filter(|g| g.source == Source::Xbox && !g.away)?;
    let (tx, rx) = mpsc::channel();
    // a drive that does not answer keeps this thread, not the help
    std::thread::Builder::new()
        .name("xbox-help".into())
        .spawn(move || {
            let _ = tx.send(look(game.native_id(), game.install_dir.clone()));
        })
        .ok()?;
    let found = rx.recv_timeout(PATIENCE).ok().flatten();
    if let Some(code) = found {
        crate::diag::note(&format!("an Xbox game did not start: {code}"));
    }
    found
}

/// The page of Gaming Services in the Microsoft Store.
#[tauri::command(async)]
pub fn open_gaming_services(app: AppHandle) -> CmdResult<()> {
    if hex_platform::Os::current() != hex_platform::Os::Windows {
        return Err("only on Windows".into());
    }
    app.state::<AppState>().launch.run_untracked(&packages::shell_cmd(SERVICES_PAGE)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_removed_game_comes_before_missing_services_and_doubt_is_no_reason() {
        for ((registered, has_config, services), code) in [
            ((false, false, false), Some("gone")),
            ((false, true, false), Some("gone")),
            ((true, true, false), Some("services")),
            ((true, true, true), None),
            ((true, false, false), None),
        ] {
            assert_eq!(trouble(registered, has_config, services), code, "{registered} {has_config} {services}");
        }
        assert_eq!(look("a b\" /x_y", None), None);
    }
}
