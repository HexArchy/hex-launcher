//! Moonlight host on Windows: Vibepollo, then Apollo, then Sunshine, from the uninstall list and the Program Files folders.

#![allow(unsafe_code, reason = "Win32 table of ports and session check")]

use crate::caps::{StreamingHost, Support};
use crate::error::Result;
use crate::stores::InstallVariant;
use crate::streaming::{StreamingHostInfo, StreamingProduct, SUNSHINE_WEB_UI};
use std::path::{Path, PathBuf};

pub struct WinStreaming;

/// What was found: the product word and the program folder (`<dir>\config\apps.json` is its list of apps).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WinHost {
    /// "Vibepollo", "Apollo" or "Sunshine"
    pub name: &'static str,
    pub dir: PathBuf,
}

impl WinHost {
    pub fn product(&self) -> StreamingProduct {
        match self.name {
            "Vibepollo" => StreamingProduct::Vibepollo,
            "Apollo" => StreamingProduct::Apollo,
            _ => StreamingProduct::Sunshine,
        }
    }
}

impl StreamingHost for WinStreaming {
    fn support(&self) -> Support {
        Support::Full
    }

    fn find(&self) -> Result<Option<StreamingHostInfo>> {
        Ok(find_with(false).map(|h| {
            let config_dir = h.dir.join("config");
            StreamingHostInfo {
                product: h.product(),
                apps_json: config_dir.join("apps.json"),
                config_dir,
                web_ui: SUNSHINE_WEB_UI.to_string(),
                variant: InstallVariant::Registry,
                needs_elevation: true,
            }
        }))
    }

    fn session_active(&self) -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_REMOTESESSION};
        // SAFETY: a plain value in, a plain value out.
        let remote = unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0;
        remote || matches!(self.find(), Ok(Some(h)) if crate::streaming::streams_now(&h, &udp_ports()))
    }
}

/// Local UDP ports in use, from the system's table; no process is opened.
fn udp_ports() -> Vec<u16> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetExtendedUdpTable, UDP_TABLE_BASIC};
    use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};
    let mut out = Vec::new();
    // a count, then rows of u32s: address and port (IPv4), or address, scope and port (IPv6); the port is the last one, in network order
    for (family, row) in [(AF_INET, 2usize), (AF_INET6, 6)] {
        let mut size = 0u32;
        // SAFETY: the first call only asks for the size; in the second one `buf` has at least `size` bytes and is aligned for u32.
        let buf = unsafe {
            GetExtendedUdpTable(std::ptr::null_mut(), &mut size, 0, u32::from(family), UDP_TABLE_BASIC, 0);
            size += 1024; // sockets opened in between
            let mut buf = vec![0u32; size as usize / 4 + 1];
            if GetExtendedUdpTable(buf.as_mut_ptr().cast(), &mut size, 0, u32::from(family), UDP_TABLE_BASIC, 0) != 0 {
                continue;
            }
            buf
        };
        out.extend(buf[1..].chunks_exact(row).take(buf[0] as usize).map(|r| u16::from_be(r[row - 1] as u16)));
    }
    out
}

/// Product by name: the text must START with the product word and the word must end there ("MySunshine" is out).
/// "Apollo Twin" still passes here; the real guard is `looks_installed` (server binary / apps.json), then the system-folder check.
pub fn product_of(text: &str) -> Option<&'static str> {
    let l = text.trim().to_lowercase();
    for (word, name) in [("vibepollo", "Vibepollo"), ("apollo", "Apollo"), ("sunshine", "Sunshine")] {
        if let Some(rest) = l.strip_prefix(word) {
            if rest.chars().next().map(|c| !c.is_alphanumeric()).unwrap_or(true) {
                return Some(name);
            }
        }
    }
    None
}

fn rank(name: &str) -> u8 {
    match name {
        "Vibepollo" => 0,
        "Apollo" => 1,
        _ => 2,
    }
}

/// An install folder counts only with a real server binary or an existing config\apps.json (a bare `config` folder is not enough).
fn looks_installed(dir: &Path) -> bool {
    ["sunshine.exe", "apollo.exe", "vibepollo.exe"].iter().any(|b| dir.join(b).is_file()) || dir.join("config").join("apps.json").is_file()
}

/// Windows / System32 and the like: never a place we write into.
pub fn is_system_dir(dir: &Path) -> bool {
    let d = dir.to_string_lossy().to_lowercase().replace('/', "\\");
    ["SystemRoot", "windir"].iter().filter_map(std::env::var_os).any(|w| {
        let w = w.to_string_lossy().to_lowercase().replace('/', "\\");
        let w = w.trim_end_matches('\\');
        !w.is_empty() && (d == w || d.starts_with(&format!("{w}\\")))
    })
}

/// Picks the best host out of (display name / folder name, install dir) candidates: Vibepollo, then Apollo, then Sunshine.
pub fn pick_host(cands: Vec<(String, PathBuf)>) -> Option<WinHost> {
    let mut hosts: Vec<WinHost> = cands
        .into_iter()
        .filter_map(|(label, dir)| {
            let name = product_of(&label).or_else(|| dir.file_name().and_then(|n| n.to_str()).and_then(product_of))?;
            (!is_system_dir(&dir) && looks_installed(&dir)).then_some(WinHost { name, dir })
        })
        .collect();
    hosts.sort_by_key(|h| rank(h.name));
    hosts.into_iter().next()
}

/// `elevated`: only machine-wide (HKLM) installs count, the user-writable HKCU keys are not trusted for an admin write.
fn registry_candidates(elevated: bool) -> Vec<(String, PathBuf)> {
    use winreg::enums::*;
    use winreg::RegKey;
    let mut out = Vec::new();
    let mut roots = vec![(HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY), (HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY)];
    if !elevated {
        roots.push((HKEY_CURRENT_USER, KEY_WOW64_64KEY));
    }
    for (root, view) in roots {
        let Ok(un) = RegKey::predef(root).open_subkey_with_flags(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall", KEY_READ | view) else { continue };
        for k in un.enum_keys().flatten() {
            let Ok(sub) = un.open_subkey_with_flags(&k, KEY_READ) else { continue };
            let name: String = sub.get_value("DisplayName").unwrap_or_default();
            if product_of(&name).is_none() && product_of(&k).is_none() {
                continue;
            }
            let label = if name.is_empty() { k.clone() } else { name };
            let loc: String = sub.get_value("InstallLocation").unwrap_or_default();
            let mut dir = PathBuf::from(loc.trim().trim_matches('"'));
            if dir.as_os_str().is_empty() {
                // fall back to the folder of the uninstaller / icon (MsiExec.exe /X{..} would give System32: filtered by is_system_dir)
                let u: String = sub.get_value("UninstallString").or_else(|_| sub.get_value("DisplayIcon")).unwrap_or_default();
                let u = u.trim().trim_start_matches('"');
                let u = u.split('"').next().unwrap_or(u);
                let u = u.split(',').next().unwrap_or(u);
                dir = Path::new(u).parent().map(|p| p.to_path_buf()).unwrap_or_default();
            }
            if !dir.as_os_str().is_empty() {
                out.push((label, dir));
            }
        }
    }
    out
}

fn default_folders() -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    for var in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
        if let Some(pf) = std::env::var_os(var) {
            for n in ["Vibepollo", "Apollo", "Sunshine"] {
                out.push((n.to_string(), PathBuf::from(&pf).join(n)));
            }
        }
    }
    out
}

/// The host of this PC. `elevated`: machine-wide installs only (used by the UAC helper).
pub fn find_with(elevated: bool) -> Option<WinHost> {
    let mut c = registry_candidates(elevated);
    c.extend(default_folders());
    pick_host(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-test-host-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn host_picking() {
        let a = tmp("hostA");
        let b = tmp("hostB");
        std::fs::create_dir_all(a.join("config")).unwrap();
        std::fs::write(a.join("sunshine.exe"), b"x").unwrap();
        std::fs::create_dir_all(b.join("config")).unwrap();
        std::fs::write(b.join("config").join("apps.json"), "{}").unwrap();
        let h = pick_host(vec![("Sunshine".into(), b.clone()), ("Apollo".into(), a.clone())]).unwrap();
        assert_eq!(h.name, "Apollo");
        assert_eq!(h.dir, a);
        let h = pick_host(vec![("Sunshine".into(), b.clone()), ("Vibepollo 1.2".into(), a.clone())]).unwrap();
        assert_eq!(h.name, "Vibepollo");
        // not an install folder / not a product
        assert!(pick_host(vec![("Apollo".into(), a.join("missing"))]).is_none());
        assert!(pick_host(vec![("Something".into(), PathBuf::from("."))]).is_none());
        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
    }

    /// Reads only: a socket of our own is in the system's table.
    #[test]
    fn open_ports_are_listed() {
        let s = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        assert!(udp_ports().contains(&s.local_addr().unwrap().port()));
        if let Ok(s6) = std::net::UdpSocket::bind("[::1]:0") {
            assert!(udp_ports().contains(&s6.local_addr().unwrap().port()));
        }
    }

    #[test]
    fn host_guards() {
        // bare config folder, no server binary: not a host
        let c = tmp("hostC");
        std::fs::create_dir_all(c.join("config")).unwrap();
        assert!(pick_host(vec![("Apollo Twin".into(), c.clone())]).is_none());
        assert_eq!(product_of("MySunshine"), None);
        assert_eq!(product_of("Sunshine"), Some("Sunshine"));
        assert_eq!(product_of("Vibepollo 1.2"), Some("Vibepollo"));
        if let Some(w) = std::env::var_os("SystemRoot") {
            let sys = PathBuf::from(w).join("System32");
            assert!(is_system_dir(&sys));
            assert!(pick_host(vec![("Apollo".into(), sys)]).is_none());
        }
        let _ = std::fs::remove_dir_all(&c);
    }
}
