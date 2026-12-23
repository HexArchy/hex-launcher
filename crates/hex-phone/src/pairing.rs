//! The code on the TV: one phone, a few minutes, a few tries.
use crate::crypto::{code_key, random, Key};
use std::time::{Duration, Instant};

pub const LIFE: Duration = Duration::from_secs(180);
pub const TRIES: u8 = 5;
const LEN: usize = 8;
/// Crockford's alphabet: no I, L, O, U.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

pub struct Offer {
    code: String,
    until: Instant,
    tries: u8,
}

impl Offer {
    pub fn new(now: Instant, life: Duration) -> Option<Offer> {
        let code = random::<LEN>()?.iter().map(|b| ALPHABET[usize::from(b & 31)] as char).collect();
        Some(Offer { code, until: now + life, tries: TRIES })
    }

    /// The key to try a greeting with; None: the code is over.
    pub fn key(&self, now: Instant) -> Option<Key> {
        (self.tries > 0 && now < self.until).then(|| code_key(&self.code))
    }

    /// A wrong try. True: that was the last one.
    pub fn missed(&mut self) -> bool {
        self.tries = self.tries.saturating_sub(1);
        self.tries == 0
    }

    pub fn alive(&self, now: Instant) -> bool {
        self.key(now).is_some()
    }

    pub fn left(&self, now: Instant) -> Duration {
        self.until.saturating_duration_since(now)
    }

    pub fn code(&self) -> &str {
        &self.code
    }
}

impl std::fmt::Debug for Offer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Offer(<redacted>)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_ends_by_time_and_by_tries() {
        let t = Instant::now();
        let mut o = Offer::new(t, LIFE).unwrap();
        assert_eq!(o.code().len(), LEN);
        assert_ne!(o.code(), Offer::new(t, LIFE).unwrap().code());
        assert!(o.alive(t) && o.alive(t + LIFE - Duration::from_secs(1)) && !o.alive(t + LIFE));
        for i in 1..=TRIES {
            assert!(o.alive(t));
            assert_eq!(o.missed(), i == TRIES);
        }
        assert!(!o.alive(t));
        assert_eq!(format!("{o:?}"), "Offer(<redacted>)");
    }
}
