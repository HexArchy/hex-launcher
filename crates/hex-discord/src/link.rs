//! The pipe itself. One task: it wakes when Discord or Hex says something, and at no other time.

use crate::auth::{self, Key, Refused, Want};
use crate::talk::{Call, Out, Over, Talk, Wish};
use crate::wire::{self, CLOSE, FRAME, HELLO, PING, PONG};
use std::collections::VecDeque;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc::UnboundedReceiver;

/// Discord answers at once, or it is not Discord.
const HELLO_TIME: Duration = Duration::from_secs(5);
/// A sign-in waits for the person.
const ASK_TIME: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Wish(Wish),
    /// Somebody looks, or nobody any more.
    Watch(bool),
    /// Another game: no [`Order::Rest`] any more.
    Stay,
    /// The game is over: end, unless the microphone would come on by that.
    Rest,
    End,
}

/// What the other side is told.
pub trait Hears: Send + 'static {
    fn call(&mut self, c: &Call);
    /// To be kept. The old one does not count any more.
    fn key(&mut self, k: &Key);
}

#[cfg(windows)]
type Pipe = tokio::net::windows::named_pipe::NamedPipeClient;
#[cfg(unix)]
type Pipe = tokio::net::UnixStream;

#[cfg(windows)]
async fn open() -> Option<Pipe> {
    // the owner of the pipe learns who we are, not what we may
    let one = |n: u32| tokio::net::windows::named_pipe::ClientOptions::new().open(format!(r"\\.\pipe\discord-ipc-{n}")).ok();
    (0..10).find_map(one)
}

#[cfg(unix)]
fn places() -> Vec<std::path::PathBuf> {
    let set = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(std::path::PathBuf::from);
    let mut dirs: Vec<_> = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"].into_iter().filter_map(set).collect();
    dirs.push("/tmp".into());
    // Discord of Flathub and of Snap keep it one step deeper
    let deep = |d: &std::path::PathBuf| [d.clone(), d.join("app/com.discordapp.Discord"), d.join("snap.discord")];
    dirs.iter().flat_map(deep).flat_map(|d| (0..10).map(move |n| d.join(format!("discord-ipc-{n}")))).collect()
}

#[cfg(unix)]
async fn open() -> Option<Pipe> {
    for p in places().into_iter().filter(|p| p.exists()) {
        if let Ok(s) = tokio::net::UnixStream::connect(p).await {
            return Some(s);
        }
    }
    None
}

/// Whether a Discord runs that can be talked to.
pub fn is_there() -> bool {
    #[cfg(windows)]
    return std::fs::read_dir(r"\\.\pipe\").is_ok_and(|d| d.flatten().any(|e| e.file_name().to_string_lossy().starts_with("discord-ipc-")));
    #[cfg(unix)]
    return places().iter().any(|p| p.exists());
}

/// Talks to Discord until it goes, an order ends it, or Discord says no. `ask`: the person has asked for Discord's question. Ok: it was
/// over as it should be, or Discord is not there.
pub async fn run(client: &str, key: Option<Key>, ask: bool, orders: UnboundedReceiver<Order>, to: impl Hears) -> Result<(), Over> {
    let Some(pkce) = auth::pkce() else { return Ok(()) };
    let Some(pipe) = open().await else { return Ok(()) };
    let id = client.to_string();
    let exchange = move |w: Want| {
        let id = id.clone();
        async move { tokio::task::spawn_blocking(move || auth::exchange(&id, &w)).await.unwrap_or(Err(Refused::Network)) }
    };
    over(pipe, Talk::new(client, key, ask, pkce), ask, orders, to, exchange).await
}

async fn over<S, F, R>(mut pipe: S, mut talk: Talk, ask: bool, mut orders: UnboundedReceiver<Order>, mut to: impl Hears, exchange: F) -> Result<(), Over>
where
    S: AsyncRead + AsyncWrite + Unpin,
    F: Fn(Want) -> R,
    R: std::future::Future<Output = Result<Key, Refused>>,
{
    if pipe.write_all(&wire::pack(HELLO, &talk.hello())).await.is_err() {
        return Ok(());
    }
    let (mut got, mut some) = (Vec::new(), [0u8; 4096]);
    let late = tokio::time::sleep(if ask { ASK_TIME } else { HELLO_TIME });
    tokio::pin!(late);
    let mut rests = false;
    loop {
        // `read` and `recv` lose nothing when the other one is first
        let out = tokio::select! {
            n = pipe.read(&mut some) => {
                let Some(n) = n.ok().filter(|n| *n > 0) else { return Ok(()) };
                got.extend_from_slice(&some[..n]);
                Vec::new()
            }
            o = orders.recv() => match o {
                Some(Order::Wish(w)) => talk.wish(w),
                Some(Order::Watch(on)) => talk.watch(on),
                Some(Order::Stay) => {
                    rests = false;
                    Vec::new()
                }
                Some(Order::Rest) => {
                    rests = true;
                    talk.watch(false)
                }
                Some(Order::End) | None => return Ok(()),
            },
            () = &mut late, if !talk.is_in() => return if ask { Err(Over::Declined) } else { Ok(()) },
        };
        let mut todo = VecDeque::from(out);
        loop {
            while let Some(o) = todo.pop_front() {
                match o {
                    Out::Send(v) => {
                        if pipe.write_all(&wire::pack(FRAME, &v)).await.is_err() {
                            return Ok(());
                        }
                    }
                    Out::Exchange(w) => todo.extend(talk.key(exchange(w).await)),
                    Out::Keep(k) => to.key(&k),
                    Out::Changed => to.call(talk.call()),
                    Out::Over(e) => return Err(e),
                }
            }
            match wire::unpack(&mut got) {
                Ok(Some((FRAME, v))) => todo.extend(talk.hear(&v)),
                Ok(Some((PING, v))) => {
                    if pipe.write_all(&wire::pack(PONG, &v)).await.is_err() {
                        return Ok(());
                    }
                }
                // it closes on an application it does not know
                Ok(Some((CLOSE, _))) => return if talk.is_in() { Ok(()) } else { Err(Over::Application) },
                Ok(Some(_)) => {}
                Ok(None) => break,
                Err(()) => return Ok(()),
            }
        }
        if rests && !talk.holds() && (talk.is_in() || !ask) {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::sync::{Arc, Mutex};
    use tokio::io::DuplexStream;
    use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

    #[derive(Clone, Default)]
    struct Ear(Arc<Mutex<(Vec<Call>, usize)>>);
    impl Hears for Ear {
        fn call(&mut self, c: &Call) {
            self.0.lock().unwrap().0.push(c.clone());
        }
        fn key(&mut self, _: &Key) {
            self.0.lock().unwrap().1 += 1;
        }
    }

    struct Discord(DuplexStream, Vec<u8>);
    impl Discord {
        async fn hear(&mut self) -> Value {
            loop {
                if let Some((_, v)) = wire::unpack(&mut self.1).unwrap() {
                    return v;
                }
                let mut b = [0; 512];
                let n = self.0.read(&mut b).await.unwrap();
                assert!(n > 0, "Hex is gone");
                self.1.extend_from_slice(&b[..n]);
            }
        }
        async fn say(&mut self, v: Value) {
            self.0.write_all(&wire::pack(FRAME, &v)).await.unwrap();
        }
    }

    fn start(ask: bool) -> (Discord, UnboundedSender<Order>, Ear, tokio::task::JoinHandle<Result<(), Over>>) {
        let (a, b) = tokio::io::duplex(64);
        let (tx, rx) = unbounded_channel();
        let ear = Ear::default();
        let k = Key { access_token: "a".into(), refresh_token: "r".into() };
        let t = Talk::new("123", (!ask).then(|| k.clone()), ask, ("v".into(), "c".into()));
        let task = tokio::spawn(over(a, t, ask, rx, ear.clone(), move |_| std::future::ready(Ok(k.clone()))));
        (Discord(b, Vec::new()), tx, ear, task)
    }

    #[test]
    fn a_whole_call() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        rt.block_on(async {
            let (mut d, tx, ear, task) = start(true);
            assert_eq!(d.hear().await["client_id"], "123");
            d.say(json!({ "cmd": "DISPATCH", "evt": "READY" })).await;
            assert_eq!(d.hear().await["cmd"], "AUTHORIZE");
            d.say(json!({ "cmd": "AUTHORIZE", "data": { "code": "x" } })).await;
            assert_eq!(d.hear().await["cmd"], "AUTHENTICATE");
            d.say(json!({ "cmd": "AUTHENTICATE", "data": {} })).await;
            for _ in 0..4 {
                d.hear().await;
            }
            d.say(json!({ "cmd": "GET_SELECTED_VOICE_CHANNEL", "data": { "id": "9", "name": "Room", "voice_states": [] } })).await;
            for _ in 0..3 {
                assert_eq!(d.hear().await["cmd"], "SUBSCRIBE");
            }
            tx.send(Order::Wish(Wish::Mic)).unwrap();
            assert_eq!(d.hear().await["args"]["mute"], true);
            d.say(json!({ "cmd": "SET_VOICE_SETTINGS", "data": { "mute": true } })).await;
            // the game ends, and the microphone must not come on by that
            tx.send(Order::Rest).unwrap();
            tokio::time::sleep(Duration::from_millis(30)).await;
            assert!(!task.is_finished());
            d.say(json!({ "cmd": "DISPATCH", "evt": "VOICE_SETTINGS_UPDATE", "data": { "mute": false } })).await;
            assert_eq!(task.await.unwrap(), Ok(()));
            let seen = ear.0.lock().unwrap();
            assert_eq!((seen.0.first().map(|c| c.room.as_str()), seen.0.iter().any(|c| c.mute), seen.1), (Some("Room"), true, 1));
        });
    }

    #[test]
    fn it_ends_with_discord_and_with_a_stranger() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        rt.block_on(async {
            let (mut d, _tx, _, task) = start(false);
            d.hear().await;
            drop(d);
            assert_eq!(task.await.unwrap(), Ok(()));
            let (mut d, _tx, _, task) = start(false);
            d.0.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await.unwrap();
            assert_eq!(task.await.unwrap(), Ok(()));
            let (mut d, _tx, _, task) = start(false);
            d.hear().await;
            d.0.write_all(&wire::pack(CLOSE, &json!({ "code": 4000 }))).await.unwrap();
            assert_eq!(task.await.unwrap(), Err(Over::Application));
        });
    }

    /// With the Discord that runs here, by hand: `cargo test -p hex-discord -- --ignored`. No sign-in, nothing is asked of the person.
    #[tokio::test]
    #[ignore = "wants a running Discord"]
    async fn the_real_one_turns_an_unknown_application_away() {
        assert!(is_there(), "no Discord runs");
        let (_to, orders) = unbounded_channel();
        assert_eq!(run("100000000000000000", None, false, orders, Ear::default()).await, Err(Over::Application));
    }
}
