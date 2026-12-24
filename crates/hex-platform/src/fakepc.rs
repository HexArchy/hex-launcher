//! Displays, sound, power and streaming of a computer that does not exist: for tests, and for `HEX_DRY_RUN`, where nothing of the real
//! one may change.

use crate::caps::{DisplayControl, DisplayMode, DisplayPart, Screen, StreamingHost, Support};
use crate::couch::{AudioControl, AudioOutput, AudioState, PowerAbilities, PowerAction, PowerControl, PowerPlan};
use crate::error::{PlatformError, Result};
use crate::streaming::StreamingHostInfo;
use std::sync::{Mutex, MutexGuard};

#[derive(Debug, Clone)]
pub struct State {
    pub screens: Vec<Screen>,
    /// The same list for every display.
    pub modes: Vec<DisplayMode>,
    pub outputs: Vec<AudioOutput>,
    pub plans: Vec<PowerPlan>,
    pub streaming: bool,
    /// Like Plasma: the main display and the mode are saved, and there is a snapshot.
    pub lasting: bool,
    /// Calls that fail from now on: `mode`, `hdr`, `main`, `sound`, `plan`, `screens` (cannot be read).
    pub broken: Vec<&'static str>,
    /// Every change that was made, in order.
    pub log: Vec<String>,
}

pub struct FakePc(Mutex<State>);

pub const fn mode(width: u32, height: u32, refresh_hz: u32) -> DisplayMode {
    DisplayMode { width, height, refresh_hz }
}

impl Default for FakePc {
    fn default() -> Self {
        let out = |id: &str, name: &str, current| AudioOutput { id: id.into(), name: name.into(), current };
        let plan = |id: &str, current| PowerPlan { id: id.into(), name: String::new(), current };
        FakePc(Mutex::new(State {
            screens: vec![
                Screen { id: "desk".into(), name: "Desk".into(), main: true, mode: mode(2560, 1440, 165), hdr: Some(false) },
                Screen { id: "tv".into(), name: "TV".into(), main: false, mode: mode(3840, 2160, 60), hdr: Some(false) },
            ],
            modes: vec![mode(1920, 1080, 60), mode(2560, 1440, 60), mode(2560, 1440, 165), mode(3840, 2160, 60), mode(3840, 2160, 120)],
            outputs: vec![out("phones", "Headphones", true), out("tv", "TV (HDMI)", false)],
            plans: vec![plan("balanced", true), plan("performance", false)],
            streaming: false,
            lasting: false,
            broken: Vec::new(),
            log: Vec::new(),
        }))
    }
}

impl FakePc {
    pub fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn change(&self, what: &'static str, line: String, f: impl FnOnce(&mut State) -> Option<()>) -> Result<()> {
        let mut s = self.state();
        if s.broken.contains(&what) {
            return Err(PlatformError::Other(format!("{what} failed")));
        }
        f(&mut s).ok_or_else(|| PlatformError::NotFound(what.into()))?;
        s.log.push(line);
        Ok(())
    }
}

impl DisplayControl for FakePc {
    fn support(&self) -> Support {
        Support::Full
    }
    fn screens(&self) -> Result<Vec<Screen>> {
        let s = self.state();
        (!s.broken.contains(&"screens")).then(|| s.screens.clone()).ok_or_else(|| PlatformError::Other("screens".into()))
    }
    fn modes(&self, id: &str) -> Result<Vec<DisplayMode>> {
        let s = self.state();
        s.screens.iter().any(|x| x.id == id).then(|| s.modes.clone()).ok_or_else(|| PlatformError::NotFound("display".into()))
    }
    fn set_mode(&self, id: &str, m: DisplayMode) -> Result<()> {
        self.change("mode", format!("mode {id} {}x{}@{}", m.width, m.height, m.refresh_hz), |s| {
            s.screens.iter_mut().find(|x| x.id == id)?.mode = m;
            Some(())
        })
    }
    fn set_hdr(&self, id: &str, on: bool) -> Result<()> {
        self.change("hdr", format!("hdr {id} {on}"), |s| {
            s.screens.iter_mut().find(|x| x.id == id)?.hdr = Some(on);
            Some(())
        })
    }
    fn set_main(&self, id: &str) -> Result<()> {
        self.change("main", format!("main {id}"), |s| {
            s.screens.iter().find(|x| x.id == id)?;
            s.screens.iter_mut().for_each(|x| x.main = x.id == id);
            Some(())
        })
    }
    fn lasting(&self) -> bool {
        self.state().lasting
    }
    fn snapshot(&self) -> Option<String> {
        let s = self.state();
        s.lasting.then(|| s.screens.iter().map(|x| format!("{} {} {} {}\n", x.id, x.mode.width, x.mode.height, x.mode.refresh_hz)).collect())
    }
    fn put_back(&self, part: DisplayPart, id: &str, snapshot: &str) -> Result<()> {
        match part {
            DisplayPart::Main => self.set_main(id),
            DisplayPart::Hdr => self.set_hdr(id, false),
            DisplayPart::Mode => {
                let n: Vec<u32> = snapshot.lines().filter_map(|l| l.strip_prefix(id)).flat_map(str::split_whitespace).filter_map(|n| n.parse().ok()).collect();
                let [w, h, hz] = n[..] else { return Err(PlatformError::NotFound("mode".into())) };
                self.set_mode(id, mode(w, h, hz))
            }
        }
    }
}

impl AudioControl for FakePc {
    fn support(&self) -> Support {
        Support::Full
    }
    fn state(&self) -> Result<AudioState> {
        Ok(AudioState { volume: 40, muted: false, outputs: FakePc::state(self).outputs.clone() })
    }
    fn set_volume(&self, _: u8) -> Result<()> {
        Ok(())
    }
    fn set_muted(&self, _: bool) -> Result<()> {
        Ok(())
    }
    fn set_output(&self, id: &str) -> Result<()> {
        self.change("sound", format!("sound {id}"), |s| {
            s.outputs.iter().find(|x| x.id == id)?;
            s.outputs.iter_mut().for_each(|x| x.current = x.id == id);
            Some(())
        })
    }
}

impl PowerControl for FakePc {
    fn support(&self) -> Support {
        Support::Full
    }
    fn abilities(&self) -> PowerAbilities {
        PowerAbilities::default()
    }
    fn run(&self, _: PowerAction) -> Result<()> {
        Ok(())
    }
    fn plans(&self) -> Vec<PowerPlan> {
        FakePc::state(self).plans.clone()
    }
    fn set_plan(&self, id: &str) -> Result<()> {
        self.change("plan", format!("plan {id}"), |s| {
            s.plans.iter().find(|x| x.id == id)?;
            s.plans.iter_mut().for_each(|x| x.current = x.id == id);
            Some(())
        })
    }
}

impl StreamingHost for FakePc {
    fn support(&self) -> Support {
        Support::Full
    }
    fn find(&self) -> Result<Option<StreamingHostInfo>> {
        Ok(None)
    }
    fn session_active(&self) -> bool {
        FakePc::state(self).streaming
    }
}
