//! Wake-on-LAN: a PC that sleeps is woken by one small packet with the address of its network card. Only sent when the user presses
//! play, and only into the home network the PC was last seen in. No port is opened and nothing is received.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

const ANSWER: Duration = Duration::from_millis(1500);
/// A PC with a slow disk needs about a minute from off to a running host program.
const PATIENCE: Duration = Duration::from_secs(120);
const RESEND: Duration = Duration::from_secs(10);
/// 9 is the usual one; Moonlight also uses its own, for routers that pass them on.
const PORTS: [u16; 2] = [9, 47009];

static GEN: AtomicU64 = AtomicU64::new(0);

/// `AA:BB:CC:DD:EE:FF`, with dashes, dots or nothing between.
pub fn parse_mac(s: &str) -> Option<[u8; 6]> {
    let hex: String = s.trim().chars().filter(|c| !matches!(c, ':' | '-' | '.' | ' ')).collect();
    if hex.len() != 12 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let mut m = [0u8; 6];
    for (i, b) in m.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    hex_platform::moonlight::good_mac(m).then_some(m)
}

pub fn mac_text(m: [u8; 6]) -> String {
    m.map(|b| format!("{b:02X}")).join(":")
}

fn packet(mac: [u8; 6]) -> [u8; 102] {
    let mut p = [0xff; 102];
    p[6..].as_chunks_mut::<6>().0.iter_mut().for_each(|c| *c = mac);
    p
}

/// A home network; everything else is somebody else's and gets no packet.
fn is_home(ip: Ipv4Addr) -> bool {
    ip.is_private() || ip.is_link_local()
}

fn resolve(addrs: &[(String, u16)]) -> Vec<SocketAddr> {
    let mut out: Vec<SocketAddr> = Vec::new();
    for (host, port) in addrs.iter().take(6) {
        for a in (host.trim_matches(['[', ']']), *port).to_socket_addrs().into_iter().flatten().take(4) {
            if !out.contains(&a) {
                out.push(a);
            }
        }
    }
    out
}

/// Whether the host program answers at one of its addresses. A connection is opened and closed, nothing is sent.
pub fn answers(addrs: &[(String, u16)]) -> bool {
    let (tx, rx) = std::sync::mpsc::channel();
    for a in addrs.iter().cloned() {
        let tx = tx.clone();
        // a name may take long to resolve: each address on its own
        std::thread::spawn(move || {
            let up = resolve(&[a]).iter().any(|s| TcpStream::connect_timeout(s, ANSWER).is_ok());
            let _ = tx.send(up);
        });
    }
    drop(tx);
    let end = Instant::now() + ANSWER + Duration::from_millis(700);
    while let Ok(up) = rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
        if up {
            return true;
        }
    }
    false
}

/// Everyone in the network of this address, which must be ours too.
fn send(mac: [u8; 6], to: Ipv4Addr) -> std::io::Result<()> {
    // no packet goes out here: the system only says which of our addresses faces that network
    let probe = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    probe.connect((to, PORTS[0]))?;
    let IpAddr::V4(own) = probe.local_addr()?.ip() else { return Ok(()) };
    if !is_home(own) {
        return Ok(());
    }
    let s = UdpSocket::bind((own, 0))?;
    s.set_broadcast(true)?;
    let p = packet(mac);
    let [a, b, c, _] = to.octets();
    for ip in [to, Ipv4Addr::BROADCAST, Ipv4Addr::new(a, b, c, 255)] {
        for port in PORTS {
            let _ = s.send_to(&p, (ip, port));
        }
    }
    Ok(())
}

pub fn stop() {
    GEN.fetch_add(1, Ordering::SeqCst);
}

/// Sends the packet every ten seconds until the PC answers. `quiet` (a dry run): sends nothing.
pub fn wake(addrs: &[(String, u16)], mac: [u8; 6], quiet: bool) -> &'static str {
    let mine = GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let live = || GEN.load(Ordering::SeqCst) == mine;
    let began = Instant::now();
    let mut sent: Option<Instant> = None;
    while live() {
        if sent.is_none_or(|t| t.elapsed() >= RESEND) && !quiet {
            sent = Some(Instant::now());
            for a in resolve(addrs) {
                if let IpAddr::V4(ip) = a.ip() {
                    if is_home(ip) {
                        let _ = send(mac, ip);
                    }
                }
            }
        }
        if answers(addrs) {
            return if live() { "up" } else { "stopped" };
        }
        if began.elapsed() >= PATIENCE {
            return "late";
        }
        for _ in 0..10 {
            if !live() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    "stopped"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_as_people_type_them() {
        let m = [0x1c, 0x83, 0x41, 0, 0x0e, 0xff];
        for s in ["1C:83:41:00:0E:FF", "1c-83-41-00-0e-ff", " 1c8341000eff ", "1c83.4100.0eff"] {
            assert_eq!(parse_mac(s), Some(m), "{s}");
        }
        for s in ["", "1C:83:41:00:0E", "1C:83:41:00:0E:FG", "00:00:00:00:00:00", "FF:FF:FF:FF:FF:FF", "яяяяяяяяяяяя"] {
            assert_eq!(parse_mac(s), None, "{s}");
        }
        assert_eq!(mac_text(m), "1C:83:41:00:0E:FF");
    }

    #[test]
    fn the_packet_and_who_gets_it() {
        let p = packet([1, 2, 3, 4, 5, 6]);
        assert_eq!((&p[..6], &p[6..12], &p[96..]), (&[0xff; 6][..], &[1, 2, 3, 4, 5, 6][..], &[1, 2, 3, 4, 5, 6][..]));
        for (ip, home) in [("192.168.1.5", true), ("10.0.0.2", true), ("169.254.3.4", true), ("100.101.1.1", false), ("8.8.8.8", false), ("127.0.0.1", false)] {
            assert_eq!(is_home(ip.parse().unwrap()), home, "{ip}");
        }
    }

    #[test]
    fn a_pc_that_answers_is_up_and_waiting_can_be_stopped() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = vec![("127.0.0.1".to_string(), l.local_addr().unwrap().port())];
        assert!(answers(&addr));
        assert_eq!(wake(&addr, [2, 0, 0, 0, 0, 1], true), "up");
        assert!(!answers(&[]));
        // nobody can listen on port 0; the port of `l`, once free, could be another test's
        let nobody = vec![("127.0.0.1".to_string(), 0)];
        assert!(!answers(&nobody));
        let before = GEN.load(Ordering::SeqCst);
        let t = std::thread::spawn(move || wake(&nobody, [2, 0, 0, 0, 0, 1], true));
        while GEN.load(Ordering::SeqCst) == before {
            std::thread::sleep(Duration::from_millis(1));
        }
        stop();
        assert_eq!(t.join().unwrap(), "stopped");
    }
}
