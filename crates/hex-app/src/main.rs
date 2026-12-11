// Release builds: no console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accounts;
mod commands;
mod diag;
mod images;
mod prepare;
mod setup;
mod state;
mod winstate;

use state::AppState;
use tauri::{Manager, WebviewWindowBuilder};

fn main() {
    diag::init();
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .register_uri_scheme_protocol("heximg", images::handle)
        .setup(|app| {
            diag::step("opening data");
            let state = match AppState::init(app.handle().clone()) {
                Ok(s) => s,
                Err(e) => {
                    setup::fatal_error(&e.to_string(), &hex_store::Paths::default_root());
                    std::process::exit(1);
                }
            };
            diag::step("data open");
            setup::heal_autostart();
            app.manage(state);
            // The window is created here (config has `create: false`) so the WebView2 profile lives in the data root.
            let root = app.state::<AppState>().store.lock().map(|s| s.paths().root.clone()).unwrap_or_default();
            let mut cfg = app.config().app.windows.first().cloned().ok_or("no window in tauri.conf.json")?;
            // Design-time aid: HEX_ROUTE=home/steam/3 opens the UI on that route (same hash syntax as the mock).
            if let Ok(route) = std::env::var("HEX_ROUTE") {
                cfg.url = tauri::WebviewUrl::App(format!("index.html#{route}").into());
            }
            diag::step("creating window (WebView2)");
            diag::step(&format!("WebView2 runtime: {}", tauri::webview_version().unwrap_or_else(|e| format!("not found ({e})"))));
            let dev = std::env::var_os("HEX_ROUTE").is_some() || std::env::var_os("HEX_WINDOW").is_some();
            // WebView2 can refuse a profile folder (0x80080005 seen on a PC with a Cyrillic user name, a profile left by
            // an elevated run, a runtime update in progress). Try the data root, then the same after a pause, then a
            // folder under %LOCALAPPDATA%, then WebView2's own default.
            let mut dirs: Vec<Option<std::path::PathBuf>> = vec![Some(root.join(if dev { "webview-dev" } else { "webview" }))];
            dirs.push(dirs[0].clone());
            if let Some(la) = std::env::var_os("LOCALAPPDATA") {
                dirs.push(Some(std::path::PathBuf::from(la).join("Hex Launcher").join("WebView2")));
            }
            dirs.push(None);
            let mut last_err = String::new();
            let mut built = None;
            for (i, dir) in dirs.iter().enumerate() {
                if let Some(old) = app.get_webview_window("main") {
                    let _ = old.destroy();
                }
                if i == 1 {
                    std::thread::sleep(std::time::Duration::from_millis(1500));
                }
                let mut b = WebviewWindowBuilder::from_config(app.handle(), &cfg)?;
                if let Some(d) = dir {
                    let _ = std::fs::create_dir_all(d);
                    b = b.data_directory(d.clone());
                }
                match b.build() {
                    Ok(w) => {
                        diag::step(&format!("window created, profile {dir:?}"));
                        built = Some(w);
                        break;
                    }
                    Err(e) => {
                        last_err = e.to_string();
                        diag::step(&format!("window failed with profile {dir:?}: {last_err}"));
                    }
                }
            }
            let Some(win) = built else {
                setup::webview_error(&last_err);
                std::process::exit(1);
            };
            let fixed = std::env::var("HEX_WINDOW").ok().and_then(|v| {
                let (w, h) = v.split_once('x')?;
                Some((w.parse::<f64>().ok()?, h.parse::<f64>().ok()?))
            });
            if let Some((w, h)) = fixed {
                // capture mode: fixed logical size, nothing is remembered
                let _ = win.set_size(tauri::LogicalSize::new(w, h));
                let _ = win.center();
            } else {
                winstate::restore_and_track(&win);
                let fs = app.state::<AppState>().store.lock().map(|s| s.settings().start_fullscreen).unwrap_or(false);
                if fs {
                    let _ = win.set_fullscreen(true);
                }
            }
            let _ = win.show();
            diag::window_shown();
            state::start_art_pass(app.handle());
            accounts::start_background_sync(app.handle());
            #[cfg(debug_assertions)]
            accounts::probe_from_env(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_library,
            commands::refresh,
            commands::play,
            commands::install,
            commands::open_launcher,
            commands::open_folder,
            commands::set_favorite,
            commands::set_hidden,
            commands::get_settings,
            commands::set_settings,
            commands::window_minimize,
            commands::window_toggle_maximize,
            commands::window_close,
            commands::window_is_maximized,
            commands::window_set_fullscreen,
            commands::get_components,
            commands::install_component,
            commands::remove_component,
            commands::get_environment,
            commands::detect_launchers,
            commands::detect_playnite,
            commands::import_playnite,
            commands::cancel_component,
            commands::start_preparation,
            commands::get_prepare_state,
            accounts::get_accounts,
            accounts::sign_in,
            accounts::cancel_sign_in,
            accounts::sign_out,
            accounts::sync_account,
            accounts::open_store_download,
            accounts::install_game,
            commands::get_data_notices,
            diag::ui_log,
        ])
        .run(tauri::generate_context!());
    if let Err(e) = result {
        diag::step(&format!("tauri error: {e}"));
        setup::fatal_error(&e.to_string(), &hex_store::Paths::default_root());
        std::process::exit(1);
    }
}
