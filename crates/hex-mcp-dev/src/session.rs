//! The two long-lived things this server owns: one selftest build job and one off-screen app process.
//! It only ever kills processes it started itself (tracked `Child` handles); nothing is looked up by name or port.
use crate::cdp::{Cdp, Res};
use crate::repo::Repo;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Tauri identifier of the selftest build: its own WebView2 profile and single-instance lock, never the installed launcher's.
pub const IDENTIFIER: &str = "local.hex.selftest.mcp";
const BUILD_LIMIT: Duration = Duration::from_secs(45 * 60);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Build {
    Idle,
    Running { since: Instant },
    Done { secs: u64 },
    Failed { code: Option<i32>, secs: u64 },
}

pub struct Builder {
    pub state: Arc<Mutex<Build>>,
    log: PathBuf,
    child: Arc<Mutex<Option<Child>>>,
}

impl Builder {
    pub fn new(repo: &Repo) -> Builder {
        Builder { state: Arc::new(Mutex::new(Build::Idle)), log: repo.run_dir().join("build.log"), child: Arc::new(Mutex::new(None)) }
    }

    /// Starts `cargo build --release -p hex-app` into the selftest target dir, unless one is running.
    pub fn start(&self, repo: &Repo) -> Res<bool> {
        {
            let st = self.state.lock().unwrap_or_else(|p| p.into_inner());
            if matches!(*st, Build::Running { .. }) {
                return Ok(false);
            }
        }
        std::fs::create_dir_all(repo.run_dir())?;
        let log = std::fs::File::create(&self.log)?;
        let log2 = log.try_clone()?;
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let child = Command::new(cargo)
            .current_dir(&repo.root)
            .args(["build", "--release", "-p", "hex-app", "--target-dir"])
            .arg(&repo.target)
            .env("TAURI_CONFIG", format!(r#"{{"identifier":"{IDENTIFIER}"}}"#))
            .env("CARGO_TERM_COLOR", "never")
            .stdin(Stdio::null())
            .stdout(log)
            .stderr(log2)
            .spawn()
            .map_err(|e| format!("cannot start cargo: {e}"))?;
        crate::job::assign(&child);
        *self.child.lock().unwrap_or_else(|p| p.into_inner()) = Some(child);
        let since = Instant::now();
        *self.state.lock().unwrap_or_else(|p| p.into_inner()) = Build::Running { since };
        let (state, slot) = (self.state.clone(), self.child.clone());
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(500));
            let mut g = slot.lock().unwrap_or_else(|p| p.into_inner());
            let Some(c) = g.as_mut() else { return };
            let secs = since.elapsed().as_secs();
            match c.try_wait() {
                Ok(Some(status)) => {
                    *g = None;
                    *state.lock().unwrap_or_else(|p| p.into_inner()) =
                        if status.success() { Build::Done { secs } } else { Build::Failed { code: status.code(), secs } };
                    return;
                }
                Ok(None) if since.elapsed() > BUILD_LIMIT => {
                    kill_tree(c);
                    *g = None;
                    *state.lock().unwrap_or_else(|p| p.into_inner()) = Build::Failed { code: None, secs };
                    return;
                }
                Ok(None) => {}
                Err(_) => {
                    *g = None;
                    *state.lock().unwrap_or_else(|p| p.into_inner()) = Build::Failed { code: None, secs };
                    return;
                }
            }
        });
        Ok(true)
    }

    pub fn status(&self) -> Build {
        self.state.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// Last lines of the build log (what cargo said).
    pub fn tail(&self, lines: usize) -> String {
        let t = std::fs::read_to_string(&self.log).unwrap_or_default();
        let v: Vec<&str> = t.lines().collect();
        v[v.len().saturating_sub(lines)..].join("\n")
    }

    pub fn stop(&self) {
        if let Some(mut c) = self.child.lock().unwrap_or_else(|p| p.into_inner()).take() {
            kill_tree(&mut c);
        }
    }
}

pub struct App {
    child: Child,
    pub cdp: Cdp,
    pub port: u16,
    pub pid: u32,
    pub route: String,
    pub data: PathBuf,
}

impl Drop for App {
    fn drop(&mut self) {
        // only the process this server started
        kill_tree(&mut self.child);
    }
}

pub fn free_port() -> Res<u16> {
    let l = std::net::TcpListener::bind("127.0.0.1:0")?;
    Ok(l.local_addr()?.port())
}

impl App {
    /// Starts the selftest exe off-screen (HEX_OFFSCREEN: far from every monitor, no taskbar button, never activated), with its own data
    /// folder under the run dir (wiped first), no accounts / art / updates / shop, dry-run launches, and a loopback DevTools port.
    pub fn start(repo: &Repo, route: &str, size: (u32, u32)) -> Res<App> {
        let exe = repo.exe();
        if !exe.is_file() {
            return Err("no selftest build yet: call build_selftest first".into());
        }
        let data = repo.run_dir().join("data");
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data)?;
        let port = free_port()?;
        let mut cmd = Command::new(&exe);
        cmd.env("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", format!("--remote-debugging-port={port} --remote-allow-origins=http://127.0.0.1:{port} --disable-features=CalculateNativeWinOcclusion --disable-backgrounding-occluded-windows --disable-renderer-backgrounding"))
            .env("HEX_DATA", &data)
            .env("HEX_DRY_RUN", "1")
            .env("HEX_NO_ACCOUNTS", "1")
            .env("HEX_NO_ART", "1")
            .env("HEX_NO_UPDATE", "1")
            .env("HEX_NO_SHOP", "1")
            .env("HEX_WINDOW", format!("{}x{}", size.0, size.1))
            .env("HEX_OFFSCREEN", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if route.is_empty() {
            cmd.env_remove("HEX_ROUTE");
        } else {
            cmd.env("HEX_ROUTE", route);
        }
        let mut child = cmd.spawn().map_err(|e| format!("cannot start {}: {e}", exe.display()))?;
        crate::job::assign(&child);
        let pid = child.id();
        let cdp = (|| -> Res<Cdp> {
            let mut c = Cdp::connect(port, Duration::from_secs(40))?;
            for m in ["Runtime.enable", "Log.enable", "Page.enable"] {
                c.call(m, serde_json::json!({}))?;
            }
            Ok(c)
        })();
        let cdp = match cdp {
            Ok(c) => c,
            Err(e) => {
                kill_tree(&mut child);
                return Err(e);
            }
        };
        let mut app = App { child, cdp, port, pid, route: route.to_string(), data };
        app.settle(1500)?;
        Ok(app)
    }

    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Waits for `document.readyState == complete` (the page may be reloading), then `ms` for the UI to settle.
    pub fn settle(&mut self, ms: u64) -> Res<()> {
        let t0 = Instant::now();
        loop {
            match self.cdp.eval("document.readyState") {
                Ok(v) if v == "complete" => break,
                _ if t0.elapsed() > Duration::from_secs(20) => return Err("the page did not finish loading in 20 s".into()),
                _ => std::thread::sleep(Duration::from_millis(200)),
            }
        }
        self.cdp.pump(ms)
    }
}

/// Kills a process this server started together with its children (cargo -> rustc, build scripts); never touches anything else.
fn kill_tree(c: &mut Child) {
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID"])
            .arg(c.id().to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = c.kill();
    let _ = c.wait();
}

impl Drop for Builder {
    fn drop(&mut self) {
        self.stop();
    }
}
