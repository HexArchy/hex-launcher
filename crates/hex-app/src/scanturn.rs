//! The looks at the launchers, one after the other. A look takes as long as its slowest launcher: two at once could finish in the wrong
//! order, and what one had read first (a Steam game that is gone by now) would replace what the other had read last.
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

pub(crate) static SCANS: Turns = Turns { begun: AtomicU64::new(0), kept: Mutex::new(0) };

pub(crate) struct Turns {
    begun: AtomicU64,
    /// Number of the last look whose result is stored. Held during a look.
    kept: Mutex<u64>,
}

pub(crate) struct Turn<'a> {
    kept: MutexGuard<'a, u64>,
    number: u64,
}

impl Turns {
    /// Remembers the moment of a request, for [`Self::wait`].
    pub fn ask(&self) -> u64 {
        self.begun.load(Ordering::SeqCst)
    }

    /// The caller looks now, once the look before it is stored.
    pub fn next(&self) -> Turn<'_> {
        let kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        Turn { kept, number: self.begun.fetch_add(1, Ordering::SeqCst) + 1 }
    }

    /// The same, or `None`: a look that began after the request is stored already, there is nothing left to read.
    pub fn wait(&self, asked: u64) -> Option<Turn<'_>> {
        let kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        (*kept <= asked).then(|| Turn { kept, number: self.begun.fetch_add(1, Ordering::SeqCst) + 1 })
    }
}

impl Turn<'_> {
    /// What was read is stored. A turn that ends without this (an error, a panic) covers nobody else's request.
    pub fn stored(mut self) {
        *self.kept = self.number;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn turns() -> Turns {
        Turns { begun: AtomicU64::new(0), kept: Mutex::new(0) }
    }

    /// Xbox's slow look has read Steam's games, then Steam removes one and asks for a second look.
    #[test]
    fn what_was_read_first_never_replaces_what_was_read_last() {
        let (turns, steam, library) = (turns(), Mutex::new(vec![1, 2]), Mutex::new(vec![]));
        let (read, slow) = mpsc::channel();
        let (go, wait) = mpsc::channel::<()>();
        std::thread::scope(|s| {
            let first = turns.ask();
            let (turns, steam, library) = (&turns, &steam, &library);
            s.spawn(move || {
                let turn = turns.wait(first).unwrap();
                let seen = steam.lock().unwrap().clone();
                read.send(()).unwrap();
                wait.recv().unwrap(); // the slow launcher
                *library.lock().unwrap() = seen;
                turn.stored();
            });
            slow.recv().unwrap();
            *steam.lock().unwrap() = vec![1];
            let second = turns.ask();
            s.spawn(move || {
                let turn = turns.wait(second).expect("the look under way began before the change");
                *library.lock().unwrap() = steam.lock().unwrap().clone();
                turn.stored();
            });
            go.send(()).unwrap();
        });
        assert_eq!(*library.lock().unwrap(), [1]);
    }

    #[test]
    fn requests_that_waited_together_share_one_look() {
        let turns = turns();
        let running = turns.next();
        let (a, b) = (turns.ask(), turns.ask());
        running.stored();
        turns.wait(a).expect("began before the request").stored();
        assert!(turns.wait(b).is_none());
        assert!(turns.wait(turns.ask()).is_some(), "a new request is a new look");
    }

    #[test]
    fn a_look_that_failed_covers_nobody() {
        let turns = turns();
        let asked = turns.ask();
        drop(turns.next());
        assert!(turns.wait(asked).is_some());
    }
}
