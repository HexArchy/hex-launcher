//! Per-game launch options (arguments, another executable) and the launcher-side "verify files" / "uninstall" requests.
//!
//! Options live in `<profile>/launch-options.json`. The executable can only be one of the `.exe` files found inside the
//! game's own install folder (the UI offers that list; nothing else is ever run). Verify / uninstall do not touch files:
//! they hand a protocol URI to the launcher, which does the work and asks its own questions.

use crate::state::AppState;
use hex_core::{Game, LaunchCmd, Source};
use hex_store::persist;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};

type CmdResult<T> = Result<T, String>;

const MAX_ARGS: usize = 1000;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Opts {
    /// Command-line arguments as the user typed them.
    pub args: String,
    /// Executable relative to the install folder; None = the launcher's own way.
    pub exe: Option<String>,
    /// Start the game without its own pre-launcher, with the argument the pre-launcher takes for that (`skip_arg`).
    pub skip_launcher: bool,
    /// How it starts with or without its mods (`hex_store::mods::Way`); None = the plain start. Holds for this PC only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mods: Option<String>,
}

impl Opts {
    pub fn is_empty(&self) -> bool {
        self.args.trim().is_empty() && self.exe.is_none() && !self.skip_launcher && self.mods.is_none()
    }
}

/// True when the game starts through `steam://run/<id>//<args>`. Steam asks the user to confirm that launch every time,
/// and that question cannot be turned off.
pub fn asks_steam(game: &Game, o: &Opts) -> bool {
    match crate::mods::adds(o) {
        crate::mods::Adds::Program => false,
        a => (o.exe.is_none() || !PICKS_EXE) && (a == crate::mods::Adds::Args || !args_text(game, o).is_empty()),
    }
}

/// The argument that makes a game's own pre-launcher start the game at once, when the folder has one. That is
/// `--launcher-skip` for CD Projekt RED's REDprelauncher (Cyberpunk 2077, Witcher 3 4.0+) and `--skip-launcher` for Larian's
/// launcher (Baldur's Gate 3). Bethesda's launchers have none, only starting the exe directly skips them.
pub fn skip_arg(dir: &Path) -> Option<&'static str> {
    if dir.join("REDprelauncher.exe").is_file() {
        Some("--launcher-skip")
    } else if dir.join("Launcher").join("LariLauncher.exe").is_file() {
        Some("--skip-launcher")
    } else {
        None
    }
}

/// The user's arguments, with the pre-launcher's skip argument in front when it is asked for and the game has one.
fn args_text(game: &Game, o: &Opts) -> String {
    let args = o.args.trim();
    match o.skip_launcher.then(|| game.install_dir.as_deref().and_then(skip_arg)).flatten() {
        Some(a) if !split_args(args).iter().any(|x| x == a) => format!("{a} {args}").trim_end().to_string(),
        _ => args.to_string(),
    }
}

#[derive(Default, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    games: BTreeMap<String, Opts>,
}

pub struct Prefs {
    path: PathBuf,
    inner: Mutex<File>,
}

impl Prefs {
    pub fn open(root: &Path) -> Prefs {
        let path = root.join("launch-options.json");
        let f = persist::read_json_mended::<File>(&path).ok().and_then(|(v, _)| v).unwrap_or_default();
        Prefs { path, inner: Mutex::new(f) }
    }
    fn lock(&self) -> std::sync::MutexGuard<'_, File> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// For backups.
    pub fn all(&self) -> BTreeMap<String, Opts> {
        self.lock().games.clone()
    }
    /// For backups: replace everything.
    pub fn replace(&self, games: BTreeMap<String, Opts>) -> Result<(), String> {
        let mut f = self.lock();
        f.games = games.into_iter().filter(|(k, o)| !k.is_empty() && k.len() <= 200 && !o.is_empty()).take(5000).collect();
        persist::write_json_atomic(&self.path, &*f).map_err(|e| e.to_string())
    }
    /// Reads the file again (a failed restore has put the old one back).
    pub fn reload(&self) -> Result<(), String> {
        *self.lock() = persist::read_json::<File>(&self.path).map_err(|e| e.to_string())?.unwrap_or_default();
        Ok(())
    }
    pub fn get(&self, id: &str) -> Option<Opts> {
        self.lock().games.get(id).cloned()
    }
    pub fn set(&self, id: &str, o: Opts) -> Result<(), String> {
        if id.is_empty() || id.len() > 200 {
            return Err("bad game id".into());
        }
        let mut f = self.lock();
        if o.is_empty() {
            f.games.remove(id);
        } else {
            f.games.insert(id.to_string(), o);
        }
        persist::write_json_atomic(&self.path, &*f).map_err(|e| e.to_string())
    }
}

/// Windows-style split: spaces separate, double quotes group.
pub fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let (mut quoted, mut any) = (false, false);
    for c in s.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            c => {
                cur.push(c);
                any = true;
            }
        }
    }
    if any {
        out.push(cur);
    }
    out
}

/// Arguments are one line of plain text.
pub fn clean_args(s: &str) -> Result<String, String> {
    let s = s.trim();
    if s.chars().count() > MAX_ARGS || s.chars().any(|c| c.is_control()) {
        return Err("bad arguments".into());
    }
    Ok(s.to_string())
}

fn is_noise(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    [
        "unins",
        "uninst",
        "crashhandler",
        "crashreport",
        "crashpad",
        "unitycrash",
        "vc_redist",
        "vcredist",
        "dxsetup",
        "dotnet",
        "ndp",
        "setup",
        "installer",
        "redist",
        "updater",
        "easyanticheat",
        "beclient",
        "bootstrap",
    ]
    .iter()
    .any(|p| n.contains(p))
}

/// Only Windows starts an `.exe` by itself. Elsewhere Steam, Heroic or Lutris start the game, and a choice that came with a library
/// from another computer is not used.
pub(crate) const PICKS_EXE: bool = matches!(hex_platform::Os::current(), hex_platform::Os::Windows);

/// `.exe` files inside the install folder (two levels deep at most), relative paths with `/`, shortest first.
pub fn list_exes(dir: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, depth: u32, out: &mut Vec<String>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten().take(400) {
            let p = e.path();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                if depth < 2 {
                    walk(root, &p, depth + 1, out);
                }
            } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("exe")) {
                let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if is_noise(name) {
                    continue;
                }
                if let Ok(rel) = p.strip_prefix(root) {
                    out.push(rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, 0, &mut out);
    out.sort_by(|a, b| a.matches('/').count().cmp(&b.matches('/').count()).then(a.to_lowercase().cmp(&b.to_lowercase())));
    out.truncate(40);
    out
}

/// A relative `.exe` path that cannot leave the folder it is joined to.
pub fn is_plain_exe(rel: &str) -> bool {
    let r = Path::new(rel);
    !rel.is_empty() && !r.is_absolute() && rel.to_ascii_lowercase().ends_with(".exe") && r.components().all(|c| matches!(c, Component::Normal(_)))
}

/// The chosen exe as a path inside `dir`, only when it is a plain relative `.exe` path to an existing file.
pub fn resolve_exe(dir: &Path, rel: &str) -> Option<PathBuf> {
    if !is_plain_exe(rel) {
        return None;
    }
    let p = dir.join(rel);
    p.is_file().then_some(p)
}

/// A start GOG lists for a game, by its name: "DirectX 12", "Settings".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedStart {
    pub name: String,
    /// As in `exes`.
    pub exe: String,
    pub args: String,
    /// What starts when nothing is chosen.
    pub primary: bool,
    #[serde(skip)]
    cwd: Option<PathBuf>,
}

const MAX_STARTS: usize = 12;

/// Programs in the game's own folder only. Fewer than two: nothing to choose.
fn named_starts(dir: &Path, id: &str) -> Vec<NamedStart> {
    let mut tasks = hex_sources::gog::info(dir, id).map(|i| i.play_tasks).unwrap_or_default();
    tasks.retain(|t| !t.hidden && (t.kind.is_empty() || t.kind == "FileTask"));
    tasks.sort_by_key(|t| !t.primary);
    let mut out: Vec<NamedStart> = Vec::new();
    for t in tasks {
        let exe = t.path.replace('\\', "/");
        let named = (1..=80).contains(&t.name.chars().count()) && !t.name.chars().any(char::is_control);
        let Ok(args) = clean_args(&t.arguments) else { continue };
        if !named || exe.contains(':') || resolve_exe(dir, &exe).is_none() || out.iter().any(|o| o.exe.eq_ignore_ascii_case(&exe) && o.args == args) {
            continue;
        }
        let cwd = hex_sources::gog::inside(dir, &t.working_dir).filter(|d| d.is_dir());
        out.push(NamedStart { name: t.name, primary: t.primary && out.is_empty(), exe, args, cwd });
        if out.len() == MAX_STARTS {
            break;
        }
    }
    if out.len() < 2 {
        out.clear();
    }
    out
}

/// The folder GOG starts the chosen program in: that of the listed start with this program whose arguments stand in front.
fn named_cwd(starts: Vec<NamedStart>, exe: &str, args: &[String]) -> Option<PathBuf> {
    let fits = starts.into_iter().filter(|s| s.exe.eq_ignore_ascii_case(exe) && args.starts_with(&split_args(&s.args)));
    fits.max_by_key(|s| s.args.len()).and_then(|s| s.cwd)
}

fn pct(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

/// Arguments reach the game without a chosen exe: Steam passes them on, and so does a start of the game's own file.
pub(crate) fn args_direct(state: &AppState, g: &Game) -> bool {
    g.source == Source::Steam
        || (g.source == Source::Custom && state.store.lock().map(|s| s.custom_def(&g.id).is_some_and(|d| d.is_exe())).unwrap_or(false))
        || (!client_starts(g.source)
            && matches!(state.sources.iter().find(|s| s.id() == g.source).and_then(|s| s.launch_cmd(g).ok()), Some(LaunchCmd::Exe { .. })))
}

/// Stores whose client is an exe called with the game's name: arguments cannot be passed on to the game.
fn client_starts(s: Source) -> bool {
    matches!(s, Source::Riot | Source::BattleNet | Source::Rockstar | Source::Xbox | Source::Prism)
}

/// The command to run for this game once the user's options are applied. Without a chosen exe, arguments reach Steam
/// (`steam://run/<id>//<args>/`) and direct launches; launchers that start games through a URI cannot take them.
pub fn apply(cmd: LaunchCmd, game: &Game, o: &Opts) -> LaunchCmd {
    // Windows starts a packaged game by its app id: no other exe, and arguments would go to Explorer
    if game.source == Source::Xbox {
        return cmd;
    }
    if let (Some(rel), Some(dir)) = (o.exe.as_deref().filter(|_| PICKS_EXE), game.install_dir.as_deref()) {
        if let Some(exe) = resolve_exe(dir, rel) {
            let args = split_args(&o.args);
            let listed = if game.source == Source::Gog { named_cwd(named_starts(dir, game.native_id()), rel, &args) } else { None };
            let cwd = listed.as_deref().or(exe.parent()).map(|p| p.to_string_lossy().into_owned());
            return LaunchCmd::Exe { exe: exe.to_string_lossy().into_owned(), args, cwd };
        }
    }
    let text = args_text(game, o);
    let args = split_args(&text);
    if args.is_empty() {
        return cmd;
    }
    match cmd {
        // the client starts the game: these arguments would reach the client
        cmd if client_starts(game.source) => cmd,
        // itch.io's tool starts the game: these arguments would reach the tool
        LaunchCmd::Exe { args: ref base, .. } if game.source == Source::Itch && base.iter().any(|a| a == "launch") => cmd,
        LaunchCmd::Exe { exe, args: mut base, cwd } => {
            base.extend(args);
            LaunchCmd::Exe { exe, args: base, cwd }
        }
        LaunchCmd::Uri { uri } => match uri.strip_prefix("steam://rungameid/") {
            Some(id) if id.chars().all(|c| c.is_ascii_digit()) => LaunchCmd::Uri { uri: format!("steam://run/{id}//{}/", pct(&text)) },
            _ => LaunchCmd::Uri { uri },
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Manage {
    Verify,
    Uninstall,
}

fn safe_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

/// Launcher URI for verify / uninstall, where the launcher has one. Steam does both directly; GOG Galaxy opens the game's
/// own page (its "Manage installation" menu has both). The others: `manage_cmd`.
pub fn manage_uri(source: Source, native_id: &str, what: Manage) -> Option<String> {
    if !safe_id(native_id) {
        return None;
    }
    match source {
        Source::Steam if native_id.chars().all(|c| c.is_ascii_digit()) => Some(match what {
            Manage::Verify => format!("steam://validate/{native_id}"),
            Manage::Uninstall => format!("steam://uninstall/{native_id}"),
        }),
        Source::Gog if native_id.chars().all(|c| c.is_ascii_digit()) => Some(format!("goggalaxy://openGameView/{native_id}")),
        _ => None,
    }
}

/// The client asks right away and removes the game itself; the others open a page with the button.
pub(crate) fn asks_itself(s: Source) -> bool {
    matches!(s, Source::Steam | Source::Epic | Source::Ubisoft | Source::Rockstar | Source::VkPlay | Source::Wargaming | Source::Lesta | Source::Humble)
}

/// The command behind verify / uninstall: a launcher link, the store's own uninstaller, or the game's page in Windows settings for an
/// Xbox / Store game.
pub(crate) fn manage_cmd(g: &Game, what: Manage) -> Option<LaunchCmd> {
    let (source, native_id) = (g.source, g.native_id());
    match (source, what) {
        (Source::Epic, Manage::Uninstall) => hex_sources::epic::uninstall_cmd(g),
        (Source::Riot, Manage::Uninstall) => hex_sources::riot::uninstall_cmd(native_id),
        (Source::BattleNet, Manage::Uninstall) => hex_sources::battlenet::uninstall_cmd(native_id),
        (Source::Ea, Manage::Uninstall) => hex_sources::ea::uninstall_cmd(g.install_dir.as_deref()?),
        (Source::Xbox, Manage::Uninstall) => hex_sources::xbox::uninstall_cmd(native_id),
        // without Galaxy its links open nothing: the game's own uninstaller, and no file check
        (Source::Gog, _) if !hex_sources::gog::GogSource::galaxy_installed() => match what {
            Manage::Uninstall => hex_sources::gog::GogSource::uninstall_cmd(native_id),
            Manage::Verify => None,
        },
        (Source::Ubisoft, Manage::Uninstall) => hex_sources::ubisoft::uninstall_cmd(native_id),
        (Source::Rockstar, Manage::Uninstall) => hex_sources::rockstar::uninstall_cmd(native_id),
        (Source::VkPlay, Manage::Uninstall) => hex_sources::more::vkplay::uninstall_cmd(native_id),
        (Source::Wargaming | Source::Lesta, Manage::Uninstall) => hex_sources::more::wargaming::uninstall_cmd(source, native_id),
        (Source::Humble, Manage::Uninstall) => hex_sources::more::humble::uninstall_cmd(native_id),
        (Source::Legacy, Manage::Uninstall) => hex_sources::more::legacy::uninstall_cmd(native_id),
        _ => manage_uri(source, native_id, what).map(LaunchCmd::uri),
    }
}

/// A program that only uninstalls is opened, not the client.
pub(crate) fn own_uninstaller(source: Source) -> bool {
    matches!(source, Source::Legacy | Source::Riot | Source::BattleNet | Source::Ea)
        || source == Source::Gog && !hex_sources::gog::GogSource::galaxy_installed()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchInfo {
    pub args: String,
    pub exe: Option<String>,
    /// Executables found in the install folder (the picker's list).
    pub exes: Vec<String>,
    /// The starts GOG lists by name; empty when there is only one.
    pub tasks: Vec<NamedStart>,
    /// Arguments reach the game without a chosen exe (Steam, direct launches).
    pub args_direct: bool,
    pub can_verify: bool,
    pub can_uninstall: bool,
    /// The launcher opens the game's own page instead of doing it at once.
    pub manage_opens_page: bool,
    /// An uninstaller does it (a GOG game without Galaxy, Riot, Battle.net, EA).
    pub own_uninstaller: bool,
    /// The game has a pre-launcher that can be skipped with this argument, and arguments reach it.
    pub skip_arg: Option<String>,
    pub skip_launcher: bool,
    /// GOG Galaxy is here and could start this game (the switch `gogGalaxy` makes sense).
    pub galaxy: bool,
}

fn game_of(state: &AppState, id: &str) -> CmdResult<Game> {
    state.store.lock().map_err(|e| e.to_string())?.game(id).ok_or_else(|| "unknown game".to_string())
}

#[tauri::command]
pub async fn get_launch_options(app: AppHandle, id: String) -> CmdResult<LaunchInfo> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let g = game_of(&state, &id)?;
        let o = state.launch_opts.get(&id).unwrap_or_default();
        // These start from their own file: no other exe to pick, no folder scan.
        let own_file = matches!(
            g.source,
            Source::Custom
                | Source::Xbox
                | Source::Prism
                | Source::Hydra
                | Source::Thirdparty
                | Source::Emulators
                | Source::Heroic
                | Source::Lutris
                | Source::Crossover
        );
        let dir = g.install_dir.as_deref().filter(|d| PICKS_EXE && !g.away && d.is_dir() && !own_file);
        let exes = dir.map(list_exes).unwrap_or_default();
        let tasks = dir.filter(|_| g.source == Source::Gog).map(|d| named_starts(d, g.native_id())).unwrap_or_default();
        let direct = args_direct(&state, &g);
        let uninstall = manage_cmd(&g, Manage::Uninstall).is_some();
        let skip = g.install_dir.as_deref().filter(|_| direct && !own_file).and_then(skip_arg).map(str::to_string);
        Ok(LaunchInfo {
            skip_arg: skip,
            skip_launcher: o.skip_launcher,
            args: o.args,
            exe: o.exe,
            exes,
            tasks,
            args_direct: direct,
            can_verify: g.is_ready() && manage_cmd(&g, Manage::Verify).is_some(),
            can_uninstall: g.is_ready() && (uninstall || crate::itch::has(&app, &id) || hex_sources::heroic::is_own(g.source, g.native_id())),
            manage_opens_page: !asks_itself(g.source),
            own_uninstaller: uninstall && own_uninstaller(g.source),
            galaxy: crate::gogstart::can(&g).is_some(),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command(async)]
pub fn set_launch_options(state: State<'_, AppState>, id: String, args: String, exe: Option<String>, skip: Option<bool>) -> CmdResult<()> {
    // Without `skip` (an older page) the stored choice stays.
    let old = state.launch_opts.get(&id).unwrap_or_default();
    let skip_launcher = skip.unwrap_or(old.skip_launcher);
    let g = game_of(&state, &id)?;
    let args = clean_args(&args)?;
    let exe = match exe.filter(|e| !e.trim().is_empty()) {
        Some(e) => {
            let dir = g.install_dir.as_deref().ok_or("game has no install folder")?;
            resolve_exe(dir, &e).ok_or("not an executable of this game")?;
            Some(e.replace('\\', "/"))
        }
        None => None,
    };
    state.launch_opts.set(&id, Opts { args, exe, skip_launcher, mods: old.mods })
}

fn manage(app: &tauri::AppHandle, state: &AppState, id: &str, what: Manage) -> CmdResult<()> {
    let g = game_of(state, id)?;
    if !g.is_ready() {
        return Err("game is not installed, or its drive is not connected".into());
    }
    if what == Manage::Uninstall && state.launch.is_active(id) {
        return Err("the game is running".into());
    }
    let cmd = manage_cmd(&g, what).ok_or("this launcher has no such link")?;
    let why = match what {
        Manage::Verify => crate::prompts::watch::Why::Verify,
        Manage::Uninstall => crate::prompts::watch::Why::Uninstall,
    };
    crate::prompts::expect(app, g.source, Some(id), why);
    state.launch.run_untracked(&cmd).map_err(|e| e.to_string())
}

/// Steam's own window for one game: its branch, language and add-ons. The page name is in Steam's program, the link is not documented.
fn properties_uri(g: &Game) -> Option<String> {
    let id = g.native_id();
    (g.source == Source::Steam && (1..=10).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit())).then(|| format!("steam://gameproperties/{id}"))
}

#[tauri::command(async)]
pub fn steam_properties(app: tauri::AppHandle, state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let g = game_of(&state, &id)?;
    let uri = properties_uri(&g).filter(|_| g.is_ready()).ok_or("not an installed Steam game")?;
    crate::prompts::expect(&app, g.source, Some(&id), crate::prompts::watch::Why::Open);
    state.launch.run_untracked(&LaunchCmd::uri(uri)).map_err(|e| e.to_string())
}

/// Asks the game's launcher to verify the game files.
#[tauri::command(async)]
pub fn game_verify(app: tauri::AppHandle, state: State<'_, AppState>, id: String) -> CmdResult<()> {
    manage(&app, &state, &id, Manage::Verify)
}

/// Asks the game's launcher to uninstall the game. The launcher confirms with the user. An itch.io game Hex installed is deleted
/// here, with butler, and the Mac version of an Epic game with legendary; the UI has asked before.
#[tauri::command(async)]
pub fn game_uninstall(app: AppHandle, state: State<'_, AppState>, id: String) -> CmdResult<()> {
    if crate::itch::has(&app, &id) {
        return crate::itch::uninstall(&app, &id);
    }
    let g = game_of(&state, &id)?;
    if hex_sources::heroic::is_own(g.source, g.native_id()) {
        if state.launch.is_active(&id) {
            return Err("the game is running".into());
        }
        crate::downloads::epic_uninstall(&app, g.native_id())?;
        tauri::async_runtime::spawn(async move {
            let _ = crate::commands::refresh(app).await;
        });
        return Ok(());
    }
    manage(&app, &state, &id, Manage::Uninstall)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_core::ScannedGame;

    fn game(source: Source, native: &str, dir: Option<&Path>) -> Game {
        let mut s = ScannedGame::new(source, native, "G", true);
        s.install_dir = dir.map(Path::to_path_buf);
        Game::merge(s, &hex_core::UserState::default())
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-test-lo-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn split_keeps_quotes_together() {
        assert_eq!(split_args(r#"-windowed  -w 1920 "+map my map" ''"#), vec!["-windowed", "-w", "1920", "+map my map", "''"]);
        assert_eq!(split_args(r#"a "" b"#), vec!["a", "", "b"]);
        assert!(split_args("   ").is_empty());
    }

    #[test]
    fn args_must_be_one_line() {
        assert!(clean_args("-a\n-b").is_err());
        assert_eq!(clean_args("  -novid ").unwrap(), "-novid");
        assert!(clean_args(&"x".repeat(1001)).is_err());
    }

    #[test]
    fn steam_arguments_go_through_the_run_uri() {
        let g = game(Source::Steam, "730", None);
        let o = Opts { args: "-novid +fps_max 144".into(), exe: None, ..Default::default() };
        assert_eq!(apply(LaunchCmd::uri("steam://rungameid/730"), &g, &o), LaunchCmd::uri("steam://run/730//-novid%20%2Bfps_max%20144/"));
        let none = Opts::default();
        assert_eq!(apply(LaunchCmd::uri("steam://rungameid/730"), &g, &none), LaunchCmd::uri("steam://rungameid/730"));
    }

    #[test]
    fn other_launchers_keep_their_uri_but_exe_launches_take_args() {
        let g = game(Source::Epic, "Sugar", None);
        let o = Opts { args: "-x".into(), exe: None, ..Default::default() };
        let epic = LaunchCmd::uri("com.epicgames.launcher://apps/Sugar?action=launch&silent=true");
        assert_eq!(apply(epic.clone(), &g, &o), epic);
        let direct = apply(LaunchCmd::exe("a.exe", vec!["-base".into()]), &g, &o);
        assert_eq!(direct, LaunchCmd::exe("a.exe", vec!["-base".into(), "-x".into()]));
        for s in [Source::Riot, Source::BattleNet, Source::Rockstar, Source::Prism] {
            let client = LaunchCmd::exe("client.exe", vec!["--start".into()]);
            assert_eq!(apply(client.clone(), &game(s, "a", None), &o), client, "{s:?}: not for the client");
        }
    }

    #[test]
    fn chosen_exe_must_live_in_the_install_folder() {
        let d = tmp("exe");
        std::fs::create_dir_all(d.join("bin")).unwrap();
        std::fs::write(d.join("bin").join("Game64.exe"), b"x").unwrap();
        std::fs::write(d.join("unins000.exe"), b"x").unwrap();
        std::fs::write(d.join("readme.txt"), b"x").unwrap();
        assert_eq!(list_exes(&d), vec!["bin/Game64.exe"]);
        assert!(resolve_exe(&d, "bin/Game64.exe").is_some());
        assert!(resolve_exe(&d, "../evil.exe").is_none());
        assert!(resolve_exe(&d, "C:/Windows/notepad.exe").is_none());
        assert!(resolve_exe(&d, "readme.txt").is_none());
        assert!(resolve_exe(&d, "bin/missing.exe").is_none());
        let g = game(Source::Steam, "5", Some(&d));
        if !PICKS_EXE {
            let o = Opts { exe: Some("bin/Game64.exe".into()), ..Default::default() };
            assert_eq!(apply(LaunchCmd::uri("steam://rungameid/5"), &g, &o), LaunchCmd::uri("steam://rungameid/5"));
            return;
        }
        let o = Opts { args: "-dx11".into(), exe: Some("bin/Game64.exe".into()), ..Default::default() };
        match apply(LaunchCmd::uri("steam://rungameid/5"), &g, &o) {
            LaunchCmd::Exe { exe, args, cwd } => {
                assert!(exe.ends_with("Game64.exe"));
                assert_eq!(args, vec!["-dx11"]);
                assert!(cwd.unwrap().ends_with("bin"));
            }
            other => panic!("{other:?}"),
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn starts_gog_lists_by_name() {
        let d = tmp("starts");
        std::fs::create_dir_all(d.join("bin")).unwrap();
        for f in ["Racer.exe", "bin/setup.exe", "readme.txt"] {
            std::fs::write(d.join(f), b"x").unwrap();
        }
        let put = |tasks: serde_json::Value| {
            std::fs::write(d.join("goggame-11.info"), serde_json::json!({ "gameId": "11", "playTasks": tasks }).to_string()).unwrap();
        };
        let names = || named_starts(&d, "11").into_iter().map(|s| (s.name, s.exe, s.args, s.primary)).collect::<Vec<_>>();
        let start = |name: &str, exe: &str, args: &str, primary| (name.to_string(), exe.to_string(), args.to_string(), primary);
        let good = [
            serde_json::json!({ "type": "FileTask", "name": "DirectX 12", "path": "Racer.exe", "arguments": "-dx12 -big", "workingDir": "bin" }),
            serde_json::json!({ "type": "FileTask", "name": "Settings", "path": "bin\\setup.exe", "workingDir": "..\\x" }),
            serde_json::json!({ "name": "Racer", "path": "Racer.exe", "isPrimary": true, "category": "game" }),
        ];
        put(good.clone().into());
        let want =
            [start("Racer", "Racer.exe", "", true), start("DirectX 12", "Racer.exe", "-dx12 -big", false), start("Settings", "bin/setup.exe", "", false)];
        assert_eq!(names(), want);
        // nothing of these is offered
        let bad = [
            serde_json::json!({ "type": "URLTask", "name": "Manual", "path": "Racer.exe", "link": "https://example.com" }),
            serde_json::json!({ "name": "Out", "path": "..\\Racer.exe" }),
            serde_json::json!({ "name": "Absolute", "path": "C:\\Windows\\notepad.exe" }),
            serde_json::json!({ "name": "Stream", "path": "Racer.exe:x.exe" }),
            serde_json::json!({ "name": "Not there", "path": "none.exe" }),
            serde_json::json!({ "name": "Text", "path": "readme.txt" }),
            serde_json::json!({ "name": "Hidden", "path": "Racer.exe", "arguments": "-h", "isHidden": true }),
            serde_json::json!({ "name": "", "path": "Racer.exe", "arguments": "-n" }),
            serde_json::json!({ "name": "x".repeat(81), "path": "Racer.exe", "arguments": "-l" }),
            serde_json::json!({ "name": "Lines", "path": "Racer.exe", "arguments": "-a\n-b" }),
            serde_json::json!({ "name": "Again", "path": "racer.exe", "arguments": "-dx12 -big" }),
        ];
        put(good.iter().chain(&bad).cloned().collect::<Vec<_>>().into());
        assert_eq!(names().len(), if hex_platform::files::ignores_case(hex_platform::Os::current()) { 3 } else { names().len() });
        assert!(names().iter().all(|n| want.contains(n)));
        put(bad.into());
        assert!(names().is_empty(), "one that is left is no choice");
        put((0..30).map(|i| serde_json::json!({ "name": format!("{i}"), "path": "Racer.exe", "arguments": format!("-n {i}") })).collect::<Vec<_>>().into());
        assert_eq!(names().len(), MAX_STARTS);

        // the folder a start is run in
        put(good.into());
        let g = game(Source::Gog, "11", Some(&d));
        let run = |g: &Game, exe: &str, args: &str| {
            let o = Opts { args: args.into(), exe: Some(exe.into()), ..Default::default() };
            match apply(LaunchCmd::exe("auto.exe", vec![]), g, &o) {
                LaunchCmd::Exe { exe, args, cwd } => {
                    (PathBuf::from(exe).file_name().unwrap().to_string_lossy().into_owned(), args.len(), cwd.map(PathBuf::from))
                }
                other => panic!("{other:?}"),
            }
        };
        if PICKS_EXE {
            assert_eq!(run(&g, "Racer.exe", "-dx12 -big -mine"), ("Racer.exe".into(), 3, Some(d.join("bin"))));
            assert_eq!(run(&g, "Racer.exe", "-mine"), ("Racer.exe".into(), 1, Some(d.clone())));
            assert_eq!(run(&g, "bin/setup.exe", ""), ("setup.exe".into(), 0, Some(d.join("bin"))), "a folder outside the game is not used");
            assert_eq!(run(&game(Source::Steam, "11", Some(&d)), "Racer.exe", "-dx12 -big").2, Some(d.clone()));
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn pre_launcher_skip_argument_goes_in_front_of_the_users_arguments() {
        let d = tmp("skip");
        std::fs::write(d.join("REDprelauncher.exe"), b"x").unwrap();
        assert_eq!(skip_arg(&d), Some("--launcher-skip"));
        let g = game(Source::Steam, "1091500", Some(&d));
        let o = Opts { args: "-skipStartScreen".into(), skip_launcher: true, ..Default::default() };
        assert!(asks_steam(&g, &o));
        assert_eq!(apply(LaunchCmd::uri("steam://rungameid/1091500"), &g, &o), LaunchCmd::uri("steam://run/1091500//--launcher-skip%20-skipStartScreen/"));
        let o = Opts { skip_launcher: true, ..Default::default() };
        assert!(!o.is_empty());
        assert_eq!(apply(LaunchCmd::uri("steam://rungameid/1091500"), &g, &o), LaunchCmd::uri("steam://run/1091500//--launcher-skip/"));
        // typed by hand already: not twice; off: the plain Steam link
        let o = Opts { args: "--launcher-skip".into(), skip_launcher: true, ..Default::default() };
        assert_eq!(apply(LaunchCmd::uri("steam://rungameid/1091500"), &g, &o), LaunchCmd::uri("steam://run/1091500//--launcher-skip/"));
        assert_eq!(apply(LaunchCmd::uri("steam://rungameid/1091500"), &g, &Opts::default()), LaunchCmd::uri("steam://rungameid/1091500"));
        // Larian's launcher; a folder without a known pre-launcher gets nothing
        let l = tmp("skip-larian");
        std::fs::create_dir_all(l.join("Launcher")).unwrap();
        std::fs::write(l.join("Launcher").join("LariLauncher.exe"), b"x").unwrap();
        assert_eq!(skip_arg(&l), Some("--skip-launcher"));
        let n = tmp("skip-none");
        assert_eq!(skip_arg(&n), None);
        let g = game(Source::Steam, "377160", Some(&n));
        assert!(!asks_steam(&g, &Opts { skip_launcher: true, ..Default::default() }), "no pre-launcher left: Steam asks nothing");
        let mods = |m: &str| Opts { mods: Some(m.into()), ..Default::default() };
        assert!(asks_steam(&g, &mods("off")) && !asks_steam(&g, &mods("mo2||Main")), "mods as arguments are asked about, another program is not");
        assert_eq!(
            apply(LaunchCmd::uri("steam://rungameid/377160"), &g, &Opts { skip_launcher: true, ..Default::default() }),
            LaunchCmd::uri("steam://rungameid/377160")
        );
        for x in [d, l, n] {
            let _ = std::fs::remove_dir_all(x);
        }
    }

    #[test]
    fn manage_links() {
        assert_eq!(manage_uri(Source::Steam, "730", Manage::Verify).as_deref(), Some("steam://validate/730"));
        assert_eq!(manage_uri(Source::Steam, "730", Manage::Uninstall).as_deref(), Some("steam://uninstall/730"));
        assert_eq!(manage_uri(Source::Gog, "1207658930", Manage::Verify).as_deref(), Some("goggalaxy://openGameView/1207658930"));
        assert_eq!(manage_uri(Source::Steam, "7 30&x", Manage::Verify), None);
        assert_eq!(manage_uri(Source::Steam, "abc", Manage::Verify), None);
        assert_eq!(manage_uri(Source::Epic, "Sugar", Manage::Verify), None);
        assert_eq!(manage_cmd(&game(Source::Ubisoft, "5059", None), Manage::Uninstall), Some(LaunchCmd::uri("uplay://uninstall/5059")));
        assert_eq!(manage_cmd(&game(Source::Ubisoft, "5059", None), Manage::Verify), None);
    }

    #[test]
    fn steams_window_opens_for_steam_games_only() {
        assert_eq!(properties_uri(&game(Source::Steam, "730", None)).as_deref(), Some("steam://gameproperties/730"));
        for bad in ["", "73a", "730/x", "12345678901"] {
            assert_eq!(properties_uri(&game(Source::Steam, bad, None)), None, "{bad}");
        }
        assert_eq!(properties_uri(&game(Source::Gog, "730", None)), None);
    }

    #[test]
    fn prefs_roundtrip_and_empty_removes() {
        let d = tmp("prefs");
        let p = Prefs::open(&d);
        p.set("steam:1", Opts { args: "-a".into(), exe: None, ..Default::default() }).unwrap();
        assert_eq!(Prefs::open(&d).get("steam:1").unwrap().args, "-a");
        p.set("steam:1", Opts::default()).unwrap();
        assert!(Prefs::open(&d).get("steam:1").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }
}
