//! The wizard's last step: scan every enabled launcher, then fetch Steam art, reporting `prepare-progress`.
//! Runs on its own thread, can be left running in the background, and is idempotent while running.

use crate::state::AppState;
use hex_core::{PreparePhase, PrepareState, EVENT_PREPARE_PROGRESS};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

const MIN_GAP: Duration = Duration::from_millis(200);

pub fn current(app: &AppHandle) -> PrepareState {
    app.state::<AppState>().prepare.lock().map(|s| s.clone()).unwrap_or_else(|_| PrepareState::idle())
}

fn publish(app: &AppHandle, next: PrepareState, force: bool) {
    let state = app.state::<AppState>();
    if let Ok(mut s) = state.prepare.lock() {
        *s = next.clone();
    }
    if let Ok(mut last) = state.prepare_emit.lock() {
        if !force && last.elapsed() < MIN_GAP {
            return;
        }
        *last = Instant::now();
    }
    let _ = app.emit(EVENT_PREPARE_PROGRESS, next);
}

/// Start (or join) the preparation. Returns the state right now.
pub fn start(app: &AppHandle) -> PrepareState {
    let state = app.state::<AppState>();
    if state.prepare_running.swap(true, Ordering::SeqCst) {
        return current(app);
    }
    let first = PrepareState { phase: PreparePhase::Scanning, ..PrepareState::idle() };
    publish(app, first.clone(), true);
    let handle = app.clone();
    std::thread::spawn(move || {
        // Clears the flag even if `run` panics. A stuck flag would hold back the store, friends and the art pass for the session.
        struct Done(AppHandle);
        impl Drop for Done {
            fn drop(&mut self) {
                self.0.state::<AppState>().prepare_running.store(false, Ordering::SeqCst);
            }
        }
        let done = Done(handle);
        run(&done.0);
    });
    first
}

fn run(app: &AppHandle) {
    let state = app.state::<AppState>();
    let turn = crate::scanturn::SCANS.next();
    let settings = state.store.lock().map(|s| s.settings()).unwrap_or_default();

    // 1. Scan every enabled launcher at the same time; the UI names the one that finished last.
    let enabled: Vec<&dyn hex_core::LibrarySource> =
        state.scan_sources().iter().map(|b| b.as_ref()).filter(|s| !settings.disabled_sources.contains(&s.id())).collect();
    let total = enabled.len() as u32;
    // counted and published under one lock, so the bar never steps back
    let finished = std::sync::Mutex::new(0u32);
    let reports = hex_sources::scan_each(&enabled, |s| {
        let mut done = finished.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        *done += 1;
        let label = Some(s.display_name().to_string());
        publish(app, PrepareState { phase: PreparePhase::Scanning, done: *done, total, label, offline: false, error: None }, false);
    });
    crate::diag::log_detection();
    let kept = state.store.lock().map(|mut st| st.save_later(|st| st.apply_scan(reports)));
    let scan_error = match kept {
        Ok((r, save)) => r.and_then(|()| save.map_or(Ok(()), |s| s.write())).err().map(|e| e.to_string()),
        Err(_) => Some("store lock".into()),
    };
    match &scan_error {
        None => turn.stored(),
        Some(_) => drop(turn),
    }
    let _ = crate::commands::emit_library_changed(app);
    if let Some(e) = scan_error {
        publish(app, PrepareState { phase: PreparePhase::Done, done: total, total, label: None, offline: false, error: Some(e) }, true);
        return;
    }

    crate::storage::measure_quietly(app);

    // 2. Art from the Steam image CDN (opt-out), then the enhancer.
    let mut offline = false;
    if settings.download_art && std::env::var("HEX_NO_ART").as_deref() != Ok("1") && !crate::state::ART_STARTED.swap(true, Ordering::SeqCst) {
        publish(app, PrepareState { phase: PreparePhase::Art, done: 0, total: 0, label: None, offline: false, error: None }, true);
        let root = hex_store::steamart::steam_root_from(&state.sources);
        let (h1, h2) = (app.clone(), app.clone());
        let pass = hex_store::steamart::spawn_pass_progress(
            state.store.clone(),
            root,
            hex_store::steamart::Manners::default(), // the setup screen waits for it
            move || {
                crate::commands::emit_library_if_changed(&h1);
            },
            move |done, total, label, off| {
                publish(&h2, PrepareState { phase: PreparePhase::Art, done, total, label, offline: off, error: None }, false);
            },
        );
        if let Ok(rep) = pass.join() {
            offline = rep.aborted_offline;
            crate::state::ART_CUT.over(rep.cut_short, false);
        }
        crate::state::start_square_pass(app, !offline);
        state.art.kick();
    }
    publish(app, PrepareState { phase: PreparePhase::Done, done: total, total, label: None, offline, error: None }, true);
}
