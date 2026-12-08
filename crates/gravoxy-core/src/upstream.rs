//! Upstream target parsing and formatting.
//!
//! Destination allowlist and network policy live in [`crate::policy`].

use std::fmt;
use std::net::{IpAddr, Ipv6Addr};
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::{invalid, Result};
pub use crate::policy::{Network, UpstreamPolicy};

/// Transport a proxy host may forward to. Only these two are supported (FR-02).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scheme {
    /// Plain HTTP to the upstream.
    Http,
    /// TLS to the upstream, with certificate verification.
    Https,
}

impl Scheme {
    /// Default port when the operator did not state one.
    pub const fn default_port(self) -> u16 {
        match self {
            Self::Http => 80,
            Self::Https => 443,
        }
    }

    /// Literal used in the upstream URL.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Https => "https",
        }
    }
}

impl FromStr for Scheme {
    type Err = crate::error::Error;

    fn from_str(value: &str) -> Result<Self> {
        match value.to_ascii_lowercase().as_str() {
            "http" => Ok(Self::Http),
            "https" => Ok(Self::Https),
            other => Err(invalid(format!(
                "unsupported upstream scheme '{other}'; use http or https"
            ))),
        }
    }
}

/// A validated upstream: scheme, host name and port.
///
/// The host name is kept because TLS to an `https` upstream must verify the
/// name the operator wrote (SEC-04).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Upstream {
    /// Transport to the upstream.
    pub scheme: Scheme,
    /// Host name or bracketed IP literal, lower case.
    pub host: String,
    /// Destination port, always inside the operator allowlist.
    pub port: u16,
}

impl Upstream {
    /// Parse `http://host[:port]` or `https://host[:port]`.
    ///
    /// # Errors
    /// Returns 422 for a missing scheme, an unsupported scheme, credentials,
    /// a path, an empty host or a port outside 1–65535.
    pub fn parse(raw: &str) -> Result<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(invalid("upstream is required"));
        }

        let (scheme_raw, rest) = trimmed
            .split_once("://")
            .ok_or_else(|| invalid("upstream must start with http:// or https://"))?;
        let scheme = Scheme::from_str(scheme_raw)?;

        if rest.contains('@') {
            return Err(invalid("upstream must not embed credentials"));
        }
        let (authority, tail) = match rest.find(['/', '?', '#']) {
            Some(index) => (&rest[..index], &rest[index..]),
            None => (rest, ""),
        };
        if !tail.is_empty() && tail != "/" {
            return Err(invalid(
                "upstream must not contain a path; route the whole host",
            ));
        }
        if authority.is_empty() {
            return Err(invalid("upstream host is required"));
        }

        let (host, port) = parse_authority(authority, scheme)?;
        if host.is_empty() {
            return Err(invalid("upstream host is required"));
        }
        if host != host.trim() {
            return Err(invalid("upstream host must not contain spaces"));
        }

        Ok(Self { scheme, host, port })
    }

    fn parse_port(raw: &str) -> Result<u16> {
        if raw.is_empty() {
            return Err(invalid("upstream port is empty"));
        }
        let port: u16 = raw
            .parse()
            .map_err(|_| invalid("upstream port must be a number between 1 and 65535"))?;
        if port == 0 {
            return Err(invalid("upstream port must be between 1 and 65535"));
        }
        Ok(port)
    }

    /// Host and port, without the scheme.
    pub fn authority(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }

    /// Address the operator wrote, if it was a literal rather than a name.
    pub fn literal_ip(&self) -> Option<IpAddr> {
        let inner = self.host.trim_start_matches('[').trim_end_matches(']');
        inner.parse().ok()
    }
}

fn parse_authority(authority: &str, scheme: Scheme) -> Result<(String, u16)> {
    if let Some(stripped) = authority.strip_prefix('[') {
        let (inner, after) = stripped
            .split_once(']')
            .ok_or_else(|| invalid("unterminated IPv6 upstream address"))?;
        inner
            .parse::<Ipv6Addr>()
            .map_err(|_| invalid("invalid IPv6 upstream address"))?;
        let port = match after.strip_prefix(':') {
            Some(value) => Upstream::parse_port(value)?,
            None if after.is_empty() => scheme.default_port(),
            None => return Err(invalid("unexpected characters after IPv6 address")),
        };
        return Ok((format!("[{inner}]"), port));
    }

    if let Some((name, value)) = authority.rsplit_once(':') {
        if name.contains(':') {
            return Err(invalid("wrap IPv6 upstream addresses in brackets"));
        }
        return Ok((name.to_ascii_lowercase(), Upstream::parse_port(value)?));
    }

    Ok((authority.to_ascii_lowercase(), scheme.default_port()))
}

impl fmt::Display for Upstream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}://{}", self.scheme.as_str(), self.authority())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn upstream_parse_should_default_port_by_scheme() {
        let http = Upstream::parse("http://app.internal").unwrap_or_else(|_| unreachable!());
        assert_eq!(http.port, 80);
        let https = Upstream::parse("https://app.internal").unwrap_or_else(|_| unreachable!());
        assert_eq!(https.port, 443);
    }

    #[test]
    fn upstream_parse_should_lowercase_host_and_accept_ipv6() {
        let up = Upstream::parse("http://App.Internal:8080").unwrap_or_else(|_| unreachable!());
        assert_eq!(up.host, "app.internal");
        let v6 = Upstream::parse("http://[2001:db8::1]:8080").unwrap_or_else(|_| unreachable!());
        assert_eq!(v6.host, "[2001:db8::1]");
        assert!(Upstream::parse("http://2001:db8::1").is_err());
    }

    #[test]
    fn upstream_parse_should_reject_bad_forms() {
        for bad in [
            "app.internal:8080",
            "ftp://app.internal",
            "http://app.internal/api",
            "http://user:pass@app.internal",
            "http://app.internal:0",
            "http://app.internal:70000",
        ] {
            assert!(Upstream::parse(bad).is_err(), "{bad} should fail");
        }
        assert!(Upstream::parse("http://app.internal/").is_ok());
    }

    #[test]
    fn display_should_round_trip() {
        let raw = "https://app.internal:8443";
        let up = Upstream::parse(raw).unwrap_or_else(|_| unreachable!());
        assert_eq!(up.to_string(), raw);
    }
}
