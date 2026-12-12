//! Updates from GitHub Releases (tauri-plugin-updater): `latest.json` of the newest release, installer signed with the
//! project's update key (public key in tauri.conf.json). Checked 10 s after start and every 6 hours; the user is asked
//! first, then the installer runs in passive mode (its own progress window) and Hex Launcher restarts.

use tauri::AppHandle;
use tauri_plugin_updater::UpdaterExt;

pub fn start(app: &AppHandle) {
    if std::env::var_os("HEX_DRY_RUN").is_some() || std::env::var_os("HEX_NO_UPDATE").is_some() || std::env::var_os("HEX_ROUTE").is_some() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(10));
        let mut declined: Option<String> = None;
        loop {
            match tauri::async_runtime::block_on(check_once(&app, declined.as_deref())) {
                Ok(Some(v)) => declined = Some(v),
                Ok(None) => {}
                Err(e) => crate::diag::step(&format!("update check failed: {e}")),
            }
            std::thread::sleep(std::time::Duration::from_secs(6 * 3600));
        }
    });
}

/// Returns the version the user declined (not asked again in this run).
async fn check_once(app: &AppHandle, declined: Option<&str>) -> Result<Option<String>, String> {
    let Some(update) = app.updater().map_err(|e| e.to_string())?.check().await.map_err(|e| e.to_string())? else {
        crate::diag::step("update check: up to date");
        return Ok(None);
    };
    let (new, cur) = (update.version.clone(), update.current_version.clone());
    if declined == Some(new.as_str()) {
        return Ok(Some(new));
    }
    crate::diag::step(&format!("update available: {cur} -> {new}"));
    crate::sysmod::announce(app, "update", &new, &new, "");
    let notes = update.body.clone().unwrap_or_default();
    let notes = if notes.chars().count() > 600 { format!("{}…", notes.chars().take(600).collect::<String>()) } else { notes };
    let ru = crate::setup::system_language() == "ru";
    let body = if ru {
        format!("Вышла новая версия Hex Launcher: {new} (у вас {cur}).\n\n{notes}\n\nОбновить сейчас? Hex Launcher закроется, установит обновление и откроется снова.")
    } else {
        format!("A new version of Hex Launcher is out: {new} (you have {cur}).\n\n{notes}\n\nUpdate now? Hex Launcher closes, installs the update and opens again.")
    };
    if !crate::setup::ask_yes_no(&body) {
        crate::diag::step("update declined");
        return Ok(Some(new));
    }
    crate::diag::set_busy(true);
    update.download_and_install(|_, _| {}, || {}).await.map_err(|e| e.to_string())?;
    crate::diag::step("update installed, restarting");
    app.restart();
}
