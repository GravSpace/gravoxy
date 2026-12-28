//! Bounded TTL DNS cache with SSRF policy validation and IP pinning.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use gravoxy_core::UpstreamPolicy;

const MAX_CACHE_ENTRIES: usize = 4_096;

#[derive(Clone)]
struct CacheEntry {
    addrs: Arc<[SocketAddr]>,
    expires_at: Instant,
    policy_gen: u64,
}

/// Thread-safe DNS cache that only stores addresses vetted by [`UpstreamPolicy`].
///
/// Entries are automatically invalidated when `policy_gen` changes (e.g. an operator
/// updates `GRAVOXY_UPSTREAM_NETWORKS` or `GRAVOXY_UPSTREAM_PORTS`).
pub struct DnsCache {
    ttl: Duration,
    entries: RwLock<HashMap<String, Vec<(u16, CacheEntry)>>>,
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
            entries: RwLock::new(HashMap::new()),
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
        let bare = host.trim_start_matches('[').trim_end_matches(']');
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
        let guard = self.entries.read().ok()?;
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
        let Ok(mut guard) = self.entries.write() else {
            return;
        };
        if guard.len() >= MAX_CACHE_ENTRIES {
            guard.retain(|_, list| {
                list.retain(|(_, e)| e.expires_at > now && e.policy_gen == policy_gen);
                !list.is_empty()
            });
            if guard.len() >= MAX_CACHE_ENTRIES {
                let drop_n = guard.len() / 4;
                let keys: Vec<_> = guard.keys().take(drop_n).cloned().collect();
                for k in keys {
                    guard.remove(&k);
                }
            }
        }
        let list = guard.entry(host.to_ascii_lowercase()).or_default();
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
    }

    /// Clear expired or stale entries during periodic maintenance.
    pub fn prune(&self, current_policy_gen: u64) {
        let now = Instant::now();
        if let Ok(mut guard) = self.entries.write() {
            guard.retain(|_, list| {
                list.retain(|(_, e)| e.expires_at > now && e.policy_gen == current_policy_gen);
                !list.is_empty()
            });
        }
    }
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
        assert_eq!(cache.get("svc.internal", 8080, 2), None);
    }
}
