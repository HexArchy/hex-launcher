//! Transport: a local named pipe (`\\.\pipe\hex-launcher-mcp-<hash of the data root>`), Windows only.
//!
//! Why a pipe and not Streamable HTTP on 127.0.0.1: a pipe has no port, so a web page cannot reach it (no DNS rebinding, no
//! Origin games, no other user's browser), remote clients are rejected by the OS, and the handshake in [`crate::auth`] proves
//! both sides know the per-install token before a byte of MCP is exchanged. The client side is `hex-launcher.exe --mcp`
//! ([`bridge`]), which MCP clients start as an ordinary stdio server.

use crate::auth;
use crate::server::UserServer;
use rmcp::ServiceExt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::windows::named_pipe::{ClientOptions, ServerOptions};
use tokio::sync::watch;

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
/// More simultaneous assistants than this are turned away.
pub const MAX_CLIENTS: usize = 4;

/// The token the listener checks: shared so "revoke" takes effect for the next handshake at once.
pub type SharedToken = Arc<RwLock<String>>;

/// A running listener. Dropping it (or `stop`) closes the pipe and every session.
pub struct Listener {
    stop: watch::Sender<bool>,
}

impl Listener {
    pub fn stop(&self) {
        let _ = self.stop.send(true);
    }
}
impl Drop for Listener {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Opens the pipe and serves in the background (on the current tokio runtime). `Err` when the name is already taken.
pub fn listen(name: String, token: SharedToken, server: UserServer) -> std::io::Result<Listener> {
    let (stop, stop_rx) = watch::channel(false);
    let first = crate::acl::create(ServerOptions::new().first_pipe_instance(true).reject_remote_clients(true).max_instances(MAX_CLIENTS + 4), &name)?;
    tokio::spawn(accept_loop(name, first, token, server, stop_rx));
    Ok(Listener { stop })
}

async fn accept_loop(
    name: String,
    mut next: tokio::net::windows::named_pipe::NamedPipeServer,
    token: SharedToken,
    server: UserServer,
    mut stop: watch::Receiver<bool>,
) {
    let live = Arc::new(AtomicUsize::new(0));
    let throttle = Arc::new(Mutex::new(auth::Throttle::new()));
    loop {
        tokio::select! {
            _ = stop.changed() => break,
            r = next.connect() => {
                if r.is_err() { break; }
            }
        }
        let conn = next;
        next = match crate::acl::create(ServerOptions::new().reject_remote_clients(true).max_instances(MAX_CLIENTS + 4), &name) {
            Ok(n) => n,
            Err(_) => break,
        };
        if live.load(Ordering::SeqCst) >= MAX_CLIENTS {
            drop(conn);
            continue;
        }
        live.fetch_add(1, Ordering::SeqCst);
        let (token, server, throttle, live2, stop2) = (token.clone(), server.clone(), throttle.clone(), live.clone(), stop.clone());
        tokio::spawn(async move {
            let _ = session(conn, token, server, throttle, stop2).await;
            live2.fetch_sub(1, Ordering::SeqCst);
        });
    }
}

/// Server side of the handshake over any duplex stream (the real pipe, or a test stream). Returns the stream halves when it passed.
pub async fn server_handshake<R, W>(r: &mut R, w: &mut W, token: &str) -> bool
where
    R: tokio::io::AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
{
    let ns = auth::random_hex(16);
    let go = async {
        w.write_all(format!("{} {ns}\n", auth::HELLO).as_bytes()).await.ok()?;
        let line = auth::read_line(r).await.ok()?;
        match auth::check_client_line(&line, token, &ns) {
            Ok(proof) => {
                w.write_all(format!("OK {proof}\n").as_bytes()).await.ok()?;
                w.flush().await.ok()?;
                Some(())
            }
            Err(_) => {
                let _ = w.write_all(b"ERR\n").await;
                None
            }
        }
    };
    matches!(tokio::time::timeout(HANDSHAKE_TIMEOUT, go).await, Ok(Some(())))
}

async fn session(
    conn: tokio::net::windows::named_pipe::NamedPipeServer,
    token: SharedToken,
    server: UserServer,
    throttle: Arc<Mutex<auth::Throttle>>,
    mut stop: watch::Receiver<bool>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    if throttle.lock().unwrap_or_else(|p| p.into_inner()).blocked(Instant::now()) {
        return Ok(());
    }
    let (mut r, mut w) = tokio::io::split(conn);
    let tok = token.read().unwrap_or_else(|p| p.into_inner()).clone();
    if !server_handshake(&mut r, &mut w, &tok).await {
        throttle.lock().unwrap_or_else(|p| p.into_inner()).failed(Instant::now());
        return Ok(());
    }
    let service = server.serve((r, w)).await?;
    tokio::select! {
        _ = service.waiting() => {}
        _ = stop.changed() => {}
    }
    Ok(())
}

// ---- the companion: stdio <-> pipe

/// What the companion does. Returns the process exit code.
pub async fn bridge(root: &std::path::Path) -> i32 {
    let Some(token) = auth::TokenStore::new(root).read() else {
        eprintln!("Hex Launcher: the MCP server has not been set up. Open Hex > Settings > AI assistants (MCP) and switch it on.");
        return 2;
    };
    let name = crate::pipe_name(root);
    let mut tries = 0;
    let pipe = loop {
        match ClientOptions::new().open(&name) {
            Ok(p) => break p,
            Err(e) if e.raw_os_error() == Some(231) && tries < 20 => {
                tries += 1;
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            Err(_) => {
                eprintln!("Hex Launcher is not running, or MCP is switched off in Settings > AI assistants (MCP). Start Hex and switch it on.");
                return 3;
            }
        }
    };
    let (mut pr, mut pw) = tokio::io::split(pipe);
    if let Err(e) = client_handshake(&mut pr, &mut pw, &token).await {
        eprintln!("Hex Launcher: {e}");
        return 4;
    }
    let up = async {
        let mut stdin = tokio::io::stdin();
        let mut buf = vec![0u8; 16 * 1024];
        loop {
            let n = stdin.read(&mut buf).await?;
            if n == 0 {
                return Ok::<(), std::io::Error>(());
            }
            pw.write_all(&buf[..n]).await?;
            pw.flush().await?;
        }
    };
    let down = async {
        let mut out = tokio::io::stdout();
        let mut buf = vec![0u8; 16 * 1024];
        loop {
            let n = pr.read(&mut buf).await?;
            if n == 0 {
                return Ok::<(), std::io::Error>(());
            }
            out.write_all(&buf[..n]).await?;
            out.flush().await?;
        }
    };
    tokio::select! { _ = up => {}, _ = down => {} }
    0
}

/// Client side of the handshake: also checks that the server knows the token (a squatter of the pipe name does not).
pub async fn client_handshake<R, W>(r: &mut R, w: &mut W, token: &str) -> Result<(), String>
where
    R: tokio::io::AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
{
    let go = async {
        let hello = auth::read_line(r).await.map_err(|_| "no greeting from the app".to_string())?;
        let ns = auth::parse_hello(&hello).ok_or("not Hex's MCP pipe")?;
        let nc = auth::random_hex(16);
        w.write_all(format!("{nc} {}\n", auth::client_proof(token, &ns, &nc)).as_bytes()).await.map_err(|e| e.to_string())?;
        w.flush().await.map_err(|e| e.to_string())?;
        let ans = auth::read_line(r).await.map_err(|_| "access was refused (revoked or a new token: restart the assistant)".to_string())?;
        let proof = ans.strip_prefix("OK ").ok_or("access was refused (revoked or a new token: restart the assistant)")?;
        if auth::ct_eq(proof.as_bytes(), auth::server_proof(token, &ns, &nc).as_bytes()) {
            Ok(())
        } else {
            Err("the pipe is not Hex's (wrong proof): refusing to talk to it".to_string())
        }
    };
    tokio::time::timeout(HANDSHAKE_TIMEOUT, go).await.map_err(|_| "handshake timed out".to_string())?
}
