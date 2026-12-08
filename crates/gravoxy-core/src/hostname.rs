//! Hostname canonicalisation and exact-match validation.
//!
//! Gravoxy routes by exact hostname only: no wildcards, no suffix matching and
//! no case folding differences left to the data plane (PRD FR-02). Normalisation
//! happens once, when a host is saved, so the routing table and the uniqueness
//! check always compare the same string.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::{invalid, Result};

/// Maximum total length of a canonical hostname, per RFC 1035.
const MAX_HOSTNAME: usize = 253;
/// Maximum length of one DNS label.
const MAX_LABEL: usize = 63;

/// A hostname that passed canonicalisation. The inner string is already lower
/// case, has no trailing dot and no port.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Hostname(String);

impl Hostname {
    /// Canonicalise raw operator input.
    ///
    /// # Errors
    /// Returns 422 when the input is empty, carries a port, is an IP literal or
    /// contains a label outside the DNS letter-digit-hyphen rule.
    pub fn parse(raw: &str) -> Result<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(invalid("hostname is required"));
        }

        // A port, path or scheme means the operator pasted a URL. Rejecting is
        // clearer than silently extracting a host they did not intend.
        if trimmed.contains("://") {
            return Err(invalid("enter a hostname, not a URL"));
        }
        if trimmed.contains('/') || trimmed.contains('?') || trimmed.contains('#') {
            return Err(invalid("hostname must not contain a path or query"));
        }
        if trimmed.contains('@') {
            return Err(invalid("hostname must not contain credentials or a user part"));
        }

        // IPv6 literals are bracketed; neither form is a routable hostname here.
        if trimmed.starts_with('[') || trimmed.contains(':') {
            return Err(invalid("IP addresses cannot be used as proxy hostnames"));
        }

        // A single trailing dot is the DNS root; drop it before comparing.
        let without_root = trimmed.strip_suffix('.').unwrap_or(trimmed);
        if without_root.is_empty() {
            return Err(invalid("hostname is required"));
        }

        let lowered = without_root.to_ascii_lowercase();

        if lowered.len() > MAX_HOSTNAME {
            return Err(invalid("hostname is longer than 253 characters"));
        }
        if !lowered.contains('.') {
            return Err(invalid("hostname must contain a dot, for example app.example.com"));
        }
        if lowered.chars().all(|c| c.is_ascii_digit() || c == '.') {
            return Err(invalid("IP addresses cannot be used as proxy hostnames"));
        }

        for label in lowered.split('.') {
            Self::check_label(label)?;
        }

        // The final label must start with a letter: a numeric TLD is either an IP
        // literal written oddly or a typo, and neither should reach routing.
        if let Some(tld) = lowered.rsplit('.').next() {
            if !tld.starts_with(|c: char| c.is_ascii_alphabetic()) {
                return Err(invalid("hostname must end in an alphabetic top-level domain"));
            }
        }

        Ok(Self(lowered))
    }

    fn check_label(label: &str) -> Result<()> {
        if label.is_empty() {
            return Err(invalid("hostname must not contain an empty label"));
        }
        if label.len() > MAX_LABEL {
            return Err(invalid("each hostname label must be 63 characters or fewer"));
        }
        let bytes = label.as_bytes();
        if bytes.first() == Some(&b'-') || bytes.last() == Some(&b'-') {
            return Err(invalid("hostname labels must not start or end with a hyphen"));
        }
        if !label
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(invalid(
                "hostname labels may contain only letters, digits and hyphens",
            ));
        }
        Ok(())
    }

    /// The canonical string, safe to compare and to store.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Hostname {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for Hostname {
    type Error = crate::error::Error;

    fn try_from(value: String) -> Result<Self> {
        Self::parse(&value)
    }
}

impl From<Hostname> for String {
    fn from(value: Hostname) -> Self {
        value.0
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::error::Code;

    #[test]
    fn parse_should_lowercase_and_strip_root_dot() {
        let host = Hostname::parse("App.Example.COM.").unwrap_or_else(|_| unreachable!());
        assert_eq!(host.as_str(), "app.example.com");
    }

    #[test]
    fn parse_should_trim_surrounding_whitespace() {
        let host = Hostname::parse("  api.example.com \n").unwrap_or_else(|_| unreachable!());
        assert_eq!(host.as_str(), "api.example.com");
    }

    #[test]
    fn parse_should_reject_url_input() {
        let err = Hostname::parse("https://api.example.com").unwrap_err();
        assert_eq!(err.code, Code::InvalidInput);
    }

    #[test]
    fn parse_should_reject_explicit_port() {
        let err = Hostname::parse("api.example.com:8080").unwrap_err();
        assert_eq!(err.code, Code::InvalidInput);
    }

    #[test]
    fn parse_should_reject_ipv4_literal() {
        assert!(Hostname::parse("192.168.1.10").is_err());
    }

    #[test]
    fn parse_should_reject_ipv6_literal() {
        assert!(Hostname::parse("[::1]").is_err());
    }

    #[test]
    fn parse_should_reject_empty_label() {
        assert!(Hostname::parse("api..example.com").is_err());
    }

    #[test]
    fn parse_should_reject_leading_hyphen_label() {
        assert!(Hostname::parse("-api.example.com").is_err());
    }

    #[test]
    fn parse_should_reject_trailing_hyphen_label() {
        assert!(Hostname::parse("api-.example.com").is_err());
    }

    #[test]
    fn parse_should_reject_underscore() {
        assert!(Hostname::parse("_dmarc.example.com").is_err());
    }

    #[test]
    fn parse_should_reject_single_label() {
        assert!(Hostname::parse("localhost").is_err());
    }

    #[test]
    fn parse_should_reject_numeric_tld() {
        assert!(Hostname::parse("api.123").is_err());
    }

    #[test]
    fn parse_should_reject_overlong_label() {
        let label = "a".repeat(64);
        assert!(Hostname::parse(&format!("{label}.example.com")).is_err());
    }

    #[test]
    fn parse_should_accept_single_character_label() {
        let host = Hostname::parse("a.b.co").unwrap_or_else(|_| unreachable!());
        assert_eq!(host.as_str(), "a.b.co");
    }

    #[test]
    fn parse_should_reject_user_part() {
        assert!(Hostname::parse("user@api.example.com").is_err());
    }

    #[test]
    fn parse_should_reject_path() {
        assert!(Hostname::parse("api.example.com/admin").is_err());
    }

    #[test]
    fn equality_should_be_exact_after_normalisation() {
        let a = Hostname::parse("API.example.com").unwrap_or_else(|_| unreachable!());
        let b = Hostname::parse("api.example.com.").unwrap_or_else(|_| unreachable!());
        assert_eq!(a, b);
        assert_ne!(a, Hostname::parse("app.example.com").unwrap_or_else(|_| unreachable!()));
    }
}
