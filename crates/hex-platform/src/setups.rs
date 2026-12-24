//! Setups of other companies (the launchers of the stores): who signed a downloaded file, and showing it to the person.
//!
//! Hex never installs anything by itself: [`Setup::open`] only shows the company's own window, without a single switch. A file is
//! opened only after [`VendorSetups::check`] has read its signature, and nobody can swap it between the two.

use crate::caps::Support;
use crate::error::{PlatformError, Result};
use std::path::Path;

/// Whose signature a file has to carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signer {
    /// Windows: common name and organisation of the certificate, both exactly this (runs of spaces count as one).
    Company(&'static str),
    /// macOS: the Developer ID team.
    Team(&'static str),
}

pub trait VendorSetups: Send + Sync {
    fn support(&self) -> Support {
        Support::Full
    }
    /// The signature is valid and from `signer`, else [`PlatformError::Invalid`]. After any error the file must not be opened.
    fn check(&self, file: &Path, signer: Signer) -> Result<Box<dyn Setup>>;
    /// Removes a folder with setups that are not needed any more. What is still in use stays until the next time.
    fn tidy(&self, dir: &Path) {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// A checked setup. As long as it lives the file cannot be changed.
pub trait Setup: Send {
    /// Before a start: removes everything else from the setup's folder. [`Self::open`] does it by itself.
    fn clear_beside(&self) -> Result<()> {
        Ok(())
    }
    /// Shows the company's window. Blocks while the system asks for permission.
    fn open(&mut self) -> Result<()>;
    /// Is it still open? `None`: this system does not say.
    fn running(&mut self) -> Option<bool>;
}

/// The person said no to the system's question.
pub fn was_refused(e: &PlatformError) -> bool {
    const ERROR_CANCELLED: i32 = 1223;
    matches!(e, PlatformError::Io(e) if e.raw_os_error() == Some(ERROR_CANCELLED))
}

/// `Valid|<subject>` with this company as the only common name and the only organisation.
pub fn signed_by(signature: &str, company: &str) -> bool {
    let Some(subject) = signature.trim().strip_prefix("Valid|") else { return false };
    let plain = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let parts = parts(subject);
    ["CN", "O"].iter().all(|k| {
        let mut v = parts.iter().filter(|(name, _)| name == k);
        matches!((v.next(), v.next()), (Some((_, one)), None) if plain(one) == plain(company))
    })
}

/// `CN="A, Inc.", O=B` as Windows writes it: a value with a separator in it stands in quotes, a quote in it is doubled.
fn parts(subject: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut it = subject.chars().peekable();
    while it.peek().is_some() {
        let name: String = it.by_ref().take_while(|c| *c != '=').collect();
        let mut value = String::new();
        let mut quoted = false;
        while let Some(c) = it.next() {
            match c {
                '"' if quoted && it.peek() == Some(&'"') => value.extend(it.next()),
                '"' => quoted = !quoted,
                ',' | '+' if !quoted => break,
                c => value.push(c),
            }
        }
        out.push((name.trim().to_string(), value));
    }
    out
}

/// Answers as told and opens nothing.
#[derive(Default)]
pub struct FakeSetups {
    pub refuse: bool,
}
struct FakeSetup;
impl VendorSetups for FakeSetups {
    fn check(&self, _: &Path, _: Signer) -> Result<Box<dyn Setup>> {
        if self.refuse {
            return Err(PlatformError::Invalid("signature".into()));
        }
        Ok(Box::new(FakeSetup))
    }
}
impl Setup for FakeSetup {
    fn open(&mut self) -> Result<()> {
        Ok(())
    }
    fn running(&mut self) -> Option<bool> {
        Some(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_repair_of_webview2_takes_microsofts_own_file_only() {
        let ms = |s: &str| signed_by(s, "Microsoft Corporation");
        assert!(ms("Valid|CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, S=Washington, C=US"));
        assert!(!ms("Valid|CN=Evil, O=Microsoft Corporation"));
        assert!(!ms("NotSigned|CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, S=Washington, C=US"));
    }

    #[test]
    fn only_the_company_itself_passes() {
        let bnet = r#"Valid|CN="Blizzard Entertainment, Inc.", O="Blizzard Entertainment, Inc.", L=Irvine, S=California, C=US, SERIALNUMBER=3876899"#;
        assert!(signed_by(bnet, "Blizzard Entertainment, Inc."));
        assert!(signed_by("Valid|CN=GOG  sp. z o.o, O=GOG  sp. z o.o, L=WARSZAWA, C=PL", "GOG sp. z o.o"));
        assert!(signed_by("Valid|E=licenses@lesta.group, CN=LESTA LLC, O=LESTA LLC, STREET=\"Karl Faberge Square, 8V\"\r\n", "LESTA LLC"));
        for bad in [
            "",
            "Valid|",
            "NotSigned|",
            "HashMismatch|CN=Valve Corp., O=Valve Corp.",
            "UnknownError|CN=Valve Corp., O=Valve Corp.",
            "Valid|CN=Valve Corp., O=Somebody",
            "Valid|CN=Somebody, O=Valve Corp.",
            "Valid|CN=Valve Corp. Ltd, O=Valve Corp.",
            // the name inside another value, and a second one
            r#"Valid|CN="Valve Corp., O=Valve Corp.", O=Evil"#,
            r#"Valid|CN="x"", CN=Valve Corp., O=Valve Corp.""#,
            "Valid|CN=Valve Corp., O=Valve Corp., O=Evil",
            "Valid|CN=Evil + CN=Valve Corp., O=Valve Corp.",
        ] {
            assert!(!signed_by(bad, "Valve Corp."), "{bad}");
        }
    }
}
