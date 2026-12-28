//! Live hot-reloadable operator network policy backed by ENV defaults and optional DB override.
//!
//! Guardrails enforced on every load and update:
//! - Non-empty `upstream_networks` and `upstream_ports`
//! - No wildcard `/0` CIDR in `upstream_networks` or `trusted_proxies`
//! - No port `0`
//! - Gravoxy's own `proxy_addr` and `proxy_tls_addr` stay denied unconditionally; `admin_addr` stays denied unless `allow_admin_self_proxy` is enabled explicitly
//! - Reserved/metadata IPs remain blocked unconditionally by `UpstreamPolicy`

use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use arc_swap::ArcSwap;

use gravoxy_core::error::{invalid, Error};
use gravoxy_core::policy::Network;
use gravoxy_core::{StreamPortPolicy, UpstreamPolicy};
use serde::{Deserialize, Serialize};

use crate::config::Config;

const MAX_NETWORK_ENTRIES: usize = 64;
const MAX_PORT_ENTRIES: usize = 128;
const MAX_STREAM_ENTRIES: usize = 64;
const MAX_ORIGIN_ENTRIES: usize = 32;

/// Editable network policy fields persisted as an optional override in `settings`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PolicyOverride {
    pub trusted_proxies: Vec<String>,
    pub upstream_networks: Vec<String>,
    pub upstream_ports: Vec<u16>,
    pub stream_ports: Vec<String>,
    pub allowed_origins: Vec<String>,
    pub allow_admin_self_proxy: bool,
}

/// Immutable atomic snapshot of the active runtime network policies.
#[derive(Clone)]
pub struct PolicySnapshot {
    pub upstream_policy: Arc<UpstreamPolicy>,
    pub stream_ports: Arc<StreamPortPolicy>,
    pub trusted_proxies: Arc<Vec<Network>>,
    pub allowed_origins: Arc<Vec<String>>,
    pub explicit_allowed_origins: bool,
    pub allow_admin_self_proxy: bool,
}

/// Effective policy view exposed to the Settings API.
#[derive(Debug, Clone, Serialize)]
pub struct PolicySummary {
    pub upstream_networks: Vec<String>,
    pub upstream_ports: Vec<u16>,
    pub stream_ports: Vec<String>,
    pub trusted_proxies: Vec<String>,
    pub allowed_origins: Vec<String>,
    pub explicit_allowed_origins: bool,
    pub allow_admin_self_proxy: bool,
    pub policy_overridden: bool,
    pub policy_env_defaults: PolicyOverride,
}

struct InnerState {
    snapshot: PolicySnapshot,
    overridden: bool,
}

/// Thread-safe holder for hot-reloadable network policies.
pub struct RuntimePolicy {
    admin_addr: SocketAddr,
    proxy_addr: SocketAddr,
    proxy_tls_addr: Option<SocketAddr>,
    env_allowed_origins: Arc<Vec<String>>,
    env_explicit_origins: bool,
    env_defaults: PolicyOverride,
    env_snapshot: PolicySnapshot,
    generation: AtomicU64,
    inner: ArcSwap<InnerState>,
}

impl RuntimePolicy {
    /// Construct from startup [`Config`] and an optional persisted DB override.
    ///
    /// If the stored DB override fails validation (e.g. listener ports changed on restart),
    /// logs a warning and falls back to the environment defaults instead of blocking startup.
    pub fn new(config: &Config, db_override: Option<PolicyOverride>) -> Self {
        let env_allowed_origins = Arc::new(config.allowed_origins.clone());
        let env_explicit_origins = config.explicit_allowed_origins;
        let env_defaults = PolicyOverride {
            trusted_proxies: config.trusted_proxies.iter().map(Network::as_cidr).collect(),
            upstream_networks: config.upstream_policy.allowed_networks(),
            upstream_ports: config.upstream_policy.allowed_ports().to_vec(),
            stream_ports: config.stream_ports.allowed_ranges(),
            allowed_origins: config.allowed_origins.clone(),
            allow_admin_self_proxy: false,
        };
        let env_snapshot = PolicySnapshot {
            upstream_policy: Arc::new(config.upstream_policy.clone()),
            stream_ports: Arc::new(config.stream_ports.clone()),
            trusted_proxies: Arc::new(config.trusted_proxies.clone()),
            allowed_origins: Arc::clone(&env_allowed_origins),
            explicit_allowed_origins: env_explicit_origins,
            allow_admin_self_proxy: false,
        };

        let (snapshot, overridden) = match db_override {
            Some(saved) => match build_snapshot(
                &saved,
                config.admin_addr,
                config.proxy_addr,
                config.proxy_tls_addr,
                &env_allowed_origins,
                env_explicit_origins,
            ) {
                Ok(snap) => (snap, true),
                Err(err) => {
                    tracing::warn!(
                        error = %err.message,
                        "stored network policy override rejected; falling back to environment defaults"
                    );
                    (env_snapshot.clone(), false)
                }
            },
            None => (env_snapshot.clone(), false),
        };

        Self {
            admin_addr: config.admin_addr,
            proxy_addr: config.proxy_addr,
            proxy_tls_addr: config.proxy_tls_addr,
            env_allowed_origins,
            env_explicit_origins,
            env_defaults,
            env_snapshot,
            generation: AtomicU64::new(0),
            inner: ArcSwap::from_pointee(InnerState {
                snapshot,
                overridden,
            }),
        }
    }

    /// Validate a proposed policy override against all guardrails without applying it.
    pub fn validate(&self, input: &PolicyOverride) -> Result<PolicyOverride, Error> {
        let normalized = normalize_override(input);
        let _ = build_snapshot(
            &normalized,
            self.admin_addr,
            self.proxy_addr,
            self.proxy_tls_addr,
            &self.env_allowed_origins,
            self.env_explicit_origins,
        )?;
        Ok(normalized)
    }

    /// Validate and atomically activate a new policy override in memory.
    pub fn apply(&self, input: &PolicyOverride) -> Result<PolicyOverride, Error> {
        let normalized = normalize_override(input);
        let snapshot = build_snapshot(
            &normalized,
            self.admin_addr,
            self.proxy_addr,
            self.proxy_tls_addr,
            &self.env_allowed_origins,
            self.env_explicit_origins,
        )?;
        self.inner.store(Arc::new(InnerState {
            snapshot,
            overridden: true,
        }));
        self.generation.fetch_add(1, Ordering::Release);
        Ok(normalized)
    }

    /// Restore the startup environment defaults atomically in memory.
    pub fn reset_to_env(&self) {
        self.inner.store(Arc::new(InnerState {
            snapshot: self.env_snapshot.clone(),
            overridden: false,
        }));
        self.generation.fetch_add(1, Ordering::Release);
    }

    /// Monotonic counter incremented whenever the active policy changes (invalidates DNS cache).
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    /// Clone the current active snapshot.
    pub fn snapshot(&self) -> PolicySnapshot {
        self.inner.load().snapshot.clone()
    }

    /// Current active upstream destination policy.
    pub fn upstream_policy(&self) -> Arc<UpstreamPolicy> {
        Arc::clone(&self.inner.load().snapshot.upstream_policy)
    }

    /// Current active trusted reverse proxy CIDRs.
    pub fn trusted_proxies(&self) -> Arc<Vec<Network>> {
        Arc::clone(&self.inner.load().snapshot.trusted_proxies)
    }

    /// Borrow the active trusted reverse proxy CIDRs without cloning an `Arc`.
    pub fn with_trusted_proxies<R>(&self, f: impl FnOnce(&[Network]) -> R) -> R {
        let guard = self.inner.load();
        f(&guard.snapshot.trusted_proxies)
    }

    /// Current active browser `Origin` allowlist and whether it is explicit.
    pub fn origin_policy(&self) -> (Arc<Vec<String>>, bool) {
        let guard = self.inner.load();
        (
            Arc::clone(&guard.snapshot.allowed_origins),
            guard.snapshot.explicit_allowed_origins,
        )
    }

    /// Effective policy and ENV baseline for the Settings API response.
    pub fn summary(&self) -> PolicySummary {
        let guard = self.inner.load();
        let snapshot = &guard.snapshot;
        let overridden = guard.overridden;
        PolicySummary {
            upstream_networks: snapshot.upstream_policy.allowed_networks(),
            upstream_ports: snapshot.upstream_policy.allowed_ports().to_vec(),
            stream_ports: snapshot.stream_ports.allowed_ranges(),
            trusted_proxies: snapshot
                .trusted_proxies
                .iter()
                .map(Network::as_cidr)
                .collect(),
            allowed_origins: (*snapshot.allowed_origins).clone(),
            explicit_allowed_origins: snapshot.explicit_allowed_origins,
            allow_admin_self_proxy: snapshot.allow_admin_self_proxy,
            policy_overridden: overridden,
            policy_env_defaults: self.env_defaults.clone(),
        }
    }
}

fn normalize_override(input: &PolicyOverride) -> PolicyOverride {
    let trusted_proxies = clean_strings(&input.trusted_proxies);
    let upstream_networks = clean_strings(&input.upstream_networks);
    let stream_ports = clean_strings(&input.stream_ports);
    let allowed_origins = clean_origins(&input.allowed_origins);
    let mut upstream_ports = input.upstream_ports.clone();
    upstream_ports.sort_unstable();
    upstream_ports.dedup();
    PolicyOverride {
        trusted_proxies,
        upstream_networks,
        upstream_ports,
        stream_ports,
        allowed_origins,
        allow_admin_self_proxy: input.allow_admin_self_proxy,
    }
}

fn clean_origins(values: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(values.len());
    for raw in values {
        let trimmed = raw.trim().trim_end_matches('/').to_ascii_lowercase();
        if !trimmed.is_empty() && !out.iter().any(|existing: &String| existing == &trimmed) {
            out.push(trimmed);
        }
    }
    out
}

fn validate_origins(entries: &[String]) -> Result<(), Error> {
    if entries.len() > MAX_ORIGIN_ENTRIES {
        return Err(invalid(format!(
            "allowed_origins supports at most {MAX_ORIGIN_ENTRIES} entries"
        )));
    }
    for origin in entries {
        let Some((scheme, authority)) = origin.split_once("://") else {
            return Err(invalid(format!(
                "allowed_origins entry '{origin}' must start with http:// or https://"
            )));
        };
        if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
            return Err(invalid(format!(
                "allowed_origins entry '{origin}' must use http or https"
            )));
        }
        if authority.is_empty()
            || authority.contains(['*', '/', '?', '#', '@'])
            || authority.chars().any(char::is_whitespace)
        {
            return Err(invalid(format!(
                "allowed_origins entry '{origin}' must be an exact origin without wildcards or paths"
            )));
        }
    }
    Ok(())
}

fn clean_strings(values: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(values.len());
    for raw in values {
        let trimmed = raw.trim();
        if !trimmed.is_empty() && !out.iter().any(|existing: &String| existing == trimmed) {
            out.push(trimmed.to_string());
        }
    }
    out
}

fn validate_networks(entries: &[String], field: &str) -> Result<Vec<Network>, Error> {
    if entries.len() > MAX_NETWORK_ENTRIES {
        return Err(invalid(format!(
            "{field} supports at most {MAX_NETWORK_ENTRIES} entries"
        )));
    }
    let mut parsed = Vec::with_capacity(entries.len());
    for raw in entries {
        let net = Network::parse(raw)?;
        if net.prefix() == 0 {
            return Err(invalid(format!(
                "{field} cannot include wildcard /0 network '{raw}'"
            )));
        }
        parsed.push(net);
    }
    Ok(parsed)
}

fn build_snapshot(
    input: &PolicyOverride,
    admin_addr: SocketAddr,
    proxy_addr: SocketAddr,
    proxy_tls_addr: Option<SocketAddr>,
    env_origins: &Arc<Vec<String>>,
    env_explicit_origins: bool,
) -> Result<PolicySnapshot, Error> {
    let trusted_proxies = validate_networks(&input.trusted_proxies, "trusted_proxies")?;
    let _ = validate_networks(&input.upstream_networks, "upstream_networks")?;
    validate_origins(&input.allowed_origins)?;

    if input.upstream_ports.len() > MAX_PORT_ENTRIES {
        return Err(invalid(format!(
            "upstream_ports supports at most {MAX_PORT_ENTRIES} entries"
        )));
    }
    let mut denied_listeners = if input.allow_admin_self_proxy {
        vec![proxy_addr]
    } else {
        vec![admin_addr, proxy_addr]
    };
    let mut denied_ports = vec![admin_addr.port(), proxy_addr.port()];
    if let Some(tls_addr) = proxy_tls_addr {
        denied_listeners.push(tls_addr);
        denied_ports.push(tls_addr.port());
    }
    let upstream_policy = UpstreamPolicy::new(&input.upstream_networks, &input.upstream_ports)?
        .deny_listeners(&denied_listeners);

    if input.stream_ports.len() > MAX_STREAM_ENTRIES {
        return Err(invalid(format!(
            "stream_ports supports at most {MAX_STREAM_ENTRIES} entries"
        )));
    }
    let stream_ports = StreamPortPolicy::parse_entries(&input.stream_ports)?
        .deny_ports(&denied_ports);

    let (allowed_origins, explicit_allowed_origins) = if input.allowed_origins.is_empty() {
        (Arc::clone(env_origins), env_explicit_origins)
    } else {
        (Arc::new(input.allowed_origins.clone()), true)
    };

    Ok(PolicySnapshot {
        upstream_policy: Arc::new(upstream_policy),
        stream_ports: Arc::new(stream_ports),
        trusted_proxies: Arc::new(trusted_proxies),
        allowed_origins,
        explicit_allowed_origins,
        allow_admin_self_proxy: input.allow_admin_self_proxy,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "runtime_policy_tests.rs"]
mod tests;
