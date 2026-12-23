//! Addresses from the adapter list, private / public from the Network List Manager (what Windows shows as the network profile).

#![allow(unsafe_code, reason = "Win32 adapter list and COM")]

use super::audio::{com_err, Com};
use crate::caps::Support;
use crate::error::{PlatformError, Result};
use crate::lan::{LanInfo, LanKind, LanNet};
use std::collections::HashMap;
use std::net::Ipv4Addr;
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetAdaptersAddresses, GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_FRIENDLY_NAME, GAA_FLAG_SKIP_MULTICAST,
    IP_ADAPTER_ADDRESSES_LH,
};
use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};

pub struct WinLan;

/// Adapter GUID (`{...}`, upper case) -> kind. Asks for the category only, not for names.
fn kinds() -> Result<HashMap<String, LanKind>> {
    use windows::Win32::Networking::NetworkListManager::{INetworkListManager, NetworkListManager, NLM_NETWORK_CATEGORY_PUBLIC};
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
    let _com = Com::new();
    let mut out = HashMap::new();
    // SAFETY: plain activation, an enumeration whose buffer and counter are valid, and getters that return by value.
    unsafe {
        let m: INetworkListManager = CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL).map_err(com_err)?;
        let all = m.GetNetworkConnections().map_err(com_err)?;
        loop {
            let (mut one, mut got) = ([None], 0u32);
            if all.Next(&mut one, Some(&mut got)).is_err() || got == 0 {
                break;
            }
            let Some(c) = one[0].take() else { break };
            let (Ok(id), Ok(cat)) = (c.GetAdapterId(), c.GetNetwork().and_then(|n| n.GetCategory())) else { continue };
            let kind = if cat == NLM_NETWORK_CATEGORY_PUBLIC { LanKind::Public } else { LanKind::Private };
            // two networks on one adapter: the careful answer
            let e = out.entry(format!("{{{id:?}}}").to_uppercase()).or_insert(kind);
            if kind == LanKind::Public {
                *e = kind;
            }
        }
    }
    Ok(out)
}

impl LanInfo for WinLan {
    fn support(&self) -> Support {
        Support::Full
    }

    fn nets(&self) -> Result<Vec<LanNet>> {
        const ETHERNET: u32 = 6;
        const WIFI: u32 = 71;
        const UP: i32 = 1;
        const OVERFLOW: u32 = 111;
        const NO_DATA: u32 = 232;
        let kinds = kinds()?;
        let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER | GAA_FLAG_SKIP_FRIENDLY_NAME;
        let mut size = 32 * 1024u32;
        let mut buf: Vec<u64> = Vec::new();
        for _ in 0..4 {
            buf = vec![0u64; size as usize / 8 + 1];
            // SAFETY: the buffer is 8-aligned and at least `size` bytes long.
            match unsafe { GetAdaptersAddresses(u32::from(AF_INET), flags, std::ptr::null(), buf.as_mut_ptr().cast(), &mut size) } {
                0 => break,
                NO_DATA => return Ok(Vec::new()),
                OVERFLOW => buf.clear(),
                e => return Err(PlatformError::Other(format!("Windows error {e}"))),
            }
        }
        let mut out: Vec<(u32, LanNet)> = Vec::new();
        let mut at: *const IP_ADAPTER_ADDRESSES_LH = if buf.is_empty() { std::ptr::null() } else { buf.as_ptr().cast() };
        while !at.is_null() {
            // SAFETY: elements and everything they point to lie in `buf`, which outlives the loop.
            let a = unsafe { &*at };
            at = a.Next;
            // no way out = an adapter of a virtual machine; other types = VPN and tunnels
            if a.OperStatus != UP || !matches!(a.IfType, ETHERNET | WIFI) || a.FirstGatewayAddress.is_null() || a.AdapterName.is_null() {
                continue;
            }
            // SAFETY: a zero-terminated ANSI string in `buf`.
            let name = unsafe { std::ffi::CStr::from_ptr(a.AdapterName.cast()) }.to_string_lossy().to_uppercase();
            let kind = kinds.get(&name).copied().unwrap_or(LanKind::Public);
            let mut u = a.FirstUnicastAddress;
            while !u.is_null() {
                // SAFETY: as above; the call asked for AF_INET, so the address is a SOCKADDR_IN.
                let (addr, prefix, next) = unsafe {
                    let x = &*u;
                    let ip = (*x.Address.lpSockaddr.cast::<SOCKADDR_IN>()).sin_addr.S_un.S_addr;
                    (Ipv4Addr::from(u32::from_be(ip)), x.OnLinkPrefixLength, x.Next)
                };
                if addr.is_private() {
                    out.push((a.Ipv4Metric, LanNet { addr, prefix, kind }));
                }
                u = next;
            }
        }
        out.sort_by_key(|(metric, _)| *metric);
        Ok(out.into_iter().map(|(_, n)| n).collect())
    }
}
