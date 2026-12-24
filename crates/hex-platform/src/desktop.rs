//! The Linux desktop over D-Bus: the settings and file dialogs of the portals (GNOME, KDE, wlroots, inside and outside of sandboxes),
//! whether a tray is there, and logind. Every call has a time limit, except the dialog the user is looking at.

use crate::desk::Tone;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;
use zbus::blocking::{connection::Builder, Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

const WAIT: Duration = Duration::from_secs(4);
const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const FILES: &str = "org.freedesktop.portal.FileChooser";

pub(crate) fn session() -> zbus::Result<Connection> {
    Builder::session()?.method_timeout(WAIT).build()
}

fn system() -> zbus::Result<Connection> {
    Builder::system()?.method_timeout(WAIT).build()
}

/// Is somebody answering to `name`, or would D-Bus start it?
fn has_name(c: &Connection, name: &str, startable: bool) -> bool {
    let Ok(bus) = zbus::blocking::fdo::DBusProxy::new(c) else { return false };
    let Ok(n) = zbus::names::BusName::try_from(name) else { return false };
    bus.name_has_owner(n).unwrap_or(false) || (startable && bus.list_activatable_names().is_ok_and(|l| l.iter().any(|x| x.as_str() == name)))
}

/// A number inside any depth of variants (`Read` of old portals wraps twice).
fn number(v: &Value<'_>) -> Option<f64> {
    match v {
        Value::Value(v) => number(v),
        Value::F64(n) => Some(*n),
        Value::U32(n) => Some(f64::from(*n)),
        Value::I32(n) => Some(f64::from(*n)),
        Value::Bool(b) => Some(f64::from(u8::from(*b))),
        _ => None,
    }
}

fn setting(space: &str, key: &str) -> Option<f64> {
    let v = portal_value(space, key)?;
    number(&v)
}

fn portal_value(space: &str, key: &str) -> Option<OwnedValue> {
    let c = session().ok()?;
    let p = Proxy::new(&c, PORTAL, PORTAL_PATH, "org.freedesktop.portal.Settings").ok()?;
    p.call("ReadOne", &(space, key)).or_else(|_| p.call("Read", &(space, key))).ok()
}

/// GNOME's own tool, for a desktop without portals.
fn gsetting(schema: &str, key: &str) -> Option<String> {
    crate::unix::run_capture("gsettings", &["get", schema, key], Duration::from_secs(2)).map(|s| s.trim().to_string())
}

fn word<'a>(v: &'a Value<'_>) -> Option<&'a str> {
    match v {
        Value::Value(v) => word(v),
        Value::Str(s) => Some(s.as_str()),
        _ => None,
    }
}

/// "Time format" of GNOME. Only through the portal: its default depends on the locale, and [`gsetting`] runs without one.
/// Other desktops may have the key too, but not their own choice in it.
pub fn gnome_clock() -> Option<&'static str> {
    std::env::var("XDG_CURRENT_DESKTOP").ok().filter(|d| d.split(':').any(|d| d.eq_ignore_ascii_case("GNOME")))?;
    let v = portal_value("org.gnome.desktop.interface", "clock-format")?;
    match word(&v)? {
        "24h" => Some("h23"),
        "12h" => Some("h12"),
        _ => None,
    }
}

/// "Large text" / the font scale of GNOME, Cinnamon, Budgie, in percent.
pub fn text_scale() -> u32 {
    let (schema, key) = ("org.gnome.desktop.interface", "text-scaling-factor");
    let f = setting(schema, key).or_else(|| gsetting(schema, key)?.parse().ok()).unwrap_or(1.0);
    percent(f)
}

fn percent(factor: f64) -> u32 {
    if (0.5..=3.0).contains(&factor) {
        (factor * 100.0).round() as u32
    } else {
        100
    }
}

/// "High contrast" of the desktop.
pub fn high_contrast() -> bool {
    setting("org.freedesktop.appearance", "contrast")
        .map_or_else(|| gsetting("org.gnome.desktop.a11y.interface", "high-contrast").as_deref() == Some("true"), |n| n == 1.0)
}

/// Orca, or another reader that says so on the accessibility bus.
pub fn screen_reader() -> bool {
    let ask = || {
        let c = session().ok().filter(|c| has_name(c, "org.a11y.Bus", false))?;
        Proxy::new(&c, "org.a11y.Bus", "/org/a11y/bus", "org.a11y.Status").ok()?.get_property::<bool>("ScreenReaderEnabled").ok()
    };
    ask().unwrap_or(false)
}

/// Does the desktop show tray icons? GNOME does not without an extension: a window hidden "to the tray" would be gone there.
pub fn has_tray() -> bool {
    !crate::host::game_mode() && session().is_ok_and(|c| has_name(&c, "org.kde.StatusNotifierWatcher", false))
}

// ---- dialogs -------------------------------------------------------------------------------------------------------------------------

/// Is there anything that can show a file or folder dialog? In Game Mode a window of another program may never come in front, and
/// needs a mouse.
pub fn can_pick() -> bool {
    !crate::host::game_mode() && has_dialog()
}

fn has_dialog() -> bool {
    portal_version().is_some_and(|v| v >= 3) || ["zenity", "kdialog"].iter().any(|p| crate::linux::which(p).is_some())
}

/// Version of the portal's file dialog; choosing folders came with 3.
fn portal_version() -> Option<u32> {
    let c = session().ok().filter(|c| has_name(c, PORTAL, true))?;
    Proxy::new(&c, PORTAL, PORTAL_PATH, FILES).ok()?.get_property("version").ok()
}

/// A file through the portal. Outer `None`: there is no portal.
pub fn portal_file(title: &str) -> Option<Option<PathBuf>> {
    portal_version()?;
    portal_pick(&title.replace('\0', " "), false).ok()
}

/// The desktop's folder dialog: the portal, else zenity or kdialog. `None`: cancelled, or no dialog here ([`can_pick`]).
pub fn pick_folder(title: &str) -> Option<PathBuf> {
    let title = title.replace('\0', " ");
    if portal_version().is_some_and(|v| v >= 3) {
        if let Ok(answer) = portal_pick(&title, true) {
            return answer;
        }
    }
    let run = |c: &mut std::process::Command| {
        let out = c.output().ok().filter(|o| o.status.success())?;
        let s = String::from_utf8(out.stdout).ok()?;
        let s = s.trim_end_matches(['\n', '\r']);
        s.starts_with('/').then(|| PathBuf::from(s))
    };
    if crate::linux::which("zenity").is_some() {
        return run(crate::host::host_command("zenity").args(["--file-selection", "--directory"]).arg(format!("--title={title}")));
    }
    crate::linux::which("kdialog")?;
    run(crate::host::host_command("kdialog").args(["--title", &title, "--getexistingdirectory"]))
}

fn portal_pick(title: &str, folder: bool) -> zbus::Result<Option<PathBuf>> {
    let c = session()?;
    let token = format!("hex{}_{}", std::process::id(), std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.subsec_nanos()));
    let me = c.unique_name().map(|n| n.trim_start_matches(':').replace('.', "_")).unwrap_or_default();
    // the answer is a signal on an object whose name is known beforehand: listen first, then ask
    let expected = format!("{PORTAL_PATH}/request/{me}/{token}");
    let request = Proxy::new(&c, PORTAL, expected.as_str(), "org.freedesktop.portal.Request")?;
    let mut answers = request.receive_signal("Response")?;
    let options: HashMap<&str, Value<'_>> = HashMap::from([("handle_token", Value::from(token.as_str())), ("directory", Value::from(folder))]);
    let handle: OwnedObjectPath = Proxy::new(&c, PORTAL, PORTAL_PATH, FILES)?.call("OpenFile", &("", title, options))?;
    if handle.as_str() != expected {
        return Err(zbus::Error::Failure("the portal is too old".into()));
    }
    let Some(m) = answers.next() else { return Ok(None) };
    let (code, results): (u32, HashMap<String, OwnedValue>) = m.body().deserialize()?;
    let uris = results.get("uris").and_then(|v| v.try_clone().ok()).and_then(|v| Vec::<String>::try_from(v).ok()).unwrap_or_default();
    Ok(uris.first().filter(|_| code == 0).and_then(|u| path_of_uri(u)))
}

/// `file:///home/u/My%20Games` -> `/home/u/My Games`.
fn path_of_uri(uri: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let b = uri.strip_prefix("file://")?.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| b.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    (out.first() == Some(&b'/')).then(|| PathBuf::from(std::ffi::OsString::from_vec(out)))
}

/// A box of the desktop (no portal has one); without zenity and kdialog a text at least becomes a notification, a question cannot.
/// Game Mode: a gamepad cannot answer such a box, so nothing is asked there.
pub fn message(tone: Tone, ask: bool, text: &str) -> Option<bool> {
    // without a screen zenity ends as if the box had been read
    let screen = ["WAYLAND_DISPLAY", "DISPLAY"].iter().any(|k| std::env::var_os(k).is_some_and(|v| !v.is_empty()));
    if !screen || (ask && crate::host::game_mode()) {
        return None;
    }
    // a program that could not even start does not count as an answer
    let run = |p: &str, args: &[&str]| {
        crate::linux::which(p)?;
        crate::host::host_command(p).args(args).status().ok()?.code().map(|c| c == 0)
    };
    let (z, k) = match (ask, tone) {
        (true, _) => ("--question", "--warningyesno"),
        (false, Tone::Error) => ("--error", "--error"),
        (false, Tone::Warning) => ("--warning", "--sorry"),
    };
    let boxed =
        run("zenity", &[z, "--no-markup", "--title=Hex Launcher", &format!("--text={text}")]).or_else(|| run("kdialog", &["--title", "Hex Launcher", k, text]));
    if ask {
        return boxed;
    }
    boxed.or_else(|| run("notify-send", &["--app-name=Hex Launcher", "--", "Hex Launcher", text])).map(|_| true)
}

/// Does another process own this name on the session bus?
pub fn name_taken(name: &str) -> bool {
    session().is_ok_and(|c| has_name(&c, name, false))
}

// ---- logind (systemd and elogind) ----------------------------------------------------------------------------------------------------

const LOGIN: &str = "org.freedesktop.login1";

fn login<T>(f: impl FnOnce(&Proxy<'_>) -> zbus::Result<T>) -> zbus::Result<T> {
    let c = system()?;
    f(&Proxy::new(&c, LOGIN, "/org/freedesktop/login1", "org.freedesktop.login1.Manager")?)
}

pub fn has_logind() -> bool {
    system().is_ok_and(|c| has_name(&c, LOGIN, true))
}

/// `CanSuspend`, `CanReboot`, `CanPowerOff`: only a plain "yes" counts, "challenge" would ask for a password the sofa cannot type.
pub fn login_can(what: &str) -> bool {
    login(|p| p.call::<_, _, String>(what, &())).is_ok_and(|s| s == "yes")
}

/// `Suspend`, `Reboot`, `PowerOff`; never with a password question.
pub fn login_do(what: &str) -> zbus::Result<()> {
    login(|p| p.call::<_, _, ()>(what, &(false,)))
}

/// logind's own countdown to sleep stands still while this file is open.
pub fn inhibit_idle(why: &str) -> zbus::Result<zbus::zvariant::OwnedFd> {
    login(|p| p.call("Inhibit", &("idle", "Hex Launcher", why, "block")))
}

/// The desktop's own countdown to sleep stands still as long as this connection lives. `None`: nobody here takes such a wish.
pub fn inhibit_desktop(why: &str) -> Option<Connection> {
    const GNOME: &str = "org.gnome.SessionManager";
    const OTHERS: &str = "org.freedesktop.PowerManagement";
    /// Against sleep only: the screen may go dark.
    const SUSPEND: u32 = 4;
    let c = session().ok()?;
    let done = if has_name(&c, GNOME, false) {
        Proxy::new(&c, GNOME, "/org/gnome/SessionManager", GNOME).and_then(|p| p.call::<_, _, u32>("Inhibit", &("hex-launcher", 0u32, why, SUSPEND)))
    } else {
        Proxy::new(&c, OTHERS, "/org/freedesktop/PowerManagement/Inhibit", "org.freedesktop.PowerManagement.Inhibit")
            .and_then(|p| p.call::<_, _, u32>("Inhibit", &("Hex Launcher", why)))
    };
    done.is_ok().then_some(c)
}

/// How long nobody has touched keyboard or mouse, from GNOME's compositor. Wayland itself has no such question for one moment.
pub fn idle_gnome() -> Option<Duration> {
    const IDLE: &str = "org.gnome.Mutter.IdleMonitor";
    let c = session().ok()?;
    let p = Proxy::new(&c, IDLE, "/org/gnome/Mutter/IdleMonitor/Core", IDLE).ok()?;
    p.call::<_, _, u64>("GetIdletime", &()).ok().map(Duration::from_millis)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_uris() {
        assert_eq!(number(&Value::new(Value::new(1.25f64))), Some(1.25));
        assert_eq!(number(&Value::from("x")), None);
        assert_eq!((percent(1.25), percent(0.0), percent(f64::NAN)), (125, 100, 100));
        assert_eq!(path_of_uri("file:///home/u/My%20%D0%98%D0%B3%D1%80%D1%8B/100%").unwrap(), PathBuf::from("/home/u/My Игры/100%"));
        assert_eq!(path_of_uri("https://x/y"), None);
    }

    #[test]
    fn a_computer_without_a_desktop_answers_quickly() {
        let t = std::time::Instant::now();
        let _ = (text_scale(), high_contrast(), screen_reader(), has_tray(), can_pick());
        assert!(t.elapsed() < Duration::from_secs(40));
    }
}
