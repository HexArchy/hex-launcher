//! Moonlight hosts. Windows: Vibepollo / Apollo / Sunshine found by hex-app/src/vibepollo.rs (registry + Program Files).
//! Linux and macOS: Sunshine, whose `apps.json` has the same format Vibepollo uses (Vibepollo and Apollo are Sunshine
//! forks), so hex-app's apps.json writer works unchanged once it gets the folder from here.
//!
//! Sunshine's config folder: `$XDG_CONFIG_HOME/sunshine` (`~/.config/sunshine`, native package and AppImage, also macOS),
//! Flatpak `~/.var/app/dev.lizardbyte.app.Sunshine/config/sunshine`.

use crate::caps::{StreamingHost, Support};
use crate::error::Result;
use crate::platform::Os;
use crate::stores::InstallVariant;
use serde::Serialize;
use std::path::{Path, PathBuf};

pub const SUNSHINE_WEB_UI: &str = "https://localhost:47990";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StreamingProduct {
    Vibepollo,
    Apollo,
    Sunshine,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamingHostInfo {
    pub product: StreamingProduct,
    pub config_dir: PathBuf,
    /// The file Hex adds its "big screen" entry to.
    pub apps_json: PathBuf,
    pub web_ui: String,
    pub variant: InstallVariant,
    /// Writing `apps_json` needs administrator rights (Program Files on Windows; never on Linux/macOS).
    pub needs_elevation: bool,
}

/// The UDP port the picture of a stream leaves from. Sunshine and its forks open it with the first session and close it after the
/// last one (`stream.cpp`, `start_broadcast` / `end_broadcast`); everything they keep open all the time is TCP or another port.
pub fn video_port(conf: &str) -> u16 {
    let base = conf.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == "port").and_then(|(_, v)| v.trim().parse::<u16>().ok());
    base.filter(|p| *p <= 65500).unwrap_or(47989) + 9
}

/// Is a session of this host open? `udp`: the local UDP ports in use.
pub(crate) fn streams_now(host: &StreamingHostInfo, udp: &[u16]) -> bool {
    udp.contains(&video_port(&std::fs::read_to_string(host.config_dir.join("sunshine.conf")).unwrap_or_default()))
}

/// Local ports in `/proc/net/udp` and `udp6`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn proc_udp_ports(text: &str) -> Vec<u16> {
    text.lines().skip(1).filter_map(|l| u16::from_str_radix(l.split_whitespace().nth(1)?.rsplit(':').next()?, 16).ok()).collect()
}

/// Local ports in `netstat -an -p udp` of macOS (`udp4  0  0  *.47998  *.*`).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn netstat_udp_ports(text: &str) -> Vec<u16> {
    text.lines().filter(|l| l.starts_with("udp")).filter_map(|l| l.split_whitespace().nth(3)?.rsplit('.').next()?.parse().ok()).collect()
}

#[cfg(target_os = "linux")]
fn udp_ports() -> Vec<u16> {
    ["/proc/net/udp", "/proc/net/udp6"].iter().filter_map(|f| std::fs::read_to_string(f).ok()).flat_map(|t| proc_udp_ports(&t)).collect()
}
#[cfg(target_os = "macos")]
fn udp_ports() -> Vec<u16> {
    crate::unix::run_capture("/usr/sbin/netstat", &["-an", "-p", "udp"], std::time::Duration::from_secs(3)).map(|t| netstat_udp_ports(&t)).unwrap_or_default()
}
#[cfg(windows)]
fn udp_ports() -> Vec<u16> {
    Vec::new()
}

pub fn sunshine_candidates(os: Os, home: &Path, xdg_config: Option<&Path>) -> Vec<(PathBuf, InstallVariant)> {
    let cfg = xdg_config.map(Path::to_path_buf).unwrap_or_else(|| home.join(".config"));
    match os {
        Os::Linux => {
            vec![(cfg.join("sunshine"), InstallVariant::Native), (home.join(".var/app/dev.lizardbyte.app.Sunshine/config/sunshine"), InstallVariant::Flatpak)]
        }
        Os::Macos => vec![(cfg.join("sunshine"), InstallVariant::Native)],
        Os::Windows => Vec::new(),
    }
}

/// First candidate holding `sunshine.conf` or `apps.json`.
pub fn find_sunshine(os: Os, home: &Path, xdg_config: Option<&Path>, exists: impl Fn(&Path) -> bool) -> Option<StreamingHostInfo> {
    sunshine_candidates(os, home, xdg_config).into_iter().find(|(d, _)| exists(&d.join("sunshine.conf")) || exists(&d.join("apps.json"))).map(|(d, variant)| {
        StreamingHostInfo {
            product: StreamingProduct::Sunshine,
            apps_json: d.join("apps.json"),
            config_dir: d,
            web_ui: SUNSHINE_WEB_UI.to_string(),
            variant,
            needs_elevation: false,
        }
    })
}

pub struct Sunshine {
    pub os: Os,
    pub home: PathBuf,
    pub xdg_config: Option<PathBuf>,
}

impl StreamingHost for Sunshine {
    fn support(&self) -> Support {
        Support::Full
    }
    fn find(&self) -> Result<Option<StreamingHostInfo>> {
        Ok(find_sunshine(self.os, &self.home, self.xdg_config.as_deref(), |p| p.exists()))
    }
    fn session_active(&self) -> bool {
        matches!(self.find(), Ok(Some(h)) if streams_now(&h, &udp_ports()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_is_seen_by_its_port() {
        assert_eq!(video_port(""), 47998);
        assert_eq!(video_port("sunshine_name = PC\nport = 48989\n"), 48998);
        assert_eq!(video_port("port = 65535"), 47998, "no room for the ports after it");
        let proc = "  sl  local_address rem_address   st\n  12: 00000000:BB7E 00000000:0000 07 0 0\n  13: 0100007F:0035 00000000:0000 07 0 0\n";
        assert_eq!(proc_udp_ports(proc), [47998, 53]);
        assert_eq!(
            netstat_udp_ports(
                "Active Internet connections\nProto Recv-Q Send-Q  Local Address  Foreign Address\nudp4  0  0  *.47998  *.*\nudp6  0  0  *.5353  *.*\n"
            ),
            [47998, 5353]
        );
        let d = std::env::temp_dir().join(format!("hexplat-stream-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("sunshine.conf"), "port = 50000\n").unwrap();
        let host = StreamingHostInfo {
            product: StreamingProduct::Sunshine,
            apps_json: d.join("apps.json"),
            config_dir: d.clone(),
            web_ui: String::new(),
            variant: InstallVariant::Native,
            needs_elevation: false,
        };
        assert!(streams_now(&host, &[53, 50009]));
        assert!(!streams_now(&host, &[53, 47998]));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn native_then_flatpak_and_needs_a_config_file() {
        let home = Path::new("/home/u");
        let only = |want: &'static str| move |p: &Path| p == Path::new(want);
        let h = find_sunshine(Os::Linux, home, None, only("/home/u/.config/sunshine/sunshine.conf")).unwrap();
        assert_eq!(h.apps_json, Path::new("/home/u/.config/sunshine/apps.json"));
        assert_eq!(h.variant, InstallVariant::Native);
        assert!(!h.needs_elevation);
        let h = find_sunshine(Os::Linux, home, None, only("/home/u/.var/app/dev.lizardbyte.app.Sunshine/config/sunshine/apps.json")).unwrap();
        assert_eq!(h.variant, InstallVariant::Flatpak);
        assert!(find_sunshine(Os::Linux, home, None, |_| false).is_none());
        assert!(find_sunshine(Os::Windows, home, None, |_| true).is_none());
        let h = find_sunshine(Os::Macos, Path::new("/Users/u"), None, |_| true).unwrap();
        assert_eq!(h.config_dir, Path::new("/Users/u/.config/sunshine"));
    }
}
