//! Multi-upstream load balancing configuration inside Proxy Hosts.

use std::net::IpAddr;

use serde::{Deserialize, Serialize};

use crate::error::{invalid, Result};
use crate::policy::UpstreamPolicy;
use crate::upstream::Upstream;

/// Selection strategy across healthy pool targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LbStrategy {
    /// Distribute requests sequentially across weighted targets.
    #[default]
    RoundRobin,
    /// Pin a client peer IP consistently to one target.
    IpHash,
    /// Prefer the target with the fewest active in-flight requests.
    LeastConn,
}

/// One upstream member inside a load-balanced proxy host pool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpstreamTarget {
    /// Validated target URL (`http://` or `https://`).
    pub upstream: Upstream,
    /// Relative weight (`1..=100`).
    #[serde(default = "default_weight")]
    pub weight: u16,
}

const fn default_weight() -> u16 {
    1
}

/// Pool settings for a load-balanced proxy host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoadBalanceConfig {
    /// Target selection algorithm.
    #[serde(default)]
    pub strategy: LbStrategy,
    /// Upstream targets in the pool (must be non-empty).
    pub targets: Vec<UpstreamTarget>,
    /// Seconds to cool down a target after a connect failure (`0` disables cooldown).
    #[serde(default = "default_cooldown")]
    pub fail_cooldown_secs: u64,
}

const fn default_cooldown() -> u64 {
    15
}

impl LoadBalanceConfig {
    /// Validate every target against weight bounds and the operator upstream policy.
    ///
    /// # Errors
    /// Returns 422 when the pool is empty, a weight is out of range, or any target fails policy.
    pub fn validate(&self, policy: &UpstreamPolicy, resolved: &dyn Fn(&str) -> Vec<IpAddr>) -> Result<()> {
        if self.targets.is_empty() {
            return Err(invalid("load balance pool requires at least one upstream target"));
        }
        for target in &self.targets {
            if target.weight == 0 || target.weight > 100 {
                return Err(invalid("load balance target weight must be between 1 and 100"));
            }
            let addrs = match target.upstream.literal_ip() {
                Some(_) => Vec::new(),
                None => resolved(&target.upstream.host),
            };
            policy.check(&target.upstream, &addrs)?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn validate_should_reject_empty_targets_and_bad_weight() {
        let pol = UpstreamPolicy::new(&["203.0.113.0/24".to_string()], &[8080]).unwrap();
        let empty = LoadBalanceConfig {
            strategy: LbStrategy::RoundRobin,
            targets: Vec::new(),
            fail_cooldown_secs: 15,
        };
        assert!(empty.validate(&pol, &|_| Vec::new()).is_err());

        let zero_weight = LoadBalanceConfig {
            strategy: LbStrategy::LeastConn,
            targets: vec![UpstreamTarget {
                upstream: Upstream::parse("http://203.0.113.10:8080").unwrap(),
                weight: 0,
            }],
            fail_cooldown_secs: 15,
        };
        assert!(zero_weight.validate(&pol, &|_| Vec::new()).is_err());
    }
}
