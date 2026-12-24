//! "Ask a parent": one question of a child, answered with the PIN at this computer or on a parent's phone (docs/phone.md, "A child's
//! question"). One at a time, for five minutes, answered once; the answer names the question by a random number.

use super::{gate, get, lock, profiles, show, state_of, wall, CmdResult, Family, Inner, Now, StateView, EVENT_CHANGED};
use crate::state::AppState;
use hex_phone::{Question, Reply};
use serde_json::json;
use std::collections::BTreeSet;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

/// The question is over. Payload: `{ a: "15" | "30" | "game" | "no" | null }`, null when nobody answered.
const EVENT_ANSWER: &str = "family-answer";
const LIFE: Duration = Duration::from_secs(5 * 60);
/// After a "no" the phone is left alone for so long; the PIN works at once.
const QUIET: Duration = Duration::from_secs(10 * 60);

/// The rest of [`QUIET`] after a restart. A "no" that a wrong clock dated far off holds no longer than another.
pub(super) fn still_quiet(at: i64, now: Now, clock: Instant) -> Option<Instant> {
    let (gone, whole) = (now.utc.saturating_sub(at), QUIET.as_secs() as i64);
    let left = whole.checked_sub(gone.max(0)).filter(|l| *l > 0 && gone > -whole)?;
    Some(clock + Duration::from_secs(left as u64))
}

/// A game with all its copies.
pub struct Wish {
    pub title: String,
    pub copies: BTreeSet<String>,
}

pub struct Asked {
    n: String,
    who: String,
    game: Option<Wish>,
    until: Instant,
}

impl Family {
    /// A new question; an older one is dead.
    pub(super) fn ask(&self, game: Option<Wish>, clock: Instant) -> CmdResult<()> {
        let n = hex_phone::crypto::random::<16>().map(|b| hex_phone::crypto::hex(&b)).ok_or("no random numbers")?;
        let who = profiles::load(&self.base).list.into_iter().find(|p| p.id == self.me).map(|p| p.name).unwrap_or_default();
        let mut i = lock(&self.inner);
        i.asked = None;
        if i.locked || !i.is_child(&self.me) {
            return Err(gate::NO_CHILD.into());
        }
        if i.quiet_until.is_some_and(|t| clock < t) {
            return Err("family:quiet".into());
        }
        i.asked = Some(Asked { n, who, game, until: clock + LIFE });
        Ok(())
    }

    /// What a parent's phone is asked now.
    pub(super) fn question(&self, clock: Instant) -> Option<Question> {
        let i = lock(&self.inner);
        let q = i.asked.as_ref().filter(|q| clock < q.until)?;
        let used = i.time.children.get(&self.me).map_or(0, |l| l.used / 60);
        Some(Question { n: q.n.clone(), who: q.who.clone(), game: q.game.as_ref().map(|g| g.title.clone()), used })
    }

    /// The answer of a phone that may give one: once, in time, to this question, and only what was asked for.
    pub(super) fn reply(&self, n: &str, a: Reply, now: Now, clock: Instant) -> CmdResult<()> {
        let mut i = lock(&self.inner);
        let fits = |q: &Asked| match a {
            Reply::Quarter | Reply::Half => q.game.is_none(),
            Reply::Game => q.game.is_some(),
            Reply::No => true,
        };
        if i.locked || !i.is_child(&self.me) || !i.asked.as_ref().is_some_and(|q| q.n == n && clock < q.until && fits(q)) {
            return Err("family:gone".into());
        }
        let game = i.asked.take().and_then(|q| q.game);
        match (a, game) {
            (Reply::No, _) => {
                i.quiet_until = Some(clock + QUIET);
                i.time.refused.insert(self.me.clone(), now.utc);
                self.save_time(&mut i, clock);
            }
            (Reply::Game, Some(g)) => self.allow(&mut i, &g.copies)?,
            (Reply::Quarter | Reply::Half, _) => {
                let rules = i.rules(&self.me);
                let l = i.time.children.entry(self.me.clone()).or_default();
                l.sync(now, 0);
                // the parent does not see this computer's clock, so nothing here trusts it
                l.grant(if a == Reply::Half { 30 } else { 15 }, rules.limits(l));
                self.save_time(&mut i, clock);
            }
            (Reply::Game, None) => {}
        }
        Ok(())
    }

    /// One more game for the child of this window.
    fn allow(&self, i: &mut Inner, copies: &BTreeSet<String>) -> CmdResult<()> {
        let old = i.rules(&self.me);
        let mut new = old.clone();
        new.games.extend(copies.iter().cloned());
        i.file.children.insert(self.me.clone(), new.checked()?);
        let r = self.save(i);
        if r.is_err() {
            i.file.children.insert(self.me.clone(), old);
        }
        self.publish(i);
        r
    }

    pub(super) fn allow_here(&self, copies: &BTreeSet<String>, pin: Option<&str>, clock: Instant) -> CmdResult<()> {
        self.parents_pin(pin, clock)?;
        let mut i = lock(&self.inner);
        if i.locked || !i.is_child(&self.me) {
            return Err(gate::NO_CHILD.into());
        }
        i.asked = None;
        self.allow(&mut i, copies)
    }

    pub(super) fn ask_end(&self) {
        lock(&self.inner).asked = None;
    }
}

/// What the phone is shown now, for the server in `phoneask.rs`.
pub fn question() -> Option<Question> {
    get().ok()?.question(Instant::now())
}

pub fn reply(app: &AppHandle, n: &str, a: Reply) -> bool {
    let Ok(f) = get() else { return false };
    if let Err(e) = f.reply(n, a, wall(), Instant::now()) {
        crate::diag::step(&format!("a parent's answer was not taken: {e}"));
        return false;
    }
    if a == Reply::Game {
        show(app);
    }
    let _ = app.emit(EVENT_CHANGED, ());
    let _ = app.emit(EVENT_ANSWER, json!({ "a": a }));
    true
}

/// Nobody answered in time. False: the question had ended another way.
pub fn expired(app: &AppHandle) -> bool {
    let over = get().is_ok_and(|f| {
        let mut i = lock(&f.inner);
        i.asked.take_if(|q| Instant::now() >= q.until).is_some()
    });
    if over {
        let _ = app.emit(EVENT_ANSWER, json!({ "a": null }));
    }
    over
}

fn wish(state: &AppState, id: &str) -> CmdResult<Wish> {
    let copies = state.store.lock().map_err(|e| e.to_string())?.whole_game(id);
    let title = copies.iter().find(|g| g.id == id).map(|g| g.title.clone()).ok_or("no such game")?;
    Ok(Wish { title, copies: copies.into_iter().map(|g| g.id).collect() })
}

/// Asks for more time, or for a game that is not allowed. True: the question waits on a parent's phone. False: no phone may answer now,
/// so a parent gives the PIN here.
#[tauri::command(async)]
pub fn family_ask(app: AppHandle, state: State<'_, AppState>, game: Option<String>, lang: String) -> CmdResult<bool> {
    let f = get()?;
    let game = game.map(|id| wish(&state, &id)).transpose()?;
    if f.ask(game, Instant::now()).is_err() {
        return Ok(false);
    }
    let roots = f.adults().iter().map(|id| profiles::root_of(&f.base, id)).collect();
    let open = crate::phoneask::open(&app, roots, &lang);
    if !open {
        f.ask_end();
    }
    Ok(open)
}

#[tauri::command(async)]
pub fn family_ask_end() -> CmdResult<()> {
    get()?.ask_end();
    crate::phoneask::poke();
    Ok(())
}

/// A parent at this computer allows the game the child asked for.
#[tauri::command(async)]
pub fn family_allow(app: AppHandle, state: State<'_, AppState>, game: String, pin: Option<String>) -> CmdResult<StateView> {
    let g = wish(&state, &game)?;
    get()?.allow_here(&g.copies, pin.as_deref(), Instant::now())?;
    show(&app);
    let _ = app.emit(EVENT_CHANGED, ());
    state_of(&app)
}
