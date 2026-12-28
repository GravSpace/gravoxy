//! Lightweight in-memory fixed-window rate limiter per `(host, client_ip)`.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use gravoxy_core::custom_config::RateLimitRule;

const MAX_BUCKETS: usize = 16_384;

struct Bucket {
    count: u32,
    reset_at: Instant,
}

/// Bounded per-`(host, client_ip)` rate limiter with lazy eviction.
#[derive(Default)]
pub struct RateLimiter {
    buckets: Mutex<HashMap<(String, IpAddr), Bucket>>,
}

impl RateLimiter {
    /// Returns `true` when the request is allowed, or `false` when it exceeds `rule`.
    pub fn allow(&self, host: &str, client_ip: IpAddr, rule: RateLimitRule) -> bool {
        let now = Instant::now();
        let window = Duration::from_secs(rule.window_secs);
        let Ok(mut map) = self.buckets.lock() else {
            return true;
        };
        if map.len() >= MAX_BUCKETS {
            map.retain(|_, b| b.reset_at > now);
            if map.len() >= MAX_BUCKETS {
                // Hard cap under flood: shed oldest arbitrary entries to keep memory bounded.
                let drop_n = map.len() / 4;
                let keys: Vec<_> = map.keys().take(drop_n).cloned().collect();
                for k in keys {
                    map.remove(&k);
                }
            }
        }
        let key = (host.to_string(), client_ip);
        let entry = map.entry(key).or_insert(Bucket {
            count: 0,
            reset_at: now + window,
        });
        if entry.reset_at <= now {
            entry.count = 0;
            entry.reset_at = now + window;
        }
        if entry.count >= rule.max_requests {
            return false;
        }
        entry.count = entry.count.saturating_add(1);
        true
    }

    /// Remove expired buckets during periodic maintenance.
    pub fn prune(&self) {
        let now = Instant::now();
        if let Ok(mut map) = self.buckets.lock() {
            map.retain(|_, b| b.reset_at > now);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn rate_limiter_should_block_after_limit_per_client_and_host() {
        let limiter = RateLimiter::default();
        let rule = RateLimitRule { max_requests: 2, window_secs: 60 };
        let ip: IpAddr = "203.0.113.10".parse().unwrap();
        let other: IpAddr = "203.0.113.11".parse().unwrap();

        assert!(limiter.allow("a.example.com", ip, rule));
        assert!(limiter.allow("a.example.com", ip, rule));
        assert!(!limiter.allow("a.example.com", ip, rule));
        assert!(limiter.allow("a.example.com", other, rule));
        assert!(limiter.allow("b.example.com", ip, rule));
    }
}
