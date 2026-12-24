//! An IOKit power assertion (`pmset -g assertions` lists it with its name). macOS takes it back when the process ends.

#![allow(unsafe_code, reason = "IOKit power assertion calls")]
use crate::awake::{AwakeHold, KeepAwake};
use crate::caps::Support;
use crate::error::{PlatformError, Result};
use objc2_core_foundation::CFString;
use objc2_core_graphics::{CGEventSource, CGEventSourceStateID, CGEventType};
use std::time::Duration;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPMAssertionCreateWithName(kind: *const CFString, level: u32, name: *const CFString, id: *mut u32) -> i32;
    fn IOPMAssertionRelease(id: u32) -> i32;
}

/// `kIOPMAssertPreventUserIdleSystemSleep`, `kIOPMAssertionLevelOn`
const NO_IDLE_SLEEP: &str = "PreventUserIdleSystemSleep";
const ON: u32 = 255;
/// `kCGAnyInputEventType`
const ANY_INPUT: CGEventType = CGEventType(u32::MAX);

pub struct MacAwake;

struct Assertion(u32);
impl AwakeHold for Assertion {}

impl Drop for Assertion {
    fn drop(&mut self) {
        // SAFETY: an id the system gave us, released once.
        unsafe { IOPMAssertionRelease(self.0) };
    }
}

impl KeepAwake for MacAwake {
    fn support(&self) -> Support {
        Support::Full
    }

    fn hold(&self, why: &str) -> Result<Box<dyn AwakeHold>> {
        let (kind, name) = (CFString::from_str(NO_IDLE_SLEEP), CFString::from_str(why));
        let mut id = 0;
        // SAFETY: two strings that outlive the call and a valid out-pointer.
        let r = unsafe { IOPMAssertionCreateWithName(&*kind, ON, &*name, &mut id) };
        if r != 0 {
            return Err(PlatformError::Other(format!("IOKit error {r:#x}")));
        }
        Ok(Box::new(Assertion(id)))
    }

    fn idle(&self) -> Option<Duration> {
        let s = CGEventSource::seconds_since_last_event_type(CGEventSourceStateID::HIDSystemState, ANY_INPUT);
        Duration::try_from_secs_f64(s).ok()
    }
}
