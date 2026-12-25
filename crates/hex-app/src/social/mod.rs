//! Writing to a friend, inviting them to a game and joining them. Contract: docs/ARCHITECTURE.md ("Friends"), the facts per
//! platform: docs/ACCOUNTS-RESEARCH.md, section 11.
//!
//! No platform lets a third-party launcher send a message or an invitation. Hex works out which copy fits, prepares the text and opens
//! the platform's own chat; the user pastes and sends. Texts are made in the page and never come here. Off until switched on.

pub mod together;

use crate::friends::Friends;
use crate::state::AppState;
use hex_accounts::friends::{self as fr, Friend};
use hex_accounts::UreqHttp;
use hex_core::{Game, LaunchCmd, Source};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use together::{judge, rank, Kind, Net, Verdict};

type CmdResult<T> = Result<T, String>;

pub const EVENT: &str = "social-joinable";
/// What Steam shows of a friend's games is kept in memory only, this long.
const GAMES_FOR: Duration = Duration::from_secs(30 * 60);
/// Platforms where people meet online; the rest (itch.io, own games...) have no friends of their own.
const ONLINE: [Source; 9] =
    [Source::Steam, Source::Epic, Source::Ea, Source::Gog, Source::Ubisoft, Source::BattleNet, Source::Xbox, Source::Rockstar, Source::Riot];

type Asked = (Instant, Option<HashSet<u32>>);

/// In memory only: none of this is written down.
#[derive(Default)]
pub struct Memory {
    /// Steam id -> games Steam shows of the friend (`None`: kept private).
    games: Mutex<HashMap<String, Asked>>,
    /// (friend, lobby) pairs already announced.
    told: Mutex<HashSet<(String, u64)>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Memory {
    pub fn clear(&self) {
        lock(&self.games).clear();
        lock(&self.told).clear();
    }

    fn known_games(&self, steamid: &str) -> Option<Option<HashSet<u32>>> {
        lock(&self.games).get(steamid).filter(|(at, _)| at.elapsed() < GAMES_FOR).map(|(_, g)| g.clone())
    }

    /// The one friend to announce after a refresh. Everybody else who can be joined counts as seen: the panel shows them.
    fn next(&self, list: &[Friend], muted: &[String], owned: impl Fn(u32) -> bool) -> Option<Friend> {
        let mut told = lock(&self.told);
        let mut first = None;
        for f in list.iter().filter(|f| f.join_link().is_some() && !muted.contains(&f.key())) {
            let (Some(lobby), Some(appid)) = (f.lobby, f.game.as_ref().and_then(|g| g.appid)) else { continue };
            if owned(appid) && told.insert((f.key(), lobby)) && first.is_none() {
                first = Some(f.clone());
            }
        }
        first
    }
}

/// "Anna plays Deep Rock Galactic, you can join". The lobby stays here: "Join" asks Steam again.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Joinable {
    pub key: String,
    pub name: String,
    pub title: String,
    pub platform: String,
    pub game_id: String,
}

fn steam_copy(app: &AppHandle, appid: u32) -> Option<Game> {
    let st = app.state::<AppState>();
    let s = st.store.lock().ok()?;
    let id = format!("steam:{appid}");
    let tile = s.tile(&id)?;
    if tile.hidden {
        return None;
    }
    s.game(&id).filter(|g| g.owned || g.installed)
}

/// Called after each refresh of the friends list.
pub fn announce(app: &AppHandle) {
    let st = app.state::<AppState>();
    let f = &st.friends;
    let cfg = f.social();
    if !(f.enabled() && cfg.on && cfg.announce) || st.launch.any_active() || crate::background::is_background() {
        return;
    }
    let Some(hit) = f.memory.next(&f.joinable(), &cfg.muted, |a| steam_copy(app, a).is_some()) else { return };
    let Some(g) = hit.game.as_ref() else { return };
    let j = Joinable {
        key: hit.key(),
        name: hit.name.clone(),
        title: g.title.clone(),
        platform: hit.platform.clone(),
        game_id: format!("steam:{}", g.appid.unwrap_or(0)),
    };
    let _ = app.emit(EVENT, j);
}

fn need_on(f: &Friends) -> CmdResult<()> {
    if f.enabled() && f.social().on {
        Ok(())
    } else {
        Err("off".into())
    }
}

/// How Steam is asked: `(parameter, secret, the user's own Steam id)`.
fn steam_access(app: &AppHandle) -> Option<(&'static str, String, Option<String>)> {
    if let Some(c) = crate::accounts::steam_key_for_friends(app, true) {
        if let Some(t) = c.access_token.clone() {
            return Some(("access_token", t, c.user_id.clone()));
        }
    }
    crate::friends::steam_key_and_id(app).map(|(k, id)| ("key", k, Some(id)))
}

fn steam_one(app: &AppHandle, id: Option<&str>) -> CmdResult<Option<Friend>> {
    let (param, secret, own) = steam_access(app).ok_or("expired")?;
    let Some(id) = id.map(str::to_string).or(own) else { return Ok(None) };
    let http = UreqHttp::new(Source::Steam).map_err(|e| crate::friends::status_code(&e))?;
    fr::fetch_steam_one(&http, param, &secret, &id).map_err(|e| crate::friends::status_code(&e).to_string())
}

// ------------------------------------------------------------------ which games

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub id: String,
    pub title: String,
    /// The friend has it on Steam (only said when Steam shows it).
    pub both: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Games {
    /// shown | private | unknown (no Steam account, or Steam did not answer).
    pub theirs: &'static str,
    pub rows: Vec<Row>,
}

/// Games to invite to: those the friend has as well first, then by the last time they were played.
fn rows(tiles: &[Game], theirs: Option<&HashSet<u32>>) -> Vec<Row> {
    let mut v: Vec<(&Game, bool)> = tiles
        .iter()
        .filter(|g| !g.hidden && (g.owned || g.installed))
        .filter(|g| copies_of(g).iter().any(|(_, s)| ONLINE.contains(s)))
        .map(|g| {
            let both = theirs.is_some_and(|t| {
                copies_of(g).iter().any(|(id, _)| id.strip_prefix("steam:").and_then(|n| n.parse().ok()).is_some_and(|n: u32| t.contains(&n)))
            });
            (g, both)
        })
        .collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(b.0.last_played.cmp(&a.0.last_played)).then_with(|| a.0.title.to_lowercase().cmp(&b.0.title.to_lowercase())));
    v.into_iter().map(|(g, both)| Row { id: g.id.clone(), title: g.title.clone(), both }).collect()
}

fn copies_of(g: &Game) -> Vec<(String, Source)> {
    let mut v = vec![(g.id.clone(), g.source)];
    v.extend(g.copies.iter().filter(|c| c.id != g.id).map(|c| (c.id.clone(), c.source)));
    v
}

fn friend_games(app: &AppHandle, steamid: &str) -> Option<Option<HashSet<u32>>> {
    let st = app.state::<AppState>();
    let f = &st.friends;
    if let Some(k) = f.memory.known_games(steamid) {
        return Some(k);
    }
    let epoch = f.epoch();
    let (param, secret, _) = steam_access(app)?;
    let http = UreqHttp::new(Source::Steam).ok()?;
    let got = match fr::fetch_steam_games(&http, param, &secret, steamid) {
        Ok(g) => g.map(|l| l.into_iter().collect::<HashSet<u32>>()),
        Err(e) => {
            crate::diag::note(&format!("social steam games: {}", crate::friends::status_code(&e)));
            return None;
        }
    };
    if epoch == f.epoch() {
        lock(&f.memory.games).insert(steamid.to_string(), (Instant::now(), got.clone()));
    }
    Some(got)
}

#[tauri::command(async)]
pub fn social_games(app: AppHandle, key: String) -> CmdResult<Games> {
    let st = app.state::<AppState>();
    need_on(&st.friends)?;
    let accounts = st.friends.accounts_of(&key).ok_or("unknown person")?;
    let theirs = accounts.iter().find(|(p, _)| p == "steam").and_then(|(_, id)| friend_games(&app, id));
    let tiles = st.store.lock().map_err(|e| e.to_string())?.library().games;
    Ok(Games {
        theirs: match &theirs {
            None => "unknown",
            Some(None) => "private",
            Some(Some(_)) => "shown",
        },
        rows: rows(&tiles, theirs.flatten().as_ref()),
    })
}

// ------------------------------------------------------------------ can we play together

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub title: String,
    pub verdict: Verdict,
    /// The user's copy that fits best, and its platform.
    pub copy: String,
    pub mine: String,
    pub installed: bool,
    /// The friend's account it was checked against.
    pub friend: String,
    pub friend_id: String,
    /// The copy Hex would start for this game is another one: this one fits better.
    pub better: bool,
    /// The friend has it there: Some(false) only when Steam shows their games and it is not among them.
    pub has: Option<bool>,
    /// Page with the facts.
    pub url: Option<String>,
    /// Store page to send along.
    pub link: Option<String>,
}

struct Pick {
    copy: usize,
    account: usize,
    verdict: Verdict,
}

/// The best pair of (my copy, friend's account). Copies come best first, so ties keep the one Hex would start.
fn pick(copies: &[&str], accounts: &[(String, String)], net: Option<&Net>, has: impl Fn(usize, usize) -> Option<bool>) -> Option<Pick> {
    let mut best: Option<(i32, Pick)> = None;
    for (c, mine) in copies.iter().enumerate() {
        for (a, (theirs, _)) in accounts.iter().enumerate() {
            let verdict = judge(mine, theirs, net);
            let known = match has(c, a) {
                Some(true) => 3,
                Some(false) => -30,
                None => 0,
            };
            let r = rank(&verdict, mine == theirs) + known;
            if best.as_ref().is_none_or(|(b, _)| r > *b) {
                best = Some((r, Pick { copy: c, account: a, verdict }));
            }
        }
    }
    best.map(|(_, p)| p)
}

fn net_of(app: &AppHandle, ids: &[String], title: &str) -> Option<(Net, String)> {
    let steam = ids.iter().find(|i| i.starts_with("steam:")).or(ids.first())?;
    let page = match crate::details::resolve_appid(app, steam) {
        Some(a) => crate::extras::pcgw_net(app, a),
        None => crate::extras::pcgw_by_title(app, title),
    }?;
    Some((page.net?, page.url))
}

#[tauri::command(async)]
pub fn social_check(app: AppHandle, key: String, id: String) -> CmdResult<Check> {
    let st = app.state::<AppState>();
    need_on(&st.friends)?;
    let accounts = st.friends.accounts_of(&key).ok_or("unknown person")?;
    let (title, copies) = {
        let s = st.store.lock().map_err(|e| e.to_string())?;
        let tile = s.tile(&id).filter(|t| !t.hidden).ok_or("unknown game")?;
        let copies: Vec<Game> = s.copies(&id).into_iter().filter(|g| (g.owned || g.installed) && ONLINE.contains(&g.source)).collect();
        (s.game(&tile.id).map_or(tile.title, |g| g.title), copies)
    };
    if copies.is_empty() {
        return Err("no copy".into());
    }
    let ids: Vec<String> = copies.iter().map(|g| g.id.clone()).collect();
    let facts = net_of(&app, &ids, &title);
    let platforms: Vec<&str> = copies.iter().map(|g| g.source.as_str()).collect();
    let appid_of = |c: usize| ids[c].strip_prefix("steam:").and_then(|n| n.parse::<u32>().ok());
    let has = |c: usize, a: usize| {
        let (p, sid) = &accounts[a];
        let list = if p == "steam" { st.friends.memory.known_games(sid)?? } else { return None };
        appid_of(c).map(|n| list.contains(&n))
    };
    let p = pick(&platforms, &accounts, facts.as_ref().map(|f| &f.0), has).ok_or("no account")?;
    let g = &copies[p.copy];
    let (friend, friend_id) = accounts[p.account].clone();
    Ok(Check {
        title,
        copy: g.id.clone(),
        mine: g.source.as_str().to_string(),
        installed: g.is_ready(),
        better: p.copy != 0 && p.verdict.kind == Kind::Together,
        has: has(p.copy, p.account),
        link: appid_of(p.copy).map(|n| format!("https://store.steampowered.com/app/{n}")),
        url: facts.map(|f| f.1),
        verdict: p.verdict,
        friend,
        friend_id,
    })
}

/// Link into the user's own Steam session, when the game runs and Steam says that friends may join.
#[tauri::command(async)]
pub fn social_session(app: AppHandle, id: String) -> CmdResult<Option<String>> {
    let st = app.state::<AppState>();
    need_on(&st.friends)?;
    let Some(appid) = id.strip_prefix("steam:").and_then(|n| n.parse::<u32>().ok()) else { return Ok(None) };
    let me = steam_one(&app, None)?;
    Ok(me.filter(|m| m.game.as_ref().and_then(|g| g.appid) == Some(appid)).and_then(|m| m.join_link()))
}

// ------------------------------------------------------------------ join, mute, switches

/// Starts the friend's game and joins them. Steam is asked first: a lobby seen ten minutes ago may be gone.
#[tauri::command(async)]
pub fn social_join(app: AppHandle, key: String) -> CmdResult<()> {
    let st = app.state::<AppState>();
    need_on(&st.friends)?;
    let id = key.strip_prefix("steam:").filter(|id| st.friends.knows("steam", id)).ok_or("unknown friend")?;
    let friend = steam_one(&app, Some(id))?.ok_or("gone")?;
    let link = friend.join_link().ok_or("gone")?;
    let appid = friend.game.as_ref().and_then(|g| g.appid).ok_or("gone")?;
    let game = steam_copy(&app, appid).ok_or("no copy")?;
    if !game.is_ready() {
        return Err("not installed".into());
    }
    crate::family::may_start(&game.id)?;
    crate::saves::blocks_play()?;
    let cmd = LaunchCmd::uri(link);
    // the game already runs: Steam hands the invitation to it
    if st.launch.is_active(&game.id) {
        return st.launch.run_untracked(&cmd).map_err(|e| e.to_string());
    }
    if st.launch.any_active() {
        return Err("busy".into());
    }
    let out = st.launch.play(&game, &cmd).map_err(|e| e.to_string());
    crate::diag::note(&format!("join {}: {}", game.id, if out.is_ok() { "started" } else { "failed" }));
    out
}

#[tauri::command(async)]
pub fn social_mute(app: AppHandle, key: String, on: bool) -> CmdResult<()> {
    let st = app.state::<AppState>();
    let accounts = st.friends.accounts_of(&key).ok_or("unknown person")?;
    st.friends.mute(&accounts.iter().map(|(p, i)| fr::account_key(p, i)).collect::<Vec<_>>(), on);
    let _ = app.emit(crate::friends::EVENT, st.friends.count());
    Ok(())
}

/// Switches: `on` for writing, invitations and joining as a whole, `announce` for the card about a friend who can be joined.
#[tauri::command(async)]
pub fn social_set(app: AppHandle, on: Option<bool>, announce: Option<bool>, unmute: Option<bool>) -> CmdResult<crate::friends::ConfigView> {
    let st = app.state::<AppState>();
    st.friends.set_social(|s| {
        s.on = on.unwrap_or(s.on);
        s.announce = announce.unwrap_or(s.announce);
        if unmute == Some(true) {
            s.muted.clear();
        }
    });
    if on == Some(false) {
        st.friends.memory.clear();
    }
    let _ = app.emit(crate::friends::EVENT, st.friends.count());
    Ok(crate::friends::config_view(&app))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_accounts::friends::{FriendGame, Presence};

    fn friend(id: &str, appid: u32, lobby: Option<u64>) -> Friend {
        Friend {
            platform: "steam".into(),
            id: id.into(),
            name: "Anna".into(),
            avatar: None,
            state: Presence::Online,
            game: Some(FriendGame { title: "Deep Rock Galactic".into(), appid: Some(appid) }),
            lobby,
            ..Friend::default()
        }
    }
    fn game(id: &str, title: &str, source: Source, played: Option<i64>) -> Game {
        serde_json::from_value(serde_json::json!({
            "id": id, "title": title, "source": source, "installed": true, "owned": true, "lastPlayed": played, "hidden": false, "playtimeSecs": 0, "favorite": false,
        }))
        .unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn one_card_per_lobby_and_none_for_the_muted() {
        let m = Memory::default();
        let list = [friend("1", 10, Some(7)), friend("2", 10, Some(8)), friend("3", 10, None), friend("4", 99, Some(9))];
        assert_eq!(m.next(&list, &["steam:1".into()], |a| a == 10).map(|f| f.id), Some("2".into()));
        assert_eq!(m.next(&list, &["steam:1".into()], |a| a == 10), None, "once per lobby");
        assert_eq!(m.next(&list, &[], |a| a == 10).map(|f| f.id), Some("1".into()));
        assert_eq!(m.next(&[friend("2", 10, Some(77))], &[], |a| a == 10).map(|f| f.id), Some("2".into()), "a new lobby");
        // everybody seen in one refresh counts as told
        let m = Memory::default();
        assert!(m.next(&list, &[], |_| true).is_some());
        assert_eq!(m.next(&list, &[], |_| true), None);
    }

    #[test]
    fn a_card_does_not_carry_the_lobby() {
        let j = Joinable { key: "steam:1".into(), name: "Anna".into(), title: "X".into(), platform: "steam".into(), game_id: "steam:10".into() };
        let v = serde_json::to_value(j).unwrap();
        assert_eq!(v.as_object().unwrap().len(), 5);
        assert!(v.get("lobby").is_none());
    }

    #[test]
    fn games_the_friend_has_come_first_and_hidden_ones_never() {
        let mut hidden = game("steam:3", "Secret", Source::Steam, Some(99));
        hidden.hidden = true;
        let tiles = [
            game("steam:1", "One", Source::Steam, Some(5)),
            game("epic:x", "Two", Source::Epic, Some(9)),
            game("steam:2", "Both", Source::Steam, None),
            hidden,
            game("custom:1", "Mine", Source::Custom, Some(50)),
        ];
        let t: HashSet<u32> = [2, 3].into();
        let r = rows(&tiles, Some(&t));
        assert_eq!(r.iter().map(|r| (r.title.as_str(), r.both)).collect::<Vec<_>>(), [("Both", true), ("Two", false), ("One", false)]);
        assert!(rows(&tiles, None).iter().all(|r| !r.both));
    }

    #[test]
    fn the_better_copy_is_offered() {
        let net = Net { online: Some(true), stores: vec!["steam".into(), "epic".into()], ..Net::default() };
        let steam = [("steam".to_string(), "1".to_string())];
        // Hex would start the Epic copy, the friend is on Steam
        let p = pick(&["epic", "steam"], &steam, Some(&net), |_, _| None).unwrap();
        assert_eq!((p.copy, p.verdict.kind), (1, Kind::Together));
        // an account of the friend on Epic fits the first copy
        let both = [("steam".to_string(), "1".to_string()), ("epic".to_string(), "2".to_string())];
        let p = pick(&["epic", "steam"], &both, Some(&net), |_, _| None).unwrap();
        assert_eq!((p.copy, p.account), (0, 1));
        // but Steam shows that they have it there
        let p = pick(&["epic", "steam"], &both, Some(&net), |c, a| (c == 1 && a == 0).then_some(true)).unwrap();
        assert_eq!((p.copy, p.account), (1, 0));
        // nothing known stays unknown
        assert_eq!(pick(&["epic"], &steam, None, |_, _| None).unwrap().verdict.kind, Kind::Unknown);
        assert!(pick(&["epic"], &[], None, |_, _| None).is_none());
    }

    #[test]
    fn what_steam_shows_is_forgotten() {
        let m = Memory::default();
        lock(&m.games).insert("1".into(), (Instant::now(), None));
        assert_eq!(m.known_games("1"), Some(None));
        m.clear();
        assert_eq!(m.known_games("1"), None);
    }
}
