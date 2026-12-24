//! "Play from another PC": which PCs can be played from, and starting a game of one of them here.
//!
//! The picture comes through Moonlight (`hex_platform::moonlight` reads which PCs it is paired with and what they offered) or
//! through Steam's own Remote Play. Hex has no streaming of its own and pairs nothing. Which games another PC has installed comes from
//! the sync folder, where that PC says so (`sync.rs`). See "Playing from another PC" in docs/ARCHITECTURE.md.
//!
//! What Moonlight and the sync folder say is untrusted: a name goes to a program only as one whole argument and only when it cannot be
//! read as an option, and the page never names an app, it only chooses between "the game", "Hex" and "the desktop".

pub mod cloud;
pub mod host;
pub mod wake;

use crate::state::AppState;
use crate::sync::OtherPc;
use hex_core::{Game, LaunchCmd};
use hex_platform::moonlight::{self, RemoteHost};
use hex_store::launch::Through;
use hex_store::{normalize_title, persist};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use tauri::{AppHandle, Manager};

type CmdResult<T> = Result<T, String>;

const CONFIG: &str = "stream.json";
const DESKTOP: &str = "Desktop";

/// `<profile>/stream.json`: network card addresses the user typed, by the id of the PC. About this PC only, never synced.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Config {
    macs: BTreeMap<String, String>,
}

fn load_config(root: &Path) -> Config {
    persist::read_json_lenient::<Config>(&root.join(CONFIG)).ok().and_then(|(v, _)| v).unwrap_or_default()
}

/// Another PC as the page sees it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pc {
    pub id: String,
    pub name: String,
    /// Moonlight may connect to it. False with `steam` false: Moonlight knows it but was never paired.
    pub paired: bool,
    /// It offers Hex, or its desktop.
    pub hex: bool,
    pub desktop: bool,
    /// Tiles whose game it offers by name.
    pub games: Vec<String>,
    /// It says which games it has: `has` is the complete list, as tiles of this library.
    pub known: bool,
    pub has: Vec<String>,
    /// Not in Moonlight, but Steam is here: its Steam games can be played through Steam.
    pub steam: bool,
    /// Its network card address is known, so it can be woken.
    pub wake: bool,
    /// That address, when the user typed it.
    pub mac: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// Moonlight is installed.
    pub client: bool,
    pub pcs: Vec<Pc>,
    /// The library is synced; `tell`: with the list of what is installed here.
    pub sync: bool,
    pub tell: bool,
    /// Another PC shares the sync folder.
    pub others: bool,
    /// The GeForce NOW app, when it is installed.
    pub cloud: Option<cloud::Cloud>,
}

/// A computer's name without its domain, case and punctuation.
fn plain(name: &str) -> String {
    name.split('.').next().unwrap_or_default().chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Two names of one computer. Windows cuts one of them to 15 characters.
fn same_pc(a: &str, b: &str) -> bool {
    let (a, b) = (plain(a), plain(b));
    let cut = |x: &str, y: &str| x.chars().count() >= 13 && y.starts_with(x);
    !a.is_empty() && (a == b || cut(&a, &b) || cut(&b, &a))
}

fn offers(h: &RemoteHost, app: &str) -> Option<String> {
    h.apps.iter().find(|a| a.eq_ignore_ascii_case(app)).cloned()
}

/// Whether an app of the other PC is this game: the same title, however it is punctuated.
fn app_of_game<'a>(h: &'a RemoteHost, title: &str) -> Option<&'a String> {
    let want = normalize_title(title);
    let other = |a: &str| [DESKTOP, "Steam Big Picture", crate::vibepollo::APP_NAME].iter().any(|n| a.eq_ignore_ascii_case(n));
    h.apps.iter().find(|a| !want.is_empty() && !other(a) && normalize_title(a) == want)
}

/// Everything about the other PCs, pure. `tiles`: the library with the ids of all copies. `me`: the name of this computer.
fn pcs_of(hosts: &[RemoteHost], others: &[OtherPc], tiles: &[(Game, Vec<String>)], macs: &BTreeMap<String, String>, steam: bool, me: &str) -> Vec<Pc> {
    let has = |label: &str| -> Option<Vec<String>> {
        let lists: Vec<&HashSet<String>> = others.iter().filter(|o| same_pc(&o.label, label)).filter_map(|o| o.installed.as_ref()).collect();
        // two profiles of one PC are two lists
        (!lists.is_empty())
            .then(|| tiles.iter().filter(|(_, ids)| ids.iter().any(|i| lists.iter().any(|l| l.contains(i)))).map(|(g, _)| g.id.clone()).collect())
    };
    let titles: Vec<(String, &Game)> = tiles.iter().map(|(g, _)| (normalize_title(&g.title), g)).collect();
    let mut out: Vec<Pc> = Vec::new();
    for h in hosts.iter().filter(|h| !same_pc(&h.name, me)) {
        let apps: HashSet<String> = h.apps.iter().map(|a| normalize_title(a)).collect();
        let mine = titles.iter().filter(|(t, g)| apps.contains(t) && app_of_game(h, &g.title).is_some()).map(|(_, g)| g.id.clone()).collect();
        let (known, list) = has(&h.name).map_or((false, Vec::new()), |l| (true, l));
        let mac = macs.get(&h.uuid).filter(|m| wake::parse_mac(m).is_some()).cloned();
        out.push(Pc {
            id: h.uuid.clone(),
            name: h.name.clone(),
            paired: h.paired,
            hex: offers(h, crate::vibepollo::APP_NAME).is_some(),
            desktop: offers(h, DESKTOP).is_some(),
            games: mine,
            known,
            has: list,
            steam: false,
            wake: h.mac.is_some() || mac.is_some(),
            mac,
        });
    }
    for o in others.iter().filter(|_| steam) {
        if same_pc(&o.label, me) || out.iter().any(|p| p.paired && same_pc(&p.name, &o.label)) {
            continue;
        }
        let Some(all) = has(&o.label) else { continue };
        let list: Vec<String> = all.into_iter().filter(|id| steam_copy(tiles, id, &o.label, others).is_some()).collect();
        if !list.is_empty() && !out.iter().any(|p| p.steam && same_pc(&p.name, &o.label)) {
            out.push(Pc {
                id: format!("sync:{}", o.device),
                name: o.label.clone(),
                paired: false,
                hex: false,
                desktop: false,
                games: Vec::new(),
                known: true,
                has: list,
                steam: true,
                wake: false,
                mac: None,
            });
        }
    }
    out
}

/// The Steam number of a tile's copy that the PC `label` has installed.
fn steam_copy(tiles: &[(Game, Vec<String>)], tile: &str, label: &str, others: &[OtherPc]) -> Option<u32> {
    let (_, ids) = tiles.iter().find(|(g, _)| g.id == tile)?;
    let there = |i: &String| others.iter().any(|o| same_pc(&o.label, label) && o.installed.as_ref().is_some_and(|l| l.contains(i)));
    ids.iter().filter(|i| there(i)).find_map(|i| i.strip_prefix("steam:")?.parse().ok())
}

/// Where an evening with a streamed game is written down. The PC that runs Hex records it, and the sync brings it here; written in both
/// places it would count twice. So here only when the game was started by its name on a PC that does not offer Hex.
fn counts_here(h: &RemoteHost, how: &str) -> bool {
    how == "game" && offers(h, crate::vibepollo::APP_NAME).is_none()
}

fn steam_here(state: &AppState) -> bool {
    crate::commands::source_of(state, hex_core::Source::Steam).is_ok_and(|s| s.detect().installed)
}

fn hosts() -> Vec<RemoteHost> {
    let m = crate::platform::get().moonlight();
    if m.find().ok().flatten().is_none() {
        return Vec::new();
    }
    m.hosts().unwrap_or_default()
}

fn host_by_id(id: &str) -> CmdResult<RemoteHost> {
    hosts().into_iter().find(|h| h.uuid == id).ok_or_else(|| "gone".into())
}

fn view(app: &AppHandle) -> CmdResult<View> {
    let state = app.state::<AppState>();
    let root = crate::sync::root_of(app)?;
    let client = crate::platform::get().moonlight().find().ok().flatten().is_some();
    let hosts = if client { hosts() } else { Vec::new() };
    let (sync, tell) = crate::sync::told(&root);
    let others = crate::sync::others();
    let me = crate::platform::get().system().computer_name();
    let pcs = if hosts.is_empty() && others.iter().all(|o| o.installed.is_none()) {
        Vec::new() // nearly everybody: the library is not even looked at
    } else {
        let tiles = state.store.lock().map_err(|e| e.to_string())?.games_with_copies();
        pcs_of(&hosts, &others, &tiles, &load_config(&root).macs, steam_here(&state), &me)
    };
    Ok(View { client, pcs, sync, tell, others: !others.is_empty(), cloud: cloud::view(&state)? })
}

/// The other PCs and what can be played from them. Reads settings of Moonlight on this disk; asks no network.
#[tauri::command]
pub async fn stream_view(app: AppHandle) -> CmdResult<View> {
    crate::sync::blocking(move || view(&app)).await
}

/// Plays on this screen: `how` is `game` (the game by its name), `hex`, `desktop` or `steam` (opens the game's page in Steam, where the
/// PC to play from is chosen). `id` is the tile; without one (from Settings) nothing is followed.
#[tauri::command]
pub async fn stream_start(app: AppHandle, pc: String, how: String, id: Option<String>) -> CmdResult<()> {
    crate::sync::blocking(move || start(&app, &pc, &how, id.as_deref())).await
}

fn start(app: &AppHandle, pc: &str, how: &str, id: Option<&str>) -> CmdResult<()> {
    let state = app.state::<AppState>();
    if how == "steam" {
        let device = pc.strip_prefix("sync:").ok_or("gone")?;
        let others = crate::sync::others();
        let label = others.iter().find(|o| o.device == device).map(|o| o.label.clone()).ok_or("gone")?;
        let tiles = state.store.lock().map_err(|e| e.to_string())?.games_with_copies();
        let appid = steam_copy(&tiles, id.ok_or("gone")?, &label, &others).ok_or("gone")?;
        return state.launch.run_untracked(&LaunchCmd::Uri { uri: format!("steam://nav/games/details/{appid}") }).map_err(|e| e.to_string());
    }
    let client = crate::platform::get().moonlight().find().ok().flatten().ok_or("noMoonlight")?;
    let h = host_by_id(pc)?;
    if !h.paired {
        return Err("notPaired".into());
    }
    let game = match id {
        Some(i) => Some(state.store.lock().map_err(|e| e.to_string())?.game(i).ok_or("gone")?),
        None => None,
    };
    let name = match how {
        "game" => game.as_ref().and_then(|g| app_of_game(&h, &g.title)).cloned(),
        "hex" => offers(&h, crate::vibepollo::APP_NAME),
        "desktop" => offers(&h, DESKTOP),
        _ => None,
    };
    let args = name.and_then(|n| moonlight::stream_args(&h, &n)).ok_or("gone")?;
    let cmd = LaunchCmd::Exe { exe: client.exe.to_string_lossy().into_owned(), args, cwd: None };
    let out = match &game {
        Some(g) => state.launch.play_through(&g.id, &cmd, &Through { dir: client.image_dir, exe: client.image_name, count: counts_here(&h, how) }),
        None => state.launch.run_untracked(&cmd),
    };
    crate::diag::note(&format!(
        "play {} from another PC ({how}) -> {}",
        game.as_ref().map_or("-", |g| &g.id),
        out.as_ref().map_or_else(|e| format!("failed: {e}"), |()| "started".into())
    ));
    out.map_err(|e| e.to_string())
}

/// Opens Moonlight itself, where a PC is paired.
#[tauri::command]
pub async fn stream_open(app: AppHandle) -> CmdResult<()> {
    crate::sync::blocking(move || {
        let c = crate::platform::get().moonlight().find().ok().flatten().ok_or("noMoonlight")?;
        let cmd = LaunchCmd::Exe { exe: c.exe.to_string_lossy().into_owned(), args: Vec::new(), cwd: None };
        app.state::<AppState>().launch.run_untracked(&cmd).map_err(|e| e.to_string())
    })
    .await
}

/// The page of Moonlight in the browser: for a PC that does not have the program yet.
#[tauri::command]
pub async fn stream_site(app: AppHandle) -> CmdResult<()> {
    crate::sync::blocking(move || app.state::<AppState>().launch.run_untracked(&LaunchCmd::uri("https://moonlight-stream.org/")).map_err(|e| e.to_string()))
        .await
}

/// Keeps the network card address the user typed for a PC; an empty one forgets it. `badMac` when it is none.
#[tauri::command]
pub async fn stream_set_mac(app: AppHandle, pc: String, mac: String) -> CmdResult<View> {
    crate::sync::blocking(move || {
        let root = crate::sync::root_of(&app)?;
        let mut c = load_config(&root);
        if mac.trim().is_empty() {
            c.macs.remove(&pc);
        } else {
            let m = wake::parse_mac(&mac).ok_or("badMac")?;
            host_by_id(&pc)?;
            c.macs.insert(pc, wake::mac_text(m));
        }
        persist::write_json_atomic(&root.join(CONFIG), &c).map_err(|_| "failed")?;
        view(&app)
    })
    .await
}

/// Where a PC is looked for, and the address that wakes it.
fn target(app: &AppHandle, pc: &str) -> CmdResult<(Vec<(String, u16)>, Option<[u8; 6]>)> {
    let h = host_by_id(pc)?;
    let typed = load_config(&crate::sync::root_of(app)?).macs.get(pc).and_then(|m| wake::parse_mac(m));
    Ok((h.addrs, typed.or(h.mac)))
}

/// Whether the PC answers now: `up`, `asleep` (it can be woken) or `silent` (nobody knows how).
#[tauri::command]
pub async fn stream_reach(app: AppHandle, pc: String) -> CmdResult<&'static str> {
    crate::sync::blocking(move || {
        let (addrs, mac) = target(&app, &pc)?;
        Ok(match (wake::answers(&addrs), mac) {
            (true, _) => "up",
            (false, Some(_)) => "asleep",
            (false, None) => "silent",
        })
    })
    .await
}

/// Wakes the PC and waits until it answers: `up`, `late` (two minutes were not enough) or `stopped` (`stream_wake_stop`).
#[tauri::command]
pub async fn stream_wake(app: AppHandle, pc: String) -> CmdResult<&'static str> {
    crate::sync::blocking(move || {
        let (addrs, mac) = target(&app, &pc)?;
        let quiet = crate::devenv::is_set("HEX_DRY_RUN");
        Ok(wake::wake(&addrs, mac.ok_or("noMac")?, quiet))
    })
    .await
}

#[tauri::command]
pub fn stream_wake_stop() {
    wake::stop();
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_core::{ScannedGame, Source, UserState};

    fn game(source: Source, id: &str, title: &str) -> (Game, Vec<String>) {
        let g = Game::merge(ScannedGame::new(source, id, title, false), &UserState::default());
        let ids = vec![g.id.clone()];
        (g, ids)
    }
    fn host(name: &str, apps: &[&str]) -> RemoteHost {
        RemoteHost { uuid: format!("uuid-{name}"), name: name.into(), paired: true, apps: apps.iter().map(|s| s.to_string()).collect(), ..Default::default() }
    }
    fn other(label: &str, ids: Option<&[&str]>) -> OtherPc {
        OtherPc { device: format!("dev-{label}"), label: label.into(), installed: ids.map(|v| v.iter().map(|s| s.to_string()).collect()) }
    }

    #[test]
    fn names_of_one_computer() {
        assert!(same_pc("GAMING-PC", "gaming-pc.local"));
        assert!(same_pc("LIVINGROOM-GAMI", "LivingRoom-Gaming-Tower"), "cut to 15 characters");
        assert!(!same_pc("PC", "PC2") && !same_pc("GAMING", "GAMING-PC") && !same_pc("", "") && !same_pc("...", "-"));
    }

    #[test]
    fn what_another_pc_offers() {
        let mut tiles = vec![game(Source::Steam, "1", "ELDEN RING"), game(Source::Epic, "x", "Alan Wake 2"), game(Source::Steam, "3", "Desktop")];
        tiles[1].1.push("steam:77".into());
        let hosts = [host("GAMING-PC", &["Desktop", "Hex Launcher", "Elden Ring™"]), host("ME", &["Desktop"])];
        let sync = [other("gaming-pc", Some(&["steam:77", "steam:999"])), other("Attic", Some(&["steam:1", "epic:x"])), other("Silent", None)];
        let v = pcs_of(&hosts, &sync, &tiles, &BTreeMap::new(), true, "me");
        assert_eq!(v.len(), 2, "not this PC, not one that says nothing: {v:?}");
        assert_eq!((v[0].name.as_str(), v[0].hex, v[0].desktop, v[0].known, v[0].wake), ("GAMING-PC", true, true, true, false));
        assert_eq!(v[0].games, ["steam:1"], "a game called Desktop is not the desktop");
        assert_eq!(v[0].has, ["epic:x"], "through its other copy");
        assert_eq!((v[1].id.as_str(), v[1].steam), ("sync:dev-Attic", true));
        assert_eq!(v[1].has, ["steam:1"], "Steam cannot play the Epic copy");
        assert_eq!(steam_copy(&tiles, "steam:1", "Attic", &sync), Some(1));
        assert_eq!(pcs_of(&hosts, &sync, &tiles, &BTreeMap::new(), false, "me").len(), 1, "no Steam here");
    }

    #[test]
    fn one_evening_is_written_down_once() {
        let with_hex = host("A", &["Desktop", "Hex Launcher", "Hades"]);
        let without = host("B", &["Desktop", "Hades"]);
        assert!(!counts_here(&with_hex, "game") && !counts_here(&with_hex, "hex"), "Hex there records it");
        assert!(counts_here(&without, "game"));
        assert!(!counts_here(&without, "desktop"), "nobody knows what was played");
    }

    #[test]
    fn typed_addresses_survive_and_bad_ones_do_not_count() {
        let h = [host("A", &["Desktop"])];
        let macs = |m: &str| BTreeMap::from([("uuid-A".to_string(), m.to_string())]);
        assert!(pcs_of(&h, &[], &[], &macs("02:00:00:00:00:01"), false, "me")[0].wake);
        assert!(!pcs_of(&h, &[], &[], &macs("nonsense"), false, "me")[0].wake);
    }
}
