//! "Do not fall asleep by yourself": a request to the system that lasts as long as its [`AwakeHold`] lives. The screen may go dark.
//! Every system takes the request back when the process ends, however it ends, so nothing is left behind by a crash.

use crate::caps::Support;
use crate::error::{Capability, PlatformError, Result};
use std::time::Duration;

/// Dropping it lets the computer sleep again.
pub trait AwakeHold: Send {}

pub trait KeepAwake: Send + Sync {
    fn support(&self) -> Support;
    /// `why` is what the system shows to somebody who asks what keeps the computer awake.
    fn hold(&self, why: &str) -> Result<Box<dyn AwakeHold>>;
    /// How long nobody has touched keyboard or mouse, whatever program is in front. `None`: this system does not tell.
    /// Game pads do not count for any system.
    fn idle(&self) -> Option<Duration>;
}

impl KeepAwake for crate::unsupported::Unsupported {
    fn support(&self) -> Support {
        Support::Unsupported(self.0)
    }
    fn hold(&self, _: &str) -> Result<Box<dyn AwakeHold>> {
        Err(PlatformError::unsupported(Capability::KeepAwake, self.0))
    }
    fn idle(&self) -> Option<Duration> {
        None
    }
}

/// For tests and dry runs: counts what is held and asks the system for nothing.
#[derive(Default, Clone)]
pub struct FakeAwake(std::sync::Arc<std::sync::atomic::AtomicUsize>);

impl FakeAwake {
    pub fn held(&self) -> usize {
        self.0.load(std::sync::atomic::Ordering::SeqCst)
    }
}

struct FakeHold(FakeAwake);
impl AwakeHold for FakeHold {}
impl Drop for FakeHold {
    fn drop(&mut self) {
        self.0 .0.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

impl KeepAwake for FakeAwake {
    fn support(&self) -> Support {
        Support::Full
    }
    fn hold(&self, _: &str) -> Result<Box<dyn AwakeHold>> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(Box::new(FakeHold(self.clone())))
    }
    fn idle(&self) -> Option<Duration> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hold_ends_with_its_value() {
        let f = FakeAwake::default();
        let a = f.hold("x").unwrap();
        assert_eq!(f.held(), 1);
        drop(a);
        assert_eq!(f.held(), 0);
    }

    /// The real request for an instant. A computer without a desktop (CI) may refuse it, but must not hang or crash.
    #[test]
    fn this_system_answers() {
        let p = crate::Platform::native();
        let r = p.awake().hold("Hex Launcher test").map(drop);
        println!("{:?} {r:?} idle {:?}", p.awake().support(), p.awake().idle());
        #[cfg(windows)]
        assert!(r.is_ok() && p.awake().idle().is_some());
    }
}
