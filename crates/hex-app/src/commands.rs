//! Thin Tauri commands. Contract: docs/ARCHITECTURE.md. All errors are returned as strings.

use crate::state::AppState;
use hex_core::{ComponentInfo, LibraryPayload, Settings, Source, EVENT_COMPONENT_PROGRESS, EVENT_LIBRARY_CHANGED};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

type CmdResult<T> = Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

pub fn emit_library_changed(app: &AppHandle) -> CmdResult<()> {
    let state = app.state::<AppState>();
    let payload = state.store.lock().map_err(err)?.library();
    app.emit(EVENT_LIBRARY_CHANGED, payload).map_err(err)
}



#[tauri::command]
pub fn get_library(state: State<'_, AppState>) -> CmdResult<LibraryPayload> {
    Ok(state.store.lock().map_err(err)?.library())
}

/// Rescan all launchers (off the UI thread), persist, emit `library-changed`, return the library.
#[tauri::command]
pub async fn refresh(app: AppHandle) -> CmdResult<LibraryPayload> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = handle.state::<AppState>();
        let reports = hex_sources::scan_all(&state.sources);
        let mut st = state.store.lock().map_err(err)?;
        st.apply_scan(reports).map_err(err)?;
        Ok::<_, String>(st.library())
    })
    .await
    .map_err(err)?
    .inspect(|lib| {
        let _ = app.emit(EVENT_LIBRARY_CHANGED, lib.clone());
    })
}

fn source_of<'a>(state: &'a AppState, s: Source) -> CmdResult<&'a dyn hex_core::LibrarySource> {
    state
        .sources
        .iter()
        .find(|x| x.id() == s)
        .map(|b| b.as_ref())
        .ok_or_else(|| format!("no adapter for {}", s.as_str()))
}

#[tauri::command]
pub fn play(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let game = state.store.lock().map_err(err)?.game(&id).ok_or("unknown game")?;
    let cmd = source_of(&state, game.source)?.launch_cmd(&game).map_err(err)?;
    state.launch.play(&game, &cmd).map_err(err)
}

#[tauri::command]
pub fn install(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let game = state.store.lock().map_err(err)?.game(&id).ok_or("unknown game")?;
    let cmd = source_of(&state, game.source)?.install_cmd(&game).map_err(err)?;
    state.launch.run_untracked(&cmd).map_err(err)
}

#[tauri::command]
pub fn open_launcher(state: State<'_, AppState>, source: Source) -> CmdResult<()> {
    let cmd = source_of(&state, source)?.open_launcher_cmd().map_err(err)?;
    state.launch.run_untracked(&cmd).map_err(err)
}

/// Opens the install folder in Explorer.
#[tauri::command]
pub fn open_folder(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let game = state.store.lock().map_err(err)?.game(&id).ok_or("unknown game")?;
    let dir = game.install_dir.ok_or("game has no install folder")?;
    if !dir.is_dir() {
        return Err("install folder does not exist".into());
    }
    // Explorer is the one process we spawn directly; the dir comes from the store, not the UI.
    std::process::Command::new("explorer.exe").arg(&dir).spawn().map(|_| ()).map_err(err)
}

#[tauri::command]
pub fn set_favorite(app: AppHandle, state: State<'_, AppState>, id: String, favorite: bool) -> CmdResult<()> {
    state.store.lock().map_err(err)?.set_favorite(&id, favorite).map_err(err)?;
    emit_library_changed(&app)
}

#[tauri::command]
pub fn set_hidden(app: AppHandle, state: State<'_, AppState>, id: String, hidden: bool) -> CmdResult<()> {
    state.store.lock().map_err(err)?.set_hidden(&id, hidden).map_err(err)?;
    emit_library_changed(&app)
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> CmdResult<Settings> {
    Ok(state.store.lock().map_err(err)?.settings())
}

#[tauri::command]
pub fn set_settings(app: AppHandle, state: State<'_, AppState>, settings: Settings) -> CmdResult<Settings> {
    let (before, after) = {
        let mut st = state.store.lock().map_err(err)?;
        let before = st.settings();
        let after = st.set_settings(settings).map_err(err)?;
        (before, after)
    };
    if before.ai_upscale != after.ai_upscale {
        state.art.kick(); // the enhancer re-reads the setting before every job
    }
    if (!before.download_art || !before.setup_done) && after.download_art && after.setup_done {
        crate::state::start_art_pass(&app); // switched on later (setup wizard or settings): fetch now
    }
    Ok(after)
}

#[tauri::command]
pub fn window_minimize(window: WebviewWindow) -> CmdResult<()> {
    window.minimize().map_err(err)
}

#[tauri::command]
pub fn window_toggle_maximize(window: WebviewWindow) -> CmdResult<bool> {
    if window.is_maximized().map_err(err)? {
        window.unmaximize().map_err(err)?;
    } else {
        window.maximize().map_err(err)?;
    }
    window.is_maximized().map_err(err)
}

#[tauri::command]
pub fn window_close(window: WebviewWindow) -> CmdResult<()> {
    window.close().map_err(err)
}

#[tauri::command]
pub fn window_is_maximized(window: WebviewWindow) -> CmdResult<bool> {
    window.is_maximized().map_err(err)
}

#[tauri::command]
pub fn window_set_fullscreen(window: WebviewWindow, state: State<'_, AppState>, fullscreen: bool) -> CmdResult<()> {
    window.set_fullscreen(fullscreen).map_err(err)?;
    // remembered: the window starts the way it was left
    let mut st = state.store.lock().map_err(err)?;
    let mut s = st.settings();
    if s.start_fullscreen != fullscreen {
        s.start_fullscreen = fullscreen;
        st.set_settings(s).map_err(err)?;
    }
    Ok(())
}

fn check_component(id: &str) -> CmdResult<()> {
    if id == hex_store::components::REALESRGAN_ID {
        Ok(())
    } else {
        Err(format!("unknown component {id}"))
    }
}

#[tauri::command]
pub fn get_components(state: State<'_, AppState>) -> CmdResult<Vec<ComponentInfo>> {
    Ok(vec![state.components.info()])
}

/// Opt-in download of an optional component (checksum-verified). Returns at once; progress arrives as `component-progress`.
#[tauri::command]
pub fn install_component(app: AppHandle, state: State<'_, AppState>, id: String) -> CmdResult<ComponentInfo> {
    check_component(&id)?;
    let art = state.art.clone();
    let handle = app.clone();
    state.components.start_install(move |info| {
        let done = info.state == hex_core::ComponentState::Ready;
        let _ = handle.emit(EVENT_COMPONENT_PROGRESS, info);
        if done {
            art.kick();
        }
    })
}

#[tauri::command]
pub async fn remove_component(app: AppHandle, id: String) -> CmdResult<ComponentInfo> {
    check_component(&id)?;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        // a running upscaler holds the folder open: stop the pass first, then let it continue without the engine
        state.art.stop_and_wait(std::time::Duration::from_secs(10));
        let info = state.components.remove();
        state.art.kick();
        let info = info?;
        let _ = app.emit(EVENT_COMPONENT_PROGRESS, info.clone());
        Ok::<_, String>(info)
    })
    .await
    .map_err(err)?
}
