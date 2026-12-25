//! The diagnostics report: what "Save diagnostics" writes to a file and "Report a bug" sends. It holds no game list, titles, folders,
//! names or keys: fixed facts are written from an allow-list, free text (the log) goes through [`crate::scrub`]. Nothing is sent that
//! the user has not been shown: the page asks for the text first, and exactly that text goes.

use crate::scrub::{Known, Scrubber};
use crate::state::AppState;
use crate::sysmod::{base_root, reveal, stamp};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

type CmdResult<T> = Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// The bug report endpoint (HexArchy/vps: cluster/apps/sites/hexlauncher-report.yaml).
const REPORT_URL: &str = "https://hexlauncher.hexarch.me/report";
const LOG_LINES: usize = 300;

/// The report the page shows right now; only this text can be sent.
static SHOWN: Mutex<Option<Preview>> = Mutex::new(None);

/// Everything a bug report holds besides the user's own words.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Preview {
    pub version: String,
    pub os: String,
    pub diagnostics: String,
}

/// Builds the report for the user to read before it is sent.
#[tauri::command]
pub async fn bug_report_preview(app: AppHandle) -> CmdResult<Preview> {
    tauri::async_runtime::spawn_blocking(move || {
        let p = Preview { version: env!("CARGO_PKG_VERSION").into(), os: os_line(), diagnostics: diagnostics_text(&app)? };
        *SHOWN.lock().map_err(err)? = Some(p.clone());
        Ok(p)
    })
    .await
    .map_err(err)?
}

/// Sends the text the user typed and the report they were shown (or only the text). Only on the user's own press, never in the
/// background. Returns the report number.
#[tauri::command]
pub async fn send_bug_report(text: String, with_diagnostics: bool) -> CmdResult<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let shown = SHOWN.lock().map_err(err)?.clone();
        let body = body(&text, with_diagnostics, shown.as_ref())?;
        match agent()?.post(REPORT_URL).set("Content-Type", "application/json").send_string(&body.to_string()) {
            Ok(r) => {
                let v: Value = r.into_json().map_err(err)?;
                let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
                crate::diag::note(&format!("bug report sent: {id}"));
                Ok(id)
            }
            Err(ureq::Error::Status(429, _)) => Err("too many reports".into()),
            Err(e) => Err(format!(
                "report not sent: {}",
                match e {
                    ureq::Error::Status(c, _) => format!("HTTP {c}"),
                    ureq::Error::Transport(t) => t.kind().to_string(),
                }
            )),
        }
    })
    .await
    .map_err(err)?
}

/// ureq brings no TLS of its own here: without this connector every https request fails before it leaves the PC.
fn agent() -> Result<ureq::Agent, String> {
    let tls = hex_sources::tls::connector().map_err(err)?;
    Ok(ureq::AgentBuilder::new()
        .tls_connector(std::sync::Arc::new(tls))
        .timeout(std::time::Duration::from_secs(30))
        .redirects(0)
        .user_agent(hex_core::USER_AGENT)
        .build())
}

fn body(text: &str, with_diagnostics: bool, shown: Option<&Preview>) -> Result<Value, String> {
    let text: String = text.trim().chars().take(4000).collect();
    let p = shown.ok_or("the report was not shown")?;
    let diagnostics = if with_diagnostics { p.diagnostics.as_str() } else { "" };
    if text.is_empty() && diagnostics.is_empty() {
        return Err("empty report".into());
    }
    Ok(serde_json::json!({ "version": p.version, "os": p.os, "text": text, "diagnostics": diagnostics }))
}

/// The user's own words above the report, when there are any.
fn with_words(text: Option<&str>, report: String) -> String {
    match text.map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => format!("{}\n\n{report}", t.chars().take(4000).collect::<String>()),
        None => report,
    }
}

/// The same report as a text file, shown in the file manager. `text`: what the user wrote, when the report could not be sent.
#[tauri::command]
pub async fn export_diagnostics(app: AppHandle, text: Option<String>) -> CmdResult<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let out = with_words(text.as_deref(), diagnostics_text(&app)?);
        let dir = base_root().join("backups");
        std::fs::create_dir_all(&dir).map_err(err)?;
        let path = dir.join(format!("hex-diagnostics-{}.txt", stamp(hex_store::now_unix())));
        std::fs::write(&path, out).map_err(err)?;
        reveal(&path);
        Ok::<_, String>(path.display().to_string())
    })
    .await
    .map_err(err)?
}

fn os_line() -> String {
    crate::platform::get().system().os_line()
}

fn log_tail(n: usize) -> String {
    let p = base_root().join("logs").join("startup.log");
    // not all of it may be UTF-8 (a message of another program)
    let text = std::fs::read(p).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// Switches, numbers and choices from a fixed list stay; of anything else only that it is set, or how many there are.
fn plain_settings(v: Value) -> Value {
    const CHOICES: [&str; 17] = [
        "view",
        "segment",
        "sort",
        "launcher",
        "setupOffer",
        "language",
        "textSize",
        "contrast",
        "vibration",
        "uiSounds",
        "padConfirm",
        "padMouseSpeed",
        "lightBar",
        "theme",
        "accent",
        "region",
        "currency",
    ];
    fn one(key: &str, v: Value) -> Value {
        match v {
            Value::Object(o) => Value::Object(o.into_iter().map(|(k, v)| (k.clone(), one(&k, v))).collect()),
            Value::Array(a) if key != "disabledLaunchers" => Value::String(format!("<{}>", a.len())),
            Value::String(s) if !s.is_empty() && !CHOICES.contains(&key) => Value::String("<set>".into()),
            v => v,
        }
    }
    one("", v)
}

/// What the log may name on this PC.
fn known(app: &AppHandle) -> Result<Known, String> {
    let state = app.state::<AppState>();
    let (games, ids, collections, root) = {
        let st = state.store.lock().map_err(err)?;
        let (games, ids) = st.private_words();
        (games, ids, st.collections().to_vec(), st.paths().root.clone())
    };
    let mut people: Vec<String> = ["USERNAME", "USER", "LOGNAME"].iter().filter_map(|k| std::env::var(k).ok()).collect();
    let paths = crate::platform::get().paths();
    people.extend(paths.home_dir().and_then(|h| h.file_name().map(|n| n.to_string_lossy().into_owned())));
    people.extend(crate::profiles::view(&base_root()).into_iter().map(|p| p.name));
    for s in hex_accounts::card_sources() {
        let c = crate::accounts::card(app, s);
        people.extend([c.display_name, c.local_name, c.account_id].into_iter().flatten());
    }
    if let Some(steam) = crate::accounts::steam_root(app) {
        people.extend(hex_accounts::steam::local_names(&steam));
    }
    for p in state.friends.view().people {
        people.push(p.name);
        people.extend(p.accounts.into_iter().map(|a| a.name));
    }
    let mut computers = vec![crate::platform::get().system().computer_name()];
    computers.extend(["COMPUTERNAME", "HOSTNAME", "USERDOMAIN"].iter().filter_map(|k| std::env::var(k).ok()));
    let (folder, others) = crate::sync::names(&root);
    computers.extend(others);
    let mut names = collections;
    names.extend(folder);
    Ok(Known { games, ids, people, computers, names })
}

/// How many games lack a picture. Numbers only.
fn pictures_line(games: &[hex_core::Game], download: bool, misses: usize) -> String {
    let without = |f: fn(&hex_core::Game) -> bool| games.iter().filter(|g| f(g)).count();
    format!(
        "pictures: no cover {}, no background {}, no logo {}, no square {}, download {}, {misses} misses remembered",
        without(|g| g.cover.is_none()),
        without(|g| g.hero.is_none()),
        without(|g| g.logo.is_none()),
        without(|g| g.square.is_none()),
        if download { "on" } else { "off" }
    )
}

fn diagnostics_text(app: &AppHandle) -> Result<String, String> {
    let mut scrub = Scrubber::new(known(app)?);
    let state = app.state::<AppState>();
    let (settings, counts, root, warnings, installed, pictures) = {
        let st = state.store.lock().map_err(err)?;
        let games = st.games();
        let mut counts: BTreeMap<String, (u32, u32)> = BTreeMap::new();
        for g in &games {
            let e = counts.entry(g.source.as_str().to_string()).or_default();
            e.0 += 1;
            e.1 += g.installed as u32;
        }
        let pictures = pictures_line(&games, st.settings().download_art, st.art_misses());
        (st.settings(), counts, st.paths().root.clone(), st.open_warnings().to_vec(), games.iter().filter(|g| g.installed).count(), pictures)
    };
    let mut out = String::new();
    out.push_str(&format!(
        "Hex Launcher diagnostics\nversion: {}\ncreated: {} (UTC)\nos: {}\nwebview2: {}\n",
        env!("CARGO_PKG_VERSION"),
        stamp(hex_store::now_unix()),
        os_line(),
        scrub.line(&tauri::webview_version().unwrap_or_else(|e| format!("not found ({e})")))
    ));
    let portable = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("data"))).is_some_and(|d| d == base_root());
    out.push_str(&format!("portable: {portable}\nprofiles: {}, main one active: {}\n", crate::profiles::view(&base_root()).len(), root == base_root()));
    out.push_str(&format!("\ngames: {} installed of {}\n", installed, counts.values().map(|c| c.0).sum::<u32>()));
    for (s, (n, i)) in &counts {
        out.push_str(&format!("  {s}: {n} ({i} installed)\n"));
    }
    out.push_str(&format!("{pictures}\n"));
    // A store whose games are missing above is either not found here or found without games.
    out.push_str("\nlaunchers found:\n");
    for src in &state.sources {
        out.push_str(&format!("  {}: {}\n", src.id().as_str(), if src.detect().installed { "yes" } else { "no" }));
    }
    let json = |v: Value| serde_json::to_string_pretty(&plain_settings(v)).unwrap_or_default();
    out.push_str(&format!("\nsettings:\n{}\n", json(serde_json::to_value(&settings).unwrap_or_default())));
    out.push_str(&format!("\nstore settings:\n{}\n", json(serde_json::to_value(state.shop.settings()).unwrap_or_default())));
    out.push_str("\naccounts (state only):\n");
    for a in hex_accounts::card_sources() {
        out.push_str(&format!("  {}: {:?}\n", a.as_str(), crate::accounts::card(app, a).state));
    }
    let ci = state.components.info();
    out.push_str(&format!("\ncomponent {}: {}\n", ci.id, scrub.line(&format!("{:?}", ci.state))));
    if !warnings.is_empty() {
        out.push_str("\ndata warnings:\n");
        for w in warnings {
            out.push_str(&format!("  {}\n", scrub.text(&w)));
        }
    }
    let info = crate::display::global(&base_root()).lock().map(|c| c.info()).unwrap_or_default();
    out.push('\n');
    // without their names: "Anna's TV" is not for a report
    for s in &info.screens {
        out.push_str(&format!("display: {}x{} {} Hz, hdr {:?}{}\n", s.mode.w, s.mode.h, s.mode.hz, s.hdr, if s.main { ", main" } else { "" }));
    }
    out.push_str(&format!("sound outputs {}, power plans {}, streaming now {}\n", info.outputs.len(), info.plans.len(), info.streaming));
    out.push_str(&format!("\nlog (last {LOG_LINES} lines; titles, folders, names and keys are replaced):\n{}\n", scrub.text(&log_tail(LOG_LINES))));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_really_goes_out_encrypted() {
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let to = port.local_addr().unwrap();
        let first = std::thread::spawn(move || {
            let mut b = [0u8; 1];
            std::io::Read::read_exact(&mut port.accept().unwrap().0, &mut b).unwrap();
            b[0]
        });
        assert!(agent().unwrap().post(&format!("https://{to}/")).send_string("{}").is_err(), "nobody answers there");
        // if nothing came, this plain byte ends the waiting
        let _ = std::net::TcpStream::connect(to).and_then(|mut c| std::io::Write::write_all(&mut c, b"x"));
        assert_eq!(first.join().unwrap(), 0x16, "the first byte of a TLS handshake");
    }

    #[test]
    fn settings_say_nothing_about_the_user() {
        let s: hex_core::Settings = serde_json::from_value(serde_json::json!({
            "theme": "black", "coverSize": 220, "tray": true, "disabledLaunchers": ["epic"],
            "wallpaper": "C:\\Users\\Ivan\\pic.png",
            "homeRows": [{"id": "col:Secret", "on": true}], "homePins": ["steam:570", "custom:mine"],
            "fromANewerBuild": {"folder": "D:\\Ivan", "list": ["a"], "on": true}
        }))
        .unwrap();
        let v = plain_settings(serde_json::to_value(s).unwrap());
        let text = v.to_string();
        for gone in ["Ivan", "Secret", "570", "mine", "pic.png"] {
            assert!(!text.contains(gone), "{gone}: {text}");
        }
        assert_eq!((&v["theme"], &v["coverSize"], &v["tray"]), (&"black".into(), &220.into(), &true.into()));
        assert_eq!((&v["disabledLaunchers"][0], &v["homePins"], &v["wallpaper"]), (&"epic".into(), &"<2>".into(), &"<set>".into()));
        assert_eq!(v["fromANewerBuild"], serde_json::json!({"folder": "<set>", "list": "<1>", "on": true}));
        // every choice that is written out must still be a choice from a fixed list
        let d = plain_settings(serde_json::to_value(hex_core::Settings::default()).unwrap());
        assert!(!d.to_string().contains("<set>"), "a new text setting: is its value safe to send? {d}");
    }

    #[test]
    fn missing_pictures_are_counted_and_not_named() {
        let mut g = hex_core::Game::merge(hex_core::ScannedGame::new(hex_core::Source::Steam, "570", "Secret Game", true), &Default::default());
        let bare = g.clone();
        g.cover = Some("C:\\Users\\Ivan\\cover.jpg".into());
        g.square = g.cover.clone();
        let line = pictures_line(&[g, bare], true, 7);
        assert_eq!(line, "pictures: no cover 1, no background 2, no logo 2, no square 1, download on, 7 misses remembered");
        assert!(pictures_line(&[], false, 0).contains("download off"));
    }

    #[test]
    fn a_report_that_was_not_sent_keeps_the_words_of_the_user() {
        assert_eq!(with_words(Some(" it broke "), "the report".into()), "it broke\n\nthe report");
        assert_eq!(with_words(Some(" "), "the report".into()), "the report");
        assert_eq!(with_words(None, "the report".into()), "the report");
    }

    #[test]
    fn only_what_was_shown_can_be_sent() {
        assert!(body("it broke", true, None).is_err());
        let p = Preview { version: "1".into(), os: "Windows".into(), diagnostics: "the report".into() };
        let b = body("  it broke ", true, Some(&p)).unwrap();
        assert_eq!(b, serde_json::json!({"version": "1", "os": "Windows", "text": "it broke", "diagnostics": "the report"}));
        assert_eq!(body("it broke", false, Some(&p)).unwrap()["diagnostics"], "");
        assert!(body(" ", false, Some(&p)).is_err());
    }
}
