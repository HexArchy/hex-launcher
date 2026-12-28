//! Hex's own overlay over a running game: what the person has set, what the helper (`crates/hex-play`) is told, and what happens when
//! something is chosen in it. The helper is started and ended by `crate::frames`, never beside a protection against cheating Hex can see.
//!
//! On from the start: it opens only at a press, and draws nothing before. The choices are kept for this PC (`<data>/ingame.json`), not for a profile: a grown-up sets them for a child too.

use super::cards::{page, Facts, Mate, Window, Won};
use super::chatwin::Whose;
use crate::state::AppState;
use crate::texts::{say, T};
use hex_accounts::friends::{self as fr, Person};
use hex_core::Source;
use hex_discord::talk::Wish;
use hex_platform::surface::Area;
use hex_play::wire::{Answer, Call, Can, Confirm, Corner, Page, Said, Setup, Sound, Words, SHOT};
use hex_store::persist;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

/// So many times it says that the game hears the pad as well.
const WARNS: u8 = 5;
/// Whether the open overlay asks for the keyboard: the trial's second question. Off, the game still hears every key Hex does not take. On
/// only when real games bear it: they do not minimise or go silent, and have the keyboard again when Hex closes. No setting for it.
const FOCUS: bool = false;

/// To the page: show the pictures of this game (its id).
const EVENT_PICTURES: &str = "ingame-pictures";
const GAMES: usize = 5000;
/// The overlay says "no answer" by then; what comes later changes nothing any more.
const PATIENCE: Duration = Duration::from_secs(11);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Prefs {
    on: bool,
    call: Call,
    counter: bool,
    corner: Corner,
    /// Steam is closed while a game of another launcher runs.
    rest: bool,
    /// Games with a choice of their own.
    games: BTreeMap<String, bool>,
    /// How often it was opened, up to [`WARNS`].
    opened: u8,
}

impl Default for Prefs {
    fn default() -> Prefs {
        Prefs { on: true, call: Call::default(), counter: false, corner: Corner::default(), rest: false, games: BTreeMap::new(), opened: 0 }
    }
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
    crate::platform::get().overlay().support().is_usable()
}

// ---- beside a game

/// What the helper is to do beside this game. `stats`: frames are read for "How games run".
pub fn setup(app: &AppHandle, id: &str, stats: bool) -> Setup {
    let mut s = Setup { stats, ..Setup::default() };
    // first: while it is not offered, not even its file is read
    if !is_usable() {
        return s;
    }
    let p = book().lock().clone();
    s.open = p.for_game(id) && !crate::family::is_locked();
    if !s.open {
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
    s.warn = p.opened < WARNS;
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
        shot: say(T::in_shot),
        pictures: say(T::in_pictures),
        sound: say(T::in_sound),
        quit: say(T::in_quit),
        louder: say(T::in_louder),
        mute: say(T::in_mute),
        unmute: say(T::in_unmute),
        percent: say(T::in_percent),
        quit_ask: say(T::in_quit_ask),
        quit_note: say(T::in_quit_note),
        quit_stay: say(T::in_quit_stay),
        join: say(T::in_join),
        invite: say(T::in_invite),
        write: say(T::in_write),
        to_chat: say(T::in_to_chat),
        switch: say(T::in_switch),
        leave: say(T::in_leave),
        of: say(T::in_of),
        wait: say(T::in_wait),
        hears: say(T::in_hears),
        silent: say(T::in_silent),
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
    let friends = if child { Vec::new() } else { mates(&state.friends.view(), &game.title, id) };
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
        call: super::discord::card(app),
        discord: !child && hex_discord::is_there(),
        chat: !child && (game.source == Source::Steam || super::others::runs(app)),
        community: !child && crate::details::known_appid(app, id).is_some(),
        steam: !child && game.source == Source::Steam && super::others::opens(app),
        pictures: crate::media::has_any(app, id),
        shot: crate::platform::get().overlay().can_shoot(),
        note: if child { None } else { state.store.lock().ok()?.note(id).ok().flatten() },
        sound,
        quits: !state.launch.is_outside(id),
        now,
        offset,
    })
}

/// `None` as well for a profile that waits for its PIN: it tells nobody's friends and hours.
pub fn page_now(app: &AppHandle, id: &str, since: i64) -> Option<Page> {
    if crate::family::is_locked() {
        return None;
    }
    Some(page(&facts(app, id, since)?, &|k, v| say(app, k, v)))
}

/// Asks who is online for an overlay that has just opened. True: the page may be another one now. Blocking.
pub fn ask_friends(app: &AppHandle) -> bool {
    !crate::family::is_shut() && crate::friends::refresh_if_old(app)
}

/// A switch is another one, or the profile was locked or opened: a helper beside a game hears of it now.
pub fn changed(app: &AppHandle) {
    if is_usable() {
        crate::frames::again(app);
    }
}

/// How long an answer of a platform counts is decided in `friends.rs`: whose status is too old has none here.
fn mates(v: &crate::friends::View, title: &str, id: &str) -> Vec<Mate> {
    if !v.enabled {
        return Vec::new();
    }
    let appid = id.strip_prefix("steam:").and_then(|n| n.parse::<u32>().ok());
    let mine = hex_sources::normalize_title(title);
    let same =
        |g: &hex_accounts::friends::FriendGame| g.appid.is_some() && g.appid == appid || !mine.is_empty() && hex_sources::normalize_title(&g.title) == mine;
    let can = |p: &Person| {
        // joining and inviting are switched on in Friends; the invitation goes through a chat that a link can open
        let join = v.social && p.join.is_some() && appid.is_some() && p.game.as_ref().is_some_and(|g| g.appid == appid);
        let chat = p.accounts.iter().any(|a| a.can_chat);
        [(Can::Join, join), (Can::Invite, v.social && chat), (Can::Write, chat)].into_iter().filter(|c| c.1).map(|c| c.0).collect()
    };
    v.people
        .iter()
        .filter(|p| p.game.is_some() || p.state.is_up())
        .map(|p| Mate {
            name: p.name.clone(),
            game: p.game.as_ref().map(|g| g.title.clone()),
            same: p.game.as_ref().is_some_and(same),
            who: who(&p.key),
            can: can(p),
        })
        .collect()
}

/// The helper gets no account number of a friend, only this.
fn who(key: &str) -> u64 {
    let mut h = DefaultHasher::new();
    key.hash(&mut h);
    h.finish().max(1)
}

fn person(app: &AppHandle, of: u64) -> Result<Person, String> {
    app.state::<AppState>().friends.view().people.into_iter().find(|p| who(&p.key) == of).ok_or_else(|| "this friend is gone".into())
}

/// Something was chosen over the game. Every one of these is also a command of the page, and the family's rules for it hold here too.
/// `answer`: how the open overlay hears what became of it.
pub fn act(app: &AppHandle, id: &str, said: Said, answer: impl Fn(Answer) + Send + 'static) {
    let (app, id) = (app.clone(), id.to_string());
    match said {
        // these ask Steam first, and the next press must not wait for it
        Said::Join { who } | Said::Invite { who } => {
            std::thread::spawn(move || {
                let say = |k: T| say(&app, k, &[]);
                let r = if matches!(said, Said::Join { .. }) { join(&app, who) } else { invite(&app, &id, who) };
                answer(match r {
                    Ok(a) => Answer { who, ..a },
                    Err(e) => {
                        crate::diag::step(&format!("overlay, {}: {e}", if matches!(said, Said::Join { .. }) { "join" } else { "invite" }));
                        let head = if matches!(said, Said::Join { .. }) { T::in_join_fail } else { T::in_copy_fail };
                        Answer { who, head: say(head), note: why(&e).map(say).unwrap_or_default(), write: false }
                    }
                });
            });
        }
        Said::Shot { left, top, width, height } => {
            std::thread::spawn(move || {
                let area = Area { left, top, width, height };
                let head = match super::shot::take(&app, &id, area) {
                    Ok(()) => T::in_shot_done,
                    Err(e) => {
                        crate::diag::step(&format!("overlay, picture: {e}"));
                        T::in_shot_fail
                    }
                };
                answer(Answer { who: SHOT, head: say(&app, head, &[]), ..Answer::default() });
            });
        }
        said => {
            if let Err(e) = done(&app, &id, said) {
                crate::diag::step(&format!("overlay, {said:?}: {e}"));
            }
        }
    }
}

fn why(e: &str) -> Option<T> {
    match e {
        "gone" | "unknown friend" | "busy" | "no copy" | "not installed" => Some(T::in_e_gone),
        "network" | "rate" | "error" => Some(T::in_e_steam),
        "expired" => Some(T::in_e_expired),
        _ => None,
    }
}

/// The running game is handed to the friend's session by Steam. An empty answer: back to the game.
fn join(app: &AppHandle, of: u64) -> Result<Answer, String> {
    let key = person(app, of)?.join.ok_or("gone")?;
    crate::family::may("social_join", &serde_json::json!({ "key": key }))?;
    // Steam is asked anew. A friend who has gone on to another game is "busy": nothing is started over the one that runs
    crate::social::social_join(app.clone(), key)?;
    Ok(Answer::default())
}

/// Puts the words on the clipboard; the person pastes and sends them.
fn invite(app: &AppHandle, id: &str, of: u64) -> Result<Answer, String> {
    crate::family::may("social_session", &serde_json::json!({ "id": id }))?;
    let from = Instant::now();
    person(app, of)?;
    let game = app.state::<AppState>().store.lock().map_err(|e| e.to_string())?.game(id).ok_or("no such game")?;
    let steam = id.strip_prefix("steam:");
    let link = match steam {
        Some(_) => crate::social::social_session(app.clone(), id.into()).unwrap_or_else(|e| {
            crate::diag::step(&format!("overlay, no link for the invitation: {e}"));
            None
        }),
        None => None,
    };
    if from.elapsed() >= PATIENCE {
        return Err("too late".into());
    }
    crate::dialogs::copy_text(app, &invitation(&game.title, game.source, steam, link.as_deref(), &|k, v| say(app, k, v)))?;
    let pasted = crate::platform::get().overlay().can_press();
    let note = match (steam.is_some() && link.is_none(), pasted) {
        (true, _) => T::in_paste_only,
        (false, true) => T::in_paste_there,
        _ => T::in_paste,
    };
    *copied() = Some((of, Instant::now()));
    Ok(Answer { head: say(app, T::in_invited, &[]), note: say(app, note, &[]), write: true, ..Answer::default() })
}

/// The same words as on the page of a friend (`inviteText` in `ui/js/social.js`).
fn invitation(title: &str, source: Source, steam: Option<&str>, link: Option<&str>, say: &dyn Fn(T, &[(&str, &str)]) -> String) -> String {
    let names = [("g", title), ("a", source.display_name())];
    let first = say(if steam.is_some() { T::in_m_same } else { T::in_m_plain }, &names);
    match (link, steam) {
        (Some(l), _) => format!("{first} {}", say(T::in_m_join, &[("l", l)])),
        (None, Some(n)) => format!("{first} https://store.steampowered.com/app/{n}"),
        (None, None) => first,
    }
}

/// The friend whose invitation is on the clipboard, and since when.
fn copied() -> MutexGuard<'static, Option<(u64, Instant)>> {
    static COPIED: Mutex<Option<(u64, Instant)>> = Mutex::new(None);
    COPIED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The invitation goes into the chat of this friend, once, and only when it was asked for a moment ago.
fn pastes(who: u64) -> bool {
    copied().take().is_some_and(|(of, at)| of == who && at.elapsed() < Duration::from_secs(60))
}

fn window(app: &AppHandle, w: Window, id: &str) -> Result<(), String> {
    use super::{chatwin, web};
    match w {
        Window::Discord => {
            chatwin::open(app, id, Whose::Discord, "discord://".into(), false)?;
            super::discord::offer(app);
            return Ok(());
        }
        Window::Chat => return chatwin::open(app, id, Whose::Store(Source::Steam), "steam://open/friends".into(), false),
        Window::Steam => {
            super::others::open(app, id);
            return Ok(());
        }
        Window::Web | Window::Guides | Window::Talks | Window::Trophies => {}
    }
    let title = app.state::<AppState>().store.lock().map_err(|e| e.to_string())?.game(id).ok_or("no such game")?.title;
    let appid = crate::details::known_appid(app, id);
    let url = match w {
        Window::Guides => web::guides(appid, &title),
        Window::Talks => appid.and_then(web::community).ok_or("not for this game")?,
        Window::Trophies => appid.and_then(web::trophies).ok_or("not for this game")?,
        _ => web::start(id, &title),
    };
    // a page takes its time to come up, and the overlay's next press must not wait for it
    let (app, id) = (app.clone(), id.to_string());
    std::thread::spawn(move || {
        let r = chatwin::beside(&app, &id, Whose::Web(web::number(&app)), false, |_| web::open(&app, &id, &title, appid, url));
        if let Err(e) = r {
            crate::diag::step(&format!("overlay, browser: {e}"));
        }
    });
    Ok(())
}

fn done(app: &AppHandle, id: &str, said: Said) -> Result<(), String> {
    let may = |cmd: &str| crate::family::may(cmd, &serde_json::json!({ "id": id }));
    match said {
        Said::Join { .. } | Said::Invite { .. } | Said::Shot { .. } => {}
        Said::Soon => super::discord::begin(app),
        Said::Opened => {
            if book().lock().opened < WARNS {
                let _ = book().change(|p| p.opened += 1);
            }
            super::discord::begin(app);
            super::discord::watch(true);
        }
        Said::Closed => super::discord::watch(false),
        Said::Mic | Said::Ear | Said::Leave => {
            may("friends_open")?;
            super::discord::wish(match said {
                Said::Mic => Wish::Mic,
                Said::Ear => Wish::Ear,
                _ => Wish::Leave,
            });
        }
        Said::Covered => crate::diag::note(&format!("the overlay was called over {id}, which has the screen for itself: nothing was shown")),
        Said::Away => super::chatwin::home(app, id),
        Said::Home => crate::sysmod::show_main(app),
        Said::Pictures => {
            may("media_game")?;
            crate::sysmod::show_main(app);
            app.emit(EVENT_PICTURES, id).map_err(|e| e.to_string())?;
        }
        Said::Open { who } => {
            may("friends_open")?;
            window(app, Window::of(who).ok_or("no such window")?, id)?;
        }
        Said::Write { who } => {
            let p = person(app, who)?;
            let a = p.accounts.iter().find(|a| a.can_chat).ok_or("no chat")?;
            crate::family::may("friends_open", &serde_json::json!({ "platform": a.platform, "id": a.id, "action": "chat" }))?;
            let source = Source::parse(&a.platform).ok_or("unknown platform")?;
            let link = fr::link_for(&a.platform, &a.id, &a.name, "chat").ok_or("no such link")?;
            super::chatwin::open(app, id, Whose::Store(source), link, pastes(who))?;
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
    /// The button in the middle can be told here; macOS keeps it.
    middle: bool,
    /// `None`: frames are not read here, so there is nothing to count.
    counter: Option<bool>,
    corner: Corner,
    /// `None`: there is no Steam here that Hex may close.
    rest: Option<bool>,
}

fn view(app: &AppHandle) -> View {
    let p = book().lock().clone();
    View {
        offered: is_usable(),
        on: p.on,
        call: p.call,
        middle: crate::platform::get().pads().tells_middle(),
        counter: crate::frames::is_reading(app).then_some(p.counter),
        corner: p.corner,
        rest: super::rest::is_offered(app).then_some(p.rest),
    }
}

pub fn rests() -> bool {
    is_usable() && book().lock().rest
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
    rest: Option<bool>,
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
        p.rest = change.rest.unwrap_or(p.rest);
    })?;
    crate::frames::again(&app);
    Ok(view(&app))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameView {
    /// False: no row for this game.
    offered: bool,
    /// Every copy on this PC has a protection against cheating, or Hex cannot rule it out: the row says so instead of offering a choice that never holds.
    guarded: bool,
    /// `None`: as for all games.
    choice: Option<bool>,
    /// What holds for all games.
    all: bool,
}

fn copies(state: &AppState, id: &str) -> Result<Vec<hex_core::Game>, String> {
    Ok(state.store.lock().map_err(|e| e.to_string())?.copies(id))
}

fn game_view(state: &AppState, id: &str) -> Result<GameView, String> {
    if !is_usable() {
        return Ok(GameView { offered: false, guarded: false, choice: None, all: false });
    }
    let root = hex_store::steamart::steam_root_from(&state.sources);
    let guarded = are_guarded(&copies(state, id)?, &|g| may_have_vac(root.as_deref(), g));
    let p = book().lock();
    // where it is off anyway there is nothing to explain
    Ok(GameView { offered: !guarded || p.for_game(id), guarded, choice: p.games.get(id).copied(), all: p.on })
}

/// A copy that is only owned has no files to look at, and says nothing about the one that is played. One that is here without a known
/// folder may be protected.
fn are_guarded(copies: &[hex_core::Game], vac: &dyn Fn(&hex_core::Game) -> bool) -> bool {
    let here = |g: &&hex_core::Game| g.source == Source::Riot || g.installed || g.install_dir.is_some();
    let guarded = |g: &hex_core::Game| g.source == Source::Riot || g.install_dir.as_deref().is_none_or(may_be_guarded) || vac(g);
    copies.iter().any(|g| here(&g)) && copies.iter().filter(here).all(guarded)
}

/// Steam says of a game that Valve's own protection guards it, or does not know the game: then it may.
pub fn may_have_vac(root: Option<&Path>, g: &hex_core::Game) -> bool {
    static SEEN: Mutex<Option<HashMap<String, bool>>> = Mutex::new(None);
    let Some(app) = g.id.strip_prefix("steam:").filter(|_| g.source == Source::Steam) else { return false };
    // a number too long for an app is a game somebody has added to Steam by hand
    let Ok(app) = app.parse::<u32>() else { return false };
    let lock = || SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = lock().as_ref().and_then(|m| m.get(&g.id).copied()) {
        return known;
    }
    let Some(vac) = root.and_then(|r| hex_platform::steam::has_vac(r, app)) else { return true };
    lock().get_or_insert_default().insert(g.id.clone(), vac);
    vac
}

/// The same look as before a game is watched (`crate::frames`), kept for a while: the menu asks at every visit of a page.
fn may_be_guarded(dir: &Path) -> bool {
    const KEPT: Duration = Duration::from_secs(10 * 60);
    static SEEN: Mutex<Option<HashMap<PathBuf, (Instant, bool)>>> = Mutex::new(None);
    let lock = || SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    let known = lock().as_ref().and_then(|m| m.get(dir).copied());
    if let Some((_, g)) = known.filter(|(t, _)| t.elapsed() < KEPT) {
        return g;
    }
    let g = hex_store::mods::is_guarded(dir, &|| false) != Some(false);
    lock().get_or_insert_default().insert(dir.into(), (Instant::now(), g));
    g
}

#[tauri::command(async)]
pub fn ingame_game(state: State<'_, AppState>, id: String) -> Result<GameView, String> {
    game_view(&state, &id)
}

#[tauri::command(async)]
pub fn ingame_game_set(app: AppHandle, state: State<'_, AppState>, id: String, choice: Option<bool>) -> Result<GameView, String> {
    let ids: Vec<String> = copies(&state, &id)?.into_iter().map(|g| g.id).collect();
    if !is_usable() || ids.is_empty() {
        return Err("not here".into());
    }
    book().change(|p| p.choose(&ids, choice))?;
    crate::frames::again(&app);
    game_view(&state, &id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_accounts::friends::{FriendGame, Person, Presence};

    #[test]
    fn on_from_the_start_and_a_game_may_differ() {
        let dir = std::env::temp_dir().join(format!("hex-ingame-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let b = Book::open(dir.join("ingame.json"));
        assert_eq!(*b.lock(), Prefs::default());
        assert!(b.lock().for_game("steam:1") && !b.lock().counter && !b.lock().rest, "and nothing else is");
        b.change(|p| p.on = false).unwrap();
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
            last_seen: None,
        };
        let people = vec![
            person("off", Presence::Offline, None),
            person("same id", Presence::Online, Some(("Другое имя", Some(7)))),
            person("same name", Presence::Unknown, Some(("The Game™", None))),
            person("other", Presence::Online, Some(("Else", Some(8)))),
            person("up", Presence::Online, None),
            // what the list of friends makes of a status that is older than twenty minutes
            person("long ago", Presence::Unknown, None),
        ];
        let v = crate::friends::View { enabled: true, social: false, muted: vec![], people, platforms: vec![], in_game: 0, online: 0, updated_at: 1000 };
        let all = mates(&v, "The Game", "steam:7");
        assert!(all.iter().all(|m| m.can.is_empty() && m.who == who(&m.name) && m.who != 0), "no account that can be written to");
        let got: Vec<(String, bool)> = all.into_iter().map(|m| (m.name, m.same)).collect();
        assert_eq!(got, [("same id".into(), true), ("same name".into(), true), ("other".into(), false), ("up".into(), false)]);
        assert!(mates(&crate::friends::View { enabled: false, ..v }, "The Game", "steam:7").is_empty());
    }

    #[test]
    fn what_can_be_done_with_a_friend() {
        let person = |chat, join: bool, appid| Person {
            key: "steam:1".into(),
            name: "Anna".into(),
            avatar: None,
            state: Presence::Online,
            game: Some(FriendGame { title: "The Game".into(), appid: Some(appid) }),
            game_platform: None,
            accounts: vec![fr::PersonAccount {
                platform: "steam".into(),
                id: "1".into(),
                name: "Anna".into(),
                can_chat: chat,
                can_profile: true,
                can_client: false,
            }],
            join: join.then(|| "steam:1".into()),
            last_seen: None,
        };
        let can = |social, id, p| {
            let v = crate::friends::View { enabled: true, social, muted: vec![], people: vec![p], platforms: vec![], in_game: 0, online: 0, updated_at: 1000 };
            mates(&v, "The Game", id).remove(0).can
        };
        use Can::{Invite, Join, Write};
        assert_eq!(can(true, "steam:7", person(true, true, 7)), [Join, Invite, Write]);
        assert_eq!(can(true, "steam:7", person(true, false, 7)), [Invite, Write]);
        assert_eq!(can(false, "steam:7", person(true, true, 7)), [Write], "invitations are off");
        assert_eq!(can(true, "epic:x", person(true, true, 7)), [Invite, Write], "Steam cannot hand it to a copy of another store");
        assert_eq!(can(true, "steam:7", person(true, true, 8)), [Invite, Write], "it would start another game over this one");
        assert_eq!(can(true, "epic:x", person(false, false, 7)), [], "no way to write");
    }

    #[test]
    fn the_words_of_an_invitation() {
        let ru = |k: T, v: &[(&str, &str)]| hex_core::lang::fill(crate::texts::t(hex_core::lang::Lang::Ru, k), v);
        assert_eq!(
            invitation("Игра", Source::Steam, Some("7"), Some("steam://joinlobby/7/1/2"), &ru),
            "Приглашаю поиграть в Игра в Steam. Присоединиться ко мне: steam://joinlobby/7/1/2"
        );
        assert_eq!(invitation("Игра", Source::Steam, Some("7"), None, &ru), "Приглашаю поиграть в Игра в Steam. https://store.steampowered.com/app/7");
        assert_eq!(invitation("Игра", Source::Gog, None, None, &ru), "Приглашаю поиграть в Игра. У меня игра в GOG.");
    }

    #[test]
    fn a_protected_folder_is_seen_and_remembered() {
        let dir = std::env::temp_dir().join(format!("hex-ingame-guard-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("EasyAntiCheat")).unwrap();
        std::fs::write(dir.join("EasyAntiCheat/EasyAntiCheat_EOS_Setup.exe"), "x").unwrap();
        std::fs::create_dir_all(dir.join("other")).unwrap();
        assert!(may_be_guarded(&dir) && !may_be_guarded(&dir.join("other")));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(!may_be_guarded(&dir.join("other")), "not looked through again at every visit");
        assert!(may_be_guarded(&dir.join("gone")), "what cannot be looked through counts as protected");
        let copy = |source, at: Option<&Path>| {
            let mut s = hex_core::ScannedGame::new(source, "1", "G", at.is_some());
            s.install_dir = at.map(Into::into);
            hex_core::Game::merge(s, &hex_core::UserState::default())
        };
        let (here, owned, free) = (copy(Source::Steam, Some(&dir)), copy(Source::Epic, None), copy(Source::Gog, Some(&dir.join("other"))));
        let none = |_: &hex_core::Game| false;
        let are_guarded = |c: &[hex_core::Game]| super::are_guarded(c, &none);
        assert!(are_guarded(&[here.clone(), owned.clone()]), "the copy that is only owned is not the one that is played");
        assert!(!are_guarded(&[here, free]) && !are_guarded(&[owned]) && !are_guarded(&[]));
        assert!(are_guarded(&[copy(Source::Riot, None)]));
        let mut nowhere = copy(Source::Custom, None);
        nowhere.installed = true;
        assert!(are_guarded(&[nowhere]), "it is here, and nobody knows where");
        let steam = copy(Source::Steam, Some(&dir.join("other")));
        assert!(super::are_guarded(std::slice::from_ref(&steam), &|g| g.source == Source::Steam), "Valve's leaves no file");
        assert!(may_have_vac(None, &steam) && !may_have_vac(None, &copy(Source::Gog, None)), "a game Steam's list does not know may have it");
    }

    #[test]
    fn an_invitation_goes_into_the_chat_of_its_friend_once() {
        *copied() = Some((7, Instant::now()));
        assert!(pastes(7) && !pastes(7));
        *copied() = Some((7, Instant::now()));
        assert!(!pastes(8), "another friend");
        assert!(!pastes(7), "and what was asked for before is forgotten with that");
    }

    #[test]
    fn the_size_of_text_is_the_page_s() {
        assert_eq!(
            [("standard", 130), ("large", 100), ("largest", 100), ("auto", 100), ("auto", 110), ("auto", 150)].map(|(c, s)| text_size(c, s)),
            [1.0, 1.12, 1.25, 1.0, 1.12, 1.25]
        );
    }
}
