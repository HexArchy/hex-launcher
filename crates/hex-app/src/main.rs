// Release builds: no console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accounts;
mod addons;
mod addons_dev;
mod addons_updates;
mod artedit;
mod awake;
mod background;
mod backup;
mod bugreport;
mod commands;
mod copies;
mod couch;
mod customgames;
mod details;
mod devenv;
mod diag;
mod dialogs;
mod display;
mod dldone;
mod downloads;
mod emutrophies;
mod extras;
mod family;
mod folderscan;
mod frames;
mod friends;
mod fullscreen;
mod gamehelp;
mod gamelookup;
mod gamereturn;
mod getlauncher;
mod gogstart;
mod goodfor;
mod haptics;
mod hardware;
mod images;
mod itch;
mod launchopts;
mod libfacts;
#[cfg(test)]
mod live_tests;
mod macpads;
mod mcp;
mod media;
mod menubar;
mod mods;
mod news;
mod notify;
mod online;
mod outside;
mod overlay;
mod padawake;
mod padmouse;
mod phone;
mod phoneask;
mod platform;
mod prepare;
mod profiles;
mod prompts;
mod proton;
mod pulse;
mod redeem;
mod riotinfo;
mod samescreen;
mod saves;
mod scanturn;
mod scrub;
#[cfg(target_os = "macos")]
mod selfshot;
mod setup;
mod shop;
mod shortcut;
mod signins;
mod social;
mod speech;
mod stage;
mod state;
mod stats;
mod steamentry;
mod steamshelves;
mod steamswitch;
mod storage;
mod stream;
mod suggest;
mod sync;
mod syncfolder;
mod synckey;
mod synclock;
mod syncrest;
mod sysmod;
mod texts;
mod trophies;
mod updater;
mod vibepollo;
mod wake;
mod wakeup;
mod webcrash;
mod webprofile;
mod webview_block;
mod webview_policy;
mod webview_rt;
mod wikiinfo;
mod winstate;
mod workers;
mod xboxhelp;
mod xboxinstall;
mod yearreview;

use state::AppState;
use tauri::{Emitter, Manager, WebviewWindowBuilder};

/// Navigations the main window may make: its own pages (`tauri://localhost`, `http(s)://tauri.localhost`), the app's two protocols, a blank page.
fn nav_allowed(url: &tauri::Url) -> bool {
    let host = url.host_str().unwrap_or("");
    match url.scheme() {
        "tauri" | "heximg" | "hexaddon" | "about" | "data" | "blob" => true,
        "http" | "https" => matches!(host, "tauri.localhost" | "heximg.localhost" | "hexaddon.localhost"),
        _ => false,
    }
}

/// Builds the main window, trying the known WebView2 workarounds in turn. Exits the process with an explanation when none works.
fn create_main_window(app: &tauri::App, cfg: &tauri::utils::config::WindowConfig, root: &std::path::Path, dev: bool) -> tauri::WebviewWindow {
    let engine = webview_policy::engine(platform::get().os());
    diag::step(&format!("creating window ({engine})"));
    let forbidden = webview_policy::forbidden();
    // a registry block on msedgewebview2.exe (debloat tools) breaks every way below: offer to lift it first
    let blocks = webview_block::find();
    if !blocks.is_empty() {
        diag::step(&format!("IFEO blocks found: {blocks:?}"));
        if forbidden.is_none() {
            webview_block::offer_fix(&blocks);
        }
    }
    // Windows only, the other systems use their own WebKit. With no WebView2 at all, install it now
    // through Microsoft's signed bootstrapper, with a progress window.
    let mut repaired = false;
    if cfg!(windows)
        && forbidden.is_none()
        && tauri::webview_version().is_err()
        && webview_rt::system_version().is_none()
        && !webview_rt::preferred()
        && !crate::devenv::is_set("HEX_WEBVIEW_FORCE_FAIL")
    {
        diag::step("WebView2 missing: installing");
        diag::set_busy(true);
        let r = webview_rt::repair_with_progress();
        diag::set_busy(false);
        diag::step(&format!("WebView2 install: {r:?}"));
        repaired = true;
    }
    diag::step(&format!("{engine} runtime: {}", tauri::webview_version().unwrap_or_else(|e| format!("not found ({e})"))));
    let profile = root.join(if dev { "webview-dev" } else { "webview" });
    // The system runtime already failed on this PC once: go straight to the downloaded one.
    let mut using_fixed = false;
    let mut rights_given = false;
    if webview_rt::preferred() {
        if let Some(d) = webview_rt::fixed_dir() {
            rights_given = webview_rt::check_rights(&d);
            webview_rt::activate(&d);
            using_fixed = true;
            diag::step(&format!("using downloaded WebView2 {}", webview_rt::VERSION));
        }
    }
    // WebView2 can refuse to start (0x80080005 on a friend's PC, with both the system and the downloaded
    // runtime). Ways around it, in order: the data-root profile; the same after a pause (runtime update);
    // a profile on a path with only Latin letters (Cyrillic user names); WebView2's default; the Latin path
    // without the Chromium sandbox (it cannot start under the built-in Administrator or with UAC switched off).
    // The way that worked is remembered in <data>\webview-mode.txt and tried first next time.
    type Way = (Option<std::path::PathBuf>, bool);
    let failures = std::cell::RefCell::new(Vec::<String>::new());
    let attempt = |ways: &[Way]| -> (Option<(tauri::WebviewWindow, Way)>, String) {
        let mut last_err = String::new();
        for (i, (dir, no_sandbox)) in ways.iter().enumerate() {
            if let Some(old) = app.get_webview_window("main") {
                let _ = old.destroy();
            }
            if i == 1 {
                std::thread::sleep(std::time::Duration::from_millis(1500));
            }
            if crate::devenv::is_set("HEX_WEBVIEW_FORCE_FAIL") && std::env::var_os("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER").is_none() {
                last_err = "forced failure (test)".into();
                diag::step(&format!("window failed with profile {dir:?}, no-sandbox {no_sandbox}: {last_err}"));
                continue;
            }
            let mut b = match WebviewWindowBuilder::from_config(app.handle(), cfg) {
                Ok(b) => b,
                Err(e) => return (None, e.to_string()),
            };
            if let Some(d) = dir {
                let _ = std::fs::create_dir_all(d);
                b = b.data_directory(d.clone());
            }
            // the main window never leaves the app's own pages (audit M3): a stray link or redirect opens nothing here
            b = b.on_navigation(nav_allowed);
            // WebKit keeps the data of a page in the user's Library whatever the data folder is: a test run leaves nothing there
            if engine == "WKWebView" && dev {
                b = b.incognito(true);
            }
            // An elevated program gets nothing from WebView2's own environment variables, and the CI runner is one: a test run asks here.
            let mut flags = crate::devenv::var("HEX_BROWSER_ARGS");
            if *no_sandbox {
                flags = Some(format!("--disable-features=msWebOOUI,msPdfOOUI --no-sandbox {}", flags.unwrap_or_default()).trim_end().to_string());
            }
            if let Some(f) = &flags {
                b = b.additional_browser_args(f);
            }
            match b.build() {
                Ok(w) => {
                    if engine == "WebView2" {
                        diag::step(&format!("window created, profile {dir:?}, no-sandbox {no_sandbox}"));
                    } else {
                        diag::step("window created");
                    }
                    return (Some((w, (dir.clone(), *no_sandbox))), String::new());
                }
                Err(e) => {
                    last_err = e.to_string();
                    failures.borrow_mut().push(last_err.clone());
                    diag::step(&format!("window failed with profile {dir:?}, no-sandbox {no_sandbox}: {last_err}"));
                }
            }
        }
        (None, last_err)
    };
    let latin = webview_rt::latin_profile_dir(dev);
    let mode_file = root.join("webview-mode.txt");
    let mut ways: Vec<Way> = Vec::new();
    if let Ok(m) = std::fs::read_to_string(&mode_file) {
        // A "no sandbox" remembered by older builds is ignored: the sandbox is tried first on every start (audit M2).
        let d = m.trim().split_once('|').map_or(m.trim(), |(d, _)| d);
        ways.push(((!d.is_empty()).then(|| std::path::PathBuf::from(d)), false));
    }
    // Twice: the second try comes after a pause.
    ways.push((Some(profile.clone()), false));
    ways.push((Some(profile.clone()), false));
    if let Some(l) = &latin {
        ways.push((Some(l.clone()), false));
    }
    ways.push((None, false));
    let (mut built, mut last_err) = attempt(&ways);
    if built.is_none() {
        let report = diag::environment_report();
        last_err = format!("{last_err}\n\n{report}");
        let ns = webview_rt::last_ways(&ways, (latin.clone().or(Some(profile.join("nosandbox"))), true), rights_given, &failures.borrow());
        let (b, e) = attempt(&ns);
        if b.is_some() {
            built = b;
        } else {
            last_err = format!("{e}\n\n{report}");
        }
    }
    if let (None, Some(why)) = (&built, forbidden) {
        // no dialog either: nobody is there to close it
        let msg = format!("cannot open the window, and the WebView2 runtime is left alone ({why}): {last_err}");
        diag::step(&msg);
        eprintln!("{msg}");
        std::process::exit(1);
    }
    // A working runtime is not reinstalled because of a window, profile or memory problem.
    let runtime_at_fault = webview_policy::runtime_at_fault(tauri::webview_version().is_ok(), &failures.borrow());
    if built.is_none() && !runtime_at_fault {
        diag::step("all ways failed, but not because of the WebView2 runtime: no repair");
    }
    if cfg!(windows) && built.is_none() && runtime_at_fault && !using_fixed && !repaired {
        // Repair the system runtime (re-run Microsoft's installer), then the usual ways once more.
        diag::step("all ways failed: repairing the system WebView2");
        diag::set_busy(true);
        let r = webview_rt::repair_with_progress();
        diag::set_busy(false);
        diag::step(&format!("WebView2 repair: {r:?}"));
        let (b, _) = attempt(&[(Some(profile.clone()), false), (latin.clone().or(Some(profile.join("nosandbox"))), true)]);
        built = b;
    }
    if cfg!(windows) && built.is_none() && runtime_at_fault && !using_fixed {
        // Last resort: Microsoft's Fixed Version runtime (downloaded once, automatically, with a progress window).
        let dir = match webview_rt::fixed_dir() {
            Some(d) => Some(d),
            // No question is asked, a progress window shows what happens and can be cancelled.
            None => {
                diag::set_busy(true);
                let r = webview_rt::install_with_progress();
                diag::set_busy(false);
                match r {
                    Ok(d) => Some(d),
                    Err(e) => {
                        diag::step(&format!("WebView2 download failed: {e}"));
                        last_err = format!("{last_err}\n\nWebView2: {e}");
                        None
                    }
                }
            }
        };
        if let Some(d) = dir {
            let given = webview_rt::check_rights(&d);
            webview_rt::activate(&d);
            diag::step(&format!("retrying with downloaded WebView2 {}", webview_rt::VERSION));
            let fixed_dir = latin.map(|l| l.join("fixed")).unwrap_or_else(|| profile.join("fixed"));
            let before = failures.borrow().len();
            let sandboxed = [(Some(fixed_dir.clone()), false)];
            let (mut b2, mut e2) = attempt(&sandboxed);
            if b2.is_none() {
                std::thread::sleep(std::time::Duration::from_millis(1500));
                let last = webview_rt::last_ways(&sandboxed, (Some(fixed_dir), true), given, &failures.borrow()[before..]);
                (b2, e2) = attempt(&last);
            }
            if b2.is_some() {
                webview_rt::remember_preferred();
            } else {
                last_err = format!("{e2}\n\n{}", last_err.split_once("\n\n").map(|x| x.1).unwrap_or(""));
            }
            built = b2;
        }
    }
    let Some((win, way)) = built else {
        diag::set_busy(true); // the explanation may stay open: no "start hangs" box on top of it
        setup::webview_error(&last_err);
        std::process::exit(1);
    };
    if way.1 {
        // never remembered: the next start tries the sandboxed way again; Settings shows a notice while this run is unsandboxed
        webview_rt::SANDBOX_OFF.store(true, std::sync::atomic::Ordering::SeqCst);
        diag::step("WARNING: running without the WebView2 sandbox (this run only)");
    } else if !dev {
        let _ = std::fs::write(&mode_file, format!("{}|0", way.0.as_ref().map(|p| p.display().to_string()).unwrap_or_default()));
    }
    win
}

/// With the tray on, the close button hides the window and only the tray menu (or Quit in settings) really exits.
/// Dropped files are added as custom games.
fn watch_window_events(win: &tauri::WebviewWindow, app: &tauri::AppHandle) {
    let w2 = win.clone();
    let app = app.clone();
    #[cfg(target_os = "macos")]
    let was_full = std::sync::atomic::AtomicBool::new(fullscreen::is_full(win));
    win.on_window_event(move |ev| {
        background::window_event(&w2, ev);
        match ev {
            // the green button and the menu switch full screen without the page
            #[cfg(target_os = "macos")]
            tauri::WindowEvent::Resized(_) => {
                let full = fullscreen::is_full(&w2);
                if was_full.swap(full, std::sync::atomic::Ordering::SeqCst) != full {
                    let _ = tauri::Emitter::emit(&w2, "window-fullscreen", full);
                }
            }
            tauri::WindowEvent::CloseRequested { api, .. } => {
                // where the tray cannot be reached, a hidden window would be lost
                if sysmod::TRAY_ON.load(std::sync::atomic::Ordering::SeqCst) && !platform::get().system().tray_hidden() {
                    api.prevent_close();
                    let _ = w2.hide();
                    sysmod::set_webview_visible(&w2, false);
                    let a = app.clone();
                    std::thread::spawn(move || family::put_away(&a));
                } else {
                    // closing the main window ends the program, also when a sign-in window (store, Xbox) is still open:
                    // without the main window nothing could reach the process any more
                    api.prevent_close();
                    let a = app.clone();
                    std::thread::spawn(move || sysmod::quit_by_hand(&a));
                }
            }
            // back from the tray or the task bar: the resting loops do not wait for their half minute
            tauri::WindowEvent::Focused(true) => {
                if background::is_background() {
                    pulse::ring();
                }
                updater::window_here(&app);
            }
            // An .exe, a shortcut or an Internet shortcut.
            tauri::WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) => customgames::on_drop(&app, paths),
            _ => {}
        }
    });
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--mcp") {
        // The stdio end of the MCP pipe: no window, no single-instance hand-over, nothing written.
        std::process::exit(mcp::run_companion());
    }
    if args.get(1).map(String::as_str) == Some(hex_play::FLAG) {
        // The helper beside a running game: no window, one summary at its end.
        std::process::exit(hex_play::run());
    }
    if args.get(1).map(String::as_str) == Some(frames::FLAG_ACCESS) {
        // The elevated step of "How games run": one account in or out of one group of Windows.
        std::process::exit(frames::run_access(args.get(2).map(String::as_str), args.get(3).map(String::as_str)));
    }
    if vibepollo::has_flag(&args, vibepollo::FLAG_HELPER) {
        // The elevated step of "Add to Vibepollo": no window, only the file work.
        std::process::exit(vibepollo::run_helper(args.get(2).map(String::as_str).unwrap_or(""), args.get(3).map(String::as_str).unwrap_or("")));
    }
    hex_platform::host::prepare();
    if hex_platform::host::game_mode() {
        // one full-screen window and a controller
        vibepollo::LAUNCH_BIG.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    let context = tauri::generate_context!();
    devenv::init(&context.config().identifier);
    webview_policy::init(&context.config().identifier);
    if vibepollo::has_flag(&args, vibepollo::FLAG_CLOSE) && !vibepollo::instance_running(&context.config().identifier) {
        return; // nothing to close: never start the app just to quit it
    }
    if vibepollo::has_flag(&args, vibepollo::FLAG_BIG) {
        vibepollo::LAUNCH_BIG.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    workers::start();
    stream::host::ask_at_start(&args);
    // diag::init() runs in `setup` because a second start is stopped by the single-instance plugin before that and must not rotate the log.
    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder.on_web_content_process_terminate(|w| {
        // not the page of a sign-in window
        if w.label() == "main" {
            webcrash::page_ended(w.app_handle());
        }
    });
    let result = builder
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if vibepollo::has_flag(&args, vibepollo::FLAG_CLOSE) {
                sysmod::quit(app);
                return;
            }
            if vibepollo::has_flag(&args, vibepollo::FLAG_BIG) {
                stream::host::ask(&args);
                vibepollo::enter_big_screen(app, true);
                return;
            }
            if app.get_webview_window("main").is_some() {
                stream::host::ask(&args);
                sysmod::show_main(app);
                let _ = app.emit(stream::host::EVENT_ASKED, ());
            } else {
                // no main window (it was closed while the process lived on): end it, the next start is a clean one
                sysmod::quit(app);
            }
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .register_asynchronous_uri_scheme_protocol("heximg", images::handle)
        .register_asynchronous_uri_scheme_protocol("hexaddon", addons::handle)
        .setup(|app| {
            platform::get().paths().keep_private();
            diag::init();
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
            app.manage(media::Media::open(app.handle()));
            awake::after_restart(app.handle());
            // The window is created here (config has `create: false`) so the WebView2 profile lives in the base data root,
            // shared by all profiles together with the logs and the window position.
            let root = hex_store::Paths::default_root();
            let mut cfg = app.config().app.windows.first().cloned().ok_or("no window in tauri.conf.json")?;
            // macOS: the system traffic lights over the page (the UI draws its own buttons only on Windows and Linux)
            #[cfg(target_os = "macos")]
            {
                cfg.decorations = true;
                cfg.title_bar_style = tauri::utils::TitleBarStyle::Overlay;
                cfg.hidden_title = true;
            }
            // Design-time aid: HEX_ROUTE=home/steam/3 opens the UI on that route (same hash syntax as the mock).
            crate::overlay::web::try_out(app.handle());
            if let Some(route) = crate::devenv::var("HEX_ROUTE") {
                cfg.url = tauri::WebviewUrl::App(format!("index.html#{route}").into());
            }
            let dev = crate::devenv::is_set("HEX_ROUTE") || crate::devenv::is_set("HEX_WINDOW");
            let win = create_main_window(app, &cfg, &root, dev);
            let fixed = crate::devenv::var("HEX_WINDOW").and_then(|v| {
                let (w, h) = v.split_once('x')?;
                Some((w.parse::<f64>().ok()?, h.parse::<f64>().ok()?))
            });
            let boot_settings = app.state::<AppState>().store.lock().map(|s| s.settings()).unwrap_or_default();
            let offscreen = fixed.is_some() && crate::devenv::is_set("HEX_OFFSCREEN");
            if let Some((w, h)) = fixed {
                // capture mode: fixed logical size, nothing is remembered
                let _ = win.set_size(tauri::LogicalSize::new(w, h));
                if offscreen {
                    // HEX_OFFSCREEN: far off every monitor, no taskbar button, never activated (tests run while someone plays)
                    let _ = win.set_skip_taskbar(true);
                    let _ = win.set_position(tauri::PhysicalPosition::new(-32000, -32000));
                } else {
                    let _ = win.center();
                }
            } else {
                winstate::restore_and_track(&win);
                if boot_settings.start_fullscreen || boot_settings.big_screen || vibepollo::LAUNCH_BIG.load(std::sync::atomic::Ordering::SeqCst) {
                    let _ = fullscreen::enter(&win, boot_settings.full_screen_on.as_ref());
                }
            }
            platform::get().client_windows().keep_ours_on_the_desktop();
            // a screen or sound change left behind by a crash is given back before anything else
            sysmod::recover_display(app.handle());
            app.state::<AppState>().shop.set_ui_lang(texts::lang(app.handle()));
            background::start(app.handle());
            let came_back = webcrash::start(app.handle());
            online::start(app.handle());
            frames::tidy(app.handle());
            let mut start_hidden = false;
            // HEX_TRAY (selftest builds only): the tray behaviour is tested too, although HEX_WINDOW marks a design / test run
            if !dev || crate::devenv::is_set("HEX_TRAY") {
                sysmod::sync_tray(app.handle(), boot_settings.tray);
                menubar::sync(app.handle());
                start_hidden =
                    boot_settings.start_minimized && !came_back && !vibepollo::LAUNCH_BIG.load(std::sync::atomic::Ordering::SeqCst) && !stream::host::waiting();
            }
            watch_window_events(&win, app.handle());
            if start_hidden && sysmod::TRAY_ON.load(std::sync::atomic::Ordering::SeqCst) {
                // stays in the tray until the icon is used (and draws nothing meanwhile)
                if let Some(w) = app.get_webview_window("main") {
                    sysmod::set_webview_visible(&w, false);
                }
            } else if start_hidden {
                let _ = win.minimize();
                let _ = win.show();
            } else if offscreen {
                // shown without taking focus from the foreground app
                #[cfg(windows)]
                if let Ok(hwnd) = win.hwnd() {
                    #[allow(unsafe_code, reason = "Win32 ShowWindow without activation")]
                    // SAFETY: `hwnd` is the live main window handle from Tauri; ShowWindow has no other requirements.
                    unsafe {
                        windows_sys::Win32::UI::WindowsAndMessaging::ShowWindow(hwnd.0 as _, windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNOACTIVATE)
                    };
                }
                #[cfg(not(windows))]
                let _ = win.show();
            } else {
                let _ = win.show();
            }
            diag::window_shown();
            if !dev {
                setup::say_where_it_belongs();
            }
            #[cfg(target_os = "macos")]
            selfshot::start(&win);
            saves::start(app.handle());
            background::once_seen(app.handle(), start_hidden, state::start_art_pass);
            // a child profile has none of these, so nothing of them works in the background either
            if !family::is_child() {
                background::once_seen(app.handle(), start_hidden, accounts::start_background_sync);
                shop::start_background(app.handle());
                sync::start_background(app.handle());
                signins::start_background(app.handle());
                friends::start_background(app.handle());
                folderscan::start_background(app.handle());
                downloads::start_background(app.handle());
            }
            family::start_clock(app.handle());
            vibepollo::start_pad_watch(app.handle());
            haptics::configure(&boot_settings);
            updater::start(app.handle());
            mcp::start_if_enabled(app.handle());
            phone::start_if_enabled(app.handle());
            #[cfg(debug_assertions)]
            accounts::probe_from_env(app.handle());
            Ok(())
        })
        .invoke_handler(family::gated(tauri::generate_handler![
            platform::platform_capabilities,
            speech::screen_reader,
            speech::speak_aloud,
            stage::stage_begin,
            stage::stage_handoff,
            stage::stage_end,
            stage::stage_show,
            wakeup::game_end_now,
            wakeup::launch_give_up,
            prompts::prompts_view,
            prompts::prompt_show,
            prompts::prompt_dismiss,
            updater::update_view,
            updater::update_answer,
            itch::itch_licence,
            itch::itch_licence_answer,
            downloads::downloads_view,
            downloads::downloads_stores,
            downloads::downloads_plan,
            downloads::downloads_request,
            downloads::downloads_update_all,
            downloads::downloads_clear,
            itch::itch_games,
            addons::addons_list,
            addons::addons_install,
            addons::addons_pick,
            addons::addons_remove,
            addons::addons_set_enabled,
            addons::addons_set_permission,
            addons::addons_grant_all,
            addons::addons_entry,
            addons::addons_call,
            addons::addons_sanitize,
            addons::addons_launch,
            addons::addons_set_setting,
            addons::addons_themes,
            addons::addons_active_theme,
            addons::addons_set_theme,
            addons::addons_strike,
            addons::addons_open_folder,
            addons::addons_add_exe_root,
            addons::addons_remove_exe_root,
            addons::addons_providers,
            addons::addons_set_override,
            addons::addons_clear_override,
            addons::addons_route,
            addons::addons_provider_failed,
            addons::addons_provider_ok,
            addons::addons_provider_sanitize,
            addons::addons_sanitize_rich,
            addons::addons_tasks_due,
            addons::addons_warnings,
            addons::addons_wallpaper_apply,
            addons_updates::addons_updates,
            addons_updates::addons_look,
            addons_updates::addons_set_looks,
            addons_updates::addons_update,
            addons_updates::addons_update_result,
            addons_updates::addons_catalog,
            addons_updates::addons_catalog_open,
            addons_updates::addons_catalog_install,
            addons_updates::addons_dev_key,
            addons_updates::addons_dev_key_create,
            addons_dev::addons_broken,
            addons_dev::addons_event,
            addons_dev::addons_store_answer,
            addons_dev::addons_drives,
            addons_dev::addons_dev_get,
            addons_dev::addons_dev_set,
            addons_dev::addons_dev_link,
            addons_dev::addons_dev_create,
            addons_dev::addons_dev_reload,
            addons_dev::addons_dev_poll,
            addons_dev::addons_dev_check,
            addons_dev::addons_dev_pack,
            addons_dev::addons_dev_log,
            addons_dev::addons_dev_log_clear,
            addons_dev::addons_dev_note,
            commands::get_library,
            commands::refresh,
            commands::library_heard,
            commands::play,
            gogstart::play_direct,
            xboxhelp::xbox_trouble,
            xboxhelp::open_gaming_services,
            commands::install,
            commands::open_launcher,
            commands::open_folder,
            commands::set_favorite,
            commands::set_hidden,
            commands::set_status,
            commands::set_rating,
            commands::set_play_next,
            commands::game_note,
            commands::set_game_note,
            commands::create_collection,
            commands::delete_collection,
            commands::set_in_collection,
            commands::save_smart_collection,
            commands::delete_smart_collection,
            commands::update_games,
            commands::undo_update_games,
            copies::game_copies,
            copies::set_preferred_copy,
            copies::separate_copy,
            copies::join_games,
            details::library_genres,
            goodfor::library_good_for,
            online::network_gone,
            details::library_platforms,
            macpads::mac_pads,
            details::warm_genres,
            commands::get_settings,
            commands::set_settings,
            commands::window_minimize,
            commands::window_toggle_maximize,
            commands::window_close,
            commands::window_is_maximized,
            commands::window_set_fullscreen,
            fullscreen::full_screen_displays,
            commands::get_components,
            commands::install_component,
            commands::remove_component,
            commands::get_environment,
            commands::detect_launchers,
            commands::detection_report,
            commands::third_party_groups,
            commands::third_party_open,
            commands::third_party_play,
            commands::emulators_info,
            commands::detect_playnite,
            commands::import_playnite,
            commands::cancel_component,
            commands::start_preparation,
            accounts::get_accounts,
            accounts::sign_in,
            accounts::cancel_sign_in,
            accounts::sign_out,
            accounts::sync_account,
            accounts::open_store_download,
            getlauncher::launcher_setup_info,
            getlauncher::launcher_setup_view,
            getlauncher::launcher_setup_start,
            getlauncher::launcher_setup_open,
            getlauncher::launcher_setup_cancel,
            shop::shop_home,
            shop::shop_search,
            shop::shop_title_art,
            shop::shop_art_search,
            shop::shop_page,
            shop::shop_wishlist_add,
            shop::shop_wishlist_remove,
            shop::shop_wishlist_import_steam,
            shop::shop_get_settings,
            shop::shop_set_settings,
            shop::shop_open_external,
            redeem::redeem_open,
            shop::shop_mark_seen,
            shop::shop_catalog,
            shop::shop_catalog_meta,
            shop::shop_front,
            shop::shop_related,
            shop::shop_rates,
            shop::shop_ignore,
            shop::shop_wishlist_target,
            shop::shop_recent,
            shop::shop_wishlist_import_profile,
            shop::shop_catalog_extra,
            shop::shop_sales,
            shop::shop_refresh,
            sysmod::cache_info,
            sysmod::clear_cache,
            bugreport::export_diagnostics,
            bugreport::bug_report_preview,
            bugreport::send_bug_report,
            backup::backup_create,
            backup::backup_list,
            backup::backup_open_folder,
            backup::backup_preview,
            backup::backup_restore,
            sync::sync_status,
            sync::sync_choose,
            sync::sync_enable,
            sync::sync_now,
            sync::sync_backups,
            sync::sync_protect,
            sync::sync_unlock,
            sync::sync_unprotect,
            sync::stream_tell,
            stream::stream_view,
            stream::stream_start,
            stream::cloud::cloud_start,
            couch::bluetooth_open,
            setup::autostart_open,
            stream::stream_open,
            stream::stream_site,
            stream::stream_set_mac,
            stream::stream_reach,
            stream::stream_wake,
            stream::stream_wake_stop,
            stream::host::stream_host_games,
            signins::signin_share_status,
            signins::signin_share_enable,
            signins::signin_share_folder,
            signins::signin_share_find,
            signins::signin_share_ask,
            signins::signin_share_cancel,
            signins::signin_share_give,
            signins::signin_share_ignore,
            signins::signin_share_unlink,
            signins::signin_share_skip,
            sysmod::list_wallpapers,
            sysmod::open_wallpapers_folder,
            sysmod::notes_list,
            sysmod::notes_read,
            sysmod::notes_clear,
            sysmod::profiles_list,
            sysmod::profile_create,
            sysmod::profile_delete,
            sysmod::profile_rename,
            sysmod::profile_switch,
            sysmod::display_info,
            sysmod::display_set_pref,
            sysmod::display_try,
            sysmod::display_try_end,
            sysmod::quit_app,
            couch::couch_status,
            couch::couch_volume,
            couch::couch_output,
            couch::couch_power,
            awake::couch_later,
            awake::couch_timer,
            shortcut::shortcut_make,
            hardware::shop_hardware,
            hardware::shop_wont_run,
            commands::get_data_notices,
            commands::quit_game,
            gamereturn::game_window,
            gamereturn::game_return,
            commands::game_process_count,
            details::get_game_details,
            details::get_game_reviews,
            news::get_game_news,
            news::get_game_post,
            news::game_updated_since,
            gamehelp::help_places,
            gamehelp::help_open,
            details::get_store_size,
            details::open_external,
            proton::proton_info,
            proton::proton_set,
            proton::proton_open,
            overlay::others::overlay_info,
            overlay::others::overlay_set,
            overlay::ingame::ingame_view,
            overlay::ingame::ingame_set,
            overlay::ingame::ingame_game,
            overlay::ingame::ingame_game_set,
            overlay::discord::discord_view,
            overlay::discord::discord_page,
            overlay::discord::discord_link,
            overlay::discord::discord_cancel,
            overlay::discord::discord_unlink,
            launchopts::get_launch_options,
            launchopts::set_launch_options,
            launchopts::game_verify,
            launchopts::game_uninstall,
            launchopts::steam_properties,
            storage::storage_overview,
            storage::storage_measure,
            storage::storage_cancel,
            storage::storage_remove,
            storage::storage_room,
            stats::get_stats,
            stats::play_history,
            stats::game_sessions,
            stats::session_fix,
            outside::games_running,
            frames::frames_view,
            frames::frames_set,
            frames::frames_last,
            frames::frames_allow,
            yearreview::year_review,
            yearreview::year_trophies,
            yearreview::year_picture_save,
            yearreview::year_picture_show,
            yearreview::year_picture_copy,
            yearreview::year_picture_can_copy,
            suggest::suggest_games,
            suggest::suggest_refuse,
            suggest::suggest_reset,
            customgames::add_custom_game,
            customgames::preview_custom_game,
            customgames::pick_game_file,
            dialogs::path_list,
            dialogs::path_picked,
            customgames::update_custom_game,
            customgames::remove_custom_game,
            customgames::get_custom_info,
            customgames::art_candidates,
            customgames::set_art_link,
            artedit::set_user_title,
            artedit::pick_user_art,
            artedit::set_user_art_from_steam,
            artedit::reset_user_edit,
            folderscan::folder_list,
            folderscan::folder_forget,
            folderscan::folder_pick,
            folderscan::folder_scan_start,
            folderscan::folder_scan_state,
            folderscan::folder_scan_cancel,
            folderscan::folder_scan_edit,
            folderscan::folder_scan_add,
            folderscan::folder_scan_undo,
            extras::get_pcgw,
            media::media_list,
            media::media_game,
            media::media_reveal,
            media::media_copy,
            media::media_seen,
            media::media_favourite,
            media::media_delete,
            media::media_send,
            media::media_trim_info,
            media::media_trim,
            media::media_poster,
            media::media_set_backdrop,
            media::media_set_wallpaper,
            extras::get_hltb,
            extras::library_hltb,
            trophies::get_trophies,
            trophies::trophies_overview,
            trophies::get_trophy_pins,
            trophies::set_trophy_pins,
            trophies::show_trophy,
            emutrophies::retro_account,
            emutrophies::set_retro_account,
            steamswitch::steam_accounts,
            steamswitch::steam_game_owner,
            steamswitch::steam_switch,
            steamswitch::steam_forget,
            steamentry::steam_entry_status,
            steamentry::steam_entry_set,
            steamshelves::steam_shelves_preview,
            steamshelves::steam_shelves_take,
            steamshelves::steam_shelves_undo,
            extras::get_extras_settings,
            extras::set_extras_settings,
            friends::friends_get,
            friends::friends_count,
            friends::friends_get_config,
            friends::friends_set_config,
            friends::friends_link,
            friends::friends_unlink,
            friends::friends_open,
            friends::friends_xbox_sign_in,
            friends::friends_xbox_cancel,
            friends::friends_xbox_sign_out,
            social::social_games,
            social::social_check,
            social::social_session,
            social::social_join,
            social::social_mute,
            social::social_set,
            haptics::haptic,
            haptics::haptic_status,
            padmouse::pad_mouse_view,
            padmouse::pad_mouse_ask,
            padmouse::pad_is_ours,
            padawake::pad_touched,
            vibepollo::vibepollo_status,
            vibepollo::vibepollo_add,
            vibepollo::vibepollo_remove,
            vibepollo::get_launch_mode,
            vibepollo::enter_big_screen_cmd,
            diag::ui_log,
            mcp::mcp_get,
            mcp::mcp_set_enabled,
            mcp::mcp_revoke,
            mcp::mcp_forget_clients,
            mcp::mcp_audit,
            mcp::mcp_audit_clear,
            mcp::mcp_answer,
            saves::saves_info,
            saves::saves_backup,
            saves::saves_restore,
            saves::saves_delete,
            saves::saves_set,
            saves::saves_settings,
            saves::saves_place,
            saves::saves_open_backups,
            saves::saves_pick_folder,
            saves::travel::saves_ready,
            saves::travel::saves_choose,
            saves::travel::saves_skip,
            family::family_state,
            family::family_unlock,
            family::family_lock,
            family::family_hidden,
            family::family_pin_set,
            family::family_pin_asks,
            family::family_parent,
            family::family_parent_end,
            family::family_child_new,
            family::family_child_set,
            family::family_child_end,
            family::family_week,
            family::family_more,
            family::ages::family_ages,
            family::ask::family_ask,
            family::ask::family_ask_end,
            family::ask::family_allow,
            mods::mods_info,
            mods::mods_choose,
            mods::mods_open,
            mods::mods_seen,
            mods::mods_names,
            phone::phone_status,
            phone::phone_set_enabled,
            phone::phone_code,
            phone::phone_here,
            phone::phone_remove,
            phone::phone_answers,
            phone::phone_report,
            phone::phone_network_settings,
        ]))
        .build(context);
    let result = result.map(|app| {
        // HEX_OFFSCREEN: macOS brings a program to the front as it starts, and the keys of whoever works there would go to the unseen window
        #[cfg(target_os = "macos")]
        let app = {
            let mut app = app;
            if devenv::is_set("HEX_OFFSCREEN") {
                app.set_activation_policy(tauri::ActivationPolicy::Prohibited);
            }
            app
        };
        app.run(|app, event| {
            // whatever way the app ends, the display goes back to what the user had
            if let tauri::RunEvent::Exit = event {
                itch::shutdown();
                hex_platform::tool::end_all();
                sysmod::shutdown_cleanup(app);
            }
            // a click on the Dock icon (or opening the app again) while the window is hidden
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                sysmod::show_main(app);
            }
        });
    });
    if let Err(e) = result {
        diag::step(&format!("tauri error: {e}"));
        setup::fatal_error(&e.to_string(), &hex_store::Paths::default_root());
        std::process::exit(1);
    }
}

#[cfg(test)]
mod nav_tests {
    use super::nav_allowed;
    #[test]
    fn the_main_window_stays_on_its_own_pages() {
        for u in
            ["http://tauri.localhost/index.html#home", "https://tauri.localhost/", "tauri://localhost/index.html", "http://hexaddon.localhost/a/frame.html"]
        {
            assert!(nav_allowed(&u.parse().unwrap()), "{u}");
        }
        for u in ["https://evil.example/", "http://tauri.localhost.evil.example/", "file:///C:/x.html", "ms-msdt://id", "https://store.steampowered.com/"] {
            assert!(!nav_allowed(&u.parse().unwrap()), "{u}");
        }
    }
}
