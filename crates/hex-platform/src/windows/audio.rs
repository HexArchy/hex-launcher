//! Volume, mute and the default output through Core Audio.

#![allow(unsafe_code, reason = "Core Audio COM calls")]
use crate::caps::Support;
use crate::couch::{AudioControl, AudioOutput, AudioState};
use crate::error::{PlatformError, Result};
use windows::core::{interface, IUnknown, IUnknown_Vtbl, GUID, HRESULT, PCWSTR, PWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eCommunications, eConsole, eMultimedia, eRender, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE};
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ};

/// COM for the current thread, given back on drop. A thread that is already initialised another way is used as it is.
pub(super) struct Com(bool);

impl Com {
    pub(super) fn new() -> Com {
        // SAFETY: no pointers; every success is balanced by the CoUninitialize in Drop, on the same thread (Com is not Send).
        Com(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: balances the successful CoInitializeEx of `new`.
            unsafe { CoUninitialize() };
        }
    }
}

pub(super) fn com_err(e: windows::core::Error) -> PlatformError {
    PlatformError::Other(format!("Windows: {}", e.message()))
}

/// The interface behind the sound control panel's "Set as default". Windows has no documented call for this; the layout has been
/// the same since Windows 7. Only `set_default` is ever called, the ten slots before it are never touched.
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn slot0(&self) -> HRESULT;
    fn slot1(&self) -> HRESULT;
    fn slot2(&self) -> HRESULT;
    fn slot3(&self) -> HRESULT;
    fn slot4(&self) -> HRESULT;
    fn slot5(&self) -> HRESULT;
    fn slot6(&self) -> HRESULT;
    fn slot7(&self) -> HRESULT;
    fn slot8(&self) -> HRESULT;
    fn slot9(&self) -> HRESULT;
    fn set_default(&self, id: PCWSTR, role: i32) -> HRESULT;
}
const POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

fn policy() -> windows::core::Result<IPolicyConfig> {
    // SAFETY: plain activation of a system class; the caller holds a `Com`.
    unsafe { CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL) }
}

fn enumerator() -> windows::core::Result<IMMDeviceEnumerator> {
    // SAFETY: as above.
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

/// Copies a string COM allocated for us and frees it.
fn take(p: PWSTR) -> String {
    // SAFETY: `p` is a NUL-terminated string from a call that hands over ownership; it is freed once, here.
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

fn id_of(d: &IMMDevice) -> windows::core::Result<String> {
    // SAFETY: a live interface; the returned string is owned by us.
    unsafe { d.GetId() }.map(take)
}

fn name_of(d: &IMMDevice) -> windows::core::Result<String> {
    // SAFETY: live interfaces; the PROPVARIANT frees itself when dropped.
    unsafe { PropVariantToStringAlloc(&d.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_Device_FriendlyName)?) }.map(take)
}

fn volume_of_default() -> windows::core::Result<IAudioEndpointVolume> {
    // SAFETY: live interfaces, the caller holds a `Com`.
    unsafe { enumerator()?.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate(CLSCTX_ALL, None) }
}

fn outputs() -> windows::core::Result<Vec<AudioOutput>> {
    let en = enumerator()?;
    // SAFETY: live interfaces; the indices stay under GetCount.
    unsafe {
        let current = id_of(&en.GetDefaultAudioEndpoint(eRender, eConsole)?)?;
        let list = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let mut out = Vec::new();
        for i in 0..list.GetCount()? {
            // a device that vanishes meanwhile is skipped
            let Ok(d) = list.Item(i) else { continue };
            if let (Ok(id), Ok(name)) = (id_of(&d), name_of(&d)) {
                out.push(AudioOutput { current: id == current, id, name });
            }
        }
        Ok(out)
    }
}

pub struct WinAudio;

impl AudioControl for WinAudio {
    fn support(&self) -> Support {
        Support::Full
    }

    fn state(&self) -> Result<AudioState> {
        let _com = Com::new();
        let v = volume_of_default().map_err(com_err)?;
        // SAFETY: a live interface; both calls return by value.
        let (level, muted) = unsafe { (v.GetMasterVolumeLevelScalar().map_err(com_err)?, v.GetMute().map_err(com_err)?.as_bool()) };
        let mut outputs = outputs().unwrap_or_default();
        if outputs.len() > 1 && policy().is_err() {
            outputs.clear(); // this Windows cannot switch: do not offer it
        }
        Ok(AudioState { volume: (level * 100.0).round().clamp(0.0, 100.0) as u8, muted, outputs })
    }

    fn set_volume(&self, percent: u8) -> Result<()> {
        let _com = Com::new();
        let v = volume_of_default().map_err(com_err)?;
        // SAFETY: a live interface; the event context is optional.
        unsafe { v.SetMasterVolumeLevelScalar(f32::from(percent.min(100)) / 100.0, std::ptr::null()) }.map_err(com_err)
    }

    fn set_muted(&self, muted: bool) -> Result<()> {
        let _com = Com::new();
        let v = volume_of_default().map_err(com_err)?;
        // SAFETY: as above.
        unsafe { v.SetMute(muted, std::ptr::null()) }.map_err(com_err)
    }

    fn set_output(&self, id: &str) -> Result<()> {
        let _com = Com::new();
        if !outputs().map_err(com_err)?.iter().any(|o| o.id == id) {
            return Err(PlatformError::NotFound("sound output".into()));
        }
        let p = policy().map_err(com_err)?;
        let wide: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
        for role in [eConsole, eMultimedia, eCommunications] {
            // SAFETY: `wide` is NUL-terminated and outlives the call; the interface was obtained by its IID.
            unsafe { p.set_default(PCWSTR(wide.as_ptr()), role.0) }.ok().map_err(com_err)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads only. A machine without a sound card (CI) answers with an error.
    #[test]
    fn reads_the_default_output() {
        if let Ok(s) = WinAudio.state() {
            assert!(s.volume <= 100);
            assert!(s.outputs.is_empty() || s.outputs.iter().filter(|o| o.current).count() == 1);
            assert!(s.outputs.iter().all(|o| !o.name.is_empty()));
        }
        assert!(WinAudio.set_output("not a device").is_err());
    }
}
