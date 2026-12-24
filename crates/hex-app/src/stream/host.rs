//! This PC as the one that is played from: single games in the list of apps of Sunshine, Apollo or Vibepollo, beside the "Hex Launcher"
//! entry (`vibepollo.rs`, which owns the file, its backup and the administrator step).
//!
//! A game's entry starts Hex with `--big-screen --play=<id>`, so the game starts as from its tile (options, licence, play time), and
//! the end of the stream closes Hex. Such entries exist only together with the "Hex Launcher" entry: another PC takes that one as the sign
//! that the time is recorded here (`stream::counts_here`).

use crate::state::AppState;
use crate::vibepollo::{self, FLAG_BIG, FLAG_CLOSE};
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

type CmdResult<T> = Result<T, String>;

pub const FLAG_PLAY: &str = "--play=";
/// A start Hex made itself, after an update. It hands on what it was started with, and a game asked for back then has been played long ago.
pub const FLAG_AGAIN: &str = "--again";
/// The same for a restart in place, which cannot change the arguments.
const ENV_AGAIN: &str = "HEX_AGAIN";
/// More would be a second library, and the list has to fit on a command line for the administrator step.
pub const MAX_GAMES: usize = 40;
const MAX_TITLE: usize = 80;
const COVERS: &str = "stream-covers";

/// One game to put on the list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub title: String,
    /// A PNG in Hex's data folder.
    pub cover: Option<String>,
}

/// An id that can stand on a command line as it is. The hosts expand `$(NAME)` and split at spaces and quotes.
pub fn good_id(id: &str) -> bool {
    id.len() <= 160 && hex_store::libdata::good_id(id) && id.chars().all(|c| c.is_ascii_alphanumeric() || ":._-!+{}".contains(c))
}

/// The game a start of Hex asks for.
pub fn wanted(args: &[String]) -> Option<String> {
    args.iter().skip(1).find_map(|a| a.strip_prefix(FLAG_PLAY)).filter(|i| good_id(i)).map(str::to_string)
}

/// The page asks `get_launch_mode` for the game: it may still be loading, or wait for the PIN.
pub const EVENT_ASKED: &str = "play-asked";

/// Kept until the page asks for it.
static PENDING: Mutex<Option<String>> = Mutex::new(None);

/// A game waits for the page.
pub fn waiting() -> bool {
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// This process has just begun.
pub fn ask_at_start(args: &[String]) {
    let again = std::env::var_os(ENV_AGAIN).is_some();
    // not for what is started from here
    std::env::remove_var(ENV_AGAIN);
    if let Some(id) = first_wanted(args, again) {
        ask(&[String::new(), format!("{FLAG_PLAY}{id}")]);
    }
}

fn first_wanted(args: &[String], again: bool) -> Option<String> {
    wanted(args).filter(|_| !again && !vibepollo::has_flag(args, FLAG_AGAIN))
}

/// Call before `AppHandle::restart`. A game that still waits (for the PIN) goes with it.
pub fn before_restart() {
    if !waiting() {
        std::env::set_var(ENV_AGAIN, "1");
    }
}

pub fn ask(args: &[String]) {
    if let Some(id) = wanted(args) {
        *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(id);
    }
}

pub fn take() -> Option<String> {
    // it waits for the PIN too; what may start is decided where every game starts (`family::may_start`)
    if crate::family::is_locked() {
        return None;
    }
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// The game of an entry Hex made.
pub fn id_of(e: &Value) -> Option<String> {
    let (_, rest) = e.get("cmd")?.as_str()?.split_once(&format!(" {FLAG_BIG} {FLAG_PLAY}"))?;
    Some(rest.trim().to_string()).filter(|i| good_id(i))
}

fn checked(e: &Entry) -> CmdResult<()> {
    let title_ok = !e.title.trim().is_empty() && e.title.chars().count() <= MAX_TITLE && !e.title.chars().any(char::is_control);
    // the host reads the picture as the system: never from a network share
    let cover_ok = e.cover.as_deref().is_none_or(|c| {
        Path::new(c).is_absolute() && c.ends_with(".png") && !c.starts_with("\\\\") && !c.starts_with("//") && c.len() < 400 && !c.chars().any(char::is_control)
    });
    (good_id(&e.id) && title_ok && cover_ok).then_some(()).ok_or_else(|| "failed".into())
}

/// Vibepollo and Apollo keep what they know of an app by this id: the same for a game each time.
fn uuid_of(id: &str) -> String {
    let h = id.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("7E3D9A52-0C4B-4F61-{:04X}-{:012X}", h >> 48, h & 0xffff_ffff_ffff)
}

fn build(e: &Entry, exe: &Path) -> Value {
    let quoted = format!("\"{}\"", exe.display());
    json!({
        "name": e.title,
        "cmd": format!("{quoted} {FLAG_BIG} {FLAG_PLAY}{}", e.id),
        "working-dir": exe.parent().map(|p| p.display().to_string()).unwrap_or_default(),
        "image-path": e.cover.clone().unwrap_or_default(),
        "auto-detach": true,
        "wait-all": true,
        "exclude-global-prep-cmd": false,
        "elevated": false,
        "prep-cmd": [{ "do": "", "elevated": false, "undo": format!("{quoted} {FLAG_CLOSE}") }],
        "uuid": uuid_of(&e.id),
    })
}

/// Makes the games of Hex on the list exactly `want`. Entries of others are not touched, keys the user added to ours stay.
pub fn set_games(config_dir: &Path, exe: &Path, want: &[Entry]) -> CmdResult<()> {
    if want.len() > MAX_GAMES {
        return Err("tooMany".into());
    }
    want.iter().try_for_each(checked)?;
    if !want.is_empty() && !vibepollo::is_installed(config_dir) {
        return Err("failed".into());
    }
    let file = config_dir.join("apps.json");
    let mut v = vibepollo::read_apps(&file)?;
    let before = v.clone();
    let apps = v.get_mut("apps").and_then(Value::as_array_mut).ok_or("failed")?;
    let mut left: Vec<&Entry> = want.iter().collect();
    apps.retain_mut(|a| {
        let Some(id) = id_of(a) else { return true };
        let Some(i) = left.iter().position(|e| e.id == id) else { return false };
        if let (Some(old), Value::Object(new)) = (a.as_object_mut(), build(left.remove(i), exe)) {
            old.extend(new);
        }
        true
    });
    apps.extend(left.into_iter().map(|e| build(e, exe)));
    if v == before {
        return Ok(());
    }
    vibepollo::write_apps(&file, &v)
}

/// Ids of the games on the list.
pub fn games_on(config_dir: &Path) -> Vec<String> {
    let v = vibepollo::read_apps(&config_dir.join("apps.json")).unwrap_or_default();
    v.get("apps").and_then(Value::as_array).map(|a| a.iter().filter_map(id_of).collect()).unwrap_or_default()
}

/// The host keeps its list somewhere else (`file_apps` in `sunshine.conf`): Hex leaves it alone.
pub fn own_list(config_dir: &Path) -> bool {
    let text = std::fs::read_to_string(config_dir.join("sunshine.conf")).unwrap_or_default();
    let set = text.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == "file_apps").map(|(_, v)| v.trim().to_string());
    set.filter(|v| !v.is_empty()).is_some_and(|v| config_dir.join(v) != config_dir.join("apps.json"))
}

pub fn pack(want: &[Entry]) -> CmdResult<String> {
    let s = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(serde_json::to_vec(want).map_err(|e| e.to_string())?);
    // Windows takes 32767 characters, the path of the program included
    (s.len() < 30_000).then_some(s).ok_or_else(|| "tooMany".into())
}

pub fn unpack(s: &str) -> CmdResult<Vec<Entry>> {
    let b = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(s).map_err(|e| e.to_string())?;
    serde_json::from_slice(&b).map_err(|e| e.to_string())
}

/// The picture of a game as the PNG the hosts want.
fn cover(dir: &Path, id: &str, src: Option<PathBuf>) -> Option<String> {
    let dest = dir.join(format!("{}.png", uuid_of(id)));
    hex_store::images::png_cover(&src?, &dest, 600).ok()?;
    Some(dest.to_string_lossy().into_owned())
}

fn short(title: &str) -> String {
    title.chars().filter(|c| !c.is_control()).take(MAX_TITLE).collect::<String>().trim().to_string()
}

/// Those of `ids` that may stand on the list: installed and not hidden, whatever the page asked for.
fn listed(st: &hex_store::Store, ids: &[String]) -> Vec<(String, String, Option<PathBuf>)> {
    let may = st.listable_installed();
    ids.iter().filter(|i| good_id(i) && may.contains(i)).filter_map(|i| st.game(i)).map(|g| (g.id, g.title, g.cover)).collect()
}

fn entries(app: &AppHandle, ids: &[String]) -> CmdResult<(PathBuf, Vec<Entry>)> {
    let state = app.state::<AppState>();
    let (dir, games) = {
        let st = state.store.lock().map_err(|e| e.to_string())?;
        let games = listed(&st, ids);
        (st.paths().root.join(COVERS), games)
    };
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok((dir.clone(), games.into_iter().map(|(id, title, c)| Entry { cover: cover(&dir, &id, c), title: short(&title), id }).collect()))
}

/// Puts exactly these games on the host's list. On Windows this may show the administrator question.
#[tauri::command]
pub async fn stream_host_games(app: AppHandle, ids: Vec<String>) -> CmdResult<vibepollo::VpResult> {
    crate::sync::blocking(move || {
        if ids.len() > MAX_GAMES {
            return Err("tooMany".into());
        }
        let (dir, want) = entries(&app, &ids)?;
        let r = vibepollo::apply_games(&want);
        // pictures of games that are not on the list (any more)
        let keep = r.as_ref().ok().map(|r| r.status.games.iter().map(|i| format!("{}.png", uuid_of(i))).collect::<Vec<_>>());
        if let (Some(keep), Ok(rd)) = (keep, std::fs::read_dir(&dir)) {
            for e in rd.flatten().filter(|e| !keep.contains(&e.file_name().to_string_lossy().into_owned())) {
                let _ = std::fs::remove_file(e.path());
            }
        }
        r
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = if cfg!(windows) { r"C:\Program Files\Hex Launcher\hex-launcher.exe" } else { "/opt/hex/hex-launcher" };

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-test-sh-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("apps.json"), r#"{"apps":[{"name":"Desktop"},{"name":"Hades","cmd":"hades.exe"}],"env":{}}"#).unwrap();
        d
    }
    fn e(id: &str, title: &str) -> Entry {
        Entry { id: id.into(), title: title.into(), cover: None }
    }
    fn names(d: &Path) -> Vec<String> {
        let v = vibepollo::read_apps(&d.join("apps.json")).unwrap();
        v["apps"].as_array().unwrap().iter().map(|a| a["name"].as_str().unwrap().to_string()).collect()
    }

    #[test]
    fn games_come_with_hex_and_go_with_it() {
        let d = tmp("cycle");
        let exe = Path::new(EXE);
        assert!(set_games(&d, exe, &[e("steam:1", "Hades")]).is_err(), "only beside the Hex entry");
        vibepollo::install_into(&d, exe, b"x").unwrap();
        set_games(&d, exe, &[e("steam:1", "Hades"), e("xbox:A.B_8wekyb!App", "Forza")]).unwrap();
        assert_eq!(names(&d), ["Desktop", "Hades", "Hex Launcher", "Hades", "Forza"], "the user's own Hades stays");
        assert_eq!(games_on(&d), ["steam:1", "xbox:A.B_8wekyb!App"]);
        // the user's own key on ours survives, a dropped game goes
        let mut v = vibepollo::read_apps(&d.join("apps.json")).unwrap();
        v["apps"][4]["gamepad"] = json!("ds4");
        std::fs::write(d.join("apps.json"), v.to_string()).unwrap();
        set_games(&d, exe, &[e("xbox:A.B_8wekyb!App", "Forza 5")]).unwrap();
        let v = vibepollo::read_apps(&d.join("apps.json")).unwrap();
        assert_eq!((v["apps"][3]["name"].as_str(), v["apps"][3]["gamepad"].as_str()), (Some("Forza 5"), Some("ds4")));
        assert_eq!(v["apps"][3]["elevated"], false);
        vibepollo::remove_from(&d).unwrap();
        assert_eq!(names(&d), ["Desktop", "Hades"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_hidden_game_is_not_put_on_the_list() {
        use hex_core::{ScannedGame, Source};
        let d = tmp("hidden");
        let mut st = hex_store::Store::open(hex_store::Paths::new(&d)).unwrap();
        let g = |id: &str, on| ScannedGame::new(Source::Epic, id, format!("Game {id}"), on);
        let info = hex_core::LauncherInfo { installed: true, exe: None };
        st.apply_scan(vec![hex_sources::ScanReport { source: Source::Epic, info, result: Ok(vec![g("a", true), g("b", true), g("c", false)]) }]).unwrap();
        let ids = ["epic:a", "epic:b", "epic:c", "epic:zz"].map(String::from);
        let names = |st: &hex_store::Store| listed(st, &ids).into_iter().map(|x| x.0).collect::<Vec<_>>();
        assert_eq!(names(&st), ["epic:a", "epic:b"]);
        st.set_hidden("epic:a", true).unwrap();
        assert_eq!(names(&st), ["epic:b"], "hidden later: off with the next write");
        drop(st);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn nothing_from_a_library_reaches_a_command_line_unchecked() {
        for bad in ["steam:1 & calc", "steam:$(PATH)", "steam:\"x\"", "steam:1\n", "steam", "custom:а", "a:%PATH%", "x:a/b", "x:a\\b"] {
            assert!(!good_id(bad), "{bad:?}");
        }
        let d = tmp("bad");
        vibepollo::install_into(&d, Path::new(EXE), b"x").unwrap();
        let bad = |x: Entry| assert!(set_games(&d, Path::new(EXE), std::slice::from_ref(&x)).is_err(), "{x:?}");
        bad(e("steam:1 --x", "T"));
        bad(e("steam:1", ""));
        bad(e("steam:1", "a\nb"));
        for c in ["cover.png", "\\\\evil\\share\\a.png", "//evil/a.png", if cfg!(windows) { "C:\\a.exe" } else { "/a.exe" }] {
            bad(Entry { cover: Some(c.into()), ..e("steam:1", "T") });
        }
        assert!(set_games(&d, Path::new(EXE), &vec![e("steam:1", "T"); MAX_GAMES + 1]).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn start_arguments() {
        let a = |s: &[&str]| wanted(&s.iter().map(|x| x.to_string()).collect::<Vec<_>>());
        assert_eq!(a(&["hex", "--big-screen", "--play=steam:570"]).as_deref(), Some("steam:570"));
        assert_eq!(a(&["--play=steam:570"]), None, "the program's own name");
        assert_eq!(a(&["hex", "--play=../../x"]), None);
        // the installer of an update and a restart in place hand on what the old process was started with
        let first = |s: &[&str], again| first_wanted(&s.iter().map(|x| x.to_string()).collect::<Vec<_>>(), again);
        assert_eq!(first(&["hex", "--play=steam:570"], false).as_deref(), Some("steam:570"));
        assert_eq!(first(&["hex", "--play=steam:570"], true), None);
        assert_eq!(first(&["hex", "--play=steam:570", FLAG_AGAIN], false), None);
        let want = vec![Entry { id: "steam:1".into(), title: "Ведьмак".into(), cover: Some("C:\\a.png".into()) }];
        assert_eq!(unpack(&pack(&want).unwrap()).unwrap(), want);
        assert!(unpack("%%%").is_err());
        assert_ne!(uuid_of("steam:1"), uuid_of("steam:2"));
    }

    #[test]
    fn a_list_kept_elsewhere_is_left_alone() {
        let d = tmp("conf");
        assert!(!own_list(&d));
        for (text, own) in [("file_apps = apps.json\n", false), ("port = 1\nfile_apps = /etc/other.json\n", true), ("file_apps =\n", false)] {
            std::fs::write(d.join("sunshine.conf"), text).unwrap();
            assert_eq!(own_list(&d), own, "{text}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
