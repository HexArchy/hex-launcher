//! Somebody has to notice when the thread that draws and takes the keys stands still while the overlay is open: its picture would lie
//! over the game and the arrows, Enter and Esc would be gone. Then the helper ends, and Windows takes the picture and the keys with it.

use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

const LOOK: Duration = Duration::from_secs(1);
/// So many looks in a row without a beat. Counted in looks and not in time: after the PC has slept, both threads get their chance.
const LOOKS: u32 = 4;

#[derive(Default)]
struct State {
    beats: u64,
    open: bool,
    over: bool,
}

pub struct Guard(Arc<(Mutex<State>, Condvar)>);

impl Guard {
    pub fn new(end: impl FnOnce() + Send + 'static) -> Guard {
        Guard::with(LOOK, end)
    }

    fn with(look: Duration, end: impl FnOnce() + Send + 'static) -> Guard {
        let all = Arc::new((Mutex::new(State::default()), Condvar::new()));
        let mine = all.clone();
        std::thread::spawn(move || {
            let (state, bell) = &*mine;
            let (mut late, mut before) = (0, 0);
            let mut s = state.lock().unwrap_or_else(PoisonError::into_inner);
            while !s.over {
                if !s.open {
                    // closed: nothing to look after, and nobody wakes up
                    late = 0;
                    s = bell.wait(s).unwrap_or_else(PoisonError::into_inner);
                    continue;
                }
                late = if s.beats == before { late + 1 } else { 0 };
                before = s.beats;
                if late >= LOOKS {
                    drop(s);
                    return end();
                }
                s = bell.wait_timeout(s, look).unwrap_or_else(PoisonError::into_inner).0;
            }
        });
        Guard(all)
    }

    /// Everything goes on. `open`: the overlay is.
    pub fn beat(&self, open: bool) {
        let mut s = self.0 .0.lock().unwrap_or_else(PoisonError::into_inner);
        s.beats += 1;
        if std::mem::replace(&mut s.open, open) != open {
            self.0 .1.notify_one();
        }
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.0 .0.lock().unwrap_or_else(PoisonError::into_inner).over = true;
        self.0 .1.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    const SHORT: Duration = Duration::from_millis(40);

    #[test]
    fn a_thread_that_stands_still_while_it_is_open_ends_it() {
        let (tx, rx) = channel();
        let g = Guard::with(SHORT, move || tx.send(()).unwrap());
        g.beat(false);
        assert!(rx.recv_timeout(SHORT * 10).is_err(), "closed, it may sleep as long as it likes");
        for _ in 0..40 {
            g.beat(true);
            assert!(rx.recv_timeout(SHORT / 4).is_err(), "it goes on");
        }
        assert!(rx.recv_timeout(SHORT * 100).is_ok());
    }

    #[test]
    fn closing_it_ends_the_watch() {
        let (tx, rx) = channel();
        let g = Guard::with(SHORT, move || tx.send(()).unwrap());
        g.beat(true);
        g.beat(false);
        assert!(rx.recv_timeout(SHORT * 10).is_err());
        drop(g);
        assert!(rx.recv_timeout(Duration::from_secs(5)) == Err(std::sync::mpsc::RecvTimeoutError::Disconnected), "and its thread goes");
    }
}
