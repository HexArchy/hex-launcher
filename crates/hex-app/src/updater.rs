//! Updates from GitHub Releases (tauri-plugin-updater): `latest.json` of the newest release, installer signed with the
//! project's update key (public key in tauri.conf.json). Checked 10 s after start and every 6 hours; the user is asked
//! first, then the installer runs in passive mode (its own progress window) and Hex Launcher restarts.
//!
//! The question is only shown while the launcher is the thing in front: never during a game, never while the window is
//! hidden in the tray or minimised (the check is repeated every 10 minutes until it is). A new version is always put in the
//! notification centre first. Before the installer replaces the program, the shared exit hook runs (game session recorded,
//! display given back, pad released).

use tauri::{AppHandle, Manager};
use tauri_plugin_updater::UpdaterExt;

/// Result of one check round.
enum Round {
    /// Nothing more to do now: next check in 6 hours. Holds the version the user declined, if any.
    Done(Option<String>),
    /// An update exists but now is a bad moment: look again soon.
    Later,
}

const LATER: std::time::Duration = std::time::Duration::from_secs(10 * 60);
const EVERY: std::time::Duration = std::time::Duration::from_secs(6 * 3600);

pub fn start(app: &AppHandle) {
    if crate::devenv::is_set("HEX_DRY_RUN") || crate::devenv::is_set("HEX_NO_UPDATE") || crate::devenv::is_set("HEX_ROUTE") {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(10));
        let mut declined: Option<String> = None;
        loop {
            let wait = match tauri::async_runtime::block_on(check_once(&app, declined.as_deref())) {
                Ok(Round::Done(v)) => {
                    if v.is_some() {
                        declined = v;
                    }
                    EVERY
                }
                Ok(Round::Later) => LATER,
                Err(e) => {
                    crate::diag::step(&format!("update check failed: {e}"));
                    EVERY
                }
            };
            std::thread::sleep(wait);
        }
    });
}

/// The question may be shown now: no game is running or starting, and the main window is visible and not minimised.
fn good_moment(app: &AppHandle) -> bool {
    let idle = app.try_state::<crate::state::AppState>().map(|s| !s.launch.any_active()).unwrap_or(false);
    let visible = app.get_webview_window("main").map(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(true)).unwrap_or(false);
    idle && visible
}

async fn check_once(app: &AppHandle, declined: Option<&str>) -> Result<Round, String> {
    let hook_app = app.clone();
    let updater = app
        .updater_builder()
        .on_before_exit(move || {
            // runs right before the installer is started and the process ends (the plugin's own default cleanup is repeated here)
            crate::sysmod::shutdown_cleanup(&hook_app);
            hook_app.cleanup_before_exit();
        })
        .build()
        .map_err(|e| e.to_string())?;
    let Some(update) = updater.check().await.map_err(|e| e.to_string())? else {
        crate::diag::step("update check: up to date");
        return Ok(Round::Done(None));
    };
    let (new, cur) = (update.version.clone(), update.current_version.clone());
    if declined == Some(new.as_str()) {
        return Ok(Round::Done(Some(new)));
    }
    crate::diag::step(&format!("update available: {cur} -> {new}"));
    crate::sysmod::announce(app, "update", &new, &new, "");
    if !good_moment(app) {
        crate::diag::step("update question postponed (game running or window not in front)");
        return Ok(Round::Later);
    }
    let notes = update.body.clone().unwrap_or_default();
    let notes = if notes.chars().count() > 600 { format!("{}…", notes.chars().take(600).collect::<String>()) } else { notes };
    let ru = crate::setup::system_language() == "ru";
    let body = if ru {
        format!("Вышла новая версия Hex Launcher: {new} (у вас {cur}).\n\n{notes}\n\nОбновить сейчас? Hex Launcher закроется, установит обновление и откроется снова.")
    } else {
        format!(
            "A new version of Hex Launcher is out: {new} (you have {cur}).\n\n{notes}\n\nUpdate now? Hex Launcher closes, installs the update and opens again."
        )
    };
    if !crate::setup::ask_yes_no(&body) {
        crate::diag::step("update declined");
        return Ok(Round::Done(Some(new)));
    }
    // a game may have been started while the question was open
    if !good_moment(app) {
        return Ok(Round::Later);
    }
    crate::diag::set_busy(true);
    let r = match update.download(|_, _| {}, || {}).await {
        Ok(bytes) => {
            // a game started during the download is not interrupted: the installer waits for its end. So does a game on its way to
            // another drive: hours of copying would be lost, or the store's client left closed.
            while app.try_state::<crate::state::AppState>().is_some_and(|s| s.launch.any_active()) || crate::downloads::working() {
                std::thread::sleep(std::time::Duration::from_secs(10)); // this loop owns its thread (see `start`)
            }
            // a restore or a sync run ends first
            drop(crate::backup::exclusive());
            update.install(bytes)
        }
        Err(e) => Err(e),
    };
    crate::diag::set_busy(false);
    if let Err(e) = r {
        crate::diag::step(&format!("update install failed: {e}"));
        crate::sysmod::undo_shutdown(app);
        crate::setup::show_error(&if ru {
            format!("Не удалось установить обновление {new}.\n\n{e}\n\nHex Launcher продолжит работать; попытка повторится позже.")
        } else {
            format!("The update {new} could not be installed.\n\n{e}\n\nHex Launcher keeps running; it will try again later.")
        });
        return Ok(Round::Done(None));
    }
    crate::diag::step("update installed, restarting");
    // restart() ends the process without the Exit event, so the exit hook runs here
    crate::sysmod::shutdown_cleanup(app);
    app.restart();
}
