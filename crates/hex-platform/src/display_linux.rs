//! Displays on Linux: each desktop has its own way. X11 `xrandr`, Plasma `kscreen-doctor`, GNOME Mutter on the session bus. In Game Mode
//! gamescope owns the screen and Steam sets resolution and refresh rate per game, so Hex keeps out of it.

use crate::caps::{DisplayControl, DisplayMode, DisplayPart, Screen, ScreenPlace, Support};
use crate::error::{Capability, PlatformError, Reason, Result};
use crate::linux::which;
use crate::screens::{desk_of, Desk, Layout};
use crate::unix::run_capture;
use crate::xrandr::Xrandr;
use crate::{kscreen, mutter};
use std::collections::HashMap;
use std::time::Duration;
use zbus::blocking::Proxy;
use zbus::zvariant::{Structure, Value};

pub struct Displays;

fn desk() -> Desk {
    let is_set = |k: &str| std::env::var_os(k).is_some_and(|v| !v.is_empty());
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    desk_of(crate::host::game_mode(), is_set("WAYLAND_DISPLAY"), is_set("DISPLAY"), &desktop)
}

fn failed(what: &str) -> PlatformError {
    PlatformError::Other(what.into())
}

// ---- Plasma

const DOCTOR: &str = "kscreen-doctor";

fn plasma() -> Result<Layout> {
    run_capture(DOCTOR, &["-j"], Duration::from_secs(5)).and_then(|t| kscreen::parse(&t)).ok_or_else(|| failed("kscreen-doctor told nothing"))
}

fn plasma_say(from: &Layout, to: &Layout) {
    let words = kscreen::commands(from, to);
    if !words.is_empty() {
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        // its exit code says nothing; the caller looks at the displays
        let _ = run_capture(DOCTOR, &words, Duration::from_secs(10));
    }
}

fn plasma_change(f: impl Fn(&Layout) -> Option<Layout>) -> Result<()> {
    let was = plasma()?;
    let want = f(&was).ok_or_else(|| PlatformError::NotFound("display mode".into()))?;
    if want == was {
        return Ok(());
    }
    plasma_say(&was, &want);
    let mut is = None;
    for n in 0..5 {
        if n > 0 {
            std::thread::sleep(Duration::from_millis(300));
        }
        is = plasma().ok();
        if is.as_ref().is_some_and(|l| kscreen::done(&want, l)) {
            return Ok(());
        }
    }
    // half of it may have been taken
    if let Some(back) = is.as_ref().filter(|l| l.outs.len() == was.outs.len() && l.outs.iter().all(|o| was.out(&o.id).is_some())) {
        plasma_say(back, &was);
    }
    Err(failed("kscreen-doctor changed nothing"))
}

// ---- GNOME

const MUTTER: &str = "org.gnome.Mutter.DisplayConfig";
const MUTTER_PATH: &str = "/org/gnome/Mutter/DisplayConfig";
/// `ApplyMonitorsConfig`: until the next sign-in, not saved.
const TEMPORARY: u32 = 1;

fn gnome<T>(f: impl FnOnce(&Proxy<'_>) -> Result<T>) -> Result<T> {
    let c = crate::desktop::session().map_err(|e| failed(&e.to_string()))?;
    let p = Proxy::new(&c, MUTTER, MUTTER_PATH, MUTTER).map_err(|e| failed(&e.to_string()))?;
    f(&p)
}

/// The answer without its types. `left` ends a reply that never does.
fn plain(v: &Value<'_>, left: &mut usize) -> serde_json::Value {
    use serde_json::Value as J;
    *left = left.saturating_sub(1);
    if *left == 0 {
        return J::Null;
    }
    match v {
        Value::Bool(b) => J::from(*b),
        Value::I32(n) => J::from(*n),
        Value::U32(n) => J::from(*n),
        Value::F64(n) => J::from(*n),
        Value::Str(s) => J::from(s.as_str()),
        Value::Value(v) => plain(v, left),
        Value::Array(a) => a.iter().map(|v| plain(v, left)).collect(),
        Value::Structure(s) => s.fields().iter().map(|v| plain(v, left)).collect(),
        Value::Dict(d) => d.iter().filter_map(|(k, v)| if let Value::Str(k) = k { Some((k.to_string(), plain(v, left))) } else { None }).collect(),
        _ => J::Null,
    }
}

fn gnome_state(p: &Proxy<'_>) -> Result<mutter::State> {
    // newer versions can be told to refuse changes; older ones do not have the question
    if p.get_property::<bool>("ApplyMonitorsConfigAllowed").is_ok_and(|ok| !ok) {
        return Err(PlatformError::unsupported(Capability::DisplayControl, Reason::NotImplemented));
    }
    let m = p.call_method("GetCurrentState", &()).map_err(|e| failed(&e.to_string()))?;
    let body = m.body();
    let s: Structure<'_> = body.deserialize().map_err(|e| failed(&e.to_string()))?;
    mutter::parse(&plain(&Value::Structure(s), &mut 300_000)).ok_or_else(|| failed("the answer of Mutter was not understood"))
}

fn gnome_apply(p: &Proxy<'_>, s: &mutter::State, want: &Layout) -> zbus::Result<()> {
    type Props = HashMap<&'static str, Value<'static>>;
    let monitor = |m: mutter::Monitor| -> (String, String, Props) {
        let mut props = Props::new();
        if m.underscan {
            props.insert("underscanning", true.into());
        }
        // left out it would be "default", and HDR would go off with every other change
        props.extend(m.color.map(|c| ("color-mode", c.into())));
        props.extend(m.range.map(|c| ("rgb-range", c.into())));
        (m.id, m.mode, props)
    };
    let places: Vec<_> = mutter::places(want)
        .into_iter()
        .map(|p| (p.x, p.y, p.scale, p.transform, p.primary, p.monitors.into_iter().map(monitor).collect::<Vec<_>>()))
        .collect();
    let mut props = Props::new();
    props.extend(s.layout_mode.map(|m| ("layout-mode", m.into())));
    if !s.leased.is_empty() {
        let leased: Vec<(String, String, String, String)> = s.leased.iter().cloned().map(|[a, b, c, d]| (a, b, c, d)).collect();
        props.insert("monitors-for-lease", Value::new(leased));
    }
    p.call_method("ApplyMonitorsConfig", &(s.serial, TEMPORARY, places, props)).map(drop)
}

fn gnome_change(f: impl Fn(&Layout) -> Option<Layout>) -> Result<()> {
    gnome(|p| {
        let mut last = failed("Mutter changed nothing");
        // a display that came or went in between makes the serial old: once more with the new one
        for _ in 0..2 {
            let s = gnome_state(p)?;
            let want = f(&s.layout).ok_or_else(|| PlatformError::NotFound("display mode".into()))?;
            if want == s.layout {
                return Ok(());
            }
            match gnome_apply(p, &s, &want) {
                Ok(()) => return Ok(()),
                Err(e) => last = failed(&e.to_string()),
            }
        }
        Err(last)
    })
}

// ---- both

fn layout() -> Result<Layout> {
    match desk() {
        Desk::Plasma => plasma(),
        Desk::Gnome => gnome(|p| gnome_state(p).map(|s| s.layout)),
        _ => Err(PlatformError::unsupported(Capability::DisplayControl, Reason::NotImplemented)),
    }
}

fn change(f: impl Fn(&Layout) -> Option<Layout>) -> Result<()> {
    match desk() {
        Desk::Plasma => plasma_change(f),
        Desk::Gnome => gnome_change(f),
        _ => Err(PlatformError::unsupported(Capability::DisplayControl, Reason::NotImplemented)),
    }
}

impl DisplayControl for Displays {
    fn support(&self) -> Support {
        match desk() {
            Desk::X11 => Xrandr.support(),
            Desk::Plasma if which(DOCTOR).is_none() => Support::Unsupported(Reason::MissingDependency),
            Desk::Plasma => Support::Partial("Plasma under Wayland, through kscreen-doctor"),
            Desk::Gnome => Support::Partial("GNOME under Wayland, through Mutter"),
            Desk::Other => Support::Unsupported(Reason::NotImplemented),
        }
    }
    fn screens(&self) -> Result<Vec<Screen>> {
        match desk() {
            Desk::X11 => Xrandr.screens(),
            _ => Ok(layout()?.screens()),
        }
    }
    fn places(&self) -> Result<Vec<ScreenPlace>> {
        match desk() {
            Desk::X11 => Xrandr.places(),
            _ => Err(PlatformError::unsupported(Capability::DisplayControl, Reason::NotImplemented)),
        }
    }
    fn modes(&self, id: &str) -> Result<Vec<DisplayMode>> {
        match desk() {
            Desk::X11 => Xrandr.modes(id),
            _ => Ok(layout()?.modes(id)),
        }
    }
    fn set_mode(&self, id: &str, mode: DisplayMode) -> Result<()> {
        match desk() {
            Desk::X11 => Xrandr.set_mode(id, mode),
            _ => change(|l| l.with_mode(id, mode)),
        }
    }
    fn set_hdr(&self, id: &str, on: bool) -> Result<()> {
        match desk() {
            Desk::X11 => Xrandr.set_hdr(id, on),
            _ => change(|l| l.with_hdr(id, on)),
        }
    }
    fn set_main(&self, id: &str) -> Result<()> {
        match desk() {
            Desk::X11 => Xrandr.set_main(id),
            _ => change(|l| l.with_main(id)),
        }
    }
    fn lasting(&self) -> bool {
        desk() == Desk::Plasma
    }
    fn snapshot(&self) -> Option<String> {
        layout().ok()?.snapshot()
    }
    fn put_back(&self, part: DisplayPart, id: &str, snapshot: &str) -> Result<()> {
        change(|l| l.put_back(part, id, snapshot))
    }
}
