//! A game's licence agreement. Butler asks for it when the game is prepared to run (`AcceptLicense`, with the full text) and
//! remembers the answer itself, next to the game. Hex shows that text and passes on what the user chose, nothing else.
//!
//! The question comes through `Launch.External`, butler's call for clients that start the game themselves: it checks the licence and
//! then asks Hex to start the game. Hex answers "not started" there and starts the game the usual way afterwards, so butler's own
//! check stays in force. `--accept-licenses`, which would skip the question, is never used.

use super::{issue, lock, Fault, Itch, Live, Request, SHORT};
use hex_core::DownloadIssue;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Nobody answers: the question is withdrawn as "no" and comes again at the next start.
const PATIENCE: Duration = Duration::from_secs(30 * 60);

/// The question butler waits with.
pub(super) struct Asked {
    native_id: String,
    pub(super) live: Arc<Live>,
    id: i64,
    requests: Receiver<Request>,
    done: Receiver<super::Answer>,
    since: Instant,
}

/// The game in this folder has a licence that was not accepted yet (or a different one was). Reads two small files of butler.
pub fn pending(dir: &Path) -> bool {
    let Ok(text) = std::fs::read(dir.join(".itch").join("sla.txt")) else { return false };
    !text.is_empty() && std::fs::read(dir.join(".itch").join("sla-accepted-hash.sha256")).ok().as_deref() != Some(&Sha256::digest(&text)[..])
}

/// What Hex says to anything else butler asks during this call. Nothing is chosen for the user: every answer ends the call.
fn no(l: &Live, r: &Request) {
    let _ = match r.method.as_str() {
        "ExternalLaunch" => l.rpc.reply(r.id, json!({ "started": false })),
        _ => l.rpc.refuse(r.id),
    };
}

impl Itch {
    /// The licence text butler wants an answer to, or `None` when the game can start. The question stays open until
    /// [`Itch::answer_licence`].
    pub fn licence(&self, native_id: &str) -> Result<Option<String>, DownloadIssue> {
        let Some(cave) = self.cave(native_id).filter(|c| pending(&c.dir)) else { return Ok(None) };
        self.withdraw_licence();
        let live = self.live()?;
        let requests = live.rpc.listen();
        let done = live.rpc.start("Launch.External", json!({ "caveId": cave.id })).map_err(issue)?;
        self.calls.fetch_add(1, Ordering::SeqCst); // an idle butler would be ended while the user reads
        let r = loop {
            match requests.recv_timeout(SHORT) {
                Ok(r) if r.method == "AcceptLicense" => {
                    let text = r.params["text"].as_str().unwrap_or("").to_string();
                    if text.trim().is_empty() {
                        no(&live, &r); // nothing to show: nothing to agree to
                        break Err(DownloadIssue::StoreError);
                    }
                    let asked = Asked { native_id: native_id.into(), live: live.clone(), id: r.id, requests, done, since: Instant::now() };
                    *lock(&self.asked) = Some(asked);
                    return Ok(Some(text));
                }
                Ok(r) => {
                    // it went past the licence: accepted in the meantime
                    let past = r.method == "ExternalLaunch";
                    no(&live, &r);
                    if past {
                        break Ok(None);
                    }
                }
                Err(_) => match done.try_recv() {
                    Ok(Err(e)) => break Err(issue(e)),
                    Ok(Ok(_)) => break Ok(None),
                    Err(_) => break Err(DownloadIssue::StoreError),
                },
            }
        };
        live.rpc.deaf();
        self.calls.fetch_sub(1, Ordering::SeqCst);
        r
    }

    /// Passes on the user's answer. `Ok(true)`: accepted, and butler has written it down.
    pub fn answer_licence(&self, native_id: &str, accept: bool) -> Result<bool, DownloadIssue> {
        let a = lock(&self.asked).take_if(|a| a.native_id == native_id).ok_or(DownloadIssue::StartFailed)?;
        let sent = a.live.rpc.reply(a.id, json!({ "accept": accept }));
        let until = Instant::now() + SHORT;
        let mut end: Option<Result<Value, Fault>> = None;
        while sent.is_ok() && end.is_none() && Instant::now() < until && a.live.rpc.alive() {
            match a.requests.recv_timeout(Duration::from_millis(50)) {
                Ok(r) => no(&a.live, &r),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            end = a.done.try_recv().ok();
        }
        a.live.rpc.deaf();
        self.calls.fetch_sub(1, Ordering::SeqCst);
        if !accept {
            return Ok(false);
        }
        match self.cave(native_id) {
            Some(c) if !pending(&c.dir) => Ok(true),
            _ => Err(DownloadIssue::StoreError),
        }
    }

    /// A question nobody will answer any more (another game was started, Hex closes): "no".
    pub fn withdraw_licence(&self) {
        let id = lock(&self.asked).as_ref().map(|a| a.native_id.clone());
        if let Some(id) = id {
            let _ = self.answer_licence(&id, false);
        }
    }

    pub(super) fn forget_old_licence(&self) {
        if lock(&self.asked).as_ref().is_some_and(|a| a.since.elapsed() > PATIENCE) {
            self.withdraw_licence();
        }
    }
}
