//! Runtime state for multi-upstream load balancing (RR, IP Hash, Least Conn, Cooldown).

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::net::IpAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gravoxy_core::load_balance::{LbStrategy, LoadBalanceConfig};
use gravoxy_core::Upstream;

/// Tracks active connections, round-robin indexes, and temporary failure cooldowns.
#[derive(Default)]
pub struct LbRuntime {
    rr: AtomicUsize,
    active: Mutex<HashMap<String, Arc<AtomicUsize>>>,
    cooldown: Mutex<HashMap<String, Instant>>,
}

/// Decrements active connection count when a request finishes.
pub struct ActiveGuard {
    counter: Option<Arc<AtomicUsize>>,
}

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        if let Some(counter) = &self.counter {
            counter.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

impl LbRuntime {
    /// Order targets for `route` so healthy targets matching the strategy come first.
    pub fn ordered_targets(
        &self,
        config: &LoadBalanceConfig,
        peer_ip: IpAddr,
    ) -> Vec<Upstream> {
        let mut expanded: Vec<Upstream> = Vec::new();
        for t in &config.targets {
            for _ in 0..t.weight.max(1) {
                expanded.push(t.upstream.clone());
            }
        }
        if expanded.is_empty() {
            return expanded;
        }

        let start = match config.strategy {
            LbStrategy::RoundRobin => self.rr.fetch_add(1, Ordering::Relaxed) % expanded.len(),
            LbStrategy::IpHash => {
                let mut h = std::collections::hash_map::DefaultHasher::new();
                peer_ip.hash(&mut h);
                (h.finish() as usize) % expanded.len()
            }
            LbStrategy::LeastConn => self.min_active_index(&config.targets),
        };

        let mut rotated = Vec::with_capacity(config.targets.len());
        let mut seen = Vec::new();
        if config.strategy == LbStrategy::LeastConn {
            let mut pairs: Vec<(usize, &Upstream)> = config
                .targets
                .iter()
                .map(|t| (self.active_count(&t.upstream.authority()), &t.upstream))
                .collect();
            pairs.sort_by_key(|(c, _)| *c);
            for (_, up) in pairs {
                rotated.push(up.clone());
            }
        } else {
            for offset in 0..expanded.len() {
                let candidate = &expanded[(start + offset) % expanded.len()];
                if !seen.contains(candidate) {
                    seen.push(candidate.clone());
                    rotated.push(candidate.clone());
                }
            }
        }

        let now = Instant::now();
        let (mut healthy, mut cooled): (Vec<Upstream>, Vec<Upstream>) = rotated
            .into_iter()
            .partition(|u| !self.is_cooled_down(&u.authority(), now));
        healthy.append(&mut cooled);
        healthy
    }

    pub fn enter_target(&self, authority: &str) -> ActiveGuard {
        let counter = self
            .active
            .lock()
            .ok()
            .map(|mut map| {
                Arc::clone(
                    map.entry(authority.to_string())
                        .or_insert_with(|| Arc::new(AtomicUsize::new(0))),
                )
            });
        if let Some(c) = &counter {
            c.fetch_add(1, Ordering::Relaxed);
        }
        ActiveGuard { counter }
    }

    pub fn mark_failed(&self, authority: &str, cooldown_secs: u64) {
        if cooldown_secs == 0 {
            return;
        }
        if let Ok(mut map) = self.cooldown.lock() {
            map.insert(
                authority.to_string(),
                Instant::now() + Duration::from_secs(cooldown_secs),
            );
        }
    }

    /// Clear cooldown state once an active health probe succeeds.
    pub fn clear_failed(&self, authority: &str) {
        if let Ok(mut map) = self.cooldown.lock() {
            map.remove(authority);
        }
    }

    fn active_count(&self, authority: &str) -> usize {
        self.active
            .lock()
            .ok()
            .and_then(|map| map.get(authority).map(|c| c.load(Ordering::Relaxed)))
            .unwrap_or(0)
    }

    fn min_active_index(&self, targets: &[gravoxy_core::load_balance::UpstreamTarget]) -> usize {
        targets
            .iter()
            .enumerate()
            .min_by_key(|(_, t)| self.active_count(&t.upstream.authority()))
            .map_or(0, |(idx, _)| idx)
    }

    fn is_cooled_down(&self, authority: &str, now: Instant) -> bool {
        self.cooldown
            .lock()
            .ok()
            .and_then(|map| map.get(authority).copied())
            .is_some_and(|until| until > now)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use gravoxy_core::load_balance::UpstreamTarget;

    #[test]
    fn round_robin_and_cooldown_should_rotate_and_deprioritize_failed() {
        let rt = LbRuntime::default();
        let cfg = LoadBalanceConfig {
            strategy: LbStrategy::RoundRobin,
            targets: vec![
                UpstreamTarget {
                    upstream: Upstream::parse("http://203.0.113.10:8080").unwrap(),
                    weight: 1,
                },
                UpstreamTarget {
                    upstream: Upstream::parse("http://203.0.113.11:8080").unwrap(),
                    weight: 1,
                },
            ],
            fail_cooldown_secs: 15,
        };
        let ip: IpAddr = "192.0.2.1".parse().unwrap();
        let first = rt.ordered_targets(&cfg, ip);
        let second = rt.ordered_targets(&cfg, ip);
        assert_ne!(first[0], second[0]);

        rt.mark_failed(&first[0].authority(), 30);
        let after = rt.ordered_targets(&cfg, ip);
        assert_eq!(after[0], second[0]);
    }
}
