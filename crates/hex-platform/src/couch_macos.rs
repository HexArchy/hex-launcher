//! System menu on macOS: volume and power through the system's own tools, the output through Core Audio (`coreaudio.rs`);
//! controller batteries come from GameController in hex-app (`macpads.rs`).

use crate::caps::Support;
use crate::couch::*;
use crate::error::{PlatformError, Result};
use crate::unix::run_capture;
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);
/// The first restart or shut down waits for the user's answer to the Automation question.
const ASK: Duration = Duration::from_secs(120);

fn system_events(verb: &str) -> Result<String> {
    let script = format!("tell application \"System Events\" to {verb}");
    run_capture("/usr/bin/osascript", &["-e", &script], ASK).ok_or_else(|| PlatformError::Other(format!("{verb} was not allowed")))
}

fn run(program: &str, args: &[&str]) -> Result<String> {
    run_capture(program, args, WAIT).ok_or_else(|| PlatformError::Other(format!("{program} failed")))
}

pub struct OsaAudio;

impl AudioControl for OsaAudio {
    fn support(&self) -> Support {
        Support::Full
    }
    fn state(&self) -> Result<AudioState> {
        let out =
            run("/usr/bin/osascript", &["-e", "set v to (get volume settings)", "-e", "(output volume of v as text) & \" \" & (output muted of v as text)"])?;
        let (vol, muted) = out.trim().split_once(' ').unwrap_or((out.trim(), "false"));
        // "missing value": the output (HDMI, some DACs) has no volume of its own
        let volume = vol.parse::<u8>().map_err(|_| PlatformError::NotFound("sound output with a volume".into()))?;
        Ok(AudioState { volume: volume.min(100), muted: muted == "true", outputs: crate::coreaudio::outputs() })
    }
    fn outputs(&self) -> Result<Vec<AudioOutput>> {
        Ok(crate::coreaudio::outputs())
    }
    fn set_volume(&self, percent: u8) -> Result<()> {
        run("/usr/bin/osascript", &["-e", &format!("set volume output volume {}", percent.min(100))]).map(drop)
    }
    fn set_muted(&self, muted: bool) -> Result<()> {
        run("/usr/bin/osascript", &["-e", &format!("set volume output muted {muted}")]).map(drop)
    }
    fn set_output(&self, id: &str) -> Result<()> {
        crate::coreaudio::set_output(id)
    }
}

pub struct MacPower;

impl PowerControl for MacPower {
    fn support(&self) -> Support {
        Support::Partial("restart and shut down ask once for the Automation permission")
    }
    fn abilities(&self) -> PowerAbilities {
        PowerAbilities { sleep: true, restart: true, shutdown: true }
    }
    fn run(&self, action: PowerAction) -> Result<()> {
        match action {
            PowerAction::Sleep => run("/usr/bin/pmset", &["sleepnow"]),
            PowerAction::Restart => system_events("restart"),
            PowerAction::Shutdown => system_events("shut down"),
        }
        .map(drop)
    }
}

pub struct MacStatus;

/// ` -InternalBattery-0 (id=123)  62%; charging; 1:10 remaining present: true`
pub fn parse_pmset(text: &str) -> Option<Battery> {
    let line = text.lines().find(|l| l.contains("InternalBattery"))?;
    let (before, after) = line.split_once('%')?;
    let digits = before.rsplit(|c: char| !c.is_ascii_digit()).next()?;
    let state = after.split(';').nth(1).unwrap_or_default().trim();
    Some(Battery { percent: digits.parse::<u8>().ok()?.min(100), charging: state == "charging" })
}

/// The kind of `iface` in `networksetup -listallhardwareports`.
pub fn port_kind(ports: &str, iface: &str) -> NetworkKind {
    let mut port = "";
    for l in ports.lines() {
        if let Some(p) = l.strip_prefix("Hardware Port: ") {
            port = p;
        } else if l.strip_prefix("Device: ").is_some_and(|d| d.trim() == iface) {
            return match port {
                "Wi-Fi" => NetworkKind::Wifi,
                p if p.contains("Ethernet") || p.contains("LAN") => NetworkKind::Wired,
                _ => NetworkKind::Other,
            };
        }
    }
    NetworkKind::Other
}

/// `Now drawing from 'Battery Power'`
pub fn draws_from_battery(text: &str) -> bool {
    text.lines().next().is_some_and(|l| l.contains("'Battery Power'"))
}

/// The notice macOS itself posts when the network configuration changed, as something to read from.
#[allow(unsafe_code, reason = "notify(3) of libSystem")]
fn network_news() -> Result<std::fs::File> {
    use std::os::fd::FromRawFd;
    extern "C" {
        fn notify_register_file_descriptor(name: *const std::ffi::c_char, fd: *mut std::ffi::c_int, flags: std::ffi::c_int, token: *mut std::ffi::c_int)
            -> u32;
    }
    let (mut fd, mut token) = (-1, 0);
    // SAFETY: a terminated name and two valid out-pointers; with flags 0 the descriptor is a new one that is ours.
    let e = unsafe { notify_register_file_descriptor(c"com.apple.system.config.network_change".as_ptr(), &mut fd, 0, &mut token) };
    if e != 0 || fd < 0 {
        return Err(PlatformError::Other(format!("notify error {e}")));
    }
    // SAFETY: as above, nobody else closes it.
    Ok(unsafe { std::fs::File::from_raw_fd(fd) })
}

impl SystemStatus for MacStatus {
    fn on_battery(&self) -> bool {
        run("/usr/bin/pmset", &["-g", "batt"]).is_ok_and(|t| draws_from_battery(&t))
    }
    fn battery(&self) -> Option<Battery> {
        parse_pmset(&run("/usr/bin/pmset", &["-g", "batt"]).ok()?)
    }
    fn pads(&self) -> Vec<PadBattery> {
        Vec::new()
    }
    fn network(&self) -> Option<Network> {
        if !has_way_out() {
            return Some(Network { kind: NetworkKind::Offline, internet: false });
        }
        let route = run("/sbin/route", &["-n", "get", "default"]).unwrap_or_default();
        // a network without IPv4, or a tunnel: there is a way out, only its kind is not known
        let Some(iface) = route.lines().find_map(|l| l.trim().strip_prefix("interface: ")) else {
            return Some(Network { kind: NetworkKind::Other, internet: true });
        };
        let ports = run("/usr/sbin/networksetup", &["-listallhardwareports"]).unwrap_or_default();
        Some(Network { kind: port_kind(&ports, iface), internet: true })
    }
    fn watch_network(&self, changed: Box<dyn Fn() + Send + Sync>) -> Result<()> {
        let mut news = network_news()?;
        std::thread::Builder::new().name("network-news".into()).spawn(move || {
            // four bytes for each notice: which one it was, and there is only this one
            while std::io::Read::read_exact(&mut news, &mut [0u8; 4]).is_ok() {
                changed();
            }
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_output_is_parsed() {
        let b = parse_pmset("Now drawing from 'AC Power'\n -InternalBattery-0 (id=4653155)\t62%; charging; 1:10 remaining present: true\n");
        assert_eq!(b, Some(Battery { percent: 62, charging: true }));
        assert_eq!(parse_pmset("Now drawing from 'AC Power'\n"), None);
        assert!(!draws_from_battery("Now drawing from 'AC Power'\n -InternalBattery-0 (id=1)\t100%; charged;"));
        assert!(draws_from_battery("Now drawing from 'Battery Power'\n -InternalBattery-0 (id=1)\t62%; discharging;"));
        let ports = "Hardware Port: Wi-Fi\nDevice: en0\n\nHardware Port: USB 10/100 LAN\nDevice: en5\n";
        assert_eq!(port_kind(ports, "en0"), NetworkKind::Wifi);
        assert_eq!(port_kind(ports, "en5"), NetworkKind::Wired);
        assert_eq!(port_kind(ports, "utun3"), NetworkKind::Other);
    }
}
