//! Token buckets (no timers: the caller passes the clock, so tests are exact and an idle addon costs nothing).

#[derive(Debug, Clone)]
pub struct Bucket {
    capacity: f64,
    per_sec: f64,
    tokens: f64,
    at_ms: u64,
}

impl Bucket {
    /// `capacity` calls at once, refilled at `per_sec` calls per second.
    pub fn new(capacity: u32, per_sec: f64) -> Bucket {
        Bucket { capacity: capacity as f64, per_sec, tokens: capacity as f64, at_ms: 0 }
    }

    pub fn take(&mut self, now_ms: u64) -> bool {
        let dt = now_ms.saturating_sub(self.at_ms) as f64 / 1000.0;
        self.at_ms = self.at_ms.max(now_ms);
        self.tokens = (self.tokens + dt * self.per_sec).min(self.capacity);
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

/// The buckets of one addon, by kind of call.
#[derive(Debug, Clone)]
pub struct Limits {
    pub any: Bucket,
    pub write: Bucket,
    pub notify: Bucket,
    pub net: Bucket,
    pub log: Bucket,
    pub refresh: Bucket,
    pub text: Bucket,
}

/// Calls at once and calls per second, by kind of call.
pub struct Rates {
    pub any: (u32, f64),
    pub write: (u32, f64),
    pub notify: (u32, f64),
    pub net: (u32, f64),
    pub log: (u32, f64),
    pub refresh: (u32, f64),
    pub text: (u32, f64),
}

pub const RATES: Rates = Rates { any: (40, 20.0), write: (20, 5.0), notify: (3, 0.1), net: (5, 0.5), log: (60, 20.0), refresh: (3, 0.1), text: (400, 100.0) };

/// The limit of a call that was refused, for its author: `up to 5 at once, then 1 per 2 s`.
pub fn limit_of(method: &str) -> String {
    let (at_once, per_sec) = match method {
        "log" => RATES.log,
        "i18n.t" => RATES.text,
        "storage.set" | "storage.remove" => RATES.write,
        "notify" | "toast" => RATES.notify,
        "net.fetch" => RATES.net,
        "refresh" => RATES.refresh,
        _ => RATES.any,
    };
    let then = if per_sec < 1.0 { format!("1 per {} s", (1.0 / per_sec).round()) } else { format!("{per_sec} per second") };
    format!("up to {at_once} at once, then {then}")
}

impl Limits {
    pub fn new() -> Limits {
        let bucket = |(at_once, per_sec)| Bucket::new(at_once, per_sec);
        Limits {
            any: bucket(RATES.any),
            write: bucket(RATES.write),
            notify: bucket(RATES.notify),
            net: bucket(RATES.net),
            log: bucket(RATES.log),
            refresh: bucket(RATES.refresh),
            text: bucket(RATES.text),
        }
    }

    /// Does this call pass every bucket that applies to it?
    pub fn allow(&mut self, method: &str, now_ms: u64) -> bool {
        // a chatty log must not use up the calls the addon really needs
        if method == "log" {
            return self.log.take(now_ms);
        }
        // a row of 30 tiles asks for its texts at once, and each is one look into a map
        if method == "i18n.t" {
            return self.text.take(now_ms);
        }
        if !self.any.take(now_ms) {
            return false;
        }
        match method {
            "storage.set" | "storage.remove" => self.write.take(now_ms),
            "notify" | "toast" => self.notify.take(now_ms),
            "net.fetch" => self.net.take(now_ms),
            "refresh" => self.refresh.take(now_ms),
            _ => true,
        }
    }
}

impl Default for Limits {
    fn default() -> Self {
        Limits::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn burst_then_refill() {
        let mut b = Bucket::new(3, 1.0);
        assert!(b.take(0) && b.take(0) && b.take(0));
        assert!(!b.take(0));
        assert!(!b.take(500));
        assert!(b.take(1000));
        assert!(!b.take(1000));
        // never above capacity
        assert!(b.take(100_000) && b.take(100_000) && b.take(100_000));
        assert!(!b.take(100_000));
    }

    #[test]
    fn notifications_are_scarce() {
        let mut l = Limits::new();
        let ok = (0..10).filter(|_| l.allow("notify", 0)).count();
        assert_eq!(ok, 3);
        assert!(l.allow("settings.get", 0));
        assert_eq!(limit_of("toast"), "up to 3 at once, then 1 per 10 s");
        assert_eq!(limit_of("games.list"), "up to 40 at once, then 20 per second");
    }

    #[test]
    fn a_flood_is_cut_off() {
        let mut l = Limits::new();
        let ok = (0..1000).filter(|i| l.allow("settings.get", *i / 100)).count();
        assert!(ok < 100, "{ok}");
    }
}
