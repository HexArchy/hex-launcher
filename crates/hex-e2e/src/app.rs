//! Starts the selftest build in capture mode: off-screen, never activated, own data copy, free debugging port.
use crate::cdp::Res;
use std::collections::BTreeSet;
use std::path::Path;
use std::process::{Child, Command, Stdio};

pub struct App {
    child: Child,
}

/// The ids of the games a data folder holds, as the app stores them.
fn games(data: &Path) -> Res<BTreeSet<String>> {
    let file = data.join("library.json");
    let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let lib: serde_json::Value = serde_json::from_str(&text)?;
    Ok(lib["scanned"].as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default())
}

/// The run saw the invented library to its end. Without it most screens are empty and what they say is about another app.
pub fn library_kept(fixture: &Path, work: &Path) -> Res<()> {
    let (want, have) = (games(fixture)?, games(&work.join("data"))?);
    if want != have {
        let gone = want.difference(&have).count();
        let new = have.difference(&want).count();
        return Err(format!("the fixture library changed during the run ({gone} games gone, {new} new): the app looked at this PC").into());
    }
    Ok(())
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
            // the page looks for games after every load: on a PC without any that would empty the fixture, on one with some replace it
            .env("HEX_NO_SCAN", "1")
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

#[cfg(test)]
mod tests {
    use super::library_kept;

    #[test]
    fn a_library_that_lost_or_gained_games_fails_the_run() {
        let dir = std::env::temp_dir().join(format!("hex-e2e-kept-{}", std::process::id()));
        let (fixture, data) = (dir.join("fixture"), dir.join("work/data"));
        std::fs::create_dir_all(&fixture).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        let write = |at: &std::path::Path, games: &str| std::fs::write(at.join("library.json"), format!("{{\"scanned\":{{{games}}}}}")).unwrap();
        write(&fixture, "\"steam:1\":{},\"gog:2\":{}");
        write(&data, "\"gog:2\":{},\"steam:1\":{\"title\":\"x\"}");
        assert!(library_kept(&fixture, &dir.join("work")).is_ok());
        write(&data, "\"gog:2\":{},\"steam:9\":{}");
        let e = library_kept(&fixture, &dir.join("work")).unwrap_err().to_string();
        assert!(e.contains("1 games gone, 1 new"), "{e}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// flows.toml opens the year 2026 and the month 2026-12 of the fixture: with too little play there the app has nothing to show.
    #[test]
    fn the_fixture_was_played_enough_for_the_statistics_the_flows_open() {
        use hex_store::wrapup::{review, Period};
        let dir = std::env::temp_dir().join(format!("hex-e2e-fixture-{}", std::process::id()));
        super::copy_dir(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/e2e/fixture"), &dir).unwrap();
        let log = hex_store::Store::open(hex_store::Paths::new(&dir)).unwrap().play_log();
        let (zone, now) = (hex_store::zone::Zone::fixed(0), 1_798_286_400); // 2026-12-26 12:00 UTC
        assert!(review(&log, &zone, now, Period::Year(2026)).is_some(), "nothing to tell about 2026");
        assert!(log.rows.iter().any(|r| r.start >= 1_796_083_200), "no play in December 2026");
        let store = hex_store::Store::open(hex_store::Paths::new(&dir)).unwrap();
        assert_eq!(store.play_next().len(), 3, "the flows move a game in the list and open its other tab");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
