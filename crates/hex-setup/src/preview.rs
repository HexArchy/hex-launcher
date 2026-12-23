//! A computer that only exists in the preview: nothing is written, started or asked for. Timings are like those of a real PC.

use crate::host::{Facts, Host, Job, Order, Outcome, Report, Stage};
use std::path::{Path, PathBuf};
use std::time::Instant;

pub struct Pretend {
    pub installed: Option<String>,
    pub ends: Outcome,
}

impl Default for Pretend {
    fn default() -> Self {
        Pretend { installed: None, ends: Outcome::Done { webview: true } }
    }
}

impl Host for Pretend {
    fn facts(&mut self, dir: Option<&Path>) -> Facts {
        Facts {
            installed: self.installed.clone(),
            dir: dir.map_or_else(|| PathBuf::from(r"C:\Program Files\Hex Launcher"), Path::to_path_buf),
            running: false,
            elsewhere: false,
            webview: true,
            free: Some(12 << 20 << 10),
        }
    }
    fn close_hex(&mut self) {}
    fn begin(&mut self, _: &Order) -> Box<dyn Job> {
        Box::new(Script { clock: Clock::Real(Instant::now()), ends: self.ends.clone() })
    }
    fn log(&self) -> PathBuf {
        PathBuf::from(r"%TEMP%\Hex Launcher Setup.log")
    }
}

pub enum Clock {
    Real(Instant),
    /// Seconds added at every look: for pictures.
    Steps(f32, f32),
}

pub struct Script {
    pub clock: Clock,
    pub ends: Outcome,
}

const FILES: u64 = 23 << 20;

impl Job for Script {
    fn poll(&mut self) -> Report {
        let t = match &mut self.clock {
            Clock::Real(s) => s.elapsed().as_secs_f32(),
            Clock::Steps(t, d) => {
                *t += *d;
                *t
            }
        };
        let mut r = Report::at(match t {
            t if t < 0.6 => Stage::Unpack,
            t if t < 2.4 => Stage::Permission,
            t if t < 5.2 => Stage::Files,
            t if t < 6.0 => Stage::Finish,
            t if t < 10.5 => Stage::WebView,
            _ => Stage::Done,
        });
        if r.stage == Stage::Files {
            (r.done, r.total) = ((FILES as f32 * (t - 2.4) / 2.8) as u64, FILES);
        }
        let over = match self.ends {
            Outcome::Done { .. } => t >= 10.5,
            Outcome::Denied | Outcome::Damaged => t >= 2.4,
            _ => t >= 5.2,
        };
        if over {
            r.outcome = Some(self.ends.clone());
        }
        r
    }
}

/// Stands in for a moment while the show is put together again.
pub struct Nothing;
impl Host for Nothing {
    fn facts(&mut self, _: Option<&Path>) -> Facts {
        Facts { installed: None, dir: PathBuf::new(), running: false, elsewhere: false, webview: true, free: None }
    }
    fn close_hex(&mut self) {}
    fn begin(&mut self, _: &Order) -> Box<dyn Job> {
        Box::new(Script { clock: Clock::Steps(0.0, 0.0), ends: Outcome::Done { webview: true } })
    }
    fn log(&self) -> PathBuf {
        PathBuf::new()
    }
}
