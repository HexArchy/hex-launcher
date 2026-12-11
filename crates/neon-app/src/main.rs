// Release builds: no console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod images;
mod state;

use state::AppState;
use tauri::Manager;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .register_uri_scheme_protocol("neonimg", images::handle)
        .setup(|app| {
            let state = AppState::init(app.handle().clone())?;
            app.manage(state);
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
        ])
        .run(tauri::generate_context!())
        .expect("failed to run Neon");
}
