//! System menu on Linux: sound through `pactl` (PipeWire and PulseAudio) or WirePlumber's `wpctl`, power through logind, the rest
//! from `/sys` and `/proc`.

use crate::caps::Support;
use crate::couch::*;
use crate::desktop;
use crate::error::{PlatformError, Reason, Result};
use crate::linux::which;
use crate::unix::run_capture;
use std::path::Path;
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(3);

fn run(program: &str, args: &[&str]) -> Result<String> {
    run_capture(program, args, WAIT).ok_or_else(|| PlatformError::Other(format!("{program} failed")))
}

pub struct Pactl;

/// `pactl --format=json list sinks` plus the default sink's name.
pub fn parse_sinks(json: &str, default: &str) -> Option<AudioState> {
    let sinks: Vec<serde_json::Value> = serde_json::from_str(json).ok()?;
    let name = |s: &serde_json::Value| s["name"].as_str().unwrap_or_default().to_string();
    let cur = sinks.iter().find(|s| name(s) == default)?;
    let percent = cur["volume"].as_object()?.values().filter_map(|c| c["value_percent"].as_str()?.trim().trim_end_matches('%').parse::<u32>().ok()).max()?;
    Some(AudioState {
        volume: percent.min(100) as u8,
        muted: cur["mute"].as_bool().unwrap_or(false),
        outputs: sinks
            .iter()
            .map(|s| AudioOutput { id: name(s), name: s["description"].as_str().map_or_else(|| name(s), str::to_string), current: name(s) == default })
            .collect(),
    })
}

/// `wpctl get-volume`: `Volume: 0.45 [MUTED]`. Names no outputs, so the choice of an output is not offered.
pub fn parse_wpctl(text: &str) -> Option<AudioState> {
    let rest = text.trim().strip_prefix("Volume:")?;
    let v: f64 = rest.split_whitespace().next()?.parse().ok()?;
    Some(AudioState { volume: (v * 100.0).round().clamp(0.0, 100.0) as u8, muted: rest.contains("[MUTED]"), outputs: Vec::new() })
}

const WP_SINK: &str = "@DEFAULT_AUDIO_SINK@";

impl AudioControl for Pactl {
    fn support(&self) -> Support {
        if which("pactl").is_some() {
            Support::Full
        } else if which("wpctl").is_some() {
            Support::Partial("volume only; pactl (pulseaudio-utils) adds the choice of an output")
        } else {
            Support::Unsupported(Reason::MissingDependency)
        }
    }
    fn state(&self) -> Result<AudioState> {
        if which("pactl").is_none() {
            return parse_wpctl(&run("wpctl", &["get-volume", WP_SINK])?).ok_or_else(|| PlatformError::NotFound("sound output".into()));
        }
        let default = run("pactl", &["get-default-sink"])?;
        parse_sinks(&run("pactl", &["--format=json", "list", "sinks"])?, default.trim()).ok_or_else(|| PlatformError::NotFound("sound output".into()))
    }
    fn set_volume(&self, percent: u8) -> Result<()> {
        if which("pactl").is_none() {
            return run("wpctl", &["set-volume", WP_SINK, &format!("{}%", percent.min(100))]).map(drop);
        }
        run("pactl", &["set-sink-volume", "@DEFAULT_SINK@", &format!("{}%", percent.min(100))]).map(drop)
    }
    fn set_muted(&self, muted: bool) -> Result<()> {
        if which("pactl").is_none() {
            return run("wpctl", &["set-mute", WP_SINK, if muted { "1" } else { "0" }]).map(drop);
        }
        run("pactl", &["set-sink-mute", "@DEFAULT_SINK@", if muted { "1" } else { "0" }]).map(drop)
    }
    fn set_output(&self, id: &str) -> Result<()> {
        if !self.state()?.outputs.iter().any(|o| o.id == id) {
            return Err(PlatformError::NotFound("sound output".into()));
        }
        run("pactl", &["set-default-sink", id]).map(drop)
    }
}

pub struct Logind;

impl PowerControl for Logind {
    fn support(&self) -> Support {
        if desktop::has_logind() {
            Support::Full
        } else {
            Support::Unsupported(Reason::MissingDependency)
        }
    }
    fn abilities(&self) -> PowerAbilities {
        PowerAbilities { sleep: desktop::login_can("CanSuspend"), restart: desktop::login_can("CanReboot"), shutdown: desktop::login_can("CanPowerOff") }
    }
    fn run(&self, action: PowerAction) -> Result<()> {
        let verb = match action {
            PowerAction::Sleep => "Suspend",
            PowerAction::Restart => "Reboot",
            PowerAction::Shutdown => "PowerOff",
        };
        desktop::login_do(verb).map_err(|e| PlatformError::Other(e.to_string()))
    }
    /// power-profiles-daemon (or tuned, which answers to the same command). It asks no password of the user at the screen.
    fn plans(&self) -> Vec<PowerPlan> {
        if which("powerprofilesctl").is_none() {
            return Vec::new();
        }
        let list = run("powerprofilesctl", &["list"]).map(|t| crate::xrandr::parse_profiles(&t)).unwrap_or_default();
        list.into_iter().map(|(id, current)| PowerPlan { id, name: String::new(), current }).collect()
    }
    fn set_plan(&self, id: &str) -> Result<()> {
        if !self.plans().iter().any(|p| p.id == id) {
            return Err(PlatformError::NotFound("power profile".into()));
        }
        run("powerprofilesctl", &["set", id]).map(drop)
    }
}

pub struct SysfsStatus;

/// `/sys/class/power_supply`: batteries of the machine, and (scope `Device`) of controllers.
pub fn batteries(root: &Path) -> (Option<Battery>, Vec<PadBattery>) {
    let (mut own, mut pads) = (None, Vec::new());
    for dir in std::fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.path()) {
        let read = |f: &str| std::fs::read_to_string(dir.join(f)).ok().map(|s| s.trim().to_string());
        if read("type").as_deref() != Some("Battery") {
            continue;
        }
        let Some(percent) = read("capacity").and_then(|c| c.parse::<u8>().ok()).map(|p| p.min(100)) else { continue };
        let charging = read("status").as_deref() == Some("Charging");
        if read("scope").as_deref() != Some("Device") {
            own.get_or_insert(Battery { percent, charging });
            continue;
        }
        let id = dir.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        let model = read("model_name").unwrap_or_default();
        // mice, keyboards and headsets report here too
        let known = format!("{id} {}", model.to_lowercase());
        if ["controller", "gamepad", "dualsense", "dualshock", "xbox", "xpadneo", "gip", "joy-con", "nintendo"].iter().any(|k| known.contains(k)) {
            let name = if id.starts_with("ps-controller") {
                "PlayStation".to_string()
            } else if model.is_empty() {
                "Gamepad".into()
            } else {
                model
            };
            pads.push(PadBattery { name, percent: Some(percent), level: None, charging });
        }
    }
    (own, pads)
}

/// The interface of the default route in `/proc/net/route` (the lowest metric wins).
pub fn default_iface(route: &str) -> Option<String> {
    route
        .lines()
        .skip(1)
        .filter_map(|l| {
            let c: Vec<&str> = l.split_whitespace().collect();
            (c.len() > 7 && c[1] == "00000000" && c[7] == "00000000").then(|| (c[6].parse::<u32>().unwrap_or(u32::MAX), c[0].to_string()))
        })
        .min()
        .map(|(_, i)| i)
}

/// The same for `/proc/net/ipv6_route`: destination, its length, source, its length, next hop, metric, references, uses, flags, interface,
/// the numbers in hex. The kernel keeps a "no way out" default on `lo`.
pub fn default_iface6(route: &str) -> Option<String> {
    const REJECT: u32 = 0x200;
    let hex = |s: &str| u32::from_str_radix(s, 16).unwrap_or(u32::MAX);
    route
        .lines()
        .filter_map(|l| {
            let c: Vec<&str> = l.split_whitespace().collect();
            let default = c.len() > 9 && c[0].bytes().all(|b| b == b'0') && c[1] == "00" && hex(c[8]) & REJECT == 0 && c[9] != "lo";
            default.then(|| (hex(c[5]), c[9].to_string()))
        })
        .min()
        .map(|(_, i)| i)
}

/// The machine's own battery is being emptied ("Full" and "Not charging" are said on the charger).
pub fn discharging(root: &Path) -> bool {
    std::fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.path()).any(|dir| {
        let is = |f: &str, v: &str| std::fs::read_to_string(dir.join(f)).is_ok_and(|s| s.trim() == v);
        is("type", "Battery") && !is("scope", "Device") && is("status", "Discharging")
    })
}

/// The kernel's own news about links, addresses and routes (what `ip monitor` reads). A cable that is pulled takes its IPv4 routes along
/// without a word about them, so the links and addresses are listened to as well.
#[allow(unsafe_code, reason = "a netlink socket")]
fn route_news() -> Result<std::os::fd::OwnedFd> {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    let groups = libc::RTMGRP_LINK | libc::RTMGRP_IPV4_IFADDR | libc::RTMGRP_IPV4_ROUTE | libc::RTMGRP_IPV6_ROUTE;
    // SAFETY: a new descriptor that belongs to nobody else; `sockaddr_nl` is plain data for which zero is valid, and its size is passed.
    unsafe {
        let fd = libc::socket(libc::AF_NETLINK, libc::SOCK_RAW | libc::SOCK_CLOEXEC, libc::NETLINK_ROUTE);
        if fd < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let fd = OwnedFd::from_raw_fd(fd);
        let mut a: libc::sockaddr_nl = std::mem::zeroed();
        a.nl_family = libc::AF_NETLINK as libc::sa_family_t;
        a.nl_groups = groups as u32;
        if libc::bind(fd.as_raw_fd(), (&raw const a).cast(), std::mem::size_of_val(&a) as libc::socklen_t) != 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(fd)
    }
}

/// Sleeps until there is news; what it says is not read. False: the socket is of no use any more.
#[allow(unsafe_code, reason = "a netlink socket")]
fn heard(socket: &std::os::fd::OwnedFd) -> bool {
    use std::os::fd::AsRawFd;
    let mut buf = [0u8; 4096];
    // SAFETY: the buffer is as long as said, the descriptor is open.
    let n = unsafe { libc::recv(socket.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len(), 0) };
    // more news than the socket holds is news as well
    n > 0 || n < 0 && matches!(std::io::Error::last_os_error().raw_os_error(), Some(libc::ENOBUFS | libc::EINTR))
}

impl SystemStatus for SysfsStatus {
    fn on_battery(&self) -> bool {
        discharging(Path::new("/sys/class/power_supply"))
    }
    fn battery(&self) -> Option<Battery> {
        batteries(Path::new("/sys/class/power_supply")).0
    }
    fn pads(&self) -> Vec<PadBattery> {
        batteries(Path::new("/sys/class/power_supply")).1
    }
    fn network(&self) -> Option<Network> {
        let route = std::fs::read_to_string("/proc/net/route").ok()?;
        // a network without IPv4 has its way out in the other table only
        let v6 = || default_iface6(&std::fs::read_to_string("/proc/net/ipv6_route").ok()?);
        let Some(iface) = default_iface(&route).or_else(v6) else { return Some(Network { kind: NetworkKind::Offline, internet: false }) };
        let dir = Path::new("/sys/class/net").join(&iface);
        let kind = if dir.join("wireless").is_dir() {
            NetworkKind::Wifi
        } else if dir.join("device").exists() {
            NetworkKind::Wired
        } else {
            NetworkKind::Other
        };
        Some(Network { kind, internet: true })
    }
    fn watch_network(&self, changed: Box<dyn Fn() + Send + Sync>) -> Result<()> {
        let socket = route_news()?;
        std::thread::Builder::new().name("network-news".into()).spawn(move || {
            while heard(&socket) {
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
    fn pactl_json() {
        let j = r#"[{"name":"hdmi","description":"TV","mute":false,"volume":{"front-left":{"value_percent":"40%"},"front-right":{"value_percent":"42%"}}},
                    {"name":"usb","description":"Headset","mute":true,"volume":{}}]"#;
        let s = parse_sinks(j, "hdmi").unwrap();
        assert_eq!((s.volume, s.muted, s.outputs.len(), s.outputs[0].current), (42, false, 2, true));
        assert!(parse_sinks(j, "gone").is_none());
    }

    #[test]
    fn wpctl_text() {
        let s = parse_wpctl("Volume: 0.45 [MUTED]\n").unwrap();
        assert_eq!((s.volume, s.muted, s.outputs.len()), (45, true, 0));
        assert_eq!(parse_wpctl("Volume: 1.30").unwrap().volume, 100);
        assert!(parse_wpctl("Translate ID error").is_none());
    }

    #[test]
    fn default_route() {
        let t = "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\nwlan0\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\neth0\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000\n";
        assert_eq!(default_iface(t).as_deref(), Some("eth0"));
        assert_eq!(default_iface("Iface\n"), None);
    }

    #[test]
    fn default_route_without_ipv4() {
        const ANY: &str = "00000000000000000000000000000000";
        let line = |to: &str, len: &str, metric: &str, flags: &str, dev: &str| {
            format!("{to} {len} {ANY} 00 fe800000000000000000000000000001 {metric} 00000001 00000000 {flags} {dev:>8}\n")
        };
        let none = line(ANY, "00", "ffffffff", "00200200", "lo") + &line("fe800000000000000000000000000000", "40", "00000100", "00000001", "eth0");
        assert_eq!(default_iface6(&none), None);
        let t = none + &line(ANY, "00", "00000258", "00000003", "wlan0") + &line(ANY, "00", "00000064", "00000003", "eth0");
        assert_eq!(default_iface6(&t).as_deref(), Some("eth0"));
    }
}
