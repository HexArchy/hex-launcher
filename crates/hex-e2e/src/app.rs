//! Starts the selftest build in capture mode: off-screen, never activated, own data copy, free debugging port.
use crate::cdp::Res;
use std::path::Path;
use std::process::{Child, Command, Stdio};

pub struct App {
    child: Child,
}

/// A port nobody listens on right now.
pub fn free_port() -> Res<u16> {
    let l = std::net::TcpListener::bind("127.0.0.1:0")?;
    Ok(l.local_addr()?.port())
}

fn copy_dir(from: &Path, to: &Path) -> Res<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let (src, dst) = (e.path(), to.join(e.file_name()));
        if e.file_type()?.is_dir() {
            copy_dir(&src, &dst)?;
        } else {
            std::fs::copy(&src, &dst)?;
        }
    }
    Ok(())
}

impl App {
    pub fn start(exe: &Path, fixture: &Path, work: &Path, window: (u32, u32), port: u16) -> Res<App> {
        let data = work.join("data");
        let _ = std::fs::remove_dir_all(&data);
        copy_dir(fixture, &data)?;
        let flags = format!("--remote-debugging-port={port} --remote-allow-origins=* --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion --disable-backgrounding-occluded-windows --disable-renderer-backgrounding");
        let child = Command::new(exe)
            // the second one is heard by an elevated run too, as on the CI runner; `--exe` with an older build knows only the first
            .env("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", &flags)
            .env("HEX_BROWSER_ARGS", &flags)
            .env("HEX_DATA", &data)
            .env("HEX_DRY_RUN", "1")
            .env("HEX_NO_ACCOUNTS", "1")
            .env("HEX_NO_ART", "1")
            .env("HEX_NO_UPDATE", "1")
            .env("HEX_NO_SHOP", "1")
            .env("HEX_WINDOW", format!("{}x{}", window.0, window.1))
            .env("HEX_OFFSCREEN", "1")
            .env_remove("HEX_ROUTE")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("cannot start {}: {e}", exe.display()))?;
        Ok(App { child })
    }

    /// The end of the app's own log, for a run that never found its page.
    pub fn log(work: &Path) -> String {
        let text = std::fs::read_to_string(work.join("data/logs/startup.log")).unwrap_or_else(|e| format!("no startup.log: {e}"));
        let lines: Vec<&str> = text.lines().collect();
        lines[lines.len().saturating_sub(25)..].join("\n")
    }

    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for App {
    fn drop(&mut self) {
        // only the process this run started
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
