//! Processor, system version and the graphics cards that are plugged in now.

use crate::hardware::{is_virtual_gpu, one_line, Gpu, Hardware};
use crate::platform::Os;
use windows_sys::core::GUID;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW, SetupDiGetDeviceRegistryPropertyW, DIGCF_PRESENT, SPDRP_DRIVER, SP_DEVINFO_DATA,
};
use winreg::{enums::*, RegKey};

const DISPLAY: GUID = GUID::from_u128(0x4d36e968_e325_11ce_bfc1_08002be10318);
const IMAGE_FILE_MACHINE_ARM64: u16 = 0xAA64;

pub(super) fn read(ram_bytes: Option<u64>) -> Hardware {
    let lm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let mut hw = Hardware { ram_bytes, arm: machine_is_arm(), ..Hardware::new(Os::Windows) };
    let text = |key: &str, name: &str| lm.open_subkey(key).and_then(|k| k.get_value::<String, _>(name)).ok().and_then(|s| one_line(&s));
    hw.cpu = text(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString");
    let build = text(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuild").and_then(|b| b.parse().ok()).unwrap_or(0);
    hw.os_version = (10, 0, build);
    let boot = lm.open_subkey(r"SYSTEM\CurrentControlSet\Control\SecureBoot\State").and_then(|k| k.get_value::<u32, _>("UEFISecureBootEnabled"));
    hw.secure_boot = boot.ok().and_then(|v| [false, true].get(v as usize).copied());
    hw.tpm2 = tpm2();
    // The class key also remembers cards that were taken out, so only the drivers of present devices are looked up in it.
    for driver in present_drivers() {
        let Ok(k) = lm.open_subkey(format!(r"SYSTEM\CurrentControlSet\Control\Class\{driver}")) else { continue };
        let Some(name) = k.get_value::<String, _>("DriverDesc").ok().and_then(|s| one_line(&s)) else { continue };
        if is_virtual_gpu(&name) {
            continue;
        }
        let vram_bytes = k.get_value::<u64, _>("HardwareInformation.qwMemorySize").ok().filter(|b| *b > 0);
        hw.gpus.push(Gpu { name, vram_bytes });
    }
    hw
}

/// `{4d36e968-...}\0001` of every display adapter that is connected.
fn present_drivers() -> Vec<String> {
    let mut out = Vec::new();
    // SAFETY: the set is checked and destroyed once; every buffer is ours and its size in bytes is passed with it.
    unsafe {
        let set = SetupDiGetClassDevsW(&DISPLAY, std::ptr::null(), std::ptr::null_mut(), DIGCF_PRESENT);
        if set == -1 {
            return out;
        }
        for i in 0..32 {
            let mut dev: SP_DEVINFO_DATA = std::mem::zeroed();
            dev.cbSize = std::mem::size_of::<SP_DEVINFO_DATA>() as u32;
            if SetupDiEnumDeviceInfo(set, i, &mut dev) == 0 {
                break;
            }
            let mut buf = [0u16; 128];
            let size = std::mem::size_of_val(&buf) as u32;
            if SetupDiGetDeviceRegistryPropertyW(set, &dev, SPDRP_DRIVER, std::ptr::null_mut(), buf.as_mut_ptr().cast(), size, std::ptr::null_mut()) != 0 {
                let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
                out.push(String::from_utf16_lossy(&buf[..len]));
            }
        }
        SetupDiDestroyDeviceInfoList(set);
    }
    out
}

/// Asks the TPM service of Windows which TPM there is; needs no rights.
fn tpm2() -> Option<bool> {
    use windows_sys::Win32::Foundation::FreeLibrary;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
    /// `TBS_E_TPM_NOT_FOUND`
    const NOT_FOUND: u32 = 0x8028_400F;
    type Info = unsafe extern "system" fn(u32, *mut [u32; 4]) -> u32;
    let dll: Vec<u16> = "tbs.dll\0".encode_utf16().collect();
    // SAFETY: a NUL-terminated name, looked for in the system folder only. `Tbsi_GetDeviceInfo` takes the size of a TPM_DEVICE_INFO (four
    // 32-bit numbers) and fills it; the library is given back after the call.
    unsafe {
        let m = LoadLibraryExW(dll.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if m.is_null() {
            return None;
        }
        let ask = GetProcAddress(m, c"Tbsi_GetDeviceInfo".as_ptr().cast()).map(|f| std::mem::transmute::<unsafe extern "system" fn() -> isize, Info>(f));
        let mut info = [0u32; 4];
        let code = ask.map(|f| f(std::mem::size_of_val(&info) as u32, &mut info));
        FreeLibrary(m);
        match code? {
            0 => Some(info[1] == 2),
            NOT_FOUND => Some(false),
            _ => None,
        }
    }
}

/// Asks for the real machine: an x64 build of Hex also runs on ARM.
fn machine_is_arm() -> bool {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, IsWow64Process2};
    let (mut process, mut native) = (0u16, 0u16);
    // SAFETY: the pseudo-handle of this process is always valid; both out-pointers are ours.
    let ok = unsafe { IsWow64Process2(GetCurrentProcess(), &mut process, &mut native) };
    if ok == 0 {
        cfg!(target_arch = "aarch64")
    } else {
        native == IMAGE_FILE_MACHINE_ARM64
    }
}
