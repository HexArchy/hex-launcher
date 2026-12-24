//! The ten seconds after a game: did anybody touch the mouse, the keyboard or a pad since it closed? Then nothing is moved any more
//! (`watch::Why::After`). A press may be shorter than the pause between two looks at the desktop, so this has a thread of its own that
//! ends with the wait. Pads are only read, and only for this time.

use hex_platform::padread::PadFrame;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// So long a store may take the front from Hex after a game.
pub const AFTER: Duration = Duration::from_secs(10);
const LOOK: Duration = Duration::from_millis(25);
/// The system counts in steps of up to 16 ms.
const SLACK: Duration = Duration::from_millis(100);
/// Further than any worn stick rests.
const PUSHED: f32 = 0.4;

/// What each pad already did when it was first seen: the button that closed the game may still be down.
#[derive(Default)]
struct Pads(HashMap<u64, (u32, bool)>);

impl Pads {
    fn touched(&mut self, now: &[PadFrame]) -> bool {
        let mut any = false;
        for p in now {
            let pushed = [p.left, p.right].iter().any(|(x, y)| x.hypot(*y) > PUSHED);
            let (held, was) = self.0.entry(p.id).or_insert((p.buttons, pushed));
            any |= p.buttons & !*held != 0 || pushed && !*was;
            // let go: the next press is a new one
            *held &= p.buttons;
            *was &= pushed;
        }
        any
    }
}

/// `idle`: how long the system has seen no mouse and no key. Where it cannot tell, nobody can promise that nothing was pressed.
fn typed(idle: Option<Duration>, since: Duration) -> bool {
    idle.is_none_or(|i| i + SLACK < since)
}

#[derive(Default)]
struct Shared {
    input: AtomicBool,
    over: AtomicBool,
}

pub struct Quiet(Arc<Shared>);

impl Quiet {
    pub fn start() -> Quiet {
        let s = Arc::new(Shared::default());
        let (mine, t0) = (s.clone(), Instant::now());
        let spawned = std::thread::Builder::new().name("hex-after-game".into()).spawn(move || {
            let p = crate::platform::get();
            let mut session = p.pads().open().ok();
            let mut pads = Pads::default();
            while !mine.over.load(Ordering::SeqCst) && t0.elapsed() < AFTER {
                let pad = session.as_mut().is_none_or(|s| pads.touched(&s.read()));
                if pad || typed(p.awake().idle(), t0.elapsed()) {
                    mine.input.store(true, Ordering::SeqCst);
                    return;
                }
                std::thread::sleep(LOOK);
            }
        });
        if spawned.is_err() {
            s.input.store(true, Ordering::SeqCst);
        }
        Quiet(s)
    }

    pub fn touched(&self) -> bool {
        self.0.input.load(Ordering::SeqCst)
    }
}

impl Drop for Quiet {
    fn drop(&mut self) {
        self.0.over.store(true, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_or_the_mouse_since_the_game_closed_counts() {
        let s = Duration::from_secs;
        assert!(!typed(Some(s(60)), s(3)), "the last press was in the game");
        assert!(!typed(Some(s(3)), s(3)), "the press that closed it");
        assert!(typed(Some(s(1)), s(3)));
        assert!(typed(None, s(3)), "a system that cannot tell");
    }

    #[test]
    fn a_pad_counts_from_its_next_press() {
        let pad = |buttons, x| PadFrame { id: 1, buttons, left: (x, 0.0), ..Default::default() };
        let mut p = Pads::default();
        assert!(!p.touched(&[pad(1, 0.9)]), "still down from the game's own menu");
        assert!(!p.touched(&[pad(1, 0.9)]));
        assert!(!p.touched(&[pad(0, 0.1)]), "let go");
        assert!(p.touched(&[pad(1, 0.0)]), "the same button again");
        assert!(p.touched(&[pad(0, 0.6)]));
        assert!(!p.touched(&[pad(0, 0.2)]), "a worn stick");
        assert!(!p.touched(&[]));
    }
}
