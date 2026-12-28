//! Bounded TTL DNS cache with SSRF policy validation and IP pinning.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use arc_swap::ArcSwap;
use gravoxy_core::UpstreamPolicy;

const MAX_CACHE_ENTRIES: usize = 4_096;

#[derive(Clone)]
struct CacheEntry {
    addrs: Arc<[SocketAddr]>,
    expires_at: Instant,
    policy_gen: u64,
}

type CacheMap = HashMap<String, Vec<(u16, CacheEntry)>>;

/// Thread-safe, wait-free-read DNS cache that only stores addresses vetted by [`UpstreamPolicy`].
///
/// Entries are automatically invalidated when `policy_gen` changes (e.g. an operator
/// updates `GRAVOXY_UPSTREAM_NETWORKS` or `GRAVOXY_UPSTREAM_PORTS`).
pub struct DnsCache {
    ttl: Duration,
    entries: ArcSwap<CacheMap>,
    write_lock: Mutex<()>,
}

impl Default for DnsCache {
    fn default() -> Self {
        Self::new(Duration::from_secs(30))
    }
}

impl DnsCache {
    /// Create a new bounded DNS cache with the given TTL.
    pub fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            entries: ArcSwap::from_pointee(HashMap::new()),
            write_lock: Mutex::new(()),
        }
    }

    /// Look up a cached validated address without cloning an `Arc` or taking a lock.
    ///
    /// Returns `None` for IP literals (must always be checked directly against `UpstreamPolicy`),
    /// cache misses, expired entries, or stale `policy_gen`.
    pub fn get_first_cached(&self, host: &str, port: u16, policy_gen: u64) -> Option<SocketAddr> {
        if self.ttl.is_zero() || is_ip_literal(host) {
            return None;
        }
        let now = Instant::now();
        let guard = self.entries.load();
        let ports = if host.bytes().any(|b| b.is_ascii_uppercase()) {
            guard.get(&host.to_ascii_lowercase())?
        } else {
            guard.get(host)?
        };
        let (_, entry) = ports.iter().find(|(p, _)| *p == port)?;
        if entry.policy_gen == policy_gen && entry.expires_at > now {
            entry.addrs.first().copied()
        } else {
            None
        }
    }

    /// Resolve `(host, port)`, validating every address against `policy`.
    ///
    /// IP literals bypass the cache and are always checked directly against `policy`.
    pub async fn resolve_and_check(
        &self,
        policy: &UpstreamPolicy,
        policy_gen: u64,
        host: &str,
        port: u16,
    ) -> Result<Arc<[SocketAddr]>> {
        let bare = strip_brackets(host);
        if let Ok(ip) = bare.parse::<IpAddr>() {
            policy
                .check_address_on_port(ip, Some(port))
                .map_err(|e| anyhow::anyhow!(e))?;
            return Ok(Arc::from([SocketAddr::new(ip, port)]));
        }

        if !self.ttl.is_zero() {
            if let Some(cached) = self.get(host, port, policy_gen) {
                return Ok(cached);
            }
        }

        let addrs: Arc<[SocketAddr]> = Arc::from(resolve_and_check(policy, host, port).await?);
        if !self.ttl.is_zero() {
            self.insert(host, port, policy_gen, Arc::clone(&addrs));
        }
        Ok(addrs)
    }

    fn get(&self, host: &str, port: u16, policy_gen: u64) -> Option<Arc<[SocketAddr]>> {
        let now = Instant::now();
        let guard = self.entries.load();
        let ports = if host.bytes().any(|b| b.is_ascii_uppercase()) {
            guard.get(&host.to_ascii_lowercase())?
        } else {
            guard.get(host)?
        };
        let (_, entry) = ports.iter().find(|(p, _)| *p == port)?;
        if entry.policy_gen == policy_gen && entry.expires_at > now {
            Some(Arc::clone(&entry.addrs))
        } else {
            None
        }
    }

    fn insert(&self, host: &str, port: u16, policy_gen: u64, addrs: Arc<[SocketAddr]>) {
        let now = Instant::now();
        let Ok(_writer) = self.write_lock.lock() else {
            return;
        };
        let mut next = (**self.entries.load()).clone();
        if next.len() >= MAX_CACHE_ENTRIES {
            next.retain(|_, list| {
                list.retain(|(_, e)| e.expires_at > now && e.policy_gen == policy_gen);
                !list.is_empty()
            });
            if next.len() >= MAX_CACHE_ENTRIES {
                let drop_n = next.len() / 4;
                let keys: Vec<_> = next.keys().take(drop_n).cloned().collect();
                for k in keys {
                    next.remove(&k);
                }
            }
        }
        let list = next.entry(host.to_ascii_lowercase()).or_default();
        let entry = CacheEntry {
            addrs,
            expires_at: now + self.ttl,
            policy_gen,
        };
        if let Some((_, existing)) = list.iter_mut().find(|(p, _)| *p == port) {
            *existing = entry;
        } else {
            list.push((port, entry));
        }
        self.entries.store(Arc::new(next));
    }

    /// Clear expired or stale entries during periodic maintenance.
    pub fn prune(&self, current_policy_gen: u64) {
        let now = Instant::now();
        let Ok(_writer) = self.write_lock.lock() else {
            return;
        };
        let mut next = (**self.entries.load()).clone();
        let before = next.len();
        next.retain(|_, list| {
            list.retain(|(_, e)| e.expires_at > now && e.policy_gen == current_policy_gen);
            !list.is_empty()
        });
        if next.len() != before {
            self.entries.store(Arc::new(next));
        }
    }
}

fn strip_brackets(host: &str) -> &str {
    host.trim_start_matches('[').trim_end_matches(']')
}

fn is_ip_literal(host: &str) -> bool {
    strip_brackets(host).parse::<IpAddr>().is_ok()
}

/// Resolve the upstream without caching and require every address to pass `policy`.
///
/// Returns the validated `SocketAddr` list so callers connect directly by IP (H1).
pub async fn resolve_and_check(
    policy: &UpstreamPolicy,
    host: &str,
    port: u16,
) -> Result<Vec<SocketAddr>> {
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = bare.parse::<IpAddr>() {
        policy
            .check_address_on_port(ip, Some(port))
            .map_err(|e| anyhow::anyhow!(e))?;
        return Ok(vec![SocketAddr::new(ip, port)]);
    }
    let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host, port))
        .await
        .with_context(|| format!("resolve {host}"))?
        .collect();
    if addrs.is_empty() {
        anyhow::bail!("upstream has no address");
    }
    for addr in &addrs {
        policy
            .check_address_on_port(addr.ip(), Some(port))
            .map_err(|e| anyhow::anyhow!(e))?;
    }
    Ok(addrs)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn dns_cache_should_check_ip_literals_and_invalidate_on_policy_gen() {
        let policy = UpstreamPolicy::new(&["10.0.0.0/8".to_string()], &[80, 8080]).unwrap();
        let cache = DnsCache::new(Duration::from_secs(60));

        let ok = cache.resolve_and_check(&policy, 1, "10.0.0.5", 8080).await.unwrap();
        assert_eq!(ok.as_ref(), &["10.0.0.5:8080".parse().unwrap()]);
        assert!(cache.resolve_and_check(&policy, 1, "169.254.169.254", 80).await.is_err());

        cache.insert("svc.internal", 8080, 1, Arc::clone(&ok));
        assert_eq!(cache.get("svc.internal", 8080, 1).as_deref(), Some(ok.as_ref()));
        assert_eq!(cache.get_first_cached("SVC.Internal", 8080, 1), Some(ok[0]));
        assert_eq!(cache.get_first_cached("10.0.0.5", 8080, 1), None);
        assert_eq!(cache.get("svc.internal", 8080, 2), None);
        cache.prune(2);
        assert_eq!(cache.get_first_cached("svc.internal", 8080, 1), None);
    }
}
