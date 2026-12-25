//! Sign-ins of the user's own accounts on the user's next computer. The protocol, the files and the keys are in
//! `hex_accounts::handover`; this file gives it a folder, the hidden store windows and a clock. See docs/SIGNIN-TRANSFER.md.
//! Off by default and separate from the library sync, whose folder it uses unless the user chose another one.
//! Nothing here writes a code or a key into a log.

use crate::dialogs::pick_folder;
use crate::state::AppState;
use crate::sync;
use hex_accounts::handover::{self, Fail, Item};
use hex_accounts::http::{Http, UreqHttp};
use hex_accounts::xbox::{API_HOSTS, VAULT_KEY as XBOX};
use hex_accounts::{AccError, Accounts};
use hex_core::{AccountState, Source};
use hex_platform::clouds::{stub_target, FileState};
use hex_store::{now_unix, persist};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

type CmdResult<T> = Result<T, String>;

const EVENT: &str = "signin-share-changed";
const CONFIG: &str = "signin-share.json";

/// `<profile>/signin-share.json`. About this PC only: never in a backup.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Config {
    enabled: bool,
    /// Only when it differs from the folder of the library sync.
    folder: Option<PathBuf>,
}

fn load(root: &Path) -> Config {
    persist::read_json_lenient::<Config>(&root.join(CONFIG)).ok().and_then(|(v, _)| v).unwrap_or_default()
}

fn save(root: &Path, c: &Config) -> CmdResult<()> {
    persist::write_json_atomic(&root.join(CONFIG), c).map_err(|_| "failed".into())
}

fn folder(root: &Path, c: &Config) -> Option<PathBuf> {
    c.folder.clone().or_else(|| sync::folder_of(root))
}

/// One transfer step at a time: the clock and the buttons work on the same files.
static ONE: Mutex<()> = Mutex::new(());
static BUSY: AtomicBool = AtomicBool::new(false);
/// What the last run said (a code of `Fail`), until the next good one.
static NOTE: Mutex<Option<&'static str>> = Mutex::new(None);

fn one() -> MutexGuard<'static, ()> {
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

fn note(n: Option<&'static str>) {
    *NOTE.lock().unwrap_or_else(|e| e.into_inner()) = n;
}

fn code(e: Fail) -> String {
    e.code().to_string()
}

fn accounts(app: &AppHandle) -> Arc<Accounts> {
    app.state::<AppState>().accounts.clone()
}

/// The way of the protocol to the stores.
struct Web<'a>(&'a AppHandle);

impl handover::Stores for Web<'_> {
    fn http(&self, key: &str) -> hex_accounts::Result<Box<dyn Http>> {
        Ok(Box::new(match key {
            "epic" => UreqHttp::new(Source::Epic)?,
            "gog" => UreqHttp::new(Source::Gog)?,
            XBOX => UreqHttp::for_hosts(API_HOSTS)?,
            _ => return Err(AccError::Unsupported("no second session")),
        }))
    }
    fn code(&self, key: &str) -> Option<String> {
        match key {
            "gog" => crate::accounts::second_code(self.0, Source::Gog),
            XBOX => crate::friends::xbox_second_code(self.0),
            _ => None,
        }
    }
    fn elsewhere(&self) -> Vec<Item> {
        itch(self.0).into_iter().collect()
    }
}

/// itch.io keeps its sign-in in butler, not in the vault.
fn itch(app: &AppHandle) -> Option<Item> {
    let c = crate::itch::card(app).filter(|c| c.state != AccountState::SignedOut && c.display_name.is_some())?;
    Some(Item { store: "itch".into(), name: c.display_name, user_id: c.account_id })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    store: String,
    name: Option<String>,
    /// The other device will be signed in by itself, if the store plays along.
    by_itself: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pending {
    code: String,
    until: i64,
}

/// A linked device without its key.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkView {
    id: String,
    label: String,
    at: i64,
    gave: bool,
    items: Vec<Item>,
    leaving: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    enabled: bool,
    busy: bool,
    folder: Option<PathBuf>,
    /// The same as on the page of the library sync.
    suggestions: Vec<sync::Offer>,
    offer: Vec<Offer>,
    asks: Vec<handover::AskView>,
    pending: Option<Pending>,
    todo: Vec<Item>,
    links: Vec<LinkView>,
    note: Option<&'static str>,
}

fn status(app: &AppHandle) -> CmdResult<Status> {
    let root = sync::root_of(app)?;
    let (c, acc) = (load(&root), accounts(app));
    let folder = folder(&root, &c);
    let h = acc.handover();
    let itch = itch(app);
    let mut offer: Vec<Offer> = handover::have(&acc).into_iter().map(|(store, name, by_itself)| Offer { store, name, by_itself }).collect();
    offer.extend(itch.iter().map(|i| Offer { store: i.store.clone(), name: i.name.clone(), by_itself: false }));
    let signed_in = |t: &Item| offer.iter().any(|o| o.store == t.store);
    Ok(Status {
        enabled: c.enabled,
        busy: BUSY.load(Ordering::SeqCst),
        asks: folder.as_deref().filter(|_| c.enabled).map(|f| handover::asks(&acc, f, now_unix())).unwrap_or_default(),
        folder,
        suggestions: sync::offers(crate::platform::get().clouds()),
        pending: h.waiting.as_ref().map(|w| Pending { code: w.code(), until: w.at + handover::TTL }),
        todo: h.todo.into_iter().filter(|t| !signed_in(t)).collect(),
        links: h
            .links
            .into_iter()
            .map(|l| LinkView { id: l.id, label: l.label, at: l.at, gave: l.gave, items: l.items, leaving: l.bye_at.is_some() })
            .collect(),
        note: *NOTE.lock().unwrap_or_else(|e| e.into_inner()),
        offer,
    })
}

/// Looks into the folder once. `ONE` is held by the caller.
fn run(app: &AppHandle, dir: &Path) {
    // `handover` passes over a file that is only in the cloud; here it is asked for, and the next look finds it
    let clouds = crate::platform::get().clouds();
    for own in handover::places(dir) {
        for e in std::fs::read_dir(&own).into_iter().flatten().flatten().take(200) {
            let name = e.file_name().to_string_lossy().into_owned();
            // macOS before 14 hides such a file behind another name
            let name = stub_target(&name).unwrap_or(&name);
            let real = own.join(name);
            // others can write here too: nothing that cannot be a file of the transfer is brought to this disk
            let fits = !name.starts_with('.')
                && name.to_ascii_lowercase().ends_with(".json")
                && std::fs::metadata(&real).map_or(true, |m| m.len() <= handover::MAX_FILE);
            if fits && clouds.state(&real) == FileState::CloudOnly {
                clouds.request(&real);
            }
        }
    }
    let acc = accounts(app);
    let t = match handover::tick(&acc, dir, now_unix()) {
        Ok(t) => t,
        Err(e) => return note(Some(e.code())),
    };
    // "expired" stays on the page until the next request
    let old = *NOTE.lock().unwrap_or_else(|e| e.into_inner());
    note(match () {
        () if t.newer => Some("newer"),
        () if t.damaged => Some("damaged"),
        () if t.expired => Some("expired"),
        () => old.filter(|n| *n == "expired"),
    });
    for (id, stores) in &t.sign_out {
        let gone = stores.iter().all(|k| sign_out(app, k));
        crate::diag::note(&format!(
            "sign-ins removed from another device: {}",
            if gone { "signed out here" } else { "not everything could be signed out, tried again later" }
        ));
        if gone {
            let _ = handover::obeyed(&acc, dir, id, now_unix());
        }
    }
    if t.arrived {
        crate::diag::note(&format!("sign-ins from another device: {}", t.brought.len()));
        let app = app.clone();
        // the games of the new accounts, one store after the other
        std::thread::spawn(move || {
            for k in &t.brought {
                match Source::ALL.iter().find(|s| s.as_str() == k && k != XBOX) {
                    Some(s) => drop(crate::accounts::sync_blocking(&app, *s)),
                    None => crate::friends::refresh(&app, true),
                }
            }
            let _ = app.emit(EVENT, ());
        });
    }
}

fn sign_out(app: &AppHandle, key: &str) -> bool {
    match Source::ALL.iter().find(|s| s.as_str() == key && key != XBOX) {
        Some(s) => drop(tauri::async_runtime::block_on(crate::accounts::sign_out(app.clone(), *s))),
        None => drop(tauri::async_runtime::block_on(crate::friends::friends_xbox_sign_out(app.clone()))),
    }
    accounts(app).named_credential(key).is_none()
}

/// Every 15 seconds while it is on, every two minutes while nobody looks, and never while a game runs. One small folder is listed; the network
/// is not used. While it is off only its switch is read, now and then: turning it on rings.
pub fn start_background(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(6));
        let mut last = String::new();
        loop {
            let mut off = false;
            if !app.state::<AppState>().launch.any_active() {
                let on = sync::root_of(&app).ok().map(|r| (load(&r), r)).filter(|(c, _)| c.enabled);
                off = on.is_none();
                if let Some(dir) = on.and_then(|(c, r)| folder(&r, &c)) {
                    let one = one();
                    run(&app, &dir);
                    drop(one);
                    // the page hears of it only when something it shows is different
                    let now = status(&app).ok().and_then(|s| serde_json::to_string(&(&s.asks, &s.pending, &s.todo, &s.links, s.note)).ok()).unwrap_or_default();
                    if now != last {
                        last = now;
                        let _ = app.emit(EVENT, ());
                    }
                }
            }
            let (seen, away) = if off { (120, 600) } else { (15, 120) };
            crate::pulse::nap(Duration::from_secs(seen), Duration::from_secs(away));
        }
    });
}

// ---- commands

/// Runs `f` with the folder of the transfer while the feature is on, then answers with the new state.
async fn step(app: AppHandle, f: impl FnOnce(&AppHandle, &Accounts, &Path) -> Result<(), Fail> + Send + 'static) -> CmdResult<Status> {
    sync::blocking(move || {
        let root = sync::root_of(&app)?;
        let c = load(&root);
        let dir = folder(&root, &c).filter(|_| c.enabled).ok_or("noFolder")?;
        let _one = one();
        BUSY.store(true, Ordering::SeqCst);
        let r = f(&app, &accounts(&app), &dir);
        BUSY.store(false, Ordering::SeqCst);
        r.map_err(code)?;
        status(&app)
    })
    .await
}

#[tauri::command]
pub async fn signin_share_status(app: AppHandle) -> CmdResult<Status> {
    sync::blocking(move || status(&app)).await
}

/// Off: Hex looks at nothing any more, and a request that waits for an answer is taken back.
#[tauri::command]
pub async fn signin_share_enable(app: AppHandle, on: bool) -> CmdResult<Status> {
    sync::blocking(move || {
        let root = sync::root_of(&app)?;
        let _one = one();
        let mut c = load(&root);
        if !on {
            handover::cancel(&accounts(&app), folder(&root, &c).as_deref()).map_err(code)?;
        }
        note(None);
        c.enabled = on;
        save(&root, &c)?;
        crate::pulse::ring();
        status(&app)
    })
    .await
}

/// Chooses the folder: a suggestion, or (without `path`) the system dialog with `title`.
#[tauri::command]
pub async fn signin_share_folder(app: AppHandle, path: Option<String>, title: String, own: bool) -> CmdResult<Status> {
    sync::blocking(move || {
        let root = sync::root_of(&app)?;
        let known = || sync::offers(crate::platform::get().clouds()).into_iter().map(|o| o.folder.path).chain(sync::folder_of(&root));
        let dir = match path {
            Some(p) => known().find(|s| s.to_string_lossy() == p).ok_or("noFolder")?,
            None => match pick_folder(&app, &title, own) {
                Some(p) => crate::syncfolder::base_of(&p),
                None => return status(&app),
            },
        };
        sync::check_folder(&crate::sysmod::base_root(), &root, &dir)?;
        let _one = one();
        let mut c = load(&root);
        handover::cancel(&accounts(&app), folder(&root, &c).as_deref()).map_err(code)?;
        c.folder = Some(dir.clone()).filter(|d| sync::folder_of(&root).as_ref() != Some(d));
        save(&root, &c)?;
        note(None);
        if c.enabled {
            run(&app, &dir);
        }
        status(&app)
    })
    .await
}

#[derive(Debug, Serialize)]
pub struct Other {
    folder: PathBuf,
    /// What the cloud is called.
    name: String,
    devices: Vec<String>,
}

/// First start: is there a cloud folder on this PC with the library of another Hex in it?
#[tauri::command]
pub async fn signin_share_find(app: AppHandle) -> CmdResult<Option<Other>> {
    sync::blocking(move || {
        let root = sync::root_of(&app)?;
        let found = sync::other_library(&root, crate::platform::get().clouds());
        Ok(found.map(|(f, devices)| Other { folder: f.path, name: f.name, devices }))
    })
    .await
}

/// New device: makes a request and shows its code.
#[tauri::command]
pub async fn signin_share_ask(app: AppHandle) -> CmdResult<Status> {
    note(None);
    step(app, |_, acc, dir| handover::ask(acc, dir, &crate::platform::get().system().computer_name(), now_unix())).await
}

#[tauri::command]
pub async fn signin_share_cancel(app: AppHandle) -> CmdResult<Status> {
    step(app, |_, acc, dir| handover::cancel(acc, Some(dir))).await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Given {
    status: Status,
    /// Stores that will be signed in on the other device, and those the user signs in to there.
    by_itself: Vec<String>,
    by_hand: Vec<String>,
}

/// Device with the sign-ins: sends them to the device whose screen shows `code`. Typing it is the user's yes.
#[tauri::command]
pub async fn signin_share_give(app: AppHandle, id: String, code: String) -> CmdResult<Given> {
    let out = Arc::new(Mutex::new(Vec::new()));
    let o2 = out.clone();
    let status = step(app, move |app, acc, dir| {
        let given = handover::give(acc, dir, &id, &code, &crate::platform::get().system().computer_name(), now_unix(), &Web(app))?;
        *o2.lock().unwrap_or_else(|e| e.into_inner()) = given;
        Ok(())
    })
    .await?;
    let given = std::mem::take(&mut *out.lock().unwrap_or_else(|e| e.into_inner()));
    let (a, b): (Vec<_>, Vec<_>) = given.into_iter().partition(|g| g.1);
    let names = |v: Vec<(String, bool)>| v.into_iter().map(|g| g.0).collect();
    Ok(Given { status, by_itself: names(a), by_hand: names(b) })
}

#[tauri::command]
pub async fn signin_share_ignore(app: AppHandle, id: String) -> CmdResult<Status> {
    step(app, move |_, acc, _| handover::ignore(acc, &id, now_unix())).await
}

/// Removes a linked device; see `handover::unlink` for what that can do.
#[tauri::command]
pub async fn signin_share_unlink(app: AppHandle, id: String) -> CmdResult<Status> {
    step(app, move |_, acc, dir| handover::unlink(acc, Some(dir), &id, now_unix())).await
}

/// Takes a store off the list of what is left to sign in to; without a store the whole list.
#[tauri::command]
pub async fn signin_share_skip(app: AppHandle, store: Option<String>) -> CmdResult<Status> {
    sync::blocking(move || {
        handover::todo_done(&accounts(&app), store.as_deref()).map_err(code)?;
        status(&app)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_off_until_turned_on_and_starts_with_the_folder_of_the_library() {
        let root = std::env::temp_dir().join(format!("hex-signins-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        assert_eq!((load(&root), folder(&root, &load(&root))), (Config::default(), None));
        std::fs::write(root.join("sync.json"), r#"{"enabled":false,"folder":"/cloud"}"#).unwrap();
        assert_eq!(folder(&root, &load(&root)), Some("/cloud".into()));
        save(&root, &Config { enabled: true, folder: Some("/other".into()) }).unwrap();
        assert_eq!(folder(&root, &load(&root)), Some("/other".into()));
        let _ = std::fs::remove_dir_all(&root);
    }
}
