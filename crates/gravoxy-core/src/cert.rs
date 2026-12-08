//! TLS certificate metadata and hostname coverage.
//!
//! Gravoxy never rewrites a certificate and never stores one in the browser
//! (SEC-05). This module holds only the metadata the admin needs: which names a
//! certificate covers, when it expires, and whether it was revoked. Key material
//! stays on disk under `tls/` and is referenced, never copied into a revision
//! payload (SYSTEM_ARCHITECTURE, state lokal).
//!
//! Wildcard *routing* is out of scope for the MVP, but wildcard *coverage* is
//! not: an operator may legitimately import `*.example.com`. Coverage therefore
//! follows RFC 6125 single-label matching, which is stricter than Nginx-style
//! suffix matching and is the rule the data plane relies on.

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::error::{invalid, Result};
use crate::ids::CertificateId;

/// Metadata about one imported certificate and its private key pair.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Certificate {
    /// Stable identifier referenced by proxy hosts.
    pub id: CertificateId,
    /// Operator-facing label, e.g. `wildcard-gravity-space`.
    pub label: String,
    /// Every DNS name the certificate covers, lower case, deduplicated.
    pub dns_names: Vec<String>,
    /// First instant the certificate is valid.
    pub not_before: OffsetDateTime,
    /// Last instant the certificate is valid.
    pub not_after: OffsetDateTime,
    /// Revocation is tracked outside the revision payload so a rollback can
    /// never bring a revoked certificate back (SECURITY, insiden).
    pub revoked: bool,
    /// Fingerprint of the leaf, for operator comparison. Never the key.
    pub fingerprint_sha256: String,
}

impl Certificate {
    /// Whether the certificate is usable at `now`: inside its window and not
    /// revoked.
    pub fn is_usable_at(&self, now: OffsetDateTime) -> bool {
        !self.revoked && now >= self.not_before && now < self.not_after
    }

    /// Whether one of the DNS names covers `hostname`.
    pub fn covers(&self, hostname: &str) -> bool {
        let candidate = hostname.trim().trim_end_matches('.').to_ascii_lowercase();
        self.dns_names
            .iter()
            .any(|pattern| dns_name_matches(pattern, &candidate))
    }
}

/// RFC 6125 single-label match: an exact name, or `*.suffix` covering exactly
/// one label to the left of `suffix`.
fn dns_name_matches(pattern: &str, candidate: &str) -> bool {
    let pattern = pattern.trim().trim_end_matches('.').to_ascii_lowercase();
    if pattern == candidate {
        return true;
    }
    let Some(rest) = pattern.strip_prefix("*.") else {
        // `a.*.example.com` and other partial wildcards are invalid; treat the
        // pattern as literal, which will not match.
        return false;
    };
    let Some(label_then_rest) = candidate.split_once('.') else {
        return false;
    };
    // The wildcard covers exactly one label, and that label must be non-empty.
    !label_then_rest.0.is_empty() && label_then_rest.1 == rest
}

/// Names a certificate must cover to serve `hostname` on TLS.
///
/// # Errors
/// Returns 422 when the certificate does not cover the host or is not usable at
/// `now`. The message names no key material.
pub fn require_coverage(cert: &Certificate, hostname: &str, now: OffsetDateTime) -> Result<()> {
    if cert.revoked {
        return Err(invalid("certificate is revoked and cannot serve traffic"));
    }
    if now < cert.not_before {
        return Err(invalid("certificate is not valid yet"));
    }
    if now >= cert.not_after {
        return Err(invalid("certificate has expired"));
    }
    if !cert.covers(hostname) {
        return Err(invalid(
            "certificate does not cover this hostname; import one whose names include it",
        ));
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn cert(names: &[&str]) -> Certificate {
        let id = CertificateId::new("cert_7e57").unwrap_or_else(|_| unreachable!());
        Certificate {
            id,
            label: "test".to_string(),
            dns_names: names.iter().map(|n| n.to_string()).collect(),
            not_before: OffsetDateTime::UNIX_EPOCH,
            not_after: OffsetDateTime::UNIX_EPOCH + time::Duration::days(90),
            revoked: false,
            fingerprint_sha256: "00".to_string(),
        }
    }

    #[test]
    fn exact_name_should_match() {
        assert!(cert(&["app.example.com"]).covers("app.example.com"));
    }

    #[test]
    fn exact_name_should_match_case_insensitively() {
        assert!(cert(&["app.example.com"]).covers("APP.Example.COM"));
    }

    #[test]
    fn exact_name_should_not_match_sibling() {
        assert!(!cert(&["app.example.com"]).covers("api.example.com"));
    }

    #[test]
    fn wildcard_should_cover_one_label() {
        assert!(cert(&["*.example.com"]).covers("app.example.com"));
    }

    #[test]
    fn wildcard_should_not_cover_apex() {
        assert!(!cert(&["*.example.com"]).covers("example.com"));
    }

    #[test]
    fn wildcard_should_not_cover_two_labels() {
        assert!(!cert(&["*.example.com"]).covers("deep.app.example.com"));
    }

    #[test]
    fn wildcard_should_not_cover_empty_label() {
        assert!(!cert(&["*.example.com"]).covers(".example.com"));
    }

    #[test]
    fn partial_wildcard_should_not_match() {
        assert!(!cert(&["app.*.example.com"]).covers("app.eu.example.com"));
    }

    #[test]
    fn coverage_should_reject_revoked() {
        let mut c = cert(&["app.example.com"]);
        c.revoked = true;
        let now = OffsetDateTime::UNIX_EPOCH + time::Duration::days(1);
        assert!(require_coverage(&c, "app.example.com", now).is_err());
    }

    #[test]
    fn coverage_should_reject_expired() {
        let c = cert(&["app.example.com"]);
        let now = OffsetDateTime::UNIX_EPOCH + time::Duration::days(365);
        assert!(require_coverage(&c, "app.example.com", now).is_err());
    }

    #[test]
    fn coverage_should_reject_not_yet_valid() {
        let c = cert(&["app.example.com"]);
        let now = OffsetDateTime::UNIX_EPOCH - time::Duration::days(1);
        assert!(require_coverage(&c, "app.example.com", now).is_err());
    }

    #[test]
    fn coverage_should_accept_inside_window() {
        let c = cert(&["app.example.com"]);
        let now = OffsetDateTime::UNIX_EPOCH + time::Duration::days(1);
        assert!(require_coverage(&c, "app.example.com", now).is_ok());
    }

    #[test]
    fn usable_at_should_respect_boundaries() {
        let c = cert(&["app.example.com"]);
        assert!(c.is_usable_at(OffsetDateTime::UNIX_EPOCH));
        assert!(!c.is_usable_at(c.not_after));
    }
}
