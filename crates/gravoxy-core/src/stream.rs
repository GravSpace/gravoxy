//! TCP/UDP stream forwarding definitions and operator port allowlist.

use std::collections::HashSet;
use std::net::IpAddr;

use serde::{Deserialize, Serialize};

use crate::error::{invalid, Code, Error, Result};
use crate::ids::StreamId;
use crate::policy::UpstreamPolicy;

/// Inclusive port range allowed for stream listeners by operator config.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortRange {
    /// First allowed port.
    pub start: u16,
    /// Last allowed port.
    pub end: u16,
}

impl PortRange {
    /// Whether `port` falls inside `[start, end]`.
    pub const fn contains(self, port: u16) -> bool {
        port >= self.start && port <= self.end
    }
}

/// Operator-owned allowlist for public stream listen ports (`GRAVOXY_STREAM_PORTS`).
#[derive(Debug, Clone, Default)]
pub struct StreamPortPolicy {
    ranges: Vec<PortRange>,
    denied_ports: Vec<u16>,
}

impl StreamPortPolicy {
    /// Parse comma-separated ports or `start-end` ranges (e.g. `3000-3010,5432`).
    ///
    /// # Errors
    /// Returns 422 when any entry is invalid or specifies port 0.
    pub fn parse_entries(entries: &[String]) -> Result<Self> {
        let mut ranges = Vec::with_capacity(entries.len());
        for raw in entries {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some((a, b)) = trimmed.split_once('-') {
                let start: u16 = a
                    .trim()
                    .parse()
                    .map_err(|_| invalid(format!("invalid stream port range '{trimmed}'")))?;
                let end: u16 = b
                    .trim()
                    .parse()
                    .map_err(|_| invalid(format!("invalid stream port range '{trimmed}'")))?;
                if start == 0 || start > end {
                    return Err(invalid(format!("invalid stream port range '{trimmed}'")));
                }
                ranges.push(PortRange { start, end });
            } else {
                let port: u16 = trimmed
                    .parse()
                    .map_err(|_| invalid(format!("invalid stream port '{trimmed}'")))?;
                if port == 0 {
                    return Err(invalid("stream port 0 cannot be allowed"));
                }
                ranges.push(PortRange { start: port, end: port });
            }
        }
        Ok(Self {
            ranges,
            denied_ports: Vec::new(),
        })
    }

    /// Prevent stream routes from binding Gravoxy's own admin or HTTP proxy ports.
    pub fn deny_ports(mut self, ports: &[u16]) -> Self {
        self.denied_ports = ports.to_vec();
        self
    }

    /// Human-readable ranges for read-only Settings display.
    pub fn allowed_ranges(&self) -> Vec<String> {
        self.ranges
            .iter()
            .map(|r| {
                if r.start == r.end {
                    r.start.to_string()
                } else {
                    format!("{}-{}", r.start, r.end)
                }
            })
            .collect()
    }

    /// Check whether `port` may be bound by a stream route.
    ///
    /// # Errors
    /// Returns 422 when the port collides with a Gravoxy listener or is outside `GRAVOXY_STREAM_PORTS`.
    pub fn check_listen_port(&self, port: u16) -> Result<()> {
        if port == 0 {
            return Err(invalid("stream listen port must be between 1 and 65535"));
        }
        if self.denied_ports.contains(&port) {
            return Err(invalid(format!(
                "stream listen port {port} collides with a Gravoxy listener"
            )));
        }
        if !self.ranges.iter().any(|r| r.contains(port)) {
            return Err(invalid(format!(
                "stream listen port {port} is not in operator GRAVOXY_STREAM_PORTS"
            )));
        }
        Ok(())
    }
}

/// One TCP/UDP stream forwarding rule inside a revision and snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamRoute {
    /// Stable stream identifier.
    pub id: StreamId,
    /// Public TCP/UDP port Gravoxy listens on.
    pub listen_port: u16,
    /// Target host or IP literal.
    pub upstream_host: String,
    /// Target port on the upstream.
    pub upstream_port: u16,
    /// Enable TCP forwarding.
    #[serde(default = "default_true")]
    pub tcp: bool,
    /// Enable UDP forwarding.
    #[serde(default)]
    pub udp: bool,
    /// Disabled streams stay in revisions without binding sockets.
    #[serde(default = "default_true")]
    pub enabled: bool,
}

const fn default_true() -> bool {
    true
}

/// Validate every stream route against port collisions, `StreamPortPolicy`, and `UpstreamPolicy`.
///
/// # Errors
/// Returns 409 on duplicate listen ports and 422 on invalid protocols, ports, or upstream targets.
pub fn validate_streams(
    streams: &[StreamRoute],
    stream_policy: &StreamPortPolicy,
    upstream_policy: &UpstreamPolicy,
    resolved: &dyn Fn(&str) -> Vec<IpAddr>,
) -> Result<()> {
    let mut seen_ports = HashSet::new();
    for stream in streams {
        if !seen_ports.insert(stream.listen_port) {
            return Err(Error::new(
                Code::Conflict,
                format!("stream listen port {} appears more than once", stream.listen_port),
            ));
        }
        if !stream.tcp && !stream.udp {
            return Err(invalid("stream must enable at least TCP or UDP"));
        }
        if stream.upstream_host.trim().is_empty() {
            return Err(invalid("stream upstream host is required"));
        }
        if !upstream_policy.allowed_ports().contains(&stream.upstream_port) {
            return Err(invalid(format!(
                "stream upstream port {} is not in the operator allowlist (set GRAVOXY_UPSTREAM_PORTS; allowed: {})",
                stream.upstream_port,
                upstream_policy.format_allowed_ports()
            )));
        }
        stream_policy.check_listen_port(stream.listen_port)?;

        let bare = stream
            .upstream_host
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']');
        let addrs: Vec<IpAddr> = match bare.parse::<IpAddr>() {
            Ok(ip) => vec![ip],
            Err(_) => resolved(bare),
        };
        if addrs.is_empty() {
            return Err(invalid("stream upstream host has no usable address"));
        }
        for ip in addrs {
            upstream_policy.check_address_on_port(ip, Some(stream.upstream_port))?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn stream_port_policy_should_parse_and_check_ranges() {
        let pol = StreamPortPolicy::parse_entries(&["3000-3005".into(), "5432".into()])
            .unwrap()
            .deny_ports(&[3002]);
        assert!(pol.check_listen_port(3000).is_ok());
        assert!(pol.check_listen_port(5432).is_ok());
        assert!(pol.check_listen_port(3002).is_err());
        assert!(pol.check_listen_port(9000).is_err());
    }
}
