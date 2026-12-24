//! Sleep, restart, shut down; this PC's battery and network.

#![allow(unsafe_code, reason = "Win32 power, token and network calls")]
use super::audio::{com_err, Com};
use crate::caps::Support;
use crate::couch::{Battery, Network, NetworkKind, PadBattery, PowerAbilities, PowerAction, PowerControl, PowerPlan, SystemStatus};
use crate::error::{PlatformError, Result};
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, LocalFree, SetLastError, ERROR_SUCCESS, HANDLE};
use windows_sys::Win32::NetworkManagement::IpHelper::{GetBestInterface, GetIfEntry, MIB_IFROW};
use windows_sys::Win32::Security::{
    AdjustTokenPrivileges, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, SE_SHUTDOWN_NAME, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows_sys::Win32::System::Power::{
    GetPwrCapabilities, GetSystemPowerStatus, PowerEnumerate, PowerGetActiveScheme, PowerReadFriendlyName, PowerSetActiveScheme, SetSuspendState,
    ACCESS_SCHEME, SYSTEM_POWER_CAPABILITIES, SYSTEM_POWER_STATUS,
};
use windows_sys::Win32::System::Shutdown::{ExitWindowsEx, EWX_HYBRID_SHUTDOWN, EWX_POWEROFF, EWX_REBOOT, SHTDN_REASON_FLAG_PLANNED};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DefWindowProcW, DestroyWindow, SC_MONITORPOWER, WM_SYSCOMMAND};

fn last_error() -> PlatformError {
    std::io::Error::last_os_error().into()
}

/// Turns the shutdown privilege of our own process on or off. False: this user does not have it (a policy took it away).
fn shutdown_privilege(on: bool) -> bool {
    // SAFETY: the pseudo handle of our own process; the token handle is closed; every struct is initialised and outlives the calls.
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut tp: TOKEN_PRIVILEGES = std::mem::zeroed();
        tp.PrivilegeCount = 1;
        tp.Privileges[0].Attributes = if on { SE_PRIVILEGE_ENABLED } else { 0 };
        let mut ok = LookupPrivilegeValueW(std::ptr::null(), SE_SHUTDOWN_NAME, &mut tp.Privileges[0].Luid) != 0;
        if ok {
            SetLastError(ERROR_SUCCESS);
            // the call "succeeds" without the privilege too; only the last error tells
            ok = AdjustTokenPrivileges(token, 0, &tp, 0, std::ptr::null_mut(), std::ptr::null_mut()) != 0 && GetLastError() == ERROR_SUCCESS;
        }
        CloseHandle(token);
        ok
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SleepWay {
    /// Classic S1-S3 sleep.
    Suspend,
    /// Modern Standby (S0): the PC sleeps when its screen goes off.
    ScreenOff,
}

fn sleep_way() -> Option<SleepWay> {
    let mut c = SYSTEM_POWER_CAPABILITIES::default();
    // SAFETY: a valid out-pointer.
    if !unsafe { GetPwrCapabilities(&mut c) } {
        return None;
    }
    if c.AoAc {
        Some(SleepWay::ScreenOff)
    } else {
        (c.SystemS1 || c.SystemS2 || c.SystemS3).then_some(SleepWay::Suspend)
    }
}

/// `SC_MONITORPOWER` handled by the default procedure of a window of ours. Broadcasting it, as is common, would also send it to games.
fn screen_off() -> Result<()> {
    let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
    // SAFETY: a system class name, NUL-terminated; the hidden window belongs to this thread and is destroyed here.
    unsafe {
        let w = CreateWindowExW(
            0,
            class.as_ptr(),
            std::ptr::null(),
            0,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        );
        if w.is_null() {
            return Err(last_error());
        }
        DefWindowProcW(w, WM_SYSCOMMAND, SC_MONITORPOWER as usize, 2);
        DestroyWindow(w);
    }
    Ok(())
}

fn guid_text(g: &GUID) -> String {
    let d = g.data4;
    format!("{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}", g.data1, g.data2, g.data3, d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7])
}

fn active_scheme() -> Option<GUID> {
    let mut p: *mut GUID = std::ptr::null_mut();
    // SAFETY: a valid out-pointer; the GUID the call allocated is copied and freed once.
    unsafe {
        if PowerGetActiveScheme(std::ptr::null_mut(), &mut p) != ERROR_SUCCESS || p.is_null() {
            return None;
        }
        let g = *p;
        LocalFree(p.cast());
        Some(g)
    }
}

fn schemes() -> Vec<GUID> {
    let mut out = Vec::new();
    for i in 0..64 {
        let (mut g, mut size) = (GUID::from_u128(0), std::mem::size_of::<GUID>() as u32);
        // SAFETY: the buffer is one GUID and the call is told its size; the other keys may be null.
        let r = unsafe { PowerEnumerate(std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), ACCESS_SCHEME, i, (&raw mut g).cast(), &mut size) };
        if r != ERROR_SUCCESS {
            break;
        }
        out.push(g);
    }
    out
}

fn scheme_name(g: &GUID) -> Option<String> {
    let mut buf = [0u16; 256];
    let mut size = std::mem::size_of_val(&buf) as u32;
    // SAFETY: `buf` has `size` bytes; subgroup and setting may be null, which asks for the name of the plan itself.
    let r = unsafe { PowerReadFriendlyName(std::ptr::null_mut(), g, std::ptr::null(), std::ptr::null(), buf.as_mut_ptr().cast(), &mut size) };
    let name = String::from_utf16_lossy(&buf[..buf.iter().position(|c| *c == 0).unwrap_or(buf.len())]).trim().to_string();
    (r == ERROR_SUCCESS && !name.is_empty()).then_some(name)
}

pub struct WinPower;

impl PowerControl for WinPower {
    fn support(&self) -> Support {
        Support::Full
    }

    fn abilities(&self) -> PowerAbilities {
        let allowed = shutdown_privilege(true);
        if allowed {
            shutdown_privilege(false);
        }
        let sleep = match sleep_way() {
            Some(SleepWay::ScreenOff) => true,
            Some(SleepWay::Suspend) => allowed,
            None => false,
        };
        PowerAbilities { sleep, restart: allowed, shutdown: allowed }
    }

    fn run(&self, action: PowerAction) -> Result<()> {
        if action == PowerAction::Sleep && sleep_way() == Some(SleepWay::ScreenOff) {
            return screen_off();
        }
        if !shutdown_privilege(true) {
            return Err(PlatformError::Other("this Windows account may not turn the PC off".into()));
        }
        // No EWX_FORCE: Windows asks about programs with unsaved work.
        // SAFETY: plain values.
        let ok = unsafe {
            match action {
                PowerAction::Sleep => SetSuspendState(false, false, false),
                PowerAction::Restart => ExitWindowsEx(EWX_REBOOT, SHTDN_REASON_FLAG_PLANNED) != 0,
                // hybrid = what the Start menu does (fast startup when it is on)
                PowerAction::Shutdown => ExitWindowsEx(EWX_POWEROFF | EWX_HYBRID_SHUTDOWN, SHTDN_REASON_FLAG_PLANNED) != 0,
            }
        };
        let res = if ok { Ok(()) } else { Err(last_error()) };
        shutdown_privilege(false);
        res
    }

    fn plans(&self) -> Vec<PowerPlan> {
        let Some(now) = active_scheme().map(|g| guid_text(&g)) else { return Vec::new() };
        schemes().iter().filter_map(|g| Some((guid_text(g), scheme_name(g)?))).map(|(id, name)| PowerPlan { current: id == now, id, name }).collect()
    }

    fn set_plan(&self, id: &str) -> Result<()> {
        let g = schemes().into_iter().find(|g| guid_text(g) == id).ok_or_else(|| PlatformError::NotFound("power plan".into()))?;
        // SAFETY: a valid GUID; the first parameter is reserved.
        let r = unsafe { PowerSetActiveScheme(std::ptr::null_mut(), &g) };
        (r == ERROR_SUCCESS).then_some(()).ok_or_else(|| std::io::Error::from_raw_os_error(r as i32).into())
    }
}

pub struct WinStatus;

/// `BatteryFlag` 128 = no battery, 255 = unknown; bit 3 = charging; a percentage of 255 = unknown.
fn battery_from(s: &SYSTEM_POWER_STATUS) -> Option<Battery> {
    (s.BatteryFlag & 128 == 0 && s.BatteryLifePercent <= 100).then_some(Battery { percent: s.BatteryLifePercent, charging: s.BatteryFlag & 8 != 0 })
}

fn internet() -> Result<(bool, bool)> {
    use windows::Win32::Networking::NetworkListManager::{INetworkListManager, NetworkListManager};
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
    let _com = Com::new();
    // SAFETY: plain activation and two getters that return by value.
    unsafe {
        let m: INetworkListManager = CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL).map_err(com_err)?;
        Ok((m.IsConnected().map_err(com_err)?.as_bool(), m.IsConnectedToInternet().map_err(com_err)?.as_bool()))
    }
}

/// What the route to the internet runs over. Only the routing table is read, nothing is sent; network names are left alone because
/// asking for them can bring up Windows' location permission prompt.
fn route_kind() -> NetworkKind {
    const ETHERNET: u32 = 6;
    const WIFI: u32 = 71;
    // SAFETY: MIB_IFROW is plain data for which zero is valid; both out-pointers are valid.
    unsafe {
        let mut index = 0u32;
        if GetBestInterface(u32::from_ne_bytes([1, 1, 1, 1]), &mut index) != 0 {
            return NetworkKind::Other;
        }
        let mut row: MIB_IFROW = std::mem::zeroed();
        row.dwIndex = index;
        if GetIfEntry(&mut row) != 0 {
            return NetworkKind::Other;
        }
        match row.dwType {
            ETHERNET => NetworkKind::Wired,
            WIFI => NetworkKind::Wifi,
            _ => NetworkKind::Other,
        }
    }
}

impl SystemStatus for WinStatus {
    fn battery(&self) -> Option<Battery> {
        let mut s = SYSTEM_POWER_STATUS::default();
        // SAFETY: a valid out-pointer.
        (unsafe { GetSystemPowerStatus(&mut s) } != 0).then(|| battery_from(&s)).flatten()
    }

    fn on_battery(&self) -> bool {
        let mut s = SYSTEM_POWER_STATUS::default();
        // SAFETY: a valid out-pointer.
        let ok = unsafe { GetSystemPowerStatus(&mut s) } != 0;
        ok && s.ACLineStatus == 0 && battery_from(&s).is_some()
    }

    fn network(&self) -> Option<Network> {
        let (connected, internet) = internet().ok()?;
        // the switch of a virtual machine is a connected network too, but there is no way out of it
        let out = internet || connected && crate::couch::has_way_out();
        Some(Network { kind: if out { route_kind() } else { NetworkKind::Offline }, internet })
    }

    fn watch_network(&self, changed: Box<dyn Fn() + Send + Sync>) -> Result<()> {
        use windows_sys::Win32::NetworkManagement::IpHelper::{NotifyRouteChange2, MIB_IPFORWARD_ROW2, MIB_NOTIFICATION_TYPE};
        use windows_sys::Win32::Networking::WinSock::AF_UNSPEC;
        type Told = Box<dyn Fn() + Send + Sync>;
        unsafe extern "system" fn told(context: *const core::ffi::c_void, _: *const MIB_IPFORWARD_ROW2, _: MIB_NOTIFICATION_TYPE) {
            // SAFETY: the context is the box leaked below, which lives as long as the program.
            unsafe { (*context.cast::<Told>())() }
        }
        let context = Box::into_raw(Box::new(changed));
        let mut handle: HANDLE = std::ptr::null_mut();
        // SAFETY: the callback has the asked signature, the context is never freed once it is registered, the handle is a valid out-pointer.
        let e = unsafe { NotifyRouteChange2(AF_UNSPEC, Some(told), context.cast(), false, &mut handle) };
        if e == 0 {
            return Ok(());
        }
        // SAFETY: not registered, so nobody else has the box.
        drop(unsafe { Box::from_raw(context) });
        Err(PlatformError::Other(format!("Windows error {e}")))
    }

    fn pads(&self) -> Vec<PadBattery> {
        super::padbattery::read_all()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_flags() {
        let s = |flag, pct| SYSTEM_POWER_STATUS { BatteryFlag: flag, BatteryLifePercent: pct, ..Default::default() };
        assert_eq!(battery_from(&s(128, 255)), None, "desktop PC");
        assert_eq!(battery_from(&s(255, 255)), None, "unknown");
        assert_eq!(battery_from(&s(8, 40)), Some(Battery { percent: 40, charging: true }));
        assert_eq!(battery_from(&s(1, 90)), Some(Battery { percent: 90, charging: false }));
    }

    /// Reads only; prints what this PC says (`--nocapture`).
    #[test]
    fn status_answers_without_changing_anything() {
        println!("abilities {:?}, sleep way {:?}", WinPower.abilities(), sleep_way());
        assert!(WinStatus.watch_network(Box::new(|| ())).is_ok());
        println!("battery {:?}, network {:?}, pads {:?}", WinStatus.battery(), WinStatus.network(), WinStatus.pads());
        let plans = WinPower.plans();
        println!("plans {plans:?}");
        assert!(plans.iter().filter(|p| p.current).count() <= 1);
        assert!(WinPower.set_plan("not a plan").is_err());
    }
}
