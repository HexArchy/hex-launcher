//! Hex's own overlay over a running game: what the person has set, what the helper (`crates/hex-play`) is told, and what happens when
//! something is chosen in it. The helper is started and ended by `crate::frames`, never beside a protection against cheating.
//!
//! Off from the start. The choices are kept for this PC (`<data>/ingame.json`), not for a profile: a grown-up sets them for a child too.

use super::cards::{page, Facts, Mate, Won};
use crate::state::AppState;
use crate::texts::{say, T};
use hex_core::{LaunchCmd, Source};
use hex_play::wire::{Call, Confirm, Corner, Page, Said, Setup, Sound, Words};
use hex_store::persist;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock};
use tauri::{AppHandle, Emitter, Manager, State};

/// The trial over real games (`crates/hex-play/examples/overlay_trial.rs`) is not answered yet. Until then no row shows it and nothing starts it.
const READY: bool = false;
/// Whether the open overlay asks for the keyboard: the trial's second question.
const FOCUS: bool = false;

/// To the page: show the pictures of this game (its id).
const EVENT_PICTURES: &str = "ingame-pictures";
/// A list of friends older than this says nothing about now; it is asked for every ten minutes.
const FRIENDS_OLD: i64 = 25 * 60;
const GAMES: usize = 5000;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Prefs {
    on: bool,
    call: Call,
    counter: bool,
    corner: Corner,
    /// Games with a choice of their own.
    games: BTreeMap<String, bool>,
}

impl Prefs {
    fn for_game(&self, id: &str) -> bool {
        self.games.get(id).copied().unwrap_or(self.on)
    }
    /// `None`: as for all games.
    fn choose(&mut self, ids: &[String], on: Option<bool>) {
        for id in ids {
            match on {
                Some(on) if self.games.len() < GAMES || self.games.contains_key(id) => _ = self.games.insert(id.clone(), on),
                Some(_) => {}
                None => _ = self.games.remove(id),
            }
        }
    }
}

struct Book {
    path: PathBuf,
    inner: Mutex<Prefs>,
}

impl Book {
    fn open(path: PathBuf) -> Book {
        let f = persist::read_json_lenient::<Prefs>(&path).ok().and_then(|(v, _)| v).unwrap_or_default();
        Book { path, inner: Mutex::new(f) }
    }
    fn lock(&self) -> MutexGuard<'_, Prefs> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn change(&self, f: impl FnOnce(&mut Prefs)) -> Result<(), String> {
        let mut p = self.lock();
        let mut new = p.clone();
        f(&mut new);
        persist::write_json_atomic(&self.path, &new).map_err(|e| e.to_string())?;
        *p = new;
        Ok(())
    }
}

fn book() -> &'static Book {
    static BOOK: OnceLock<Book> = OnceLock::new();
    BOOK.get_or_init(|| Book::open(crate::sysmod::base_root().join("ingame.json")))
}

/// Whether Hex says anything about it here.
pub fn is_usable() -> bool {
    READY && crate::platform::get().overlay().support().is_usable()
}

// ---- beside a game

/// What the helper is to do beside this game. `stats`: frames are read for "How games run".
pub fn setup(app: &AppHandle, id: &str, stats: bool) -> Setup {
    let p = book().lock().clone();
    let open = is_usable() && p.for_game(id) && !crate::family::is_locked();
    let mut s = Setup { stats, open, ..Setup::default() };
    if !open {
        return s;
    }
    let system = crate::platform::get().system();
    let set = app.state::<AppState>().store.lock().map(|s| (s.settings().text_size.clone(), s.settings().pad_confirm.clone())).unwrap_or_default();
    s.call = p.call;
    s.counter = (stats && p.counter).then_some(p.corner);
    s.confirm = match set.1.as_str() {
        "bottom" => Confirm::Bottom,
        "right" => Confirm::Right,
        _ => Confirm::Auto,
    };
    s.focus = FOCUS;
    s.text = text_size(&set.0, system.text_scale());
    s.half_day = system.clock() == "h12";
    s.offset = system.utc_offset_min().unwrap_or(0);
    s.words = words(&|k| say(app, k, &[]));
    s
}

/// The sizes of the page (`ui/js/scale.js`).
fn text_size(chosen: &str, system: u32) -> f32 {
    match chosen {
        "standard" => 1.0,
        "large" => 1.12,
        "largest" => 1.25,
        _ if system >= 120 => 1.25,
        _ if system >= 108 => 1.12,
        _ => 1.0,
    }
}

fn words(say: &dyn Fn(T) -> String) -> Words {
    Words {
        fps: say(T::in_fps),
        stutters: say(T::in_stutters),
        comma: say(T::in_comma),
        smooth: say(T::in_smooth),
        slow: say(T::in_slow),
        sometimes: say(T::in_sometimes),
        often: say(T::in_often),
        open: say(T::in_open),
        to_game: say(T::in_to_game),
        back: say(T::in_back),
        choose: say(T::in_choose),
        home: say(T::tray_open),
        chat: say(T::in_chat),
        pictures: say(T::in_pictures),
        sound: say(T::in_sound),
        quit: say(T::in_quit),
        mute: say(T::in_mute),
        unmute: say(T::in_unmute),
        percent: say(T::in_percent),
        quit_ask: say(T::in_quit_ask),
        quit_note: say(T::in_quit_note),
        quit_stay: say(T::in_quit_stay),
    }
}

/// What is known without asking the network. `since`: when this session began.
fn facts(app: &AppHandle, id: &str, since: i64) -> Option<Facts> {
    let state = app.try_state::<AppState>()?;
    let game = state.store.lock().ok()?.game(id)?;
    let (now, child) = (hex_store::now_unix(), crate::family::is_child());
    let offset = crate::platform::get().system().utc_offset_min().unwrap_or(0);
    let (today, week) = if child { (0, 0) } else { crate::stats::of_game(app, id, now, offset).unwrap_or_default() };
    let here = u64::try_from(now - since).unwrap_or(0);
    let friends = if child { Vec::new() } else { mates(&state.friends.view(), &game.title, id, now) };
    let sound = crate::platform::get().audio().state().ok().map(|a| Sound { percent: a.volume, muted: a.muted });
    Some(Facts {
        source: game.source,
        child,
        left: if child { crate::family::time_left() } else { None },
        today: today + here,
        week: week + here,
        friends,
        trophies: crate::trophies::of_game_on_disk(app, id).map(|t| Won {
            unlocked: t.unlocked,
            total: t.total,
            last: t.items.iter().filter(|i| i.unlocked).take(hex_play::menu::LINES).map(|i| (i.name.clone(), i.at)).collect(),
        }),
        pictures: crate::media::has_any(app, id),
        sound,
        quits: !state.launch.is_outside(id),
        now,
        offset,
    })
}

pub fn page_now(app: &AppHandle, id: &str, since: i64) -> Option<Page> {
    Some(page(&facts(app, id, since)?, &|k, v| say(app, k, v)))
}

fn mates(v: &crate::friends::View, title: &str, id: &str, now: i64) -> Vec<Mate> {
    if !v.enabled || !(0..FRIENDS_OLD).contains(&(now - v.updated_at)) {
        return Vec::new();
    }
    let appid = id.strip_prefix("steam:").and_then(|n| n.parse::<u32>().ok());
    let mine = hex_sources::normalize_title(title);
    let same =
        |g: &hex_accounts::friends::FriendGame| g.appid.is_some() && g.appid == appid || !mine.is_empty() && hex_sources::normalize_title(&g.title) == mine;
    v.people
        .iter()
        .filter(|p| p.game.is_some() || p.state.is_up())
        .map(|p| Mate { name: p.name.clone(), game: p.game.as_ref().map(|g| g.title.clone()), same: p.game.as_ref().is_some_and(same) })
        .collect()
}

/// Something was chosen over the game. Every one of these is also a command of the page, and the family's rules for it hold here too.
pub fn act(app: &AppHandle, id: &str, said: Said) {
    let r = done(app, id, said);
    if let Err(e) = r {
        crate::diag::step(&format!("overlay, {said:?}: {e}"));
    }
}

fn done(app: &AppHandle, id: &str, said: Said) -> Result<(), String> {
    let may = |cmd: &str| crate::family::may(cmd, &serde_json::json!({ "id": id }));
    match said {
        Said::Opened => {}
        Said::Home => crate::sysmod::show_main(app),
        Said::Pictures => {
            may("media_game")?;
            crate::sysmod::show_main(app);
            app.emit(EVENT_PICTURES, id).map_err(|e| e.to_string())?;
        }
        Said::Chat => {
            may("friends_open")?;
            crate::prompts::expect(app, Source::Steam, None, crate::prompts::watch::Why::Chat);
            let open = app.state::<AppState>().launch.run_untracked(&LaunchCmd::uri("steam://open/friends"));
            if let Err(e) = open {
                crate::prompts::nothing_asked(app, Source::Steam);
                return Err(e.to_string());
            }
        }
        Said::Volume { percent } => {
            may("couch_volume")?;
            crate::couch::couch_volume(Some(percent.min(100)), None)?;
        }
        Said::Mute { on } => {
            may("couch_volume")?;
            crate::couch::couch_volume(None, Some(on))?;
        }
        Said::Quit => {
            may("quit_game")?;
            // asked to close, as the page does it: a game may still want to save
            app.state::<AppState>().launch.quit_game(id, false);
        }
    }
    Ok(())
}

// ---- commands

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// False: nothing about it is shown anywhere.
    offered: bool,
    on: bool,
    call: Call,
    /// `None`: frames are not read here, so there is nothing to count.
    counter: Option<bool>,
    corner: Corner,
}

fn view(app: &AppHandle) -> View {
    let p = book().lock().clone();
    View { offered: is_usable(), on: p.on, call: p.call, counter: crate::frames::is_reading(app).then_some(p.counter), corner: p.corner }
}

#[tauri::command(async)]
pub fn ingame_view(app: AppHandle) -> View {
    view(&app)
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Change {
    on: Option<bool>,
    call: Option<Call>,
    counter: Option<bool>,
    corner: Option<Corner>,
}

/// A game that runs already follows within seconds.
#[tauri::command(async)]
pub fn ingame_set(app: AppHandle, change: Change) -> Result<View, String> {
    if !is_usable() {
        return Err("not here".into());
    }
    book().change(|p| {
        p.on = change.on.unwrap_or(p.on);
        p.call = change.call.unwrap_or(p.call);
        p.counter = change.counter.unwrap_or(p.counter);
        p.corner = change.corner.unwrap_or(p.corner);
    })?;
    Ok(view(&app))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameView {
    /// False: no row for this game.
    offered: bool,
    /// `None`: as for all games.
    choice: Option<bool>,
    /// What holds for all games.
    all: bool,
}

fn copies(state: &AppState, id: &str) -> Result<Vec<hex_core::Game>, String> {
    Ok(state.store.lock().map_err(|e| e.to_string())?.copies(id))
}

fn game_view(state: &AppState, id: &str) -> Result<GameView, String> {
    // Riot's protection is there whatever is set: a choice that never holds is not offered
    let offered = is_usable() && copies(state, id)?.iter().any(|g| g.source != Source::Riot);
    let p = book().lock();
    Ok(GameView { offered, choice: p.games.get(id).copied(), all: p.on })
}

#[tauri::command(async)]
pub fn ingame_game(state: State<'_, AppState>, id: String) -> Result<GameView, String> {
    game_view(&state, &id)
}

#[tauri::command(async)]
pub fn ingame_game_set(state: State<'_, AppState>, id: String, choice: Option<bool>) -> Result<GameView, String> {
    let ids: Vec<String> = copies(&state, &id)?.into_iter().map(|g| g.id).collect();
    if !is_usable() || ids.is_empty() {
        return Err("not here".into());
    }
    book().change(|p| p.choose(&ids, choice))?;
    game_view(&state, &id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_accounts::friends::{FriendGame, Person, Presence};

    #[test]
    fn off_from_the_start_and_a_game_may_differ() {
        let dir = std::env::temp_dir().join(format!("hex-ingame-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let b = Book::open(dir.join("ingame.json"));
        assert_eq!(*b.lock(), Prefs::default());
        assert!(!b.lock().for_game("steam:1") && !b.lock().counter);
        let two = ["steam:1".to_string(), "epic:x".to_string()];
        b.change(|p| p.choose(&two, Some(true))).unwrap();
        let again = Book::open(dir.join("ingame.json"));
        assert_eq!(["steam:1", "epic:x", "gog:2"].map(|i| again.lock().for_game(i)), [true, true, false]);
        again.change(|p| p.on = true).unwrap();
        again.change(|p| p.choose(&two[..1], Some(false))).unwrap();
        again.change(|p| p.choose(&two[1..], None)).unwrap();
        assert_eq!(["steam:1", "epic:x", "gog:2"].map(|i| again.lock().for_game(i)), [false, true, true]);
        std::fs::write(dir.join("broken.json"), "{\"on\":").unwrap();
        assert_eq!(*Book::open(dir.join("broken.json")).lock(), Prefs::default(), "a broken file is off");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn friends_who_count() {
        let person = |name: &str, state, game: Option<(&str, Option<u32>)>| Person {
            key: name.into(),
            name: name.into(),
            avatar: None,
            state,
            game: game.map(|(t, appid)| FriendGame { title: t.into(), appid }),
            game_platform: None,
            accounts: vec![],
            join: None,
        };
        let people = vec![
            person("off", Presence::Offline, None),
            person("same id", Presence::Online, Some(("Другое имя", Some(7)))),
            person("same name", Presence::Unknown, Some(("The Game™", None))),
            person("other", Presence::Online, Some(("Else", Some(8)))),
            person("up", Presence::Online, None),
        ];
        let v = crate::friends::View { enabled: true, social: false, muted: vec![], people, platforms: vec![], in_game: 0, online: 0, updated_at: 1000 };
        let got: Vec<(String, bool)> = mates(&v, "The Game", "steam:7", 1100).into_iter().map(|m| (m.name, m.same)).collect();
        assert_eq!(got, [("same id".into(), true), ("same name".into(), true), ("other".into(), false), ("up".into(), false)]);
        assert!(mates(&v, "The Game", "steam:7", 1000 + FRIENDS_OLD).is_empty(), "nobody could be asked for a while");
        assert!(mates(&crate::friends::View { enabled: false, ..v }, "The Game", "steam:7", 1100).is_empty());
    }

    #[test]
    fn the_size_of_text_is_the_page_s() {
        assert_eq!(
            [("standard", 130), ("large", 100), ("largest", 100), ("auto", 100), ("auto", 110), ("auto", 150)].map(|(c, s)| text_size(c, s)),
            [1.0, 1.12, 1.25, 1.0, 1.12, 1.25]
        );
    }
}
