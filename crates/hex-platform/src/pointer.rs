//! The pointer, the mouse buttons and Escape, for a pad that steers a store's window from the sofa.
//!
//! An adapter does what a mouse and a keyboard of the user would do, through the system's own call for it: no driver, no hook, nothing
//! inside another program. It does NOT decide whether that is allowed right now. The one caller, hex-app/src/padmouse, asks
//! [`PointerControl::under`] and `ClientWindows::foreground` before every single event.

use crate::caps::{ProcInfo, Support};
use crate::clientwin::Front;
use crate::error::{Capability, PlatformError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
}

pub trait PointerControl: Send + Sync {
    fn support(&self) -> Support;
    /// The user has allowed it, where the system wants to be asked (macOS: Accessibility).
    fn allowed(&self) -> bool {
        true
    }
    /// Brings up the system's question, or the place in its settings where the answer is changed.
    fn ask(&self) {}

    fn position(&self) -> Option<(i32, i32)>;
    /// Height of the main screen in the same units as [`PointerControl::position`]: the speed follows it.
    fn screen_height(&self) -> i32;
    /// The middle of a window.
    fn centre(&self, window: u64) -> Option<(i32, i32)>;
    /// The window a click would go to right now, whoever owns it.
    fn under(&self) -> Option<Front>;

    fn move_to(&self, x: i32, y: i32);
    fn button(&self, b: Button, down: bool);
    /// Notches of a wheel: right and down positive.
    fn scroll(&self, x: i32, y: i32);
    /// Escape, pressed and released at once.
    fn escape(&self);

    /// This process draws the system's on-screen keyboard.
    fn is_keyboard(&self, p: &ProcInfo) -> bool;
    fn keyboard_shown(&self) -> bool;
    fn keyboard(&self, show: bool) -> Result<()>;
}

impl PointerControl for crate::unsupported::Unsupported {
    fn support(&self) -> Support {
        Support::Unsupported(self.0)
    }
    fn allowed(&self) -> bool {
        false
    }
    fn position(&self) -> Option<(i32, i32)> {
        None
    }
    fn screen_height(&self) -> i32 {
        0
    }
    fn centre(&self, _: u64) -> Option<(i32, i32)> {
        None
    }
    fn under(&self) -> Option<Front> {
        None
    }
    fn move_to(&self, _: i32, _: i32) {}
    fn button(&self, _: Button, _: bool) {}
    fn scroll(&self, _: i32, _: i32) {}
    fn escape(&self) {}
    fn is_keyboard(&self, _: &ProcInfo) -> bool {
        false
    }
    fn keyboard_shown(&self) -> bool {
        false
    }
    fn keyboard(&self, _: bool) -> Result<()> {
        Err(PlatformError::unsupported(Capability::Pointer, self.0))
    }
}

/// What a test sees of an adapter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Sent {
    Move(i32, i32),
    Button(Button, bool),
    Scroll(i32, i32),
    Escape,
    Keyboard(bool),
}

/// A pointer for tests: it writes down what it was told, and `under` is what the test says.
#[derive(Default)]
pub struct FakePointer {
    pub state: std::sync::Mutex<FakeState>,
}

#[derive(Default)]
pub struct FakeState {
    pub at: (i32, i32),
    pub under: Option<Front>,
    pub sent: Vec<Sent>,
    /// The system swallows everything, as Windows does above a window of an administrator's program.
    pub deaf: bool,
    pub keyboard: bool,
}

impl FakePointer {
    pub fn state(&self) -> std::sync::MutexGuard<'_, FakeState> {
        self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl PointerControl for FakePointer {
    fn support(&self) -> Support {
        Support::Full
    }
    fn position(&self) -> Option<(i32, i32)> {
        Some(self.state().at)
    }
    fn screen_height(&self) -> i32 {
        1000
    }
    fn centre(&self, _: u64) -> Option<(i32, i32)> {
        Some((500, 500))
    }
    fn under(&self) -> Option<Front> {
        self.state().under
    }
    fn move_to(&self, x: i32, y: i32) {
        let mut s = self.state();
        s.sent.push(Sent::Move(x, y));
        if !s.deaf {
            s.at = (x.clamp(0, 1999), y.clamp(0, 999));
        }
    }
    fn button(&self, b: Button, down: bool) {
        self.state().sent.push(Sent::Button(b, down));
    }
    fn scroll(&self, x: i32, y: i32) {
        self.state().sent.push(Sent::Scroll(x, y));
    }
    fn escape(&self) {
        self.state().sent.push(Sent::Escape);
    }
    fn is_keyboard(&self, p: &ProcInfo) -> bool {
        p.name == "keyboard"
    }
    fn keyboard_shown(&self) -> bool {
        self.state().keyboard
    }
    fn keyboard(&self, show: bool) -> Result<()> {
        let mut s = self.state();
        s.keyboard = show;
        s.sent.push(Sent::Keyboard(show));
        Ok(())
    }
}
