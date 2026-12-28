//! Windows of the store clients and of the installers they start: which are open, which one is in front, bring one forward.
//! Hex uses it when a store asks the user something (an agreement, an install folder, a sign-in), so the question is never lost
//! behind Hex's full-screen window; and to go back to a running game when the player presses "Back to game" (the windows of the
//! processes the launch service follows).
//!
//! What an adapter may do: read the process list and window facts (size, minimised, owner process), and bring one window forward
//! the way a click on its taskbar button does. What it may never do: read or change what a window shows, send it input, close it,
//! restyle it, open a handle to a process, or touch the system's own permission prompt. It moves a window in two cases only: a store's chat
//! that was asked for over a running game ([`ClientWindows::place_beside`]), which is put back, and a window that opened on another display
//! than Hex, for something Hex itself started ([`ClientWindows::bring_to`]). Which windows count is the
//! caller's decision, by the program's path and its parent, never by a title; that is why no title is reported here.

use crate::caps::{ProcInfo, Support};
use serde::Serialize;

/// A process and the one that started it. `parent` is 0 when the system does not tell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientProc {
    pub info: ProcInfo,
    pub parent: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientWindow {
    /// The adapter's own number for the window (HWND, X11 window, CGWindowID).
    pub id: u64,
    pub pid: u32,
    /// Size at 100 % scale, so the same dialog has the same size on every monitor. 0 when unknown.
    pub width: i32,
    pub height: i32,
    /// Share of its monitor it covers, 0..=1.
    pub cover: f32,
    pub minimised: bool,
}

/// What is in front. `pid` is 0 when only "not us" is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Front {
    pub id: u64,
    pub pid: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Raised {
    Front,
    /// The system kept the foreground where it was (the window may blink in the taskbar or the dock).
    Refused,
    /// No such window any more.
    Gone,
}

pub trait ClientWindows: Send + Sync {
    /// `Partial` where windows can be raised but not told apart, or the other way round.
    fn support(&self) -> Support;
    /// All processes, read without opening any of them.
    fn procs(&self) -> Vec<ClientProc>;
    /// [`Self::procs`] never older than this call, where that one may answer with its last list.
    fn procs_now(&self) -> Vec<ClientProc> {
        self.procs()
    }
    fn foreground(&self) -> Option<Front>;
    /// Windows of these processes a user can see or bring back, front to back: minimised ones too; not hidden ones (a client in
    /// the tray), tool windows, or windows of another virtual desktop.
    fn windows(&self, pids: &[u32]) -> Vec<ClientWindow>;
    /// Restores the window if it is minimised and brings it to the front. Works only while Hex itself is in front; for a store's
    /// window the caller makes sure no game runs.
    fn raise(&self, id: u64) -> Raised;
    /// The system asks for administrator rights right now (UAC, `SecurityAgent`). It is only noticed, never raised or read.
    fn permission_asked(&self, procs: &[ClientProc]) -> bool;
    /// The system puts its permission prompt above everything, also above a full-screen Hex, so Hex has nothing to make way for.
    fn permission_on_top(&self) -> bool {
        false
    }
    /// Puts a client's own window on the right side of the screen where the window `game` is, without giving it the keyboard. Only for a
    /// chat somebody asked for over a running game. `None`: it stayed where it is; a maximised window is left alone.
    fn place_beside(&self, _id: u64, _game: u64, _wide: bool) -> Option<Placed> {
        None
    }
    /// Whether [`Self::bring_to`] can move windows here.
    fn moves(&self) -> bool {
        false
    }
    /// Moves a window to the display at this point of the desktop. One that fills its display fills that one too, a maximised or minimised
    /// one stays so, any other stands in the middle in its own size. Not waited for. False: it is there already, or was left alone (a game
    /// in exclusive full screen holds its display itself).
    fn bring_to(&self, _id: u64, _at: (i32, i32)) -> bool {
        false
    }
    /// Our own windows get no Space of their own from the system's full screen. Main thread.
    fn keep_ours_on_the_desktop(&self) {}
    /// Back to where it was, if it is still there.
    fn put_back(&self, _was: &Placed) {}
}

/// Where a window was before [`ClientWindows::place_beside`]: left, top, width and height in pixels of the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed {
    pub id: u64,
    pub was: [i32; 4],
}

impl ClientWindows for crate::unsupported::Unsupported {
    fn support(&self) -> Support {
        Support::Unsupported(self.0)
    }
    fn procs(&self) -> Vec<ClientProc> {
        Vec::new()
    }
    fn foreground(&self) -> Option<Front> {
        None
    }
    fn windows(&self, _: &[u32]) -> Vec<ClientWindow> {
        Vec::new()
    }
    fn raise(&self, _: u64) -> Raised {
        Raised::Refused
    }
    fn permission_asked(&self, _: &[ClientProc]) -> bool {
        false
    }
}

/// A desktop for tests: the test changes `state`, the code under test looks and raises.
#[derive(Default)]
pub struct FakeWindows {
    state: std::sync::Mutex<FakeDesk>,
}

#[derive(Debug, Clone, Default)]
pub struct FakeDesk {
    pub procs: Vec<ClientProc>,
    pub front: Option<Front>,
    pub windows: Vec<ClientWindow>,
    pub permission: bool,
    /// The system refuses to hand over the foreground.
    pub refuse: bool,
    pub raised: Vec<u64>,
    /// Windows that stand beside a game, and those that were put back.
    pub placed: Vec<u64>,
    pub back: Vec<u64>,
    /// Windows that were moved to a display, with the point asked for.
    pub brought: Vec<(u64, (i32, i32))>,
}

impl FakeWindows {
    pub fn state(&self) -> std::sync::MutexGuard<'_, FakeDesk> {
        self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl ClientWindows for FakeWindows {
    fn support(&self) -> Support {
        Support::Full
    }
    fn procs(&self) -> Vec<ClientProc> {
        self.state().procs.clone()
    }
    fn foreground(&self) -> Option<Front> {
        self.state().front
    }
    fn windows(&self, pids: &[u32]) -> Vec<ClientWindow> {
        self.state().windows.iter().filter(|w| pids.contains(&w.pid)).copied().collect()
    }
    fn raise(&self, id: u64) -> Raised {
        let mut s = self.state();
        s.raised.push(id);
        let Some(i) = s.windows.iter().position(|w| w.id == id) else { return Raised::Gone };
        if s.refuse {
            return Raised::Refused;
        }
        let mut w = s.windows.remove(i);
        w.minimised = false;
        s.front = Some(Front { id, pid: w.pid });
        s.windows.insert(0, w);
        Raised::Front
    }
    fn permission_asked(&self, _: &[ClientProc]) -> bool {
        self.state().permission
    }
    fn place_beside(&self, id: u64, _: u64, _: bool) -> Option<Placed> {
        self.state().placed.push(id);
        Some(Placed { id, was: [0, 0, 800, 600] })
    }
    fn moves(&self) -> bool {
        true
    }
    fn bring_to(&self, id: u64, at: (i32, i32)) -> bool {
        self.state().brought.push((id, at));
        true
    }
    fn put_back(&self, was: &Placed) {
        self.state().back.push(was.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fake_raises_and_remembers() {
        let f = FakeWindows::default();
        f.state().windows = vec![ClientWindow { id: 7, pid: 1, width: 500, height: 400, cover: 0.1, minimised: true }];
        assert_eq!(f.raise(8), Raised::Gone);
        assert_eq!(f.raise(7), Raised::Front);
        assert_eq!(f.foreground(), Some(Front { id: 7, pid: 1 }));
        assert!(!f.windows(&[1])[0].minimised && f.windows(&[2]).is_empty());
        assert_eq!(f.state().raised, [8, 7]);
    }

    #[test]
    fn unsupported_sees_nothing() {
        let u = crate::unsupported::Unsupported(crate::Reason::NotImplemented);
        assert!(!ClientWindows::support(&u).is_usable() && u.procs().is_empty() && u.raise(1) == Raised::Refused);
    }
}
