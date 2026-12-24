//! logind's "idle" inhibitor, and the same wish to the program that really puts a desktop to sleep: GNOME's session manager, or the
//! power manager of KDE, Xfce and others. None of them stops the user from choosing "Suspend". The kernel closes the inhibitor and
//! D-Bus the connection when the process ends, and both give the wish back then.

use crate::awake::{AwakeHold, KeepAwake};
use crate::caps::Support;
use crate::clientwin_linux::x11_session;
use crate::desktop;
use crate::error::{PlatformError, Reason, Result};
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::screensaver::ConnectionExt as _;

pub struct LinuxAwake;

struct Held {
    _idle: Option<zbus::zvariant::OwnedFd>,
    _desktop: Option<zbus::blocking::Connection>,
}
impl AwakeHold for Held {}

impl KeepAwake for LinuxAwake {
    fn support(&self) -> Support {
        if crate::host::game_mode() {
            Support::Partial("Game Mode decides itself when it sleeps")
        } else if desktop::has_logind() {
            Support::Full
        } else {
            Support::Unsupported(Reason::MissingDependency)
        }
    }

    fn hold(&self, why: &str) -> Result<Box<dyn AwakeHold>> {
        let idle = desktop::inhibit_idle(why);
        let session = desktop::inhibit_desktop(why);
        if let (Err(e), None) = (&idle, &session) {
            return Err(PlatformError::Other(e.to_string()));
        }
        Ok(Box::new(Held { _idle: idle.ok(), _desktop: session }))
    }

    fn idle(&self) -> Option<Duration> {
        if !x11_session() {
            return desktop::idle_gnome();
        }
        let (c, n) = x11rb::connect(None).ok()?;
        let root = c.setup().roots.get(n)?.root;
        let i = c.screensaver_query_info(root).ok()?.reply().ok()?;
        Some(Duration::from_millis(u64::from(i.ms_since_user_input)))
    }
}
