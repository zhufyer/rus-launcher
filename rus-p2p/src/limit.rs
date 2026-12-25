//! Rate limits: a token bucket per peer.
//!
//! Every inbound request and every gossip message costs a token from its
//! sender's bucket. A peer that floods runs dry and is ignored until the
//! bucket refills, so one bad node cannot keep the launcher busy verifying
//! signatures or decoding PNGs. Buckets of peers not heard from in a while
//! are dropped to keep the table small.

use std::collections::HashMap;
use std::hash::Hash;
use std::time::{Duration, Instant};

pub struct Limiter<K> {
    burst: f64,
    per_second: f64,
    buckets: HashMap<K, (f64, Instant)>,
}

impl<K: Eq + Hash + Clone> Limiter<K> {
    /// `burst` tokens at most, refilled at `per_second`.
    pub fn new(burst: u32, per_second: f64) -> Self {
        Limiter { burst: burst as f64, per_second, buckets: HashMap::new() }
    }

    pub fn allow(&mut self, key: &K) -> bool {
        self.allow_at(key, Instant::now())
    }

    pub fn allow_at(&mut self, key: &K, now: Instant) -> bool {
        if self.buckets.len() > 4096 {
            let horizon = Duration::from_secs(600);
            self.buckets.retain(|_, (_, last)| now.saturating_duration_since(*last) < horizon);
        }
        let (tokens, last) = self.buckets.entry(key.clone()).or_insert((self.burst, now));
        let elapsed = now.saturating_duration_since(*last).as_secs_f64();
        *tokens = (*tokens + elapsed * self.per_second).min(self.burst);
        *last = now;
        if *tokens >= 1.0 {
            *tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floods_run_dry_and_refill() {
        let mut l = Limiter::new(3, 1.0);
        let t = Instant::now();
        assert!(l.allow_at(&"p", t));
        assert!(l.allow_at(&"p", t));
        assert!(l.allow_at(&"p", t));
        assert!(!l.allow_at(&"p", t));
        assert!(l.allow_at(&"q", t));
        assert!(l.allow_at(&"p", t + Duration::from_millis(1100)));
    }
}
