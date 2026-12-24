//! The home networks this PC is in: its own IPv4 addresses on Ethernet and Wi-Fi, and what kind of network the system says each one is.
//! Read only: nothing is sent, no firewall or network setting is changed, and names of networks are not asked for.

use crate::caps::Support;
use crate::error::Result;
use serde::Serialize;
use std::net::Ipv4Addr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LanKind {
    /// The user called it a private (home, work) network.
    Private,
    /// Hotel, cafe, or never asked.
    Public,
    /// This system does not tell.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanNet {
    pub addr: Ipv4Addr,
    /// Length of the network part.
    pub prefix: u8,
    pub kind: LanKind,
}

impl LanNet {
    /// `127.0.0.1`, for tests.
    pub fn this_pc() -> LanNet {
        LanNet { addr: Ipv4Addr::LOCALHOST, prefix: 8, kind: LanKind::Private }
    }

    /// A service for the home may listen here: a private address in a network that is not called public.
    pub fn usable(&self) -> bool {
        self.addr.is_private() && self.kind != LanKind::Public
    }

    /// `ip` is a neighbour in this network (not only somebody who can be reached through a router).
    pub fn contains(&self, ip: Ipv4Addr) -> bool {
        let mask = u32::MAX.checked_shl(32 - u32::from(self.prefix.min(32))).unwrap_or(0);
        u32::from(self.addr) & mask == u32::from(ip) & mask
    }
}

/// Sleeps until somebody connects to `socket` (which does not block), at most `most`. True = somebody is there. The standard library can
/// only wait for ever or not at all.
#[allow(unsafe_code, reason = "poll(2) and WSAPoll on one socket")]
pub fn wait_for_caller(socket: &std::net::TcpListener, most: std::time::Duration) -> bool {
    let ms = i32::try_from(most.as_millis()).unwrap_or(i32::MAX);
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawSocket;
        use windows_sys::Win32::Networking::WinSock::{WSAPoll, POLLRDNORM, WSAPOLLFD};
        let mut fd = WSAPOLLFD { fd: socket.as_raw_socket() as usize, events: POLLRDNORM, revents: 0 };
        // SAFETY: `fd` is one valid entry that lives as long as the call, and `socket` is open behind the reference.
        let n = unsafe { WSAPoll(&mut fd, 1, ms) };
        n > 0
    }
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        let mut fd = libc::pollfd { fd: socket.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        // SAFETY: `fd` is one valid entry that lives as long as the call, and `socket` is open behind the reference.
        let n = unsafe { libc::poll(&mut fd, 1, ms) };
        n > 0
    }
}

pub trait LanInfo: Send + Sync {
    fn support(&self) -> Support;
    /// The network with the way to the internet first. Virtual adapters and VPNs are left out.
    fn nets(&self) -> Result<Vec<LanNet>>;
}

/// For tests: what was put in, exchangeable while something looks at it.
#[derive(Default)]
pub struct FakeLan(pub std::sync::Mutex<Vec<LanNet>>);

impl LanInfo for FakeLan {
    fn support(&self) -> Support {
        Support::Full
    }
    fn nets(&self) -> Result<Vec<LanNet>> {
        Ok(self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone())
    }
}

/// Adapters of virtual machines, containers and VPNs on Linux and macOS: by their name, and every line to a single other end
/// (`IFF_POINTOPOINT`), which is how VPNs with names of their own look ("nordlynx", "proton0").
#[cfg_attr(not(unix), allow(dead_code))]
fn left_out(name: &str, one_other_end: bool) -> bool {
    const START: [&str; 17] =
        ["lo", "docker", "br-", "veth", "virbr", "vmnet", "vboxnet", "tun", "tap", "wg", "utun", "bridge", "awdl", "llw", "tailscale", "zt", "podman"];
    one_other_end || START.iter().any(|s| name.starts_with(s))
}

#[cfg(unix)]
pub struct UnixLan;

#[cfg(unix)]
impl LanInfo for UnixLan {
    fn support(&self) -> Support {
        Support::Partial("the system does not say whether a network is public")
    }

    #[allow(unsafe_code, reason = "getifaddrs")]
    fn nets(&self) -> Result<Vec<LanNet>> {
        let mut out: Vec<(String, LanNet)> = Vec::new();
        let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
        // SAFETY: a valid out-pointer; the list is freed below.
        if unsafe { libc::getifaddrs(&mut list) } != 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let mut at = list;
        while !at.is_null() {
            // SAFETY: `at` is an element of the list getifaddrs made, which lives until freeifaddrs.
            let i = unsafe { &*at };
            at = i.ifa_next;
            if i.ifa_addr.is_null() || i.ifa_netmask.is_null() || i.ifa_flags as i32 & libc::IFF_UP == 0 {
                continue;
            }
            // SAFETY: ifa_addr is a valid sockaddr; its family says what it is.
            if i32::from(unsafe { (*i.ifa_addr).sa_family }) != libc::AF_INET {
                continue;
            }
            // SAFETY: AF_INET addresses and their masks are sockaddr_in; the name is a C string of the list.
            let (addr, mask, name) = unsafe {
                (
                    (*i.ifa_addr.cast::<libc::sockaddr_in>()).sin_addr.s_addr,
                    (*i.ifa_netmask.cast::<libc::sockaddr_in>()).sin_addr.s_addr,
                    std::ffi::CStr::from_ptr(i.ifa_name).to_string_lossy().into_owned(),
                )
            };
            let addr = Ipv4Addr::from(u32::from_be(addr));
            if addr.is_private() && !left_out(&name, i.ifa_flags as i32 & libc::IFF_POINTOPOINT != 0) {
                out.push((name, LanNet { addr, prefix: u32::from_be(mask).count_ones() as u8, kind: LanKind::Unknown }));
            }
        }
        // SAFETY: made by getifaddrs, freed once, no references into it are left.
        unsafe { libc::freeifaddrs(list) };
        let way_out = way_out();
        out.sort_by_key(|(_, n)| Some(n.addr) != way_out);
        Ok(out.into_iter().map(|(_, n)| n).collect())
    }
}

/// The own address the system would use towards the internet. `connect` on a UDP socket only asks the routing table; nothing is sent.
#[cfg(unix)]
fn way_out() -> Option<Ipv4Addr> {
    let s = std::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    s.connect((Ipv4Addr::new(1, 1, 1, 1), 53)).ok()?;
    match s.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(ip) => Some(ip),
        std::net::IpAddr::V6(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_private_addresses_of_networks_that_are_not_public() {
        let n = |a: [u8; 4], kind| LanNet { addr: a.into(), prefix: 24, kind };
        assert!(n([192, 168, 1, 5], LanKind::Private).usable() && n([10, 0, 0, 2], LanKind::Unknown).usable());
        assert!(!n([192, 168, 1, 5], LanKind::Public).usable());
        for a in [[8, 8, 8, 8], [100, 64, 0, 1], [169, 254, 1, 1], [127, 0, 0, 1], [172, 32, 0, 1], [0, 0, 0, 0]] {
            assert!(!n(a, LanKind::Private).usable(), "{a:?}");
        }
        let net = n([192, 168, 1, 5], LanKind::Private);
        assert!(net.contains([192, 168, 1, 77].into()) && !net.contains([192, 168, 2, 77].into()) && !net.contains([8, 8, 8, 8].into()));
        assert!(LanNet { prefix: 0, ..net.clone() }.contains([8, 8, 8, 8].into()));
        assert!(!LanNet { prefix: 32, ..net }.contains([192, 168, 1, 6].into()));
        let by_name = |n| left_out(n, false);
        assert!(by_name("docker0") && by_name("utun3") && !by_name("en0") && !by_name("wlp3s0") && !by_name("eth0"));
        assert!(left_out("nordlynx", true), "a VPN with a name of its own");
    }

    /// Reads only; prints what this PC says (`--nocapture`).
    #[test]
    fn this_pc_answers() {
        let nets = crate::Platform::native().lan().nets().unwrap();
        println!("{nets:?}");
        assert!(nets.iter().all(|n| n.addr.is_private()));
    }
}
