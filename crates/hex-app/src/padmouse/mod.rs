//! The pad as a mouse in a store's window: an agreement, a sign-in, an installer that Hex has just brought to the front. The person sits
//! on the sofa, and without this the way ends at "take the mouse".
//!
//! It starts only when Hex itself brought such a window forward ([`allow`]) and is over as soon as Hex, a game or another program is in
//! front. [`gate`] decides, [`hands`] turns sticks into movement, [`drive`] sends; nothing here runs at any other time.
//! Tests, dry runs and the off-screen checks never get here.

mod drive;
mod gate;
mod hands;

use crate::prompts::who::{self, Role};
use crate::state::AppState;
use drive::{Driver, Out, Stop, Wish, TICK};
use gate::Seen;
use hands::Confirm;
use hex_core::Source;
use serde::Serialize;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

const EVENT: &str = "pad-mouse";
const LOOK: Duration = Duration::from_millis(250);

struct Grant {
    source: Source,
    /// Counts up each time Hex brings a window forward.
    turn: u64,
}
static GRANT: Mutex<Option<Grant>> = Mutex::new(None);
/// The page must not act on the pad while it steers a store's window.
static STEERS: AtomicBool = AtomicBool::new(false);

fn grant<T>(f: impl FnOnce(&mut Option<Grant>) -> T) -> T {
    f(&mut GRANT.lock().unwrap_or_else(PoisonError::into_inner))
}

fn settings(app: &AppHandle) -> hex_core::Settings {
    app.state::<AppState>().store.lock().map(|s| s.settings()).unwrap_or_default()
}

fn usable() -> bool {
    let p = crate::platform::get();
    p.pointer().support().is_usable() && p.pads().support().is_usable() && p.client_windows().support().is_usable()
}

/// Hex has just brought a window of this store to the front.
pub fn allow(app: &AppHandle, source: Source) {
    if cfg!(test) || crate::devenv::is_set("HEX_DRY_RUN") || crate::devenv::is_set("HEX_OFFSCREEN") || !usable() {
        return;
    }
    if !settings(app).pad_mouse || !crate::platform::get().pointer().allowed() {
        return;
    }
    let first = grant(|g| {
        let turn = g.as_ref().map_or(1, |g| g.turn + 1);
        g.replace(Grant { source, turn }).is_none()
    });
    if first {
        let a = app.clone();
        if std::thread::Builder::new().name("hex-pad-mouse".into()).spawn(move || run(&a)).is_err() {
            grant(|g| *g = None);
        }
    }
}

/// One look at the processes: which windows count, and does a game run?
fn look(app: &AppHandle, source: Source, games: &[String]) -> Seen {
    let p = crate::platform::get();
    let w = p.client_windows();
    let at = Instant::now();
    let procs = w.procs();
    let game_dir = |pid: u32| procs.iter().find(|x| x.info.pid == pid).and_then(|x| x.info.image.as_deref()).is_some_and(|i| gate::in_a_game(games, i));
    // a store's component may be installed from the game's folder; a "client" in there is no client
    let ours: HashSet<u32> = who::roles(source, &procs).into_iter().filter(|(pid, r)| *r == Role::Installer || !game_dir(*pid)).map(|(pid, _)| pid).collect();
    let others: Vec<u32> = procs
        .iter()
        .filter(|x| !ours.contains(&x.info.pid) && x.info.image.as_deref().is_some_and(|i| gate::in_a_game(games, i)))
        .map(|x| x.info.pid)
        .collect();
    let game = app.state::<AppState>().launch.any_running()
        || crate::steamswitch::steam_running_app(app) != 0
        || (!others.is_empty() && !w.windows(&others).is_empty());
    let keyboards = procs.iter().filter(|x| p.pointer().is_keyboard(&x.info)).map(|x| x.info.pid).collect();
    Seen { at, ours, keyboards, game, permission: w.permission_asked(&procs) }
}

fn wish(s: &hex_core::Settings) -> Wish {
    Wish { confirm: Confirm::parse(&s.pad_confirm), dead: s.pad_dead_zone as f32 / 100.0 }
}

/// One thread as long as there is a grant. A window brought forward while the last round was being put away starts the next one.
fn run(app: &AppHandle) {
    while round(app) {}
}

/// True when there is a newer grant.
fn round(app: &AppHandle) -> bool {
    let p = crate::platform::get();
    let folders = || gate::game_folders(app.state::<AppState>().store.lock().map(|s| s.store_install_dirs()).unwrap_or_default());
    let games = folders();
    let Some((mut source, mut turn)) = grant(|g| g.as_ref().map(|g| (g.source, g.turn))) else { return false };
    let mut pads = match p.pads().open() {
        Ok(s) => s,
        Err(e) => {
            crate::diag::note(&format!("pad mouse: no pads: {e}"));
            grant(|g| *g = None);
            return false;
        }
    };
    let picture = Arc::new(Mutex::new((look(app, source, &games), wish(&settings(app)))));
    let done = Arc::new(AtomicBool::new(false));
    let looker = {
        let (app, picture, done) = (app.clone(), picture.clone(), done.clone());
        std::thread::Builder::new().name("hex-pad-look".into()).spawn(move || {
            while !done.load(Ordering::SeqCst) {
                std::thread::sleep(LOOK);
                // without a fresh picture nothing is sent, so the source of another turn is safe a moment too late
                let Some(s) = grant(|g| g.as_ref().map(|g| g.source)) else { continue };
                let new = (look(&app, s, &games), wish(&settings(&app)));
                *picture.lock().unwrap_or_else(PoisonError::into_inner) = new;
            }
        })
    };
    crate::diag::note(&format!("pad mouse: on for {}", source.as_str()));
    steer(app, true);
    let keyboard = Arc::new(AtomicBool::new(false));
    let mut d = Driver::new(p.client_windows(), p.pointer(), std::process::id(), Instant::now());
    let (mut last, mut told, mut why) = (Instant::now(), false, Stop::Left(gate::End::Elsewhere));
    if looker.is_ok() {
        'steer: loop {
            std::thread::sleep(TICK);
            let now = Instant::now();
            // after a hiccup the pointer must not jump
            let dt = now.duration_since(last).as_secs_f32().min(0.05);
            last = now;
            let (seen, wish) = picture.lock().unwrap_or_else(PoisonError::into_inner).clone();
            if let Some((s, n)) = grant(|g| g.as_ref().map(|g| (g.source, g.turn))).filter(|(_, n)| *n != turn) {
                turn = n;
                d.renew(now);
                if s != source {
                    source = s;
                    let fresh = look(app, s, &folders());
                    picture.lock().unwrap_or_else(PoisonError::into_inner).0 = fresh;
                    continue;
                }
            }
            let frames = pads.read();
            if !told && !frames.is_empty() && seen.ours.contains(&p.client_windows().foreground().map_or(0, |f| f.pid)) {
                told = true;
                hint_once(app);
            }
            d.keyboard = keyboard.load(Ordering::SeqCst);
            for o in d.tick(now, dt, &frames, &seen, wish) {
                match o {
                    Out::Keyboard => toggle_keyboard(app, &keyboard),
                    Out::Home => crate::prompts::to_front(app),
                    Out::Deaf => say(app, DEAF),
                    Out::Over(s) => {
                        why = s;
                        break 'steer;
                    }
                }
            }
        }
    }
    done.store(true, Ordering::SeqCst);
    d.finish();
    if keyboard.load(Ordering::SeqCst) {
        let _ = p.pointer().keyboard(false);
    }
    crate::diag::note(&format!("pad mouse: off ({why:?})"));
    steer(app, false);
    grant(|g| {
        let newer = g.as_ref().is_some_and(|g| g.turn != turn);
        if !newer {
            *g = None;
        }
        newer
    })
}

fn steer(app: &AppHandle, on: bool) {
    STEERS.store(on, Ordering::SeqCst);
    let _ = app.emit(EVENT, on);
}

/// Showing the keyboard may start a program and wait for it: not in the loop that moves the pointer.
fn toggle_keyboard(app: &AppHandle, mine: &Arc<AtomicBool>) {
    let (app, mine) = (app.clone(), mine.clone());
    let _ = std::thread::Builder::new().name("hex-pad-keys".into()).spawn(move || {
        let hand = crate::platform::get().pointer();
        let show = !hand.keyboard_shown();
        match hand.keyboard(show) {
            Ok(()) => mine.store(show, Ordering::SeqCst),
            Err(e) => {
                crate::diag::note(&format!("pad mouse: keyboard: {e}"));
                say(&app, NO_KEYBOARD);
            }
        }
    });
}

type Text = (&'static str, &'static str);
const HINT: Text = ("Правый стик двигает указатель, триггер нажимает", "The right stick moves the pointer, the trigger clicks");
const DEAF: Text = ("Это окно открыто с правами администратора. Здесь нужна мышь", "This window runs as administrator. It needs a mouse");
const NO_KEYBOARD: Text = ("В системе нет экранной клавиатуры", "This system has no on-screen keyboard");

fn say(app: &AppHandle, (ru, en): Text) {
    let _ = crate::platform::get().notifier().notify("Hex Launcher", if crate::accounts::app_is_ru(app) { ru } else { en });
}

/// Once ever, the first time a pad could be used this way.
fn hint_once(app: &AppHandle) {
    let new = {
        let st = app.state::<AppState>();
        let Ok(mut s) = st.store.lock() else { return };
        let mut v = s.settings();
        let new = !v.pad_mouse_hint;
        if new {
            v.pad_mouse_hint = true;
            let _ = s.set_settings(v);
        }
        new
    };
    if new {
        // PowerShell takes its time to start
        let a = app.clone();
        let _ = std::thread::Builder::new().name("hex-pad-hint".into()).spawn(move || say(&a, HINT));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PadMouse {
    /// It works on this system.
    usable: bool,
    /// The system's permission is there (macOS: Accessibility).
    allowed: bool,
    /// It would do something for the next window of a store.
    ready: bool,
}

#[tauri::command(async)]
pub fn pad_mouse_view(app: AppHandle) -> PadMouse {
    let usable = usable();
    let allowed = usable && crate::platform::get().pointer().allowed();
    PadMouse { usable, allowed, ready: allowed && settings(&app).pad_mouse }
}

/// Brings up the system's own question for the permission.
#[tauri::command(async)]
pub fn pad_mouse_ask() {
    if usable() && !crate::devenv::is_set("HEX_OFFSCREEN") {
        crate::platform::get().pointer().ask();
    }
}

/// The page has lost the focus and a button was pressed: is it meant for the page? See [`gate::page_has_pad`].
#[tauri::command(async)]
pub fn pad_is_ours() -> bool {
    let w = crate::platform::get().client_windows();
    let front = w.foreground();
    let cover = front.and_then(|f| w.windows(&[f.pid]).into_iter().find(|x| x.id == f.id)).map_or(0.0, |x| x.cover);
    gate::page_has_pad(std::process::id(), front, cover, STEERS.load(Ordering::SeqCst))
}
