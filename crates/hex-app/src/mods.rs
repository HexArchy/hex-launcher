//! "Mods" of one game ("Manage game" > Mods): what is there, how the game starts with or without it, and the way to the program that
//! manages it. The reading is `hex_store::mods`; this module knows the library, keeps the choice in the launch options and asks Steam
//! for the names of Workshop items.
//!
//! The page never sends a path or a command: it names a group or a way of the last answer, and that is looked up again here.

use crate::extras::{cached, gate, http, Gated};
use crate::launchopts::{self, Opts};
use crate::state::AppState;
use hex_core::{Game, LaunchCmd, Source};
use hex_platform::modtools::ModTools;
use hex_shop::net::Http;
use hex_store::mods::{self, Group, Outside, Query, Report, Start, Warning, Way};
use hex_store::persist;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

type CmdResult<T> = Result<T, String>;

/// Said to `play` when the chosen way is gone. The UI knows these words (`launchReason` in actions.js).
const GONE: &str = "the chosen mod setup is not there";

// ---- the choice at the start of a game -----------------------------------------------------------------------------------------------

/// What a stored choice adds to the start, told from its name alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Adds {
    Nothing,
    Args,
    /// Another program or another file of the game starts, so Steam is not asked.
    Program,
}

pub fn adds(o: &Opts) -> Adds {
    match o.mods.as_deref().and_then(|m| m.split('|').next()) {
        Some("off" | "bepinex" | "redmod" | "r2") => Adds::Args,
        Some("mo2" | "smapi") => Adds::Program,
        _ => Adds::Nothing,
    }
}

pub enum Started {
    /// The command is complete.
    As(LaunchCmd),
    /// The usual launch options still apply, these ones.
    With(LaunchCmd, Opts),
}

/// The start with the chosen way. A way that is gone is an error: a game started without the mods its saves need can damage them.
pub fn start(state: &AppState, game: &Game, cmd: LaunchCmd, o: Opts) -> CmdResult<Started> {
    let Some(id) = o.mods.clone() else { return Ok(Started::With(cmd, o)) };
    // the Minecraft tile starts the launcher the user picked last, which may be another one now
    let ours = |w: &str| id.split('|').next() == Some(w);
    if (ours("prism") || ours("multimc")) && !minecraft(state, game).is_some_and(|m| ours(&m.0)) {
        return Ok(Started::With(cmd, o));
    }
    let look = Look::of(state, game);
    if needless(&id, look.dir.as_deref()) {
        return Ok(Started::With(cmd, o));
    }
    let way = mods::way(&look.query(Some(&id), &|| false), &id).ok_or(GONE)?;
    Ok(applied(way.start, cmd, o))
}

/// "Without mods" was chosen and the loader was removed since: the plain start is without mods.
fn needless(id: &str, dir: Option<&Path>) -> bool {
    id == "off" && dir.is_some_and(|d| d.is_dir() && !d.join("BepInEx").exists())
}

fn applied(start: Option<Start>, cmd: LaunchCmd, o: Opts) -> Started {
    let exe = |exe: PathBuf, args| {
        let cwd = exe.parent().map(|p| p.to_string_lossy().into_owned());
        Started::As(LaunchCmd::Exe { exe: exe.to_string_lossy().into_owned(), args, cwd })
    };
    match start {
        None => Started::With(cmd, o),
        Some(Start::Program { exe: p, args }) => exe(p, args),
        Some(Start::GameExe(p)) => exe(p, launchopts::split_args(&o.args)),
        Some(Start::LauncherArgs(more)) => Started::As(hex_sources::thirdparty::with_args(cmd, more)),
        Some(Start::Args(more)) => {
            let own = launchopts::split_args(&o.args);
            let quoted = |a: &String| if a.contains(char::is_whitespace) { format!("\"{a}\"") } else { a.clone() };
            // what the user typed already is not given twice
            let twice = more.len() == 1 && own.contains(&more[0]);
            let more = if twice { String::new() } else { more.iter().map(quoted).collect::<Vec<_>>().join(" ") };
            let args = format!("{more} {}", o.args.trim()).trim().to_string();
            Started::With(cmd, Opts { args, ..o })
        }
    }
}

// ---- looking -------------------------------------------------------------------------------------------------------------------------

/// Everything a [`Query`] borrows.
struct Look {
    dir: Option<PathBuf>,
    titles: Vec<String>,
    steam: Option<u32>,
    minecraft: Option<(String, PathBuf)>,
    tools: ModTools,
    takes_args: bool,
}

/// The Minecraft launcher that starts now, with its program.
fn minecraft(state: &AppState, g: &Game) -> Option<(String, PathBuf)> {
    if g.source != Source::Thirdparty || g.native_id() != "minecraft" {
        return None;
    }
    let found = hex_sources::thirdparty::detect();
    let group = found.iter().find(|d| d.id == "minecraft")?;
    let current = hex_sources::thirdparty::to_group(group, state.thirdparty.get("minecraft").as_deref()).current;
    match hex_sources::thirdparty::launch_cmd_for(&found, "minecraft", Some(&current), &state.thirdparty) {
        Ok(LaunchCmd::Exe { exe, .. }) => Some((current, exe.into())),
        _ => Some((current, PathBuf::new())),
    }
}

fn tools() -> ModTools {
    let p = crate::platform::get();
    ModTools::native(p.os(), &p.folders().known())
}

impl Look {
    fn of(state: &AppState, g: &Game) -> Look {
        let mut l = Look::cheap(g, tools());
        let own_exe = launchopts::PICKS_EXE && state.launch_opts.get(&g.id).is_some_and(|o| o.exe.is_some());
        l.takes_args = g.source != Source::Xbox && (own_exe || launchopts::args_direct(state, g));
        l.minecraft = minecraft(state, g);
        l
    }

    fn cheap(g: &Game, tools: ModTools) -> Look {
        let p = crate::platform::get();
        let home = p.paths().home_dir();
        // a game added by hand may lie in a folder of many things
        let one_game =
            |d: &PathBuf| !hex_store::is_unc(d) && !hex_store::diskuse::is_broad(p.os(), home.as_deref(), &hex_platform::drives::path_key(p.os(), d));
        Look {
            dir: g.install_dir.clone().filter(one_game),
            // the mod managers know the PC game of that title, not the console one
            titles: if g.source == Source::Emulators { vec![] } else { std::iter::once(g.title.clone()).chain(g.original_title.clone()).collect() },
            steam: if g.source == Source::Steam { g.native_id().parse().ok() } else { None },
            minecraft: None,
            tools,
            takes_args: false,
        }
    }

    fn query<'a>(&'a self, chosen: Option<&'a str>, stop: &'a dyn Fn() -> bool) -> Query<'a> {
        Query {
            os: crate::platform::get().os(),
            dir: self.dir.as_deref(),
            titles: self.titles.iter().map(String::as_str).collect(),
            steam: self.steam,
            minecraft: self.minecraft.as_ref().map(|(id, exe)| (id.as_str(), exe.as_path())),
            tools: &self.tools,
            takes_args: self.takes_args,
            chosen,
            stop,
        }
    }
}

// ---- commands ------------------------------------------------------------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupOut {
    #[serde(flatten)]
    group: Group,
    /// Its program can be opened.
    manager: bool,
    /// Its folder can be opened.
    folder: bool,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModsInfo {
    /// A game runs: the disk is left alone and nothing was read.
    waiting: bool,
    groups: Vec<GroupOut>,
    ways: Vec<Way>,
    /// The way that starts now; empty is the plain start.
    chosen: String,
    /// The chosen way is not on this PC any more, so the game does not start until another one is chosen.
    gone: bool,
    /// Said until the user has read it.
    warning: Option<Warning>,
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> CmdResult<T> + Send + 'static) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

fn installed(state: &AppState, id: &str) -> CmdResult<Game> {
    state.store.lock().map_err(|e| e.to_string())?.game(id).filter(|g| g.is_ready()).ok_or_else(|| "game is not installed".to_string())
}

fn is_smapi(o: &Opts) -> bool {
    o.exe.as_deref().is_some_and(|e| e.rsplit('/').next().is_some_and(|n| n.eq_ignore_ascii_case("StardewModdingAPI.exe")))
}

/// The choice as it works now, also when the user made it earlier by hand: SMAPI picked as the game's file, or `-modded` typed.
fn chosen(o: &Opts, ways: &[Way]) -> String {
    let has = |id: &str| ways.iter().any(|w| w.id == id);
    match &o.mods {
        Some(m) => m.clone(),
        None if is_smapi(o) && has("smapi") => "smapi".into(),
        None if has("redmod") && launchopts::split_args(&o.args).iter().any(|a| a == "-modded") => "redmod".into(),
        None => String::new(),
    }
}

/// The options with another way chosen. What the user had done by hand for the old way goes with it.
fn choose(mut o: Opts, id: &str) -> Opts {
    o.mods = (!id.is_empty()).then(|| id.to_string());
    if id != "smapi" && is_smapi(&o) {
        o.exe = None;
    }
    if id != "redmod" && launchopts::split_args(&o.args).iter().any(|a| a == "-modded") {
        o.args = o.args.split(' ').filter(|a| *a != "-modded").collect::<Vec<_>>().join(" ").trim().to_string();
    }
    o
}

fn read(app: &AppHandle, g: &Game) -> Report {
    let state = app.state::<AppState>();
    let look = Look::of(&state, g);
    let mine = state.launch_opts.get(&g.id).unwrap_or_default();
    let launch = state.launch.clone();
    mods::look(&look.query(mine.mods.as_deref(), &|| launch.any_active()))
}

/// What is known about the mods of a game. Reads the disk, never the network, and not while a game runs.
#[tauri::command]
pub async fn mods_info(app: AppHandle, id: String) -> CmdResult<ModsInfo> {
    blocking(move || {
        let state = app.state::<AppState>();
        let g = installed(&state, &id)?;
        let waits = || state.launch.any_active();
        if waits() {
            return Ok(ModsInfo { waiting: true, ..Default::default() });
        }
        let mut r = read(&app, &g);
        // a game started meanwhile: this is only a part
        if waits() {
            return Ok(ModsInfo { waiting: true, ..Default::default() });
        }
        let o = state.launch_opts.get(&id).unwrap_or_default();
        let mut chosen = chosen(&o, &r.ways);
        if needless(&chosen, g.install_dir.as_deref()) {
            chosen.clear();
        }
        let gone = !chosen.is_empty() && !r.ways.iter().any(|w| w.id == chosen) && !another_launcher(&state, &g, &chosen);
        if gone && r.ways.is_empty() {
            r.ways.push(Way { id: String::new(), mods: false, name: String::new(), detail: None, start: None });
        }
        let seen = Seen::load(&seen_file(&state)?);
        let warning = r.warnings.into_iter().find(|w| !seen.has(&id, &w.key));
        let program = |g: &Group| g.manager.is_some() || g.kind == "prism";
        let groups = r.groups.into_iter().map(|g| GroupOut { manager: program(&g), folder: g.folder.is_some(), group: g }).collect();
        Ok(ModsInfo { waiting: false, groups, ways: r.ways, chosen, gone, warning })
    })
    .await
}

/// A choice for Prism while the tile starts another Minecraft launcher: it rests, nothing is wrong.
fn another_launcher(state: &AppState, g: &Game, id: &str) -> bool {
    let of = id.split('|').next().unwrap_or_default();
    ["prism", "multimc"].contains(&of) && minecraft(state, g).is_some_and(|m| m.0 != of)
}

/// Remembers how the game starts. `way`: an id of the last answer, empty for the plain start.
#[tauri::command]
pub async fn mods_choose(app: AppHandle, id: String, way: String) -> CmdResult<()> {
    blocking(move || {
        let state = app.state::<AppState>();
        let g = installed(&state, &id)?;
        if !way.is_empty() {
            let look = Look::of(&state, &g);
            let known = mods::is_way_id(&way) && mods::way(&look.query(Some(&way), &|| false), &way).is_some();
            if !known {
                return Err(GONE.into());
            }
        }
        state.launch_opts.set(&id, choose(state.launch_opts.get(&id).unwrap_or_default(), &way))
    })
    .await
}

/// Opens the program of a group, its folder, the game's Workshop page or one item of it.
#[tauri::command]
pub async fn mods_open(app: AppHandle, id: String, group: String, what: String, item: Option<String>) -> CmdResult<()> {
    blocking(move || {
        let state = app.state::<AppState>();
        let g = installed(&state, &id)?;
        if what == "workshop" {
            let uri = workshop_page(&g, item.as_deref()).ok_or("no such page")?;
            return state.launch.run_untracked(&LaunchCmd::uri(uri)).map_err(|e| e.to_string());
        }
        let look = Look::of(&state, &g);
        let mine = state.launch_opts.get(&id).unwrap_or_default();
        let r = mods::look(&look.query(mine.mods.as_deref(), &|| false));
        let found = r.groups.into_iter().find(|x| x.id == group).ok_or("unknown group")?;
        match what.as_str() {
            "folder" => {
                let d = found.folder.ok_or("no folder")?;
                crate::platform::get().launcher().open_path(&d).map_err(|e| e.to_string())
            }
            "manager" => {
                let cmd = match found.manager {
                    Some((exe, args)) => {
                        let cwd = exe.parent().map(|p| p.to_string_lossy().into_owned());
                        LaunchCmd::Exe { exe: exe.to_string_lossy().into_owned(), args, cwd }
                    }
                    None if found.kind == "prism" => {
                        let all = hex_sources::thirdparty::detect();
                        hex_sources::thirdparty::launch_cmd_for(&all, "minecraft", Some(&found.id), &state.thirdparty).map_err(|e| e.to_string())?
                    }
                    None => return Err("no program".into()),
                };
                state.launch.run_untracked(&cmd).map_err(|e| e.to_string())
            }
            _ => Err("unknown action".into()),
        }
    })
    .await
}

/// Steam's own window shows it (Valve's list of `steam://url/` names).
fn workshop_page(g: &Game, item: Option<&str>) -> Option<String> {
    let digits = |s: &str| !s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit());
    if g.source != Source::Steam || !digits(g.native_id()) {
        return None;
    }
    match item {
        Some(i) => digits(i).then(|| format!("steam://url/CommunityFilePage/{i}")),
        None => Some(format!("steam://url/SteamWorkshopPage/{}", g.native_id())),
    }
}

// ---- said once -----------------------------------------------------------------------------------------------------------------------

/// `mods-seen.json`: which warnings the user has read, by game.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Seen {
    #[serde(default)]
    games: BTreeMap<String, Vec<String>>,
}

impl Seen {
    fn load(file: &Path) -> Seen {
        persist::read_json_lenient(file).ok().and_then(|(v, _)| v).unwrap_or_default()
    }
    fn has(&self, id: &str, key: &str) -> bool {
        self.games.get(id).is_some_and(|k| k.iter().any(|x| x == key))
    }
    fn add(&mut self, id: &str, key: &str) {
        let keys = self.games.entry(id.to_string()).or_default();
        // "older" names one update of the game: the note about the one before is of no use any more
        let topic = |k: &str| k.rsplitn(2, ':').last().unwrap_or(k).to_string();
        if key.starts_with("older:") {
            keys.retain(|k| topic(k) != topic(key));
        }
        if !keys.iter().any(|k| k == key) {
            keys.push(key.to_string());
        }
        keys.truncate(20);
    }
}

fn seen_file(state: &AppState) -> CmdResult<PathBuf> {
    Ok(state.store.lock().map_err(|e| e.to_string())?.paths().root.join("mods-seen.json"))
}

/// The user has read this warning: it is not said again.
#[tauri::command]
pub async fn mods_seen(app: AppHandle, id: String, key: String) -> CmdResult<()> {
    static ONE: Mutex<()> = Mutex::new(());
    blocking(move || {
        if id.len() > 200 || key.len() > 100 || key.chars().any(char::is_control) {
            return Err("bad key".into());
        }
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let file = seen_file(&app.state::<AppState>())?;
        let mut s = Seen::load(&file);
        s.add(&id, &key);
        persist::write_json_atomic(&file, &s).map_err(|e| e.to_string())
    })
    .await
}

// ---- names of Workshop items ---------------------------------------------------------------------------------------------------------

const NAMES_URL: &str = "https://api.steampowered.com/ISteamRemoteStorage/GetPublishedFileDetails/v1/";
const NAMES_TTL: i64 = 14 * 86_400;
/// Items in one question.
const ASK: usize = 50;

pub(crate) fn ask_names(http: &dyn Http, items: &[&str]) -> Result<BTreeMap<String, Option<String>>, String> {
    let mut out = BTreeMap::new();
    for part in items.chunks(ASK) {
        let body = mods::ask_body(part);
        let fields: Vec<(&str, &str)> = body.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        out.extend(mods::read_answer(&http.post_form(NAMES_URL, &fields).map_err(|e| e.to_string())?)?);
    }
    Ok(out)
}

/// Names of the game's Workshop items by number, from the cache or from Steam. Only the open page asks. Empty when Steam does not answer:
/// the numbers stay on the screen.
#[tauri::command]
pub async fn mods_names(app: AppHandle, id: String) -> CmdResult<BTreeMap<String, Option<String>>> {
    blocking(move || {
        let state = app.state::<AppState>();
        let g = installed(&state, &id)?;
        if state.launch.any_active() {
            return Ok(BTreeMap::new());
        }
        let look = Look::cheap(&g, ModTools::default());
        let r = mods::look_workshop(&look.query(None, &|| false));
        let items: Vec<&str> = r.iter().flat_map(|g| &g.mods).filter_map(|m| m.item.as_deref()).collect();
        let (Some(dir), false) = (crate::details::cache_dir(&app), items.is_empty()) else { return Ok(BTreeMap::new()) };
        let file = dir.join(format!("workshop-{}.json", g.native_id()));
        // an item that came since the last question makes the answer old
        let have: Option<BTreeMap<String, Option<String>>> = crate::details::read_cache(&file, NAMES_TTL, false).and_then(|v| serde_json::from_value(v).ok());
        let ttl = if have.is_some_and(|h| items.iter().all(|i| h.contains_key(*i))) { NAMES_TTL } else { 0 };
        let fetch = || {
            let http = Gated { http: http().ok_or(())?, gate: gate("steam") };
            ask_names(&http, &items).map(Some).map_err(|e| crate::diag::note(&format!("names of Workshop items: {e}")))
        };
        Ok(cached(&file, ttl, "workshop", fetch).unwrap_or_default())
    })
    .await
}

// ---- disk space ----------------------------------------------------------------------------------------------------------------------

/// Mods of these games that lie outside their folders, by game id. Remembered for a moment, because the disk space screen asks after every
/// folder it has measured.
pub fn outside(state: &AppState, games: &[&Game]) -> HashMap<String, Vec<Outside>> {
    static LAST: Mutex<Option<(Instant, usize, HashMap<String, Vec<Outside>>)>> = Mutex::new(None);
    const KEEP: Duration = Duration::from_secs(120);
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, _, m)) = last.as_ref().filter(|(at, n, _)| *n == games.len() && at.elapsed() < KEEP || state.launch.any_active()) {
        return m.clone();
    }
    if state.launch.any_active() {
        return HashMap::new();
    }
    let tools = tools();
    let home = crate::platform::get().paths().home_dir();
    let mut out = HashMap::new();
    for g in games.iter().filter(|g| g.source == Source::Steam || tools.any()) {
        let look = Look::cheap(g, tools.clone());
        let mut found = mods::outside(&look.query(None, &|| false));
        found.retain(|o| for_one_game(crate::platform::get().os(), home.as_deref(), g.install_dir.as_deref(), &o.dir));
        if !found.is_empty() {
            out.insert(g.id.clone(), found);
        }
    }
    *last = Some((Instant::now(), games.len(), out.clone()));
    out
}

/// A file in the game's folder may name any folder as the one with its mods: a drive, the user's files or the place where all games lie is
/// not measured as the mods of one game.
fn for_one_game(os: hex_platform::Os, home: Option<&Path>, game: Option<&Path>, mods: &Path) -> bool {
    use hex_platform::drives::{key_within, path_key};
    let k = path_key(os, mods);
    !hex_store::diskuse::is_broad(os, home, &k) && !game.is_some_and(|g| key_within(&path_key(os, g), &k))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_shop::net::NetError;

    fn opts(args: &str, exe: Option<&str>, mods: Option<&str>) -> Opts {
        Opts { args: args.into(), exe: exe.map(Into::into), mods: mods.map(Into::into), ..Default::default() }
    }
    #[test]
    fn a_folder_of_many_things_is_not_the_mods_of_one_game() {
        let os = hex_platform::Os::Windows;
        let ok = |m: &str| for_one_game(os, Some(Path::new(r"C:\Users\u")), Some(Path::new(r"D:\Games\Skyrim")), Path::new(m));
        for bad in [r"C:\", r"C:\Users", r"C:\Users\u", r"C:\Users\u\Documents", r"C:\Windows\System32", r"D:\Games", r"D:\Games\Skyrim"] {
            assert!(!ok(bad), "{bad}");
        }
        for good in [r"D:\Games\Skyrim mods", r"D:\Vortex Mods\skyrimse", r"C:\Users\u\AppData\Roaming\Vortex\skyrimse\mods"] {
            assert!(ok(good), "{good}");
        }
    }

    fn way(id: &str) -> Way {
        Way { id: id.into(), mods: true, name: String::new(), detail: None, start: None }
    }

    #[test]
    fn a_way_changes_the_start() {
        let steam = || LaunchCmd::uri("steam://rungameid/5");
        let a = Start::Args(vec!["--doorstop-target".into(), r"C:\my mods\x.dll".into()]);
        match applied(Some(a), steam(), opts("-windowed", None, Some("r2|a|b"))) {
            Started::With(c, o) => {
                assert_eq!((c, o.args.as_str()), (steam(), r#"--doorstop-target "C:\my mods\x.dll" -windowed"#));
                assert_eq!(launchopts::split_args(&o.args), ["--doorstop-target", r"C:\my mods\x.dll", "-windowed"]);
            }
            Started::As(c) => panic!("{c:?}"),
        }
        match applied(Some(Start::Args(vec!["-modded".into()])), steam(), opts("-modded -x", None, Some("redmod"))) {
            Started::With(_, o) => assert_eq!(o.args, "-modded -x"),
            Started::As(c) => panic!("{c:?}"),
        }
        let exe = std::env::temp_dir().join("StardewModdingAPI.exe");
        match applied(Some(Start::GameExe(exe.clone())), steam(), opts("--no-terminal", None, Some("smapi"))) {
            Started::As(LaunchCmd::Exe { exe: e, args, cwd }) => {
                assert_eq!((PathBuf::from(e), args, cwd.map(PathBuf::from).as_deref()), (exe.clone(), vec!["--no-terminal".to_string()], exe.parent()));
            }
            _ => panic!(),
        }
        let mac = LaunchCmd::exe("open", vec!["-a".into(), "Prism Launcher.app".into()]);
        match applied(Some(Start::LauncherArgs(vec!["--launch".into(), "Fab".into()])), mac, opts("", None, None)) {
            Started::As(LaunchCmd::Exe { args, .. }) => assert_eq!(args, ["-n", "-a", "Prism Launcher.app", "--args", "--launch", "Fab"]),
            _ => panic!(),
        }
    }

    #[test]
    fn without_mods_needs_no_loader() {
        let d = std::env::temp_dir().join(format!("hex-test-mods-off-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        assert!(needless("off", Some(&d)) && !needless("r2|r2modman|Default", Some(&d)));
        assert!(!needless("off", Some(&d.join("unplugged"))) && !needless("off", None));
        std::fs::create_dir_all(d.join("BepInEx")).unwrap();
        assert!(!needless("off", Some(&d)));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn what_was_set_by_hand_counts_and_goes_with_the_choice() {
        let ways = [way(""), way("smapi"), way("redmod")];
        assert_eq!(chosen(&opts("", Some("StardewModdingAPI.exe"), None), &ways), "smapi");
        assert_eq!(chosen(&opts("-x -modded", None, None), &ways), "redmod");
        assert_eq!(chosen(&opts("-modded", None, None), &ways[..1]), "");
        assert_eq!(choose(opts("", Some("StardewModdingAPI.exe"), None), ""), Opts::default());
        assert_eq!(choose(opts("-x -modded", None, Some("redmod")), ""), opts("-x", None, None));
        assert_eq!(choose(opts("-x", Some("bin/Game.exe"), None), "off"), opts("-x", Some("bin/Game.exe"), Some("off")));
        assert_eq!(
            (adds(&opts("", None, Some("mo2|a|b"))), adds(&opts("", None, Some("off"))), adds(&opts("", None, None))),
            (Adds::Program, Adds::Args, Adds::Nothing)
        );
    }

    #[test]
    fn a_warning_is_said_once_and_a_new_update_again() {
        let mut s = Seen::default();
        s.add("steam:5", "older:SMAPI:100");
        s.add("steam:5", "anticheat:UE4SS");
        s.add("steam:5", "older:UE4SS:100");
        assert!(s.has("steam:5", "older:SMAPI:100") && !s.has("steam:5", "older:SMAPI:200") && !s.has("steam:6", "older:SMAPI:100"));
        s.add("steam:5", "older:SMAPI:200");
        assert_eq!(s.games["steam:5"], ["anticheat:UE4SS", "older:UE4SS:100", "older:SMAPI:200"]);
    }

    #[test]
    fn workshop_pages_are_numbers_only() {
        let game = |s, id: &str| Game::merge(hex_core::ScannedGame::new(s, id, "G", true), &hex_core::UserState::default());
        let g = game(Source::Steam, "294100");
        assert_eq!(workshop_page(&g, None).as_deref(), Some("steam://url/SteamWorkshopPage/294100"));
        assert_eq!(workshop_page(&g, Some("12")).as_deref(), Some("steam://url/CommunityFilePage/12"));
        assert_eq!((workshop_page(&g, Some("1/../x")), workshop_page(&game(Source::Gog, "5"), None)), (None, None));
    }

    #[test]
    fn names_are_asked_in_parts() {
        struct Fake(Mutex<Vec<usize>>);
        impl Http for Fake {
            fn get(&self, _: &str) -> Result<Vec<u8>, NetError> {
                Err(NetError::NotFound)
            }
            fn post_form(&self, url: &str, fields: &[(&str, &str)]) -> Result<Vec<u8>, NetError> {
                assert!(hex_shop::net::allowed(url));
                self.0.lock().unwrap().push(fields.len() - 1);
                let one = |(_, id): &(&str, &str)| format!(r#"{{"publishedfileid":"{id}","title":"T{id}"}}"#);
                Ok(format!(r#"{{"response":{{"publishedfiledetails":[{}]}}}}"#, fields[1..].iter().map(one).collect::<Vec<_>>().join(",")).into_bytes())
            }
        }
        let f = Fake(Mutex::default());
        let ids: Vec<String> = (1..=120).map(|n: u32| n.to_string()).collect();
        let r = ask_names(&f, &ids.iter().map(String::as_str).collect::<Vec<_>>()).unwrap();
        assert_eq!((r.len(), r["120"].as_deref(), f.0.into_inner().unwrap()), (120, Some("T120"), vec![50, 50, 20]));
    }
}
