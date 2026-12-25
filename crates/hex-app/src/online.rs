//! Is there a network at all? The system says when its routes change ([`hex_platform::SystemStatus::watch_network`]) and is then asked once;
//! no server is asked. Only "no way out of this computer" counts as offline: a network without internet, or a system that cannot tell, does
//! not, because then everything goes on as usual. When the system sees the internet again behind such a network (the line of the provider
//! works again, somebody signed in at the hotel), what failed is asked for again, as after an outage.

use hex_platform::couch::{Network, NetworkKind};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

/// The page: `true` = there is no network.
const EVENT: &str = "network-gone";

/// A change comes as a handful of notices, and names can be looked up a moment after the route is there.
const SETTLE: Duration = Duration::from_secs(2);
/// A network that never comes to rest is looked at all the same.
const LONGEST: Duration = Duration::from_secs(10);

static OFFLINE: AtomicBool = AtomicBool::new(false);
/// There is a network, and the system says that no internet is behind it.
static SHUT_IN: AtomicBool = AtomicBool::new(false);
/// How often the network came back.
static BACK: AtomicU32 = AtomicU32::new(0);
static ASK: OnceLock<Sender<()>> = OnceLock::new();
/// The system tells about changes.
static TOLD: AtomicBool = AtomicBool::new(false);

pub fn offline() -> bool {
    OFFLINE.load(Ordering::Relaxed)
}

/// Nothing can be reached now, as far as the system knows: a wait that is on may end when that changes.
pub fn cut_off() -> bool {
    offline() || SHUT_IN.load(Ordering::Relaxed)
}

pub fn times_back() -> u32 {
    BACK.load(Ordering::Relaxed)
}

#[tauri::command]
pub fn network_gone() -> bool {
    offline()
}

/// `None`: this system cannot tell.
fn is_offline(n: Option<Network>) -> bool {
    n.is_some_and(|n| n.kind == NetworkKind::Offline && !n.internet)
}

/// A network without internet behind it. A system whose own check is blocked says so for ever, and then this never ends either.
fn is_shut_in(n: Option<&Network>) -> bool {
    n.is_some_and(|n| n.kind != NetworkKind::Offline && !n.internet)
}

/// Can what failed be asked for again? `was` and `now`: (offline, shut in).
fn came_back(was: (bool, bool), now: (bool, bool)) -> bool {
    was.0 && !now.0 || was.1 && now == (false, false)
}

/// The supervisor's look every half minute, only while Hex is seen: for a system that does not tell, for a notice that got lost while offline,
/// and for the internet behind a network, about which there is no notice.
pub fn look() {
    if cut_off() || !TOLD.load(Ordering::Relaxed) {
        if let Some(ask) = ASK.get() {
            let _ = ask.send(());
        }
    }
}

pub fn start(app: &AppHandle) {
    // selftest builds: the look of it, without touching the network of the computer
    if crate::devenv::is_set("HEX_OFFLINE") {
        OFFLINE.store(true, Ordering::Relaxed);
        return;
    }
    let (tell, news) = channel();
    if ASK.set(tell.clone()).is_err() {
        return;
    }
    let app = app.clone();
    let _ = std::thread::Builder::new().name("network".into()).spawn(move || {
        let status = crate::platform::get().status();
        match status.watch_network(Box::new(move || {
            let _ = tell.send(());
        })) {
            Ok(()) => TOLD.store(true, Ordering::Relaxed),
            Err(e) => crate::diag::step(&format!("no news about the network from the system: {e}")),
        }
        loop {
            let n = status.network();
            let shut_in = is_shut_in(n.as_ref());
            say(&app, is_offline(n), shut_in);
            if news.recv().is_err() {
                return;
            }
            settle(&news, SETTLE, LONGEST);
        }
    });
}

/// Waits until nothing came for `quiet`, at most `longest`.
fn settle(news: &Receiver<()>, quiet: Duration, longest: Duration) {
    let from = Instant::now();
    while from.elapsed() < longest && !matches!(news.recv_timeout(quiet), Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected)) {}
}

fn say(app: &AppHandle, now: bool, shut_in: bool) {
    let was = (OFFLINE.swap(now, Ordering::Relaxed), SHUT_IN.swap(shut_in, Ordering::Relaxed));
    let back = came_back(was, (now, shut_in));
    if was.0 == now && !back {
        return;
    }
    crate::diag::step(if now { "the network is gone" } else { "the network is back" });
    if back {
        // what failed without a network may be asked again at once
        crate::extras::forget_all_failed();
        hex_shop::net::forget_failures();
        if let Some(st) = app.try_state::<crate::state::AppState>() {
            st.friends.ask_again();
        }
        BACK.fetch_add(1, Ordering::Relaxed);
        crate::wake::network_back();
        crate::state::art_when_back(app);
    }
    let _ = app.emit(EVENT, now);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_no_way_out_is_offline() {
        let n = |kind, internet| Some(Network { kind, internet });
        assert!(is_offline(n(NetworkKind::Offline, false)));
        assert!(!is_offline(None), "cannot tell");
        assert!(!is_offline(n(NetworkKind::Wifi, false)), "a network without internet, or a check that is blocked");
        assert!(!is_offline(n(NetworkKind::Wired, true)));
    }

    #[test]
    fn the_internet_behind_a_network_is_a_way_back_too() {
        let shut_in = |kind, internet| is_shut_in(Some(&Network { kind, internet }));
        assert!(shut_in(NetworkKind::Wifi, false) && !shut_in(NetworkKind::Wifi, true));
        assert!(!shut_in(NetworkKind::Offline, false) && !is_shut_in(None));
        let (gone, shut, fine) = ((true, false), (false, true), (false, false));
        assert!(came_back(gone, fine) && came_back(shut, fine) && came_back(gone, shut));
        assert!(!came_back(fine, fine) && !came_back(shut, shut), "a check that is blocked says the same for ever");
        assert!(!came_back(fine, shut) && !came_back(shut, gone) && !came_back(fine, gone));
    }

    #[test]
    fn a_handful_of_notices_is_one_change() {
        let (tx, rx) = channel();
        (0..5).for_each(|_| tx.send(()).unwrap());
        settle(&rx, Duration::from_millis(5), Duration::from_secs(5));
        assert!(rx.try_recv().is_err());
        let end = std::thread::spawn(move || {
            while tx.send(()).is_ok() {
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        settle(&rx, Duration::from_secs(5), Duration::from_millis(50));
        drop(rx);
        end.join().unwrap();
    }
}
