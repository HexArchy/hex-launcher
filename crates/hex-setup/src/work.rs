//! The order of the real work, without Windows: unpack, ask, watch, judge, clean up. `win::system` supplies the hands.

use crate::host::{Order, Outcome, Report, Stage, Why};

/// What the installer left in the registry: `<token> <word>`.
pub fn stage_of(value: &str, token: &str) -> Option<(Stage, bool)> {
    let word = value.strip_prefix(token)?.strip_prefix(' ')?;
    Some(match word {
        "files" => (Stage::Files, true),
        "finish" => (Stage::Finish, true),
        "webview" => (Stage::WebView, true),
        "done" => (Stage::Done, true),
        "done-webview-failed" => (Stage::Done, false),
        _ => return None,
    })
}

pub enum Started {
    Yes,
    Denied,
    No(String),
}

pub trait Hands {
    /// Waits for a Hex that was asked to close, a few seconds at most.
    fn wait_for_hex(&mut self);
    /// Writes the installer into a fresh private folder and checks it there. `Err(None)`: it is not the file it should be.
    fn unpack(&mut self) -> Result<(), Option<String>>;
    fn start(&mut self, order: &Order) -> Started;
    /// Exit code when it has ended; waits a moment otherwise.
    fn ended(&mut self) -> Option<u32>;
    fn stage(&mut self) -> Option<(Stage, bool)>;
    /// Bytes written so far and in all.
    fn written(&mut self) -> (u64, u64);
    fn webview(&mut self) -> bool;
    fn online(&mut self) -> bool;
    fn hex_running(&mut self) -> bool;
    /// The program on the disk is the new one: silent NSIS skips a file it cannot write and still says 0.
    fn replaced(&mut self) -> bool;
    /// The drive has no room left.
    fn full(&mut self) -> bool;
    /// What is done for the user after the installer: start with Windows.
    fn after(&mut self, order: &Order);
    fn clean(&mut self);
}

pub fn run(h: &mut dyn Hands, order: &Order, tell: &mut dyn FnMut(Report)) -> Outcome {
    let end = install(h, order, tell);
    h.clean();
    end
}

fn install(h: &mut dyn Hands, order: &Order, tell: &mut dyn FnMut(Report)) -> Outcome {
    tell(Report::at(Stage::Unpack));
    h.wait_for_hex();
    match h.unpack() {
        Ok(()) => {}
        Err(None) => return Outcome::Damaged,
        Err(Some(e)) => return Outcome::Failed(Why::Unpack(e)),
    }
    tell(Report::at(Stage::Permission));
    match h.start(order) {
        Started::Yes => {}
        Started::Denied => return Outcome::Denied,
        Started::No(e) => return Outcome::Failed(Why::Start(e)),
    }
    let had_webview = h.webview();
    let mut last = None;
    let code = loop {
        let ended = h.ended();
        last = h.stage().or(last);
        // the installer brings a missing WebView2 first and says nothing meanwhile
        let mut r = Report::at(match last {
            Some((s, _)) => s,
            None if had_webview => Stage::Files,
            None => Stage::WebView,
        });
        if r.stage == Stage::Files {
            (r.done, r.total) = h.written();
        }
        if r.stage != Stage::Done {
            tell(r);
        }
        if let Some(c) = ended {
            break c;
        }
    };
    let begun = last.is_some_and(|l| l.0 >= Stage::Files);
    if begun && (code != 0 || !h.replaced()) && h.full() {
        return Outcome::Failed(Why::Full);
    }
    if code == 0 && !h.replaced() {
        return Outcome::Failed(Why::Locked);
    }
    if code == 0 {
        h.after(order);
        return Outcome::Done { webview: last.is_none_or(|l| l.1) };
    }
    if last.is_none() && !h.webview() {
        return if h.online() { Outcome::Failed(Why::WebView) } else { Outcome::NoNetwork };
    }
    if h.hex_running() {
        return Outcome::Failed(Why::Locked);
    }
    Outcome::Failed(Why::Code(code))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        damaged: bool,
        deny: bool,
        code: u32,
        stages: Vec<&'static str>,
        webview: bool,
        online: bool,
        running: bool,
        old_file: bool,
        full: bool,
        after: usize,
        cleaned: usize,
        started: usize,
        polls: usize,
    }
    impl Hands for Fake {
        fn wait_for_hex(&mut self) {}
        fn unpack(&mut self) -> Result<(), Option<String>> {
            if self.damaged {
                Err(None)
            } else {
                Ok(())
            }
        }
        fn start(&mut self, _: &Order) -> Started {
            self.started += 1;
            if self.deny {
                Started::Denied
            } else {
                Started::Yes
            }
        }
        fn ended(&mut self) -> Option<u32> {
            self.polls += 1;
            (self.polls > self.stages.len()).then_some(self.code)
        }
        fn stage(&mut self) -> Option<(Stage, bool)> {
            stage_of(self.stages.get(self.polls.min(self.stages.len()).checked_sub(1)?)?, "7")
        }
        fn written(&mut self) -> (u64, u64) {
            (self.polls as u64, 10)
        }
        fn webview(&mut self) -> bool {
            self.webview
        }
        fn online(&mut self) -> bool {
            self.online
        }
        fn hex_running(&mut self) -> bool {
            self.running
        }
        fn replaced(&mut self) -> bool {
            !self.old_file
        }
        fn full(&mut self) -> bool {
            self.full
        }
        fn after(&mut self, _: &Order) {
            self.after += 1;
        }
        fn clean(&mut self) {
            self.cleaned += 1;
        }
    }

    fn go(f: &mut Fake) -> (Outcome, Vec<Stage>) {
        let mut seen = vec![];
        let o = run(f, &Order::default(), &mut |r| {
            if seen.last() != Some(&r.stage) {
                seen.push(r.stage);
            }
        });
        assert_eq!(f.cleaned, 1, "the unpacked file is always removed");
        (o, seen)
    }

    #[test]
    fn a_good_run_goes_through_the_stages_in_order() {
        let mut f = Fake { stages: vec!["", "7 files", "7 files", "7 finish", "7 webview", "7 done"], webview: true, ..Default::default() };
        let (o, seen) = go(&mut f);
        assert_eq!(o, Outcome::Done { webview: true });
        assert_eq!(seen, [Stage::Unpack, Stage::Permission, Stage::Files, Stage::Finish, Stage::WebView]);
        assert_eq!(f.after, 1);
    }

    #[test]
    fn a_no_is_not_a_failure_and_changes_nothing() {
        let mut f = Fake { deny: true, ..Default::default() };
        assert_eq!(go(&mut f).0, Outcome::Denied);
        assert_eq!(f.after, 0);
    }

    #[test]
    fn a_changed_file_is_never_started() {
        let mut f = Fake { damaged: true, ..Default::default() };
        assert_eq!(go(&mut f).0, Outcome::Damaged);
        assert_eq!(f.started, 0);
    }

    #[test]
    fn failures_say_what_happened() {
        let gone = |webview, online, running, stages: Vec<&'static str>| go(&mut Fake { code: 2, webview, online, running, stages, ..Default::default() }).0;
        assert_eq!(gone(false, false, false, vec![""]), Outcome::NoNetwork);
        assert_eq!(gone(false, true, false, vec![""]), Outcome::Failed(Why::WebView));
        assert_eq!(gone(true, true, true, vec!["7 files"]), Outcome::Failed(Why::Locked));
        assert_eq!(gone(true, true, false, vec!["7 files"]), Outcome::Failed(Why::Code(2)));
        let mut f = Fake { old_file: true, webview: true, stages: vec!["7 done"], ..Default::default() };
        assert_eq!((go(&mut f).0, f.after), (Outcome::Failed(Why::Locked), 0));
    }

    #[test]
    fn a_disk_that_fills_up_is_named() {
        for (code, old_file) in [(2, false), (0, true)] {
            let mut f = Fake { code, old_file, full: true, webview: true, stages: vec!["7 files"], ..Default::default() };
            assert_eq!((go(&mut f).0, f.after), (Outcome::Failed(Why::Full), 0));
        }
        // a full disk that did not hurt is nobody's business
        let mut f = Fake { full: true, webview: true, stages: vec!["7 done"], ..Default::default() };
        assert_eq!(go(&mut f).0, Outcome::Done { webview: true });
    }

    #[test]
    fn words_of_another_run_are_ignored() {
        assert_eq!(stage_of("7 done", "8"), None);
        assert_eq!(stage_of("77 done", "7"), None);
        assert_eq!(stage_of("7 done-webview-failed", "7"), Some((Stage::Done, false)));
    }
}
