//! What a system menu needs from the OS: sound volume and output, sleep / restart / shut down, batteries, network.
//! Also [`DryRun`], a stand-in that only remembers what it was asked, for development and tests.

use crate::caps::Support;
use crate::error::{PlatformError, Result};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioOutput {
    pub id: String,
    pub name: String,
    pub current: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioState {
    /// 0..=100 of the default output.
    pub volume: u8,
    pub muted: bool,
    /// Empty where the output cannot be switched.
    pub outputs: Vec<AudioOutput>,
}

pub trait AudioControl: Send + Sync {
    fn support(&self) -> Support;
    /// An error when there is no sound device: the menu then shows no sound rows.
    fn state(&self) -> Result<AudioState>;
    /// The outputs alone, also when the current one has no volume of its own. Empty where the output cannot be switched.
    fn outputs(&self) -> Result<Vec<AudioOutput>> {
        self.state().map(|s| s.outputs)
    }
    fn set_volume(&self, percent: u8) -> Result<()>;
    fn set_muted(&self, muted: bool) -> Result<()>;
    /// `id` must be one of the ids `state` listed.
    fn set_output(&self, id: &str) -> Result<()>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PowerAction {
    Sleep,
    Restart,
    Shutdown,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerAbilities {
    pub sleep: bool,
    pub restart: bool,
    pub shutdown: bool,
}

/// A power plan of Windows, a power profile of Linux.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerPlan {
    pub id: String,
    /// In the language of the system; empty when only the id is known (`performance`, `balanced`, `power-saver`).
    pub name: String,
    pub current: bool,
}

pub trait PowerControl: Send + Sync {
    fn support(&self) -> Support;
    /// What this machine and this user may do right now.
    fn abilities(&self) -> PowerAbilities;
    /// Never forces programs to close: one with unsaved work can still stop a restart.
    fn run(&self, action: PowerAction) -> Result<()>;
    /// What this user may choose from without a password. Empty: nothing to choose here.
    fn plans(&self) -> Vec<PowerPlan> {
        Vec::new()
    }
    /// `id` must be one of `plans`.
    fn set_plan(&self, _id: &str) -> Result<()> {
        Err(PlatformError::unsupported(crate::Capability::Power, crate::Reason::NotImplemented))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PadLevel {
    Empty,
    Low,
    Medium,
    Full,
}

/// A controller that reports its charge: an exact percentage or, for Xbox pads, one of four levels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PadBattery {
    pub name: String,
    pub percent: Option<u8>,
    pub level: Option<PadLevel>,
    pub charging: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NetworkKind {
    Wifi,
    Wired,
    /// Connected, by something else (VPN, mobile, unknown).
    Other,
    Offline,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Network {
    pub kind: NetworkKind,
    /// False: connected to a network that has no internet.
    pub internet: bool,
}

/// Read-only facts; `None` / empty means "not here", and the menu shows nothing for it.
pub trait SystemStatus: Send + Sync {
    fn support(&self) -> Support {
        Support::Full
    }
    fn battery(&self) -> Option<Battery>;
    /// The computer runs from its battery right now. A full battery on the charger is not "charging" and still no.
    fn on_battery(&self) -> bool {
        false
    }
    fn network(&self) -> Option<Network>;
    /// `changed` is called from a thread of the system, for as long as the program runs, whenever the ways out of this computer changed. It may
    /// be called often and for nothing; [`SystemStatus::network`] has the answer.
    fn watch_network(&self, changed: Box<dyn Fn() + Send + Sync>) -> Result<()> {
        drop(changed);
        Err(PlatformError::unsupported(crate::Capability::SystemStatus, crate::error::Reason::NotImplemented))
    }
    fn pads(&self) -> Vec<PadBattery>;
}

/// Is there a way out into the internet, by the routing table? "Connecting" a UDP socket only looks the way up, nothing is sent.
#[cfg_attr(target_os = "linux", allow(dead_code, reason = "Linux reads the table itself"))]
pub(crate) fn has_way_out() -> bool {
    use std::net::{Ipv4Addr, Ipv6Addr, UdpSocket};
    let v4 = || UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).and_then(|s| s.connect((Ipv4Addr::new(1, 1, 1, 1), 53)));
    let v6 = || UdpSocket::bind((Ipv6Addr::UNSPECIFIED, 0)).and_then(|s| s.connect((Ipv6Addr::new(0x2606, 0x4700, 0x4700, 0, 0, 0, 0, 0x1111), 53)));
    v4().is_ok() || v6().is_ok()
}

impl AudioControl for crate::unsupported::Unsupported {
    fn support(&self) -> Support {
        Support::Unsupported(self.0)
    }
    fn state(&self) -> Result<AudioState> {
        Err(PlatformError::unsupported(crate::Capability::Audio, self.0))
    }
    fn set_volume(&self, _: u8) -> Result<()> {
        Err(PlatformError::unsupported(crate::Capability::Audio, self.0))
    }
    fn set_muted(&self, _: bool) -> Result<()> {
        Err(PlatformError::unsupported(crate::Capability::Audio, self.0))
    }
    fn set_output(&self, _: &str) -> Result<()> {
        Err(PlatformError::unsupported(crate::Capability::Audio, self.0))
    }
}

impl PowerControl for crate::unsupported::Unsupported {
    fn support(&self) -> Support {
        Support::Unsupported(self.0)
    }
    fn abilities(&self) -> PowerAbilities {
        PowerAbilities::default()
    }
    fn run(&self, _: PowerAction) -> Result<()> {
        Err(PlatformError::unsupported(crate::Capability::Power, self.0))
    }
}

// ---- batteries of Sony pads (input report layouts as in the Linux hid-playstation driver) --------------------------------------------

/// DualSense status byte: the low nibble is the charge in tenths, the high one the charging state.
pub fn dualsense_battery(status: u8) -> Option<(u8, bool)> {
    let pct = ((status & 0x0f) * 10 + 5).min(100);
    match status >> 4 {
        0 => Some((pct, false)),
        1 => Some((pct, true)),
        2 => Some((100, true)),
        _ => None, // voltage / temperature out of range, or a charging error
    }
}

/// DualShock 4 status byte: the low nibble is the charge, bit 4 says a cable is plugged in.
pub fn dualshock4_battery(status: u8) -> Option<(u8, bool)> {
    let (cap, cable) = (status & 0x0f, status & 0x10 != 0);
    match (cable, cap) {
        (_, 0..=9) => Some((cap * 10 + 5, cable)),
        (_, 10) | (true, 11) => Some((100, cable)),
        (false, _) => Some((100, false)),
        _ => None,
    }
}

// ---- dry run -------------------------------------------------------------------------------------------------------------------------

/// Changes nothing on the PC. Volume and output live in memory, power actions are only recorded.
pub struct DryRun {
    audio: Mutex<AudioState>,
    pub asked: Mutex<Vec<PowerAction>>,
}

impl Default for DryRun {
    fn default() -> Self {
        let out = |id: &str, name: &str, current| AudioOutput { id: id.into(), name: name.into(), current };
        DryRun {
            audio: Mutex::new(AudioState { volume: 40, muted: false, outputs: vec![out("tv", "TV (HDMI)", true), out("phones", "Headphones", false)] }),
            asked: Mutex::new(Vec::new()),
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl AudioControl for DryRun {
    fn support(&self) -> Support {
        Support::Full
    }
    fn state(&self) -> Result<AudioState> {
        Ok(lock(&self.audio).clone())
    }
    fn set_volume(&self, percent: u8) -> Result<()> {
        lock(&self.audio).volume = percent.min(100);
        Ok(())
    }
    fn set_muted(&self, muted: bool) -> Result<()> {
        lock(&self.audio).muted = muted;
        Ok(())
    }
    fn set_output(&self, id: &str) -> Result<()> {
        let mut a = lock(&self.audio);
        if !a.outputs.iter().any(|o| o.id == id) {
            return Err(PlatformError::NotFound("sound output".into()));
        }
        a.outputs.iter_mut().for_each(|o| o.current = o.id == id);
        Ok(())
    }
}

impl PowerControl for DryRun {
    fn support(&self) -> Support {
        Support::Full
    }
    fn abilities(&self) -> PowerAbilities {
        PowerAbilities { sleep: true, restart: true, shutdown: true }
    }
    fn run(&self, action: PowerAction) -> Result<()> {
        lock(&self.asked).push(action);
        eprintln!("[hex] dry run: {action:?} not performed");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sony_status_bytes() {
        assert_eq!(dualsense_battery(0x07), Some((75, false)));
        assert_eq!(dualsense_battery(0x13), Some((35, true)));
        assert_eq!(dualsense_battery(0x0a), Some((100, false)));
        assert_eq!(dualsense_battery(0x2a), Some((100, true)));
        assert_eq!(dualsense_battery(0xf0), None);
        assert_eq!(dualshock4_battery(0x04), Some((45, false)));
        assert_eq!(dualshock4_battery(0x1b), Some((100, true)));
        assert_eq!(dualshock4_battery(0x1f), None);
    }

    #[test]
    fn dry_run_only_remembers() {
        let d = DryRun::default();
        d.set_volume(200).unwrap();
        d.set_output("phones").unwrap();
        assert!(d.set_output("nope").is_err());
        let s = d.state().unwrap();
        assert_eq!(s.volume, 100);
        assert_eq!(s.outputs.iter().filter(|o| o.current).map(|o| o.id.as_str()).collect::<Vec<_>>(), ["phones"]);
        d.run(PowerAction::Shutdown).unwrap();
        assert_eq!(*d.asked.lock().unwrap(), [PowerAction::Shutdown]);
    }
}
