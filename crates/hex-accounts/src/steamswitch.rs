//! Steam account switcher. Quick switching between the accounts Steam already remembers on this PC; no password is ever read,
//! typed or stored. If Steam needs one it shows its own sign-in window.
//!
//! Where things are: `<Steam>\config\loginusers.vdf` (accounts with remembered logins, persona names, `MostRecent`),
//! `<Steam>\config\avatarcache\<steamid64>.png`, `HKCU\Software\Valve\Steam` (`AutoLoginUser`, `RememberPassword`,
//! `ActiveProcess\ActiveUser`), `steamapps\appmanifest_*.acf` (`LastOwner` = who owns an installed game).
//!
//! Everything that touches the registry or processes sits behind [`SteamEnv`], so tests run on a fake Steam folder and a fake
//! registry. Files are plain `std::fs` under `SteamEnv::root()`. Switch order: Steam is asked to exit (`-shutdown`) and waited for;
//! only then `loginusers.vdf` is edited (a `.bak` is kept, formatting is preserved line by line) and `AutoLoginUser` is set; then
//! Steam is started again (`-silent` if it ran silent). If anything fails after the shutdown, Steam is started again anyway.

use crate::util::STEAM64_BASE;
use serde::Serialize;
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How often a running Steam is asked "are you gone?", and for how long in total (cloud sync can make it slow).
const POLL: Duration = Duration::from_millis(500);
pub const SHUTDOWN_WAIT: Duration = Duration::from_secs(45);
/// A short breath after Steam is gone, before its files are touched.
const SETTLE: Duration = Duration::from_millis(1500);

pub fn is_steam64(s: &str) -> bool {
    s.len() == 17 && s.starts_with("7656119") && s.bytes().all(|b| b.is_ascii_digit())
}

/// The 32-bit account id (what `ActiveUser` holds) of a steamid64.
pub fn account_id(steam_id: &str) -> Option<u32> {
    let n: u64 = steam_id.parse().ok()?;
    n.checked_sub(STEAM64_BASE).and_then(|a| u32::try_from(a).ok())
}

// ---- the accounts

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginUser {
    pub steam_id: String,
    pub account_name: String,
    pub persona: String,
    /// Steam keeps a sign-in token for this account (a switch needs no password).
    pub remembered: bool,
    pub most_recent: bool,
    pub timestamp: i64,
}

impl LoginUser {
    /// What the UI shows: the persona, or the login name when the persona is empty.
    pub fn name(&self) -> &str {
        if self.persona.is_empty() {
            &self.account_name
        } else {
            &self.persona
        }
    }
}

/// Accounts of `loginusers.vdf`, last used first.
pub fn parse_users(text: &str) -> Vec<LoginUser> {
    let Ok(root) = hex_sources::vdf::parse_text(text) else { return Vec::new() };
    let users = root.get("users").unwrap_or(&root);
    let mut out: Vec<LoginUser> = users
        .children()
        .iter()
        .filter(|(id, _)| is_steam64(id))
        .filter_map(|(id, u)| {
            let account_name = u.get_str("AccountName")?.to_string();
            Some(LoginUser {
                steam_id: id.clone(),
                persona: u.get_str("PersonaName").unwrap_or("").to_string(),
                remembered: u.get_str("RememberPassword") == Some("1"),
                most_recent: u.get_str("MostRecent") == Some("1"),
                timestamp: u.get_u64("Timestamp").unwrap_or(0) as i64,
                account_name,
            })
        })
        .collect();
    out.sort_by(|a, b| b.most_recent.cmp(&a.most_recent).then(b.timestamp.cmp(&a.timestamp)));
    out
}

pub fn loginusers_path(root: &Path) -> PathBuf {
    root.join("config").join("loginusers.vdf")
}

pub fn read_users(root: &Path) -> Vec<LoginUser> {
    std::fs::read_to_string(loginusers_path(root)).map(|t| parse_users(&t)).unwrap_or_default()
}

/// Steam's own cached avatar, when it has one.
pub fn avatar_path(root: &Path, steam_id: &str) -> Option<PathBuf> {
    if !is_steam64(steam_id) {
        return None;
    }
    let p = root.join("config").join("avatarcache").join(format!("{steam_id}.png"));
    p.is_file().then_some(p)
}

/// The avatar as a `data:` URL (it is a few KB; the image protocol of the app only serves its own caches). A huge file is ignored.
fn data_url(p: &Path) -> Option<String> {
    use base64::Engine;
    let bytes = std::fs::read(p).ok().filter(|b| !b.is_empty() && b.len() <= 256 * 1024)?;
    Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

/// `appid -> steamid64` of the account that owns each installed game (`LastOwner` of its manifest).
pub fn game_owners(root: &Path) -> BTreeMap<u32, String> {
    let mut out = BTreeMap::new();
    for lib in hex_sources::steam::libraries(root) {
        let Ok(rd) = std::fs::read_dir(lib.join("steamapps")) else { continue };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if !(n.starts_with("appmanifest_") && n.ends_with(".acf")) {
                continue;
            }
            let Ok(t) = std::fs::read_to_string(e.path()) else { continue };
            if let Some((appid, owner)) = parse_owner(&t) {
                out.insert(appid, owner);
            }
        }
    }
    out
}

/// The same for one game: only its own manifest is read. A game that was moved can have an old one left in another library; the last
/// one counts, as in [`game_owners`].
fn owner_in_manifest(root: &Path, appid: u32) -> Option<String> {
    let of = |lib: PathBuf| parse_owner(&std::fs::read_to_string(lib.join("steamapps").join(format!("appmanifest_{appid}.acf"))).ok()?);
    hex_sources::steam::libraries(root).into_iter().rev().filter_map(of).find(|(id, _)| *id == appid).map(|(_, owner)| owner)
}

pub fn parse_owner(manifest: &str) -> Option<(u32, String)> {
    let v = hex_sources::vdf::parse_text(manifest).ok()?;
    let s = v.get("AppState")?;
    let appid = u32::try_from(s.get_u64("appid")?).ok()?;
    let owner = s.get_str("LastOwner")?.trim().to_string();
    is_steam64(&owner).then_some((appid, owner))
}

// ---- the environment

/// Registry and process access. The real one is in the app; tests bring a fake. Never used for files.
pub trait SteamEnv {
    /// The Steam folder (holds `steam.exe`, `config`, `steamapps`).
    fn root(&self) -> PathBuf;
    /// `HKCU\Software\Valve\Steam\AutoLoginUser`.
    fn auto_login_user(&self) -> Option<String>;
    /// `HKCU\...\Steam\ActiveProcess\ActiveUser` (account id, 0 = nobody signed in).
    fn active_account_id(&self) -> u32;
    /// Write `AutoLoginUser = account` and `RememberPassword = 1`.
    fn set_auto_login(&self, account: &str) -> io::Result<()>;
    /// `HKCU\Software\Valve\Steam\RunningAppID`: the game Steam runs now (0 = none), however it was started.
    fn running_app_id(&self) -> u32;
    /// The Steam client process is alive.
    fn running(&self) -> bool;
    /// The running client was started with `-silent` (no window).
    fn started_silent(&self) -> bool;
    /// `steam.exe -shutdown`: Steam closes by itself.
    fn shutdown(&self) -> io::Result<()>;
    /// Start `steam.exe` (with `-silent`).
    fn start(&self, silent: bool) -> io::Result<()>;
    /// Wait; tests do not.
    fn pause(&self, d: Duration);
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SteamAccountView {
    pub steam_id: String,
    pub name: String,
    pub account_name: String,
    pub remembered: bool,
    pub active: bool,
    pub avatar: Option<String>,
    /// Installed games whose manifest says this account owns them (`LastOwner`).
    pub games: u32,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SteamAccountsView {
    /// Steam is installed and has at least one account (the UI hides the feature otherwise).
    pub available: bool,
    pub running: bool,
    pub active: Option<String>,
    pub accounts: Vec<SteamAccountView>,
}

/// Who is signed in now: a running client's `ActiveUser` only; with Steam closed, the configured auto-login, else the most recent account.
pub fn active_user<'a>(env: &dyn SteamEnv, users: &'a [LoginUser]) -> Option<&'a LoginUser> {
    if env.running() {
        // a running client: only its own ActiveUser counts (0 = it waits for a sign-in, nobody is active)
        let id = env.active_account_id();
        return users.iter().find(|u| id != 0 && account_id(&u.steam_id) == Some(id));
    }
    if let Some(name) = env.auto_login_user().filter(|n| !n.is_empty()) {
        if let Some(u) = users.iter().find(|u| u.account_name.eq_ignore_ascii_case(&name)) {
            return Some(u);
        }
    }
    users.iter().find(|u| u.most_recent)
}

pub fn view(env: &dyn SteamEnv) -> SteamAccountsView {
    view_of(env, true)
}

/// Who there is and who is signed in, without pictures and numbers of games: for the question before a start. It reads one small file
/// instead of the manifest of every game.
pub fn view_light(env: &dyn SteamEnv) -> SteamAccountsView {
    view_of(env, false)
}

fn view_of(env: &dyn SteamEnv, full: bool) -> SteamAccountsView {
    let root = env.root();
    let users = read_users(&root);
    if users.is_empty() {
        return SteamAccountsView::default();
    }
    let active = active_user(env, &users).map(|u| u.steam_id.clone());
    let owners = if full { game_owners(&root) } else { BTreeMap::new() };
    SteamAccountsView {
        available: true,
        running: env.running(),
        accounts: users
            .iter()
            .map(|u| SteamAccountView {
                steam_id: u.steam_id.clone(),
                name: u.name().to_string(),
                account_name: u.account_name.clone(),
                remembered: u.remembered,
                active: active.as_deref() == Some(&u.steam_id),
                avatar: full.then(|| avatar_path(&root, &u.steam_id).and_then(|p| data_url(&p))).flatten(),
                games: owners.values().filter(|o| **o == u.steam_id).count() as u32,
            })
            .collect(),
        active,
    }
}

/// The account that owns an installed game, when it is a known local account.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GameOwner {
    pub steam_id: String,
    pub name: String,
    /// It is the account that is signed in now.
    pub active: bool,
    pub remembered: bool,
}

pub fn owner_of(env: &dyn SteamEnv, appid: u32) -> Option<GameOwner> {
    let root = env.root();
    let owner = owner_in_manifest(&root, appid)?;
    let users = read_users(&root);
    let u = users.iter().find(|u| u.steam_id == owner)?;
    let active = active_user(env, &users).is_some_and(|a| a.steam_id == owner);
    Some(GameOwner { steam_id: owner, name: u.name().to_string(), active, remembered: u.remembered })
}

// ---- editing loginusers.vdf

fn eol_of(line: &str) -> &str {
    if line.ends_with("\r\n") {
        "\r\n"
    } else if line.ends_with('\n') {
        "\n"
    } else {
        ""
    }
}

/// `"Key"<ws>"Value"` -> (key, byte range of the value's text).
fn kv(line: &str) -> Option<(&str, std::ops::Range<usize>)> {
    let t = line.trim_start();
    if !t.starts_with('"') {
        return None;
    }
    let base = line.len() - t.len();
    let k_end = t[1..].find('"')? + 1;
    let after = &t[k_end + 1..];
    let v_open = after.find('"')? + k_end + 1;
    let v_close = t[v_open + 1..].find('"')? + v_open + 1;
    Some((&t[1..k_end], base + v_open + 1..base + v_close))
}

/// A line that is only a quoted key (the start of a block).
fn block_key(line: &str) -> Option<&str> {
    let t = line.trim();
    (t.len() >= 2 && t.starts_with('"') && t.ends_with('"') && !t[1..t.len() - 1].contains('"')).then(|| &t[1..t.len() - 1])
}

/// `loginusers.vdf` with `steam_id` marked `MostRecent = 1` (and `AllowAutoLogin = 1` where it already has that key), every other
/// account `MostRecent = 0`. Only those values change; indentation, order, line endings and everything else stay as they are.
/// `None` when the file has no such account or an unexpected shape.
pub fn mark_most_recent(text: &str, steam_id: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len() + 32);
    let mut depth = 0usize;
    let mut user: Option<String> = None;
    let (mut seen_recent, mut last_indent, mut found) = (false, String::from("\t\t"), false);
    let mut last_eol = "\r\n";
    for line in text.split_inclusive('\n') {
        let body = line.trim();
        if body == "{" {
            depth += 1;
            out.push_str(line);
            continue;
        }
        if body == "}" {
            if depth == 2 {
                if let Some(id) = user.take() {
                    if !seen_recent && id == steam_id {
                        // a block without the key gets one, laid out like the lines above it
                        let eol = if line.ends_with('\n') { eol_of(line) } else { last_eol };
                        out.push_str(&format!("{last_indent}\"MostRecent\"\t\t\"1\"{eol}"));
                    }
                }
            }
            depth = depth.saturating_sub(1);
            out.push_str(line);
            continue;
        }
        if depth == 1 {
            if let Some(k) = block_key(line) {
                user = Some(k.to_string());
                seen_recent = false;
                found |= k == steam_id;
            }
        } else if depth == 2 {
            if let (Some(id), Some((key, range))) = (&user, kv(line)) {
                last_indent = line[..line.len() - line.trim_start().len()].to_string();
                if !eol_of(line).is_empty() {
                    last_eol = if line.ends_with("\r\n") { "\r\n" } else { "\n" };
                }
                let new = if key.eq_ignore_ascii_case("MostRecent") {
                    seen_recent = true;
                    Some(if id == steam_id { "1" } else { "0" })
                } else if key.eq_ignore_ascii_case("AllowAutoLogin") && id == steam_id {
                    Some("1")
                } else {
                    None
                };
                if let Some(v) = new {
                    out.push_str(&line[..range.start]);
                    out.push_str(v);
                    out.push_str(&line[range.end..]);
                    continue;
                }
            }
        }
        out.push_str(line);
    }
    if !found || depth != 0 {
        return None;
    }
    // what we wrote must read back as intended
    let users = parse_users(&out);
    (users.iter().any(|u| u.steam_id == steam_id && u.most_recent) && users.iter().filter(|u| u.most_recent).count() == 1).then_some(out)
}

/// `loginusers.vdf` without the block of `steam_id` (Steam forgets that saved sign-in); everything else stays byte for byte.
/// `None` when the account is not there, the shape is unexpected, or the result does not read back as "the same list minus one".
pub fn remove_user(text: &str, steam_id: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let (mut depth, mut skipping, mut found) = (0usize, false, false);
    for line in text.split_inclusive('\n') {
        let body = line.trim();
        if body == "{" {
            depth += 1;
        } else if body == "}" {
            depth = depth.saturating_sub(1);
            if skipping && depth == 1 {
                skipping = false;
                continue;
            }
        } else if depth == 1 && !skipping {
            if let Some(k) = block_key(line) {
                if k == steam_id {
                    skipping = true;
                    found = true;
                    continue;
                }
            }
        }
        if !skipping {
            out.push_str(line);
        }
    }
    if !found || depth != 0 || skipping {
        return None;
    }
    let (before, after) = (parse_users(text), parse_users(&out));
    (after.len() + 1 == before.len() && !after.iter().any(|u| u.steam_id == steam_id)).then_some(out)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForgetError {
    UnknownAccount,
    /// Steam runs: it would write its own list back.
    SteamRunning,
    /// The account Steam signs in with now stays.
    ActiveAccount,
    WriteFailed,
}

impl ForgetError {
    pub fn code(&self) -> &'static str {
        match self {
            ForgetError::UnknownAccount => "unknown-account",
            ForgetError::SteamRunning => "steam-running",
            ForgetError::ActiveAccount => "active-account",
            ForgetError::WriteFailed => "write-failed",
        }
    }
}

/// Remove an account from the list Steam remembers on this PC (only the saved sign-in; the account itself is untouched).
/// Never while Steam runs and never the active account. The first `.bak` is Steam's own file.
pub fn forget(env: &dyn SteamEnv, steam_id: &str) -> Result<(), ForgetError> {
    let root = env.root();
    let users = read_users(&root);
    if !users.iter().any(|u| u.steam_id == steam_id) {
        return Err(ForgetError::UnknownAccount);
    }
    if env.running() {
        return Err(ForgetError::SteamRunning);
    }
    if active_user(env, &users).is_some_and(|u| u.steam_id == steam_id) {
        return Err(ForgetError::ActiveAccount);
    }
    let path = loginusers_path(&root);
    let text = std::fs::read_to_string(&path).map_err(|_| ForgetError::WriteFailed)?;
    let edited = remove_user(&text, steam_id).ok_or(ForgetError::WriteFailed)?;
    if env.running() {
        return Err(ForgetError::SteamRunning); // Steam may have started since the first check
    }
    write_loginusers(&path, &text, &edited).map_err(|_| ForgetError::WriteFailed)
}

// ---- the switch

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SwitchError {
    /// Not an account Steam remembers here.
    UnknownAccount,
    /// Steam did not exit in time; nothing was changed.
    ShutdownTimeout,
    /// `-shutdown` could not be sent (Steam stays as it was).
    ShutdownFailed,
    /// The files could not be edited (Steam was started again as it was).
    WriteFailed,
    /// Steam could not be started.
    StartFailed,
    /// Steam runs a game (started from anywhere): closing Steam would end it.
    GameRunning,
}

impl SwitchError {
    pub fn code(&self) -> &'static str {
        match self {
            SwitchError::UnknownAccount => "unknown-account",
            SwitchError::ShutdownTimeout => "shutdown-timeout",
            SwitchError::ShutdownFailed => "shutdown-failed",
            SwitchError::WriteFailed => "write-failed",
            SwitchError::StartFailed => "start-failed",
            SwitchError::GameRunning => "game-running",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Switched {
    /// That account is signed in already: nothing was touched.
    Already,
    /// Steam was started with the other account.
    Done { silent: bool },
}

/// Steam runs no game that would end with it.
pub(crate) fn may_close(env: &dyn SteamEnv) -> Result<(), SwitchError> {
    if env.running() && env.running_app_id() != 0 {
        return Err(SwitchError::GameRunning);
    }
    Ok(())
}

/// Ask Steam to close and wait until it is gone. `Some(silent)`: it ran, and this is how to start it again; `None`: it was closed already.
pub(crate) fn close(env: &dyn SteamEnv, wait: Duration) -> Result<Option<bool>, SwitchError> {
    if !env.running() {
        return Ok(None);
    }
    let silent = env.started_silent();
    env.shutdown().map_err(|_| SwitchError::ShutdownFailed)?;
    let mut waited = Duration::ZERO;
    while env.running() {
        if waited >= wait {
            return Err(SwitchError::ShutdownTimeout);
        }
        env.pause(POLL);
        waited += POLL;
    }
    env.pause(SETTLE);
    Ok(Some(silent))
}

/// Closes Steam, unless it runs a game. `Some(silent)`: it was open, and this is how to start it again.
pub fn rest(env: &dyn SteamEnv, wait: Duration) -> Result<Option<bool>, SwitchError> {
    may_close(env)?;
    close(env, wait)
}

/// Does `work` while Steam is closed, and starts Steam again as it was, however `work` ends. A Steam that was closed stays closed.
pub fn while_closed<T>(env: &dyn SteamEnv, wait: Duration, work: impl FnOnce() -> T) -> Result<T, SwitchError> {
    may_close(env)?;
    let was = close(env, wait)?;
    let done = work();
    if let Some(silent) = was {
        env.start(silent).map_err(|_| SwitchError::StartFailed)?;
    }
    Ok(done)
}

/// Switch Steam to `steam_id`. See the module comment for the order of steps.
pub fn switch(env: &dyn SteamEnv, steam_id: &str, shutdown_wait: Duration) -> Result<Switched, SwitchError> {
    let root = env.root();
    let users = read_users(&root);
    let target = users.iter().find(|u| u.steam_id == steam_id).ok_or(SwitchError::UnknownAccount)?.clone();
    let was_running = env.running();
    if was_running && is_signed_in(env, steam_id) {
        return Ok(Switched::Already);
    }
    may_close(env)?;

    // read first, so a file we cannot edit never costs the user a Steam restart
    let path = loginusers_path(&root);
    let text = std::fs::read_to_string(&path).map_err(|_| SwitchError::WriteFailed)?;
    let edited = mark_most_recent(&text, steam_id).ok_or(SwitchError::WriteFailed)?;

    let silent = close(env, shutdown_wait)?.unwrap_or(false);
    let written = write_loginusers(&path, &text, &edited).and_then(|_| env.set_auto_login(&target.account_name));
    let started = env.start(silent);
    match (written, started) {
        (Err(_), _) => Err(SwitchError::WriteFailed),
        (Ok(()), Err(_)) => Err(SwitchError::StartFailed),
        (Ok(()), Ok(())) => Ok(Switched::Done { silent }),
    }
}

/// `.bak` of the old file, then the new one through a temp file and a rename.
fn write_loginusers(path: &Path, old: &str, new: &str) -> io::Result<()> {
    // the first .bak is Steam's own file: keep it
    let bak = path.with_extension("vdf.bak");
    if !bak.exists() {
        hex_platform::files::replace(&bak, old.as_bytes())?;
    }
    hex_platform::files::replace(path, new.as_bytes())
}

/// After a switch: has Steam signed `steam_id` in? (`ActiveUser` becomes its account id.)
pub fn is_signed_in(env: &dyn SteamEnv, steam_id: &str) -> bool {
    env.running() && account_id(steam_id).is_some_and(|a| a != 0 && env.active_account_id() == a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    const A: &str = "76561198000000001";
    const B: &str = "76561198000000002";
    const C: &str = "76561198000000003";

    fn users_text(eol: &str) -> String {
        let t = format!(
            "\"users\"\n{{\n\t\"{A}\"\n\t{{\n\t\t\"AccountName\"\t\t\"knight_acc\"\n\t\t\"PersonaName\"\t\t\"Рыцарь\"\n\t\t\"RememberPassword\"\t\t\"1\"\n\t\t\"AllowAutoLogin\"\t\t\"1\"\n\t\t\"MostRecent\"\t\t\"1\"\n\t\t\"Timestamp\"\t\t\"1733000000\"\n\t}}\n\
             \t\"{B}\"\n\t{{\n\t\t\"AccountName\"\t\t\"other_acc\"\n\t\t\"PersonaName\"\t\t\"Other\"\n\t\t\"RememberPassword\"\t\t\"1\"\n\t\t\"AllowAutoLogin\"\t\t\"0\"\n\t\t\"MostRecent\"\t\t\"0\"\n\t\t\"Timestamp\"\t\t\"1700000000\"\n\t}}\n\
             \t\"{C}\"\n\t{{\n\t\t\"AccountName\"\t\t\"third\"\n\t\t\"PersonaName\"\t\t\"\"\n\t\t\"RememberPassword\"\t\t\"0\"\n\t\t\"Timestamp\"\t\t\"1600000000\"\n\t}}\n}}\n"
        );
        t.replace('\n', eol)
    }

    fn manifest(appid: u32, owner: &str) -> String {
        format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"{appid}\"\n\t\"name\"\t\t\"G{appid}\"\n\t\"LastOwner\"\t\t\"{owner}\"\n}}\n")
    }

    struct Fake {
        root: PathBuf,
        running: Cell<bool>,
        /// `running` turns false after this many polls (u32::MAX: never)
        exits_after: Cell<u32>,
        silent: bool,
        active: Cell<u32>,
        app: Cell<u32>,
        auto: RefCell<Option<String>>,
        calls: RefCell<Vec<String>>,
        reg_fails: bool,
    }

    impl Fake {
        fn new(tag: &str, running: bool) -> Fake {
            let root = std::env::temp_dir().join(format!("hex-ssw-{}-{tag}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(root.join("config").join("avatarcache")).unwrap();
            std::fs::create_dir_all(root.join("steamapps")).unwrap();
            std::fs::write(loginusers_path(&root), users_text("\r\n")).unwrap();
            Fake {
                root,
                running: Cell::new(running),
                exits_after: Cell::new(2),
                silent: false,
                active: Cell::new(0),
                app: Cell::new(0),
                auto: RefCell::new(Some("knight_acc".into())),
                calls: RefCell::new(vec![]),
                reg_fails: false,
            }
        }
        fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    impl SteamEnv for Fake {
        fn root(&self) -> PathBuf {
            self.root.clone()
        }
        fn auto_login_user(&self) -> Option<String> {
            self.auto.borrow().clone()
        }
        fn active_account_id(&self) -> u32 {
            self.active.get()
        }
        fn set_auto_login(&self, account: &str) -> io::Result<()> {
            if self.reg_fails {
                return Err(io::Error::other("denied"));
            }
            self.calls.borrow_mut().push(format!("reg:{account}"));
            *self.auto.borrow_mut() = Some(account.into());
            Ok(())
        }
        fn running_app_id(&self) -> u32 {
            self.app.get()
        }
        fn running(&self) -> bool {
            self.running.get()
        }
        fn started_silent(&self) -> bool {
            self.silent
        }
        fn shutdown(&self) -> io::Result<()> {
            self.calls.borrow_mut().push("shutdown".into());
            Ok(())
        }
        fn start(&self, silent: bool) -> io::Result<()> {
            self.calls.borrow_mut().push(format!("start:{silent}"));
            self.running.set(true);
            Ok(())
        }
        fn pause(&self, _d: Duration) {
            let n = self.exits_after.get();
            if n == 0 {
                self.running.set(false);
            } else if n != u32::MAX {
                self.exits_after.set(n - 1);
            }
        }
    }

    #[test]
    fn users_are_read_and_ordered() {
        let u = parse_users(&users_text("\r\n"));
        assert_eq!(u.iter().map(|x| x.steam_id.as_str()).collect::<Vec<_>>(), [A, B, C]);
        assert!(u[0].most_recent && u[0].remembered && !u[2].remembered);
        assert_eq!(u[2].name(), "third", "no persona -> the login name");
        assert_eq!(account_id("76561197960265729"), Some(1));
        assert_eq!(account_id("12"), None);
    }

    #[test]
    fn mark_changes_only_the_flags_and_keeps_the_layout() {
        for eol in ["\r\n", "\n"] {
            let old = users_text(eol);
            let new = mark_most_recent(&old, B).unwrap();
            let (o, n): (Vec<_>, Vec<_>) = (old.split_inclusive('\n').collect(), new.split_inclusive('\n').collect());
            assert_eq!(o.len(), n.len());
            let changed: Vec<_> = o.iter().zip(&n).filter(|(a, b)| a != b).map(|(a, b)| (a.trim(), b.trim())).collect();
            assert_eq!(changed.len(), 3, "A.MostRecent, B.MostRecent, B.AllowAutoLogin: {changed:?}");
            assert!(changed.contains(&("\"MostRecent\"\t\t\"1\"", "\"MostRecent\"\t\t\"0\"")));
            assert!(changed.contains(&("\"AllowAutoLogin\"\t\t\"0\"", "\"AllowAutoLogin\"\t\t\"1\"")));
            assert!(new.contains("Рыцарь"));
            let u = parse_users(&new);
            assert_eq!(u.iter().filter(|x| x.most_recent).map(|x| x.steam_id.as_str()).collect::<Vec<_>>(), [B]);
            // the third account had no MostRecent line: it got one with the file's own line ending
            let third = mark_most_recent(&old, C).unwrap();
            assert!(third.contains(&format!("\t\t\"MostRecent\"\t\t\"1\"{eol}\t}}")));
            assert!(!third.contains(&format!("\"MostRecent\"\t\t\"1\"{}{}", eol, "\t\t\"AccountName\"")));
            assert_eq!(third.matches('\n').count(), old.matches('\n').count() + 1);
            assert_eq!(third.matches("\r\n").count(), if eol == "\r\n" { third.matches('\n').count() } else { 0 });
        }
        assert!(mark_most_recent(&users_text("\n"), "76561198000000099").is_none(), "unknown account");
        assert!(mark_most_recent("\"users\"\n{\n", A).is_none(), "broken file");
    }

    #[test]
    fn switch_runs_shutdown_edit_registry_start_in_order() {
        let f = Fake::new("order", true);
        f.active.set(account_id(A).unwrap());
        let r = switch(&f, B, SHUTDOWN_WAIT).unwrap();
        assert_eq!(r, Switched::Done { silent: false });
        assert_eq!(f.calls(), ["shutdown", "reg:other_acc", "start:false"]);
        let t = std::fs::read_to_string(loginusers_path(&f.root)).unwrap();
        assert_eq!(parse_users(&t).iter().find(|u| u.most_recent).unwrap().steam_id, B);
        let bak = std::fs::read_to_string(f.root.join("config").join("loginusers.vdf.bak")).unwrap();
        assert_eq!(bak, users_text("\r\n"), "the .bak is the file as it was");
        assert!(!f.root.join("config").join("loginusers.vdf.hex-tmp").exists());
        assert_eq!(f.auto_login_user().as_deref(), Some("other_acc"));
    }

    #[test]
    fn switch_keeps_a_silent_start_and_starts_a_closed_steam() {
        let mut f = Fake::new("silent", true);
        f.silent = true;
        f.active.set(account_id(A).unwrap());
        assert_eq!(switch(&f, B, SHUTDOWN_WAIT).unwrap(), Switched::Done { silent: true });
        assert_eq!(f.calls().last().unwrap(), "start:true");
        // Steam was not running: no shutdown, a normal start
        let g = Fake::new("closed", false);
        assert_eq!(switch(&g, C, SHUTDOWN_WAIT).unwrap(), Switched::Done { silent: false });
        assert_eq!(g.calls(), ["reg:third", "start:false"]);
    }

    #[test]
    fn switch_to_the_active_account_does_nothing() {
        let f = Fake::new("same", true);
        f.active.set(account_id(A).unwrap());
        assert_eq!(switch(&f, A, SHUTDOWN_WAIT).unwrap(), Switched::Already);
        assert!(f.calls().is_empty());
        assert_eq!(std::fs::read_to_string(loginusers_path(&f.root)).unwrap(), users_text("\r\n"));
    }

    #[test]
    fn a_steam_waiting_for_a_password_is_not_signed_in() {
        let f = Fake::new("login", true);
        f.active.set(0);
        assert!(!is_signed_in(&f, A));
        assert_ne!(switch(&f, A, SHUTDOWN_WAIT).unwrap(), Switched::Already);
    }

    #[test]
    fn a_running_game_blocks_the_switch() {
        let f = Fake::new("game", true);
        f.active.set(account_id(A).unwrap());
        f.app.set(730);
        assert_eq!(switch(&f, B, SHUTDOWN_WAIT), Err(SwitchError::GameRunning));
        assert!(f.calls().is_empty());
    }

    #[test]
    fn work_while_steam_is_closed() {
        let f = Fake::new("work", true);
        assert_eq!(while_closed(&f, SHUTDOWN_WAIT, || f.running()), Ok(false));
        assert!(f.running(), "it is there again");
        let f = Fake::new("work-closed", false);
        assert_eq!(while_closed(&f, SHUTDOWN_WAIT, || 7), Ok(7));
        assert!(!f.running());
    }

    #[test]
    fn the_first_bak_is_kept() {
        let f = Fake::new("bak", false);
        switch(&f, B, SHUTDOWN_WAIT).unwrap();
        let bak = loginusers_path(&f.root).with_extension("vdf.bak");
        assert_eq!(std::fs::read_to_string(&bak).unwrap(), users_text("\r\n"));
        switch(&f, C, SHUTDOWN_WAIT).unwrap();
        assert_eq!(std::fs::read_to_string(&bak).unwrap(), users_text("\r\n"));
    }

    #[test]
    fn a_steam_that_will_not_exit_changes_nothing() {
        let f = Fake::new("stuck", true);
        f.exits_after.set(u32::MAX);
        f.active.set(account_id(A).unwrap());
        assert_eq!(switch(&f, B, Duration::from_secs(3)), Err(SwitchError::ShutdownTimeout));
        assert_eq!(f.calls(), ["shutdown"]);
        assert_eq!(std::fs::read_to_string(loginusers_path(&f.root)).unwrap(), users_text("\r\n"));
        assert!(!f.root.join("config").join("loginusers.vdf.bak").exists());
        assert_eq!(f.auto_login_user().as_deref(), Some("knight_acc"));
    }

    #[test]
    fn a_failed_registry_write_still_brings_steam_back() {
        let mut f = Fake::new("regfail", true);
        f.reg_fails = true;
        f.active.set(account_id(A).unwrap());
        assert_eq!(switch(&f, B, SHUTDOWN_WAIT), Err(SwitchError::WriteFailed));
        assert_eq!(f.calls(), ["shutdown", "start:false"]);
        assert_eq!(switch(&Fake::new("unk", false), "76561198000000099", SHUTDOWN_WAIT), Err(SwitchError::UnknownAccount));
    }

    #[test]
    fn an_unreadable_file_is_found_before_steam_is_closed() {
        let f = Fake::new("badfile", true);
        std::fs::write(loginusers_path(&f.root), "garbage").unwrap();
        assert_eq!(switch(&f, B, SHUTDOWN_WAIT), Err(SwitchError::UnknownAccount));
        std::fs::write(loginusers_path(&f.root), "\"users\"\n{\n\t\"76561198000000002\"\n\t{\n\t\t\"AccountName\"\t\t\"x\"\n").unwrap();
        assert!(switch(&f, B, SHUTDOWN_WAIT).is_err());
        assert!(f.calls().is_empty(), "Steam was never asked to exit");
    }

    #[test]
    fn active_account_comes_from_the_client_then_the_registry() {
        let f = Fake::new("active", true);
        let users = read_users(&f.root);
        f.active.set(account_id(B).unwrap());
        assert_eq!(active_user(&f, &users).unwrap().steam_id, B);
        f.active.set(0);
        assert!(active_user(&f, &users).is_none(), "running but waiting for a sign-in: nobody is active");
        f.running.set(false);
        assert_eq!(active_user(&f, &users).unwrap().steam_id, A, "closed: AutoLoginUser");
        *f.auto.borrow_mut() = Some("OTHER_ACC".into());
        assert_eq!(active_user(&f, &users).unwrap().steam_id, B);
        *f.auto.borrow_mut() = None;
        assert_eq!(active_user(&f, &users).unwrap().steam_id, A, "MostRecent");
        let v = view(&f);
        assert!(v.available && v.accounts.len() == 3 && v.active.as_deref() == Some(A));
        assert!(v.accounts[0].avatar.is_none());
        std::fs::write(f.root.join("config").join("avatarcache").join(format!("{B}.png")), b"x").unwrap();
        assert!(view(&f).accounts.iter().find(|a| a.steam_id == B).unwrap().avatar.as_deref().unwrap().starts_with("data:image/png;base64,"));
        let mut none = Fake::new("none", false);
        none.root = f.root.join("nowhere");
        assert!(!view(&none).available);
    }

    #[test]
    fn the_light_view_says_the_same_about_who_is_there() {
        let f = Fake::new("light", true);
        std::fs::write(f.root.join("steamapps").join("appmanifest_10.acf"), manifest(10, B)).unwrap();
        std::fs::write(f.root.join("config").join("avatarcache").join(format!("{B}.png")), b"x").unwrap();
        let mut full = view(&f);
        assert!(full.accounts.iter().any(|a| a.avatar.is_some()) && full.accounts.iter().any(|a| a.games > 0));
        for a in &mut full.accounts {
            (a.avatar, a.games) = (None, 0);
        }
        assert_eq!(view_light(&f), full);
    }

    /// What Play on a Steam game waits for with two accounts, before and now. Run by hand: `cargo test -p hex-accounts -- --ignored gate_cost --nocapture`
    #[test]
    #[ignore = "a measurement"]
    fn gate_cost_with_300_games() {
        let f = Fake::new("cost", true);
        let pad: String = (0..60).map(|i| format!("\t\t\"{i}\"\t\t\"{}\"\n", "7".repeat(19))).collect();
        for i in 0..300u32 {
            let text = manifest(1000 + i, B).replacen("{\n", &format!("{{\n\t\"InstalledDepots\"\n\t{{\n{pad}\t}}\n"), 1);
            assert!(parse_owner(&text).is_some());
            std::fs::write(f.root.join("steamapps").join(format!("appmanifest_{}.acf", 1000 + i)), text).unwrap();
        }
        for id in [A, B] {
            std::fs::write(f.root.join("config").join("avatarcache").join(format!("{id}.png")), vec![7u8; 9000]).unwrap();
        }
        let time = |run: &dyn Fn()| {
            let mut ms: Vec<f64> = (0..15).map(|_| (std::time::Instant::now(), run()).0.elapsed().as_secs_f64() * 1000.0).collect();
            ms.sort_by(f64::total_cmp);
            ms[7]
        };
        let before = time(&|| assert!(view(&f).available && game_owners(&f.root).contains_key(&1200)));
        let now = time(&|| assert!(view_light(&f).available && owner_of(&f, 1200).is_some()));
        println!("300 manifests: view + owner {before:.2} ms, light {now:.2} ms (median of 15)");
        assert!(now < before);
    }

    #[test]
    fn owners_come_from_the_manifests_of_every_library() {
        let f = Fake::new("owners", true);
        let lib2 = f.root.join("lib2");
        std::fs::create_dir_all(lib2.join("steamapps")).unwrap();
        let esc = lib2.to_string_lossy().replace('\\', "\\\\");
        std::fs::write(
            f.root.join("steamapps").join("libraryfolders.vdf"),
            format!("\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{esc}\"\n\t}}\n}}\n"),
        )
        .unwrap();
        std::fs::write(f.root.join("steamapps").join("appmanifest_10.acf"), manifest(10, B)).unwrap();
        std::fs::write(lib2.join("steamapps").join("appmanifest_20.acf"), manifest(20, A)).unwrap();
        std::fs::write(lib2.join("steamapps").join("appmanifest_30.acf"), manifest(30, "0")).unwrap();
        std::fs::write(lib2.join("steamapps").join("appmanifest_40.acf"), manifest(40, "76561198999999999")).unwrap();
        f.active.set(account_id(A).unwrap());
        let o = game_owners(&f.root);
        assert_eq!(o.get(&10).map(String::as_str), Some(B));
        assert_eq!(o.get(&20).map(String::as_str), Some(A));
        assert!(!o.contains_key(&30), "LastOwner 0 is nobody");
        let b = owner_of(&f, 10).unwrap();
        assert_eq!((b.steam_id.as_str(), b.name.as_str(), b.active, b.remembered), (B, "Other", false, true));
        assert!(owner_of(&f, 20).unwrap().active);
        assert!(owner_of(&f, 40).is_none(), "an owner without a local account cannot be switched to");
        assert!(owner_of(&f, 99).is_none());
        for id in [10, 20, 30, 40, 99] {
            assert_eq!(owner_in_manifest(&f.root, id), o.get(&id).cloned(), "{id}: as the long way says");
        }
        assert!(is_signed_in(&f, A) && !is_signed_in(&f, B));
        let _ = lib2;
        let v = view(&f);
        assert_eq!(v.accounts.iter().map(|a| a.games).collect::<Vec<_>>(), vec![1, 1, 0], "installed games per account");
    }

    #[test]
    fn remove_drops_one_account_and_keeps_the_rest_untouched() {
        for eol in ["\n", "\r\n"] {
            let old = users_text(eol);
            let new = remove_user(&old, B).unwrap();
            let left: Vec<_> = parse_users(&new).into_iter().map(|u| u.steam_id).collect();
            assert_eq!(left, vec![A.to_string(), C.to_string()]);
            assert!(new.contains("knight_acc") && new.contains("third") && !new.contains("other_acc"));
            assert_eq!(new.matches(eol).count() + 9, old.matches(eol).count(), "only the block's 9 lines are gone");
        }
        assert!(remove_user(&users_text("\n"), "76561198000000099").is_none(), "unknown account");
        assert!(remove_user("\"users\"\n{\n", A).is_none(), "broken file");
    }

    #[test]
    fn forget_refuses_the_running_steam_and_the_active_account() {
        let f = Fake::new("forget", true);
        assert_eq!(forget(&f, B), Err(ForgetError::SteamRunning));
        f.running.set(false);
        assert_eq!(forget(&f, A), Err(ForgetError::ActiveAccount), "MostRecent / AutoLoginUser");
        assert_eq!(forget(&f, "76561198000000099"), Err(ForgetError::UnknownAccount));
        assert_eq!(forget(&f, B), Ok(()));
        assert_eq!(read_users(&f.root).len(), 2);
        assert!(loginusers_path(&f.root).with_extension("vdf.bak").exists(), "Steam's own file is kept");
    }
}
