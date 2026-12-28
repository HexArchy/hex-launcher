//! The voice call of Discord as a card over the game. The conversation is in `hex_discord`; this file keeps the application it goes through
//! (its number in `<data>/discord.json`, its key in the secret store of the system) and one connection beside a game that Hex can lie over.
//!
//! Off until the person says yes in Discord. They are asked at a press in Settings, and once when they open Discord beside a game: then its
//! window is there in any case, whatever the answer. Nothing here asks Discord anything while no game runs, and the connection sleeps until Discord speaks.

use crate::texts::{say, T};
use hex_discord::auth::{self, Key};
use hex_discord::talk::{Call, Over, Wish};
use hex_discord::{Hears, Order};
use hex_play::wire::{Can, Card, Kind, Line};
use hex_store::persist;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use tauri::AppHandle;
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

const SECRET: &str = "discord.v1";
const APPLICATIONS: &str = "https://discord.com/developers/applications";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Prefs {
    /// The number of the application, Hex's or the person's. Empty: not connected.
    app: String,
    /// Unix time before which Hex does not ask by itself again.
    again: i64,
}

/// They said no, or have disconnected: from now on only a press in Settings asks.
const NEVER: i64 = i64::MAX;
/// Discord did not let this account in. It may do so one day.
const LATER: i64 = 30 * 86_400;

struct Wire {
    tx: UnboundedSender<Order>,
    call: Call,
}

/// The connection beside a game.
static LINE: Mutex<Option<Wire>> = Mutex::new(None);
/// Somebody is at Discord's question right now.
static ASKING: Mutex<Option<UnboundedSender<Order>>> = Mutex::new(None);
/// Discord does not take the key any more: it is not asked again and again, the page says so.
static STALE: AtomicBool = AtomicBool::new(false);

fn line() -> MutexGuard<'static, Option<Wire>> {
    LINE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn file() -> PathBuf {
    crate::sysmod::base_root().join("discord.json")
}

fn prefs() -> Prefs {
    let mut p = persist::read_json_lenient::<Prefs>(&file()).ok().and_then(|(v, _)| v).unwrap_or_default();
    if !hex_discord::is_id(&p.app) {
        p.app.clear();
    }
    p
}

fn key() -> Option<Key> {
    let b = crate::platform::get().secrets().get(SECRET).ok()??;
    serde_json::from_slice(&b).ok()
}

fn keep(k: &Key) -> bool {
    serde_json::to_vec(k).is_ok_and(|b| crate::platform::get().secrets().set(SECRET, &b).is_ok())
}

// ---- beside a game

struct Beside {
    app: AppHandle,
}

impl Hears for Beside {
    fn call(&mut self, c: &Call) {
        if let Some(l) = line().as_mut() {
            l.call = c.clone();
        }
        crate::frames::call_changed(&self.app);
    }
    fn key(&mut self, k: &Key) {
        if !keep(k) {
            crate::diag::step("the new key for Discord could not be kept");
        }
    }
}

/// A game runs that Hex can lie over, or it is about to: Discord may have started meanwhile.
pub fn begin(app: &AppHandle) {
    if crate::family::is_child() || STALE.load(Ordering::Relaxed) {
        return;
    }
    let mut l = line();
    if let Some(l) = l.as_ref() {
        let _ = l.tx.send(Order::Stay);
        return;
    }
    let client = prefs().app;
    if client.is_empty() || !hex_discord::is_there() {
        return;
    }
    let Some(key) = key() else { return };
    let (tx, rx) = unbounded_channel();
    *l = Some(Wire { tx, call: Call::default() });
    drop(l);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let r = hex_discord::run(&client, Some(key), false, rx, Beside { app: app.clone() }).await;
        *line() = None;
        if let Err(e) = r {
            crate::diag::note(&format!("Discord: {e:?}"));
            STALE.store(e == Over::SignIn, Ordering::Relaxed);
        }
        crate::frames::call_changed(&app);
    });
}

/// The game is over. Discord would switch a microphone on again that was switched off through Hex: then the connection stays until the
/// person has switched it on, or closes Hex.
pub fn rest() {
    tell(Order::Rest);
}

/// Somebody looks at the overlay, or nobody any more.
pub fn watch(on: bool) {
    tell(Order::Watch(on));
}

pub fn wish(w: Wish) {
    tell(Order::Wish(w));
}

fn tell(o: Order) {
    if let Some(l) = line().as_ref() {
        let _ = l.tx.send(o);
    }
}

/// The card of the call. None: there is none, or it is nobody's to see here.
pub fn card(app: &AppHandle) -> Option<Card> {
    if crate::family::is_child() || crate::family::is_locked() {
        return None;
    }
    let l = line();
    draw(&l.as_ref()?.call, &|k, v| say(app, k, v))
}

fn draw(c: &Call, say: &dyn Fn(T, &[(&str, &str)]) -> String) -> Option<Card> {
    if !c.is_on() {
        return None;
    }
    let is = |off: bool| say(if off { T::in_call_off } else { T::in_call_on }, &[]);
    let switch = |who, name, note, can| Line { name: say(name, &[]), note, who, can: vec![can] };
    let mut lines = vec![
        switch(11, T::in_call_mic, is(c.mute || c.deaf), Can::Mic),
        switch(12, T::in_call_ear, is(c.deaf), Can::Ear),
        switch(13, T::in_call_leave, String::new(), Can::Leave),
        switch(super::cards::Window::Discord as u64, T::in_call_window, String::new(), Can::Open),
    ];
    let does = |p: &hex_discord::talk::Person| match (p.speaks, p.mute) {
        (true, _) => say(T::in_call_talks, &[]),
        (_, true) => say(T::in_call_muted, &[]),
        _ => String::new(),
    };
    lines.extend(c.people.iter().map(|p| Line { name: super::cards::short(&p.name), note: does(p), ..Line::default() }));
    let speaks = c.people.iter().find(|p| p.speaks);
    let note = match speaks {
        // what a person must not be wrong about
        _ if c.mute || c.deaf => say(T::in_call_muted, &[]),
        Some(p) => say(T::in_call_speaks, &[("name", &super::cards::short(&p.name))]),
        None => say(T::in_call_people, &[("n", &(c.people.len() + 1).to_string())]),
    };
    Some(Card { kind: Kind::Call, title: "Discord".into(), head: super::cards::short(&c.room), note, ran: false, lines })
}

// ---- the page in Settings

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    linked: bool,
    /// The key does not count any more: connect once more.
    stale: bool,
    /// The number of the person's own application, for connecting once more. Empty with Hex's.
    app: String,
    /// Hex has an application of its own: one press connects.
    shared: bool,
}

fn view() -> View {
    let p = prefs();
    let linked = !p.app.is_empty();
    let app = if p.app == hex_discord::OURS { String::new() } else { p.app };
    View { linked, stale: STALE.load(Ordering::Relaxed), app, shared: hex_discord::is_id(hex_discord::OURS) }
}

/// The application to go through: the one that was entered, else Hex's.
fn chosen(entered: &str, ours: &str) -> Option<String> {
    let entered = entered.trim();
    let id = if entered.is_empty() { ours } else { entered };
    hex_discord::is_id(id).then(|| id.to_string())
}

#[tauri::command(async)]
pub fn discord_view() -> View {
    view()
}

/// The page where the person makes their application. One fixed address of Discord.
#[tauri::command(async)]
pub fn discord_page() -> Result<(), String> {
    crate::platform::get().launcher().open_uri(APPLICATIONS).map_err(|e| e.to_string())
}

struct Asks {
    tx: UnboundedSender<Order>,
    client: String,
}

impl Hears for Asks {
    fn call(&mut self, _: &Call) {}
    fn key(&mut self, k: &Key) {
        let kept = keep(k) && persist::write_json_atomic(&file(), &Prefs { app: self.client.clone(), again: 0 }).is_ok();
        if !kept {
            crate::platform::get().secrets().delete(SECRET).ok();
        }
        // it is taken for the first time, then this connection is over
        let _ = self.tx.send(Order::Rest);
    }
}

/// Discord asks the person in its own window. `app` is empty for Hex's own application. Err: `closed` (Discord does not run), `number`, `busy`, `declined`, `application`, `network`,
/// `failed`.
#[tauri::command]
pub async fn discord_link(app: String) -> Result<View, String> {
    let client = chosen(&app, hex_discord::OURS).ok_or("number")?;
    link(client).await
}

async fn link(client: String) -> Result<View, String> {
    if crate::devenv::is_set("HEX_DRY_RUN") {
        return Err("dry-run".into());
    }
    if !hex_discord::is_there() {
        return Err("closed".into());
    }
    let (tx, rx) = unbounded_channel();
    {
        let mut a = ASKING.lock().unwrap_or_else(PoisonError::into_inner);
        if a.is_some() {
            return Err("busy".into());
        }
        *a = Some(tx.clone());
    }
    let r = hex_discord::run(&client, None, true, rx, Asks { tx, client: client.clone() }).await;
    *ASKING.lock().unwrap_or_else(PoisonError::into_inner) = None;
    match r {
        Ok(()) if prefs().app == client => {
            STALE.store(false, Ordering::Relaxed);
            tell(Order::End); // a connection with the old key
            Ok(view())
        }
        Ok(()) => Err("failed".into()),
        Err(e) => Err(match e {
            Over::Declined => "declined",
            Over::Network => "network",
            Over::Application | Over::SignIn => "application",
        }
        .into()),
    }
}

/// Which application to ask through when Discord is opened beside a game, if at all.
fn asks_for(p: &Prefs, stale: bool, ours: &str, now: i64) -> Option<String> {
    if now < p.again || !(p.app.is_empty() || stale) {
        return None;
    }
    chosen(&p.app, ours)
}

/// When Hex may ask by itself again after this answer. None: it says nothing about the person.
fn again_after(e: &str, now: i64) -> Option<i64> {
    match e {
        "declined" => Some(NEVER),
        "application" => Some(now + LATER),
        _ => None,
    }
}

/// Discord is being opened beside a game: its question about the call comes there too, once. Whatever comes of it, nothing is said: the
/// window they wanted is there.
pub fn offer(app: &AppHandle) {
    if crate::family::is_child() || crate::family::is_locked() {
        return;
    }
    let Some(client) = asks_for(&prefs(), STALE.load(Ordering::Relaxed), hex_discord::OURS, hex_store::now_unix()) else { return };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // first the window, then the question in it
        tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
        match link(client).await {
            Ok(_) => begin(&app),
            Err(e) => {
                crate::diag::note(&format!("Discord was asked beside the game: {e}"));
                if let Some(again) = again_after(&e, hex_store::now_unix()) {
                    let _ = persist::write_json_atomic(&file(), &Prefs { again, ..prefs() });
                }
            }
        }
    });
}

/// The person does not want to wait for Discord's question any more.
#[tauri::command(async)]
pub fn discord_cancel() {
    if let Some(tx) = ASKING.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
        let _ = tx.send(Order::End);
    }
}

/// Forgets the key, and tells Discord that it does not count any more.
#[tauri::command(async)]
pub fn discord_unlink() -> Result<View, String> {
    tell(Order::End);
    let (p, k) = (prefs(), key());
    crate::platform::get().secrets().delete(SECRET).map_err(|e| e.to_string())?;
    persist::write_json_atomic(&file(), &Prefs { again: NEVER, ..Prefs::default() }).map_err(|e| e.to_string())?;
    STALE.store(false, Ordering::Relaxed);
    if let (Some(k), false) = (k, p.app.is_empty()) {
        std::thread::spawn(move || auth::revoke(&p.app, &k));
    }
    Ok(view())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::t;
    use hex_core::lang::{fill, Lang};
    use hex_discord::talk::Person;

    fn ru(key: T, v: &[(&str, &str)]) -> String {
        fill(t(Lang::Ru, key), v)
    }

    #[test]
    fn hex_has_an_application_and_a_person_may_have_another() {
        let (ours, own) = ("123456789012345678", "876543210987654321");
        assert_eq!(chosen("", ours).as_deref(), Some(ours));
        assert_eq!(chosen(&format!(" {own} "), ours).as_deref(), Some(own));
        assert_eq!((chosen("", ""), chosen("12", ours)), (None, None), "a wrong number is said, not replaced");
        assert!(hex_discord::is_id(hex_discord::OURS));
    }

    #[test]
    fn it_asks_by_itself_once_and_never_against_a_no() {
        let (ours, own, now) = ("123456789012345678", "876543210987654321", 1_000_000);
        let p = |app: &str, again| Prefs { app: app.into(), again };
        assert_eq!(asks_for(&p("", 0), false, ours, now).as_deref(), Some(ours), "the first time");
        assert_eq!(asks_for(&p(ours, 0), false, ours, now), None, "it is connected");
        assert_eq!(asks_for(&p(own, 0), true, ours, now).as_deref(), Some(own), "the key is over: the same application again");
        let no = again_after("declined", now).unwrap();
        assert_eq!(asks_for(&p("", no), false, ours, now + 100 * LATER), None);
        let shut = again_after("application", now).unwrap();
        assert_eq!((asks_for(&p("", shut), false, ours, shut - 1), asks_for(&p("", shut), false, ours, shut).is_some()), (None, true));
        assert_eq!((again_after("network", now), again_after("closed", now)), (None, None), "a cable is no answer");
    }

    #[test]
    fn the_card_of_a_call() {
        assert_eq!(draw(&Call::default(), &ru), None, "in no call there is no card");
        let person = |id: &str, speaks, mute| Person { id: id.into(), name: format!("N{id}"), speaks, mute, deaf: false };
        let mut c =
            Call {
                room: "Команда".into(), people: vec![person("1", false, false), person("2", true, false), person("3", false, true)], ..Call::default()
            };
        let d = draw(&c, &ru).unwrap();
        assert_eq!((d.head.as_str(), d.note.as_str()), ("Команда", "Говорит N2"));
        assert_eq!(
            d.lines.iter().map(|l| l.can.clone()).collect::<Vec<_>>(),
            [vec![Can::Mic], vec![Can::Ear], vec![Can::Leave], vec![Can::Open], vec![], vec![], vec![]]
        );
        assert_eq!((d.lines[0].note.as_str(), d.lines[5].note.as_str(), d.lines[6].note.as_str()), ("Включён", "Говорит", "Микрофон выключен"));
        c.people[1].speaks = false;
        assert_eq!(draw(&c, &ru).unwrap().note, "В разговоре: 4");
        c.deaf = true;
        let d = draw(&c, &ru).unwrap();
        assert_eq!(
            (d.note.as_str(), d.lines[0].note.as_str(), d.lines[1].note.as_str()),
            ("Микрофон выключен", "Выключен", "Выключен"),
            "who hears nothing says nothing"
        );
    }
}
