//! Displays under X11 through `xrandr`, the documented command line of the RandR extension. What it sets lasts until the session ends.
//! Wayland is not its business (`kscreen.rs`, `mutter.rs`), and Game Mode sets modes per game: not offered there. HDR does not exist under
//! X11. The parser runs everywhere, so its tests do too.

use crate::caps::{DisplayMode, Screen};

/// What `xrandr --query` says of one connected output that is on, with the rate of each mode as it has to be given back to `--rate`.
#[derive(Debug, Clone, PartialEq)]
pub struct Output {
    pub screen: Screen,
    /// Its corner on the desktop.
    pub at: (i32, i32),
    pub modes: Vec<(DisplayMode, String)>,
}

fn size(s: &str) -> Option<(u32, u32)> {
    let (w, h) = s.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

/// "3840x2160+2560+0"; left of or above the first display the numbers are "+-1920+0".
fn corner(s: &str) -> Option<(i32, i32)> {
    let mut p = s.split('+');
    size(p.next()?)?;
    Some((p.next()?.parse().ok()?, p.next()?.parse().ok()?))
}

pub fn parse(text: &str) -> Vec<Output> {
    let mut out: Vec<Output> = Vec::new();
    let mut on = false;
    for l in text.lines() {
        if !l.starts_with(' ') {
            let mut w = l.split_whitespace();
            let (name, state) = (w.next().unwrap_or_default(), w.next());
            // an output that is connected and off has no "3840x2160+0+0"
            let at = l.split_whitespace().find(|p| p.split_once('+').is_some_and(|(s, _)| size(s).is_some()));
            on = state == Some("connected") && at.is_some();
            if on {
                out.push(Output {
                    screen: Screen {
                        id: name.into(),
                        name: name.into(),
                        main: l.contains(" connected primary "),
                        mode: DisplayMode { width: 0, height: 0, refresh_hz: 0 },
                        hdr: None,
                    },
                    at: at.and_then(corner).unwrap_or_default(),
                    modes: Vec::new(),
                });
            }
            continue;
        }
        let Some(o) = out.last_mut().filter(|_| on) else { continue };
        let mut w = l.split_whitespace();
        // interlaced modes ("1920x1080i") and custom names do not parse and are left out
        let Some((width, height)) = w.next().and_then(size) else { continue };
        for r in w {
            let rate = r.trim_end_matches(['*', '+']);
            let Ok(hz) = rate.parse::<f64>() else { continue };
            let m = DisplayMode { width, height, refresh_hz: hz.round() as u32 };
            if r.contains('*') {
                o.screen.mode = m;
            }
            // 60.00 and 59.94 are one choice; the first is the better one, unless the other is in use
            match o.modes.iter_mut().find(|(have, _)| *have == m) {
                Some(have) if r.contains('*') => have.1 = rate.into(),
                Some(_) => {}
                None => o.modes.push((m, rate.into())),
            }
        }
    }
    out.retain(|o| o.screen.mode.width > 0);
    // no output is marked as primary: programs then take the first one
    if !out.iter().any(|o| o.screen.main) {
        if let Some(o) = out.first_mut() {
            o.screen.main = true;
        }
    }
    out
}

/// `powerprofilesctl list`: `* balanced:` is the current one, the lines below each are details.
pub fn parse_profiles(text: &str) -> Vec<(String, bool)> {
    text.lines()
        .filter_map(|l| {
            let (current, rest) = l.strip_prefix("* ").map(|r| (true, r)).or_else(|| l.strip_prefix("  ").map(|r| (false, r)))?;
            let name = rest.strip_suffix(':')?;
            (!name.is_empty() && !name.contains(char::is_whitespace)).then(|| (name.to_string(), current))
        })
        .collect()
}

#[cfg(target_os = "linux")]
mod x11 {
    use super::*;
    use crate::caps::{DisplayControl, ScreenPlace, Support};
    use crate::error::{Capability, PlatformError, Reason, Result};
    use crate::linux::which;
    use crate::unix::run_capture;
    use std::time::Duration;

    pub struct Xrandr;

    fn run(args: &[&str]) -> Result<String> {
        run_capture("xrandr", args, Duration::from_secs(5)).ok_or_else(|| PlatformError::Other("xrandr failed".into()))
    }

    fn outputs() -> Result<Vec<Output>> {
        if !Xrandr.support().is_usable() {
            return Err(PlatformError::unsupported(Capability::DisplayControl, Reason::NotImplemented));
        }
        Ok(parse(&run(&["--query"])?))
    }

    fn output(id: &str) -> Result<Output> {
        outputs()?.into_iter().find(|o| o.screen.id == id).ok_or_else(|| PlatformError::NotFound("display".into()))
    }

    impl DisplayControl for Xrandr {
        fn support(&self) -> Support {
            if crate::host::game_mode() || std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_none() {
                Support::Unsupported(Reason::NotImplemented)
            } else if which("xrandr").is_none() {
                Support::Unsupported(Reason::MissingDependency)
            } else {
                Support::Partial("X11 only, no HDR")
            }
        }
        fn screens(&self) -> Result<Vec<Screen>> {
            Ok(outputs()?.into_iter().map(|o| o.screen).collect())
        }
        fn places(&self) -> Result<Vec<ScreenPlace>> {
            Ok(outputs()?.into_iter().map(|o| ScreenPlace { id: o.screen.id, name: o.screen.name, x: o.at.0, y: o.at.1 }).collect())
        }
        fn modes(&self, id: &str) -> Result<Vec<DisplayMode>> {
            Ok(output(id)?.modes.into_iter().map(|(m, _)| m).collect())
        }
        fn set_mode(&self, id: &str, mode: DisplayMode) -> Result<()> {
            let o = output(id)?;
            let (m, rate) = o.modes.iter().find(|(m, _)| *m == mode).ok_or_else(|| PlatformError::NotFound("display mode".into()))?;
            run(&["--output", id, "--mode", &format!("{}x{}", m.width, m.height), "--rate", rate]).map(drop)
        }
        fn set_hdr(&self, _: &str, _: bool) -> Result<()> {
            Err(PlatformError::unsupported(Capability::DisplayControl, Reason::NotOnThisOs))
        }
        fn set_main(&self, id: &str) -> Result<()> {
            output(id)?;
            run(&["--output", id, "--primary"]).map(drop)
        }
    }
}
#[cfg(target_os = "linux")]
pub use x11::Xrandr;

#[cfg(test)]
mod tests {
    use super::*;

    const QUERY: &str = "\
Screen 0: minimum 320 x 200, current 6400 x 2160, maximum 16384 x 16384
HDMI-1 connected 3840x2160+2560+0 (normal left inverted right x axis y axis) 1600mm x 900mm
   3840x2160     60.00*+  59.94   120.00
   1920x1080    120.00    60.00
   1920x1080i    60.00
DP-1 connected primary 2560x1440+0+0 (normal left inverted right x axis y axis) 600mm x 340mm
   2560x1440    164.96*+  59.95
DP-2 disconnected (normal left inverted right x axis y axis)
DP-3 connected (normal left inverted right x axis y axis)
   1920x1080     60.00 +
";

    #[test]
    fn outputs_that_are_on() {
        let o = parse(QUERY);
        assert_eq!(o.iter().map(|o| (o.screen.id.as_str(), o.screen.main)).collect::<Vec<_>>(), [("HDMI-1", false), ("DP-1", true)]);
        assert_eq!((o[0].at, o[1].at), ((2560, 0), (0, 0)));
        assert_eq!(parse(&QUERY.replace("+2560+0", "+-3840+-20"))[0].at, (-3840, -20));
        assert_eq!(o[0].screen.mode, DisplayMode { width: 3840, height: 2160, refresh_hz: 60 });
        assert_eq!(
            o[0].modes.iter().map(|(m, r)| (m.width, m.refresh_hz, r.as_str())).collect::<Vec<_>>(),
            [(3840, 60, "60.00"), (3840, 120, "120.00"), (1920, 120, "120.00"), (1920, 60, "60.00")]
        );
        assert_eq!(o[1].modes[0].1, "164.96");
        assert!(parse("").is_empty());
        assert!(parse(&QUERY.replace(" primary", ""))[0].screen.main);
    }

    #[test]
    fn power_profiles() {
        let t = "  performance:\n    CpuDriver:\tamd_pstate\n    Degraded:   no\n\n* balanced:\n    CpuDriver:\tamd_pstate\n\n  power-saver:\n    PlatformDriver:\tplaceholder\n";
        assert_eq!(parse_profiles(t), [("performance".to_string(), false), ("balanced".to_string(), true), ("power-saver".to_string(), false)]);
    }
}
