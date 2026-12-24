//! Sound outputs of a Mac: which there are, which one is the default. Core Audio's hardware properties (`AudioHardware.h`) are public and
//! need no permission; there is no system tool for it.

#![allow(unsafe_code, reason = "Core Audio property calls")]

use crate::couch::AudioOutput;
use crate::error::{PlatformError, Result};
use objc2_core_foundation::{CFRetained, CFString};
use std::ffi::c_void;
use std::ptr::NonNull;

#[repr(C)]
struct Address {
    selector: u32,
    scope: u32,
    element: u32,
}

#[link(name = "CoreAudio", kind = "framework")]
extern "C" {
    fn AudioObjectGetPropertyDataSize(object: u32, address: *const Address, qualifier_size: u32, qualifier: *const c_void, size: *mut u32) -> i32;
    fn AudioObjectGetPropertyData(
        object: u32,
        address: *const Address,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: *mut u32,
        data: *mut c_void,
    ) -> i32;
    fn AudioObjectSetPropertyData(object: u32, address: *const Address, qualifier_size: u32, qualifier: *const c_void, size: u32, data: *const c_void) -> i32;
}

const SYSTEM: u32 = 1;
const GLOBAL: u32 = u32::from_be_bytes(*b"glob");
const OUTPUT: u32 = u32::from_be_bytes(*b"outp");
const DEVICES: u32 = u32::from_be_bytes(*b"dev#");
const DEFAULT_OUTPUT: u32 = u32::from_be_bytes(*b"dOut");
const STREAMS: u32 = u32::from_be_bytes(*b"stm#");
const CAN_BE_DEFAULT: u32 = u32::from_be_bytes(*b"dflt");
const UID: u32 = u32::from_be_bytes(*b"uid ");
const NAME: u32 = u32::from_be_bytes(*b"lnam");

const fn at(selector: u32, scope: u32) -> Address {
    Address { selector, scope, element: 0 }
}

fn number(object: u32, a: &Address) -> Option<u32> {
    let (mut v, mut size) = (0u32, 4u32);
    // SAFETY: a property that is one u32, and room for it.
    (unsafe { AudioObjectGetPropertyData(object, a, 0, std::ptr::null(), &mut size, (&raw mut v).cast()) } == 0).then_some(v)
}

fn text(object: u32, selector: u32) -> Option<String> {
    let (mut v, mut size) = (std::ptr::null_mut::<CFString>(), std::mem::size_of::<*mut CFString>() as u32);
    // SAFETY: a property that is one CFString; the caller owns the reference it gets.
    let r = unsafe { AudioObjectGetPropertyData(object, &at(selector, GLOBAL), 0, std::ptr::null(), &mut size, (&raw mut v).cast()) };
    let v = NonNull::new(v).filter(|_| r == 0)?;
    // SAFETY: as above, released once when dropped.
    Some(unsafe { CFRetained::from_raw(v) }.to_string())
}

fn bytes(object: u32, a: &Address) -> u32 {
    let mut size = 0u32;
    // SAFETY: only the size is asked for.
    if unsafe { AudioObjectGetPropertyDataSize(object, a, 0, std::ptr::null(), &mut size) } == 0 {
        size
    } else {
        0
    }
}

fn devices() -> Vec<u32> {
    let a = at(DEVICES, GLOBAL);
    let mut size = bytes(SYSTEM, &a);
    let mut ids = vec![0u32; size as usize / 4];
    // SAFETY: `ids` has `size` bytes; the call says how many it wrote.
    if unsafe { AudioObjectGetPropertyData(SYSTEM, &a, 0, std::ptr::null(), &mut size, ids.as_mut_ptr().cast()) } != 0 {
        return Vec::new();
    }
    ids.truncate(size as usize / 4);
    ids
}

/// Device number and what the user sees of it. The number changes when a device comes back, its UID does not.
fn all() -> Vec<(u32, AudioOutput)> {
    let now = number(SYSTEM, &at(DEFAULT_OUTPUT, GLOBAL));
    devices()
        .into_iter()
        .filter(|d| bytes(*d, &at(STREAMS, OUTPUT)) > 0 && number(*d, &at(CAN_BE_DEFAULT, OUTPUT)) == Some(1))
        .filter_map(|d| Some((d, AudioOutput { id: text(d, UID)?, name: text(d, NAME)?, current: Some(d) == now })))
        .collect()
}

pub fn outputs() -> Vec<AudioOutput> {
    all().into_iter().map(|(_, o)| o).collect()
}

pub fn set_output(id: &str) -> Result<()> {
    let (d, _) = all().into_iter().find(|(_, o)| o.id == id).ok_or_else(|| PlatformError::NotFound("sound output".into()))?;
    // SAFETY: the property is one u32, the number of a device.
    let r = unsafe { AudioObjectSetPropertyData(SYSTEM, &at(DEFAULT_OUTPUT, GLOBAL), 0, std::ptr::null(), 4, (&raw const d).cast()) };
    (r == 0).then_some(()).ok_or_else(|| PlatformError::Other(format!("Core Audio: {r}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads only. A Mac without a sound output (a virtual one) lists nothing.
    #[test]
    fn outputs_are_listed() {
        let all = outputs();
        assert!(all.iter().filter(|o| o.current).count() <= 1);
        assert!(all.iter().all(|o| !o.id.is_empty()));
        assert!(set_output("nothing").is_err());
    }
}
