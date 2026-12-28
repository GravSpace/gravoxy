//! Upstream destination network and port policy (SEC-03).
//!
//! The allowlist lives in operator configuration and is never editable from the
//! host form: a compromised admin session can point a host at a bad target only
//! inside the ranges the operator already approved.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use crate::error::{invalid, Result};
use crate::upstream::Upstream;

/// One `network/prefix` entry in the operator allowlist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Network {
    base: IpAddr,
    prefix: u8,
}

impl Network {
    /// Parse `10.0.0.0/8`, `fd00::/8` or a bare address (treated as /32 or /128).
    ///
    /// # Errors
    /// Returns 422 when the address or prefix length is invalid.
    pub fn parse(raw: &str) -> Result<Self> {
        let (addr_raw, prefix_raw) = match raw.split_once('/') {
            Some((addr, prefix)) => (addr, Some(prefix)),
            None => (raw, None),
        };
        let base: IpAddr = addr_raw
            .trim()
            .parse()
            .map_err(|_| invalid(format!("invalid network address in policy: {addr_raw}")))?;
        let max = if base.is_ipv4() { 32 } else { 128 };
        let prefix = match prefix_raw {
            Some(value) => value
                .trim()
                .parse::<u8>()
                .map_err(|_| invalid("invalid prefix length in policy"))?,
            None => max,
        };
        if prefix > max {
            return Err(invalid("prefix length exceeds address size in policy"));
        }
        Ok(Self { base, prefix })
    }

    /// Whether `addr` falls inside this network. Families must match.
    pub fn contains(&self, addr: IpAddr) -> bool {
        match (self.base, addr) {
            (IpAddr::V4(base), IpAddr::V4(candidate)) => {
                Self::prefix_match(&base.octets(), &candidate.octets(), self.prefix)
            }
            (IpAddr::V6(base), IpAddr::V6(candidate)) => {
                Self::prefix_match(&base.octets(), &candidate.octets(), self.prefix)
            }
            _ => false,
        }
    }

    /// Canonical CIDR display string.
    pub fn as_cidr(&self) -> String {
        format!("{}/{}", self.base, self.prefix)
    }

    /// Prefix length in bits.
    pub const fn prefix(&self) -> u8 {
        self.prefix
    }

    fn prefix_match(base: &[u8], candidate: &[u8], prefix: u8) -> bool {
        let full = usize::from(prefix / 8);
        let bits = prefix % 8;
        if base[..full] != candidate[..full] {
            return false;
        }
        if bits == 0 {
            return true;
        }
        let mask = 0xffu8 << (8 - bits);
        base[full] & mask == candidate[full] & mask
    }
}

/// Operator-owned destination policy.
#[derive(Debug, Clone)]
pub struct UpstreamPolicy {
    networks: Vec<Network>,
    ports: Vec<u16>,
    /// Addresses the proxy must never forward to: its own listeners (SEC-03).
    denied: Vec<std::net::SocketAddr>,
}

impl UpstreamPolicy {
    /// Build a policy from operator configuration.
    ///
    /// # Errors
    /// Returns 422 when a network or port entry cannot be parsed, or when either list is empty.
    pub fn new(networks: &[String], ports: &[u16]) -> Result<Self> {
        if networks.is_empty() {
            return Err(invalid("upstream policy needs at least one allowed network"));
        }
        if ports.is_empty() {
            return Err(invalid("upstream policy needs at least one allowed port"));
        }
        let parsed = networks
            .iter()
            .map(|raw| Network::parse(raw))
            .collect::<Result<Vec<_>>>()?;
        if ports.contains(&0) {
            return Err(invalid("port 0 cannot be allowed in upstream policy"));
        }
        Ok(Self {
            networks: parsed,
            ports: ports.to_vec(),
            denied: Vec::new(),
        })
    }

    /// Deny forwarding to Gravoxy's own listeners (SEC-01, SEC-03).
    pub fn deny_listeners(mut self, listeners: &[std::net::SocketAddr]) -> Self {
        self.denied = listeners.to_vec();
        self
    }

    /// Read-only list of allowed network CIDRs for status/settings display.
    pub fn allowed_networks(&self) -> Vec<String> {
        self.networks.iter().map(Network::as_cidr).collect()
    }

    /// Read-only slice of allowed upstream ports.
    pub fn allowed_ports(&self) -> &[u16] {
        &self.ports
    }

    /// Comma-separated summary of allowed ports for error messages.
    pub fn format_allowed_ports(&self) -> String {
        const MAX_SHOWN: usize = 16;
        let shown: Vec<String> = self
            .ports
            .iter()
            .take(MAX_SHOWN)
            .map(u16::to_string)
            .collect();
        if self.ports.len() > MAX_SHOWN {
            format!(
                "{}, +{} more",
                shown.join(", "),
                self.ports.len() - MAX_SHOWN
            )
        } else {
            shown.join(", ")
        }
    }

    fn is_denied_listener(&self, addr: IpAddr, port: u16) -> bool {
        self.denied.iter().any(|listener| {
            listener.port() == port
                && (listener.ip() == addr
                    || (listener.ip().is_unspecified() && is_loopback_addr(addr)))
        })
    }

    /// Validate an upstream against the policy without resolving DNS.
    ///
    /// # Errors
    /// Returns 422 naming the reason, never echoing credentials (SEC-05).
    pub fn check(&self, upstream: &Upstream, resolved: &[IpAddr]) -> Result<()> {
        let candidates: Vec<IpAddr> = match upstream.literal_ip() {
            Some(ip) => vec![ip],
            None => resolved.to_vec(),
        };

        // Report self-listener targets before the port allowlist error so
        // operators do not needlessly add Gravoxy's own port to env config.
        if candidates
            .iter()
            .any(|ip| !is_reserved(*ip) && self.is_denied_listener(*ip, upstream.port))
        {
            return Err(invalid(
                "upstream points at Gravoxy's own listener and cannot be proxied",
            ));
        }

        if !self.ports.contains(&upstream.port) {
            return Err(invalid(format!(
                "upstream port {} is not in the operator allowlist (set GRAVOXY_UPSTREAM_PORTS; allowed: {})",
                upstream.port,
                self.format_allowed_ports()
            )));
        }

        if candidates.is_empty() {
            return Err(invalid("upstream host has no usable address"));
        }

        // Every resolved address must pass so DNS cannot mix a good and bad record.
        for ip in &candidates {
            self.check_address_on_port(*ip, Some(upstream.port))?;
        }
        Ok(())
    }

    /// Validate a single address at connect time.
    ///
    /// # Errors
    /// Returns 422 when the address is reserved or outside the allowlist.
    pub fn check_address(&self, addr: IpAddr) -> Result<()> {
        self.check_address_on_port(addr, None)
    }

    /// Validate an address with optional destination port for listener denial.
    ///
    /// # Errors
    /// Returns 422 when the address is reserved, outside the allowlist, or a Gravoxy listener.
    pub fn check_address_on_port(&self, addr: IpAddr, port: Option<u16>) -> Result<()> {
        if is_reserved(addr) {
            return Err(invalid(
                "upstream address is reserved (metadata, link-local, multicast or unspecified)",
            ));
        }
        if let Some(port) = port {
            if self.is_denied_listener(addr, port) {
                return Err(invalid(
                    "upstream points at Gravoxy's own listener and cannot be proxied",
                ));
            }
        }
        if !self.networks.iter().any(|net| net.contains(addr)) {
            return Err(invalid(
                "upstream address is outside the operator allowlist",
            ));
        }
        Ok(())
    }
}

fn is_loopback_addr(addr: IpAddr) -> bool {
    match addr {
        IpAddr::V4(v4) => v4.is_loopback(),
        IpAddr::V6(v6) => {
            v6.is_loopback() || v6.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback())
        }
    }
}

fn is_reserved(addr: IpAddr) -> bool {
    match addr {
        IpAddr::V4(v4) => is_reserved_v4(v4),
        IpAddr::V6(v6) => is_reserved_v6(v6),
    }
}

fn is_reserved_v4(addr: Ipv4Addr) -> bool {
    let octets = addr.octets();
    addr.is_link_local()
        || addr.is_unspecified()
        || addr.is_broadcast()
        || addr.is_multicast()
        || addr == Ipv4Addr::new(169, 254, 169, 254)
        || octets[0] == 0
        || (octets[0] == 100 && (64..=127).contains(&octets[1]))
        || (octets[0] == 192 && octets[1] == 0 && octets[2] == 0)
        || (octets[0] == 198 && (octets[1] == 18 || octets[1] == 19))
        || octets[0] >= 240
}

fn is_reserved_v6(addr: Ipv6Addr) -> bool {
    if let Some(mapped) = addr.to_ipv4_mapped() {
        return is_reserved_v4(mapped);
    }
    addr.is_unspecified()
        || addr.is_multicast()
        || (addr.segments()[0] & 0xfe00) == 0xfc00
        || (addr.segments()[0] & 0xffc0) == 0xfe80
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use std::str::FromStr;

    fn policy() -> UpstreamPolicy {
        UpstreamPolicy::new(&["203.0.113.0/24".to_string()], &[80, 443, 8080])
            .unwrap_or_else(|_| unreachable!())
    }

    #[test]
    fn network_parse_should_match_inside_prefix() {
        let net = Network::parse("10.0.0.0/8").unwrap_or_else(|_| unreachable!());
        assert!(net.contains(IpAddr::from([10, 1, 2, 3])));
        assert!(!net.contains(IpAddr::from([11, 1, 2, 3])));
    }

    #[test]
    fn network_parse_should_handle_partial_byte_prefix() {
        let net = Network::parse("192.168.1.0/25").unwrap_or_else(|_| unreachable!());
        assert!(net.contains(IpAddr::from([192, 168, 1, 127])));
        assert!(!net.contains(IpAddr::from([192, 168, 1, 128])));
    }

    #[test]
    fn network_parse_should_not_match_across_families() {
        let net = Network::parse("10.0.0.0/8").unwrap_or_else(|_| unreachable!());
        assert!(!net.contains(IpAddr::from_str("::1").unwrap_or_else(|_| unreachable!())));
    }

    #[test]
    fn network_parse_should_reject_bad_prefix() {
        assert!(Network::parse("10.0.0.0/33").is_err());
        assert!(Network::parse("nonsense/8").is_err());
    }

    #[test]
    fn check_should_accept_allowed_literal() {
        let up = Upstream::parse("http://203.0.113.10:8080").unwrap_or_else(|_| unreachable!());
        assert!(policy().check(&up, &[]).is_ok());
    }

    #[test]
    fn check_should_reject_port_and_address_outside_allowlist() {
        let bad_port = Upstream::parse("http://203.0.113.10:9000").unwrap_or_else(|_| unreachable!());
        assert!(policy().check(&bad_port, &[]).is_err());
        let bad_ip = Upstream::parse("http://198.51.100.10:8080").unwrap_or_else(|_| unreachable!());
        assert!(policy().check(&bad_ip, &[]).is_err());
    }

    #[test]
    fn check_should_reject_metadata_even_if_allowlisted() {
        let permissive = UpstreamPolicy::new(
            &["0.0.0.0/0".to_string(), "169.254.0.0/16".to_string()],
            &[80],
        )
        .unwrap_or_else(|_| unreachable!());
        let up = Upstream::parse("http://169.254.169.254:80").unwrap_or_else(|_| unreachable!());
        assert!(permissive.check(&up, &[]).is_err());
    }

    #[test]
    fn check_should_allow_loopback_but_reject_own_listener() {
        let pol = UpstreamPolicy::new(&["127.0.0.0/8".to_string()], &[8080, 8787])
            .unwrap_or_else(|_| unreachable!())
            .deny_listeners(&["127.0.0.1:8787".parse().unwrap_or_else(|_| unreachable!())]);
        let ok = Upstream::parse("http://127.0.0.1:8080").unwrap_or_else(|_| unreachable!());
        assert!(pol.check(&ok, &[]).is_ok());
        let own = Upstream::parse("http://127.0.0.1:8787").unwrap_or_else(|_| unreachable!());
        let err = pol.check(&own, &[IpAddr::from([127, 0, 0, 1])]).unwrap_err();
        assert!(err.message.contains("own listener"));

        let wildcard_pol = UpstreamPolicy::new(&["127.0.0.0/8".to_string()], &[8088])
            .unwrap_or_else(|_| unreachable!())
            .deny_listeners(&["0.0.0.0:8088".parse().unwrap_or_else(|_| unreachable!())]);
        assert!(wildcard_pol
            .check_address_on_port(IpAddr::from([127, 0, 0, 1]), Some(8088))
            .is_err());
    }

    #[test]
    fn check_should_reject_mixed_or_empty_resolution_and_ipv4_mapped() {
        let up = Upstream::parse("http://app.internal:8080").unwrap_or_else(|_| unreachable!());
        let mixed = [IpAddr::from([203, 0, 113, 10]), IpAddr::from([169, 254, 169, 254])];
        assert!(policy().check(&up, &mixed).is_err());
        assert!(policy().check(&up, &[]).is_err());
        let mapped: IpAddr = "::ffff:127.0.0.1".parse().unwrap_or_else(|_| unreachable!());
        assert!(policy().check_address(mapped).is_err());
    }

    #[test]
    fn check_should_report_env_var_and_allowed_ports_when_port_denied() {
        let bad_port = Upstream::parse("http://203.0.113.10:8787").unwrap_or_else(|_| unreachable!());
        let err = policy().check(&bad_port, &[]).unwrap_err();
        assert!(err.message.contains("GRAVOXY_UPSTREAM_PORTS"));
        assert!(err.message.contains("80, 443, 8080"));
    }

    #[test]
    fn check_should_report_own_listener_even_when_port_not_allowlisted() {
        let pol = UpstreamPolicy::new(&["127.0.0.0/8".to_string()], &[80, 443, 8080])
            .unwrap_or_else(|_| unreachable!())
            .deny_listeners(&["127.0.0.1:8787".parse().unwrap_or_else(|_| unreachable!())]);
        let own = Upstream::parse("http://127.0.0.1:8787").unwrap_or_else(|_| unreachable!());
        let err = pol.check(&own, &[]).unwrap_err();
        assert!(err.message.contains("own listener"));
    }

    #[test]
    fn policy_new_should_reject_empty_lists() {
        assert!(UpstreamPolicy::new(&[], &[80]).is_err());
        assert!(UpstreamPolicy::new(&["10.0.0.0/8".to_string()], &[]).is_err());
    }
}
