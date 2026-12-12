//! Rate limits: a sliding window per (client, class), so a runaway assistant loop cannot hammer the store or spam launches.
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Class {
    /// Local reads (library, stats, friends).
    Read,
    /// Calls that go to the network (store search).
    Net,
    /// Starting a game.
    Launch,
}

#[derive(Debug, Clone, Copy)]
pub struct Limit {
    pub max: usize,
    pub window: Duration,
}

#[derive(Debug, Clone)]
pub struct Limits {
    pub read: Limit,
    pub net: Limit,
    pub launch: Limit,
    /// After a refused (or unanswered) launch question the next one is not shown for this long.
    pub launch_cooldown: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            read: Limit { max: 60, window: Duration::from_secs(60) },
            net: Limit { max: 12, window: Duration::from_secs(60) },
            launch: Limit { max: 4, window: Duration::from_secs(600) },
            launch_cooldown: Duration::from_secs(30),
        }
    }
}

pub struct RateLimiter {
    limits: Limits,
    seen: HashMap<(String, Class), VecDeque<Instant>>,
}

impl RateLimiter {
    pub fn new(limits: Limits) -> RateLimiter {
        RateLimiter { limits, seen: HashMap::new() }
    }

    fn limit(&self, c: Class) -> Limit {
        match c {
            Class::Read => self.limits.read,
            Class::Net => self.limits.net,
            Class::Launch => self.limits.launch,
        }
    }

    /// Counts the call, or says how long to wait.
    pub fn check(&mut self, client: &str, class: Class, now: Instant) -> Result<(), Duration> {
        let lim = self.limit(class);
        let q = self.seen.entry((client.to_string(), class)).or_default();
        while q.front().is_some_and(|t| now.duration_since(*t) >= lim.window) {
            q.pop_front();
        }
        if q.len() >= lim.max {
            let wait = lim.window.saturating_sub(now.duration_since(q[0]));
            return Err(wait.max(Duration::from_secs(1)));
        }
        q.push_back(now);
        if self.seen.len() > 256 {
            self.seen.retain(|_, q| !q.is_empty());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_slides_and_clients_are_separate() {
        let mut r = RateLimiter::new(Limits { launch: Limit { max: 2, window: Duration::from_secs(10) }, ..Limits::default() });
        let t0 = Instant::now();
        assert!(r.check("a", Class::Launch, t0).is_ok());
        assert!(r.check("a", Class::Launch, t0 + Duration::from_secs(1)).is_ok());
        let wait = r.check("a", Class::Launch, t0 + Duration::from_secs(2)).unwrap_err();
        assert_eq!(wait, Duration::from_secs(8));
        assert!(r.check("b", Class::Launch, t0 + Duration::from_secs(2)).is_ok(), "another client has its own budget");
        assert!(r.check("a", Class::Read, t0 + Duration::from_secs(2)).is_ok(), "another class has its own budget");
        assert!(r.check("a", Class::Launch, t0 + Duration::from_secs(11)).is_ok(), "the first call left the window");
    }

    #[test]
    fn default_read_budget() {
        let mut r = RateLimiter::new(Limits::default());
        let t0 = Instant::now();
        for _ in 0..60 {
            assert!(r.check("c", Class::Read, t0).is_ok());
        }
        assert!(r.check("c", Class::Read, t0).is_err());
    }
}
