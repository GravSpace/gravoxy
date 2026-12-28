//! Revisions: the immutable unit of configuration.
//!
//! A revision is written once and never edited. Its apply status lives in a
//! separate table, and saving a revision does not route traffic until activated.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::access_list::AccessList;
use crate::cert::{require_coverage, Certificate};
pub use crate::diff::{diff_payloads, RevisionDiff};
use crate::error::{invalid, Code, Error, Result};
use crate::hostname::Hostname;
use crate::ids::{AccessListId, CertificateId, HostId, RevisionId};
use crate::load_balance::LoadBalanceConfig;
use crate::policy::UpstreamPolicy;
use crate::routing::{HostType, RedirectConfig};
use crate::stream::{validate_streams, StreamPortPolicy, StreamRoute};
use crate::upstream::Upstream;

/// One hostname entry inside a revision (Proxy/Load Balance, Redirect, or 404).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProxyHost {
    /// Stable identifier for this host inside the revision.
    pub id: HostId,
    /// Canonical hostname traffic arrives on.
    pub hostname: Hostname,
    /// Routing behavior for this host.
    #[serde(default)]
    pub host_type: HostType,
    /// Primary upstream for `HostType::Proxy` (optional when load balance pool or Redirect/404 is used).
    #[serde(default)]
    pub upstream: Option<Upstream>,
    /// Multi-upstream load balancing configuration for `HostType::Proxy`.
    #[serde(default)]
    pub load_balance: Option<LoadBalanceConfig>,
    /// Redirection settings when `host_type == HostType::Redirect`.
    #[serde(default)]
    pub redirect: Option<RedirectConfig>,
    /// Optional reusable Access List attached to this host.
    #[serde(default)]
    pub access_list: Option<AccessListId>,
    /// Allow HTTP/1.1 WebSocket Upgrade forwarding on Proxy hosts.
    #[serde(default)]
    pub websockets: bool,
    /// Enable conservative exploit pattern blocking (null bytes, path traversal probes).
    #[serde(default)]
    pub block_exploits: bool,
    /// Certificate that serves this host. Required when the host terminates TLS.
    pub certificate: Option<CertificateId>,
    /// Send plain HTTP to HTTPS. Only valid with a usable certificate (FR-03).
    pub force_https: bool,
    /// Emit `Strict-Transport-Security` header on HTTPS responses.
    #[serde(default)]
    pub hsts: bool,
    /// Optional safe declarative custom config (NPM-inspired directives).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_config: Option<String>,
    /// Disabled hosts stay in the revision without serving traffic.
    pub enabled: bool,
}

impl ProxyHost {
    /// Convenience constructor for a plain single-upstream Proxy host.
    pub fn proxy(hostname: Hostname, upstream: Upstream) -> Self {
        Self {
            id: HostId::generate(),
            hostname,
            host_type: HostType::Proxy,
            upstream: Some(upstream),
            load_balance: None,
            redirect: None,
            access_list: None,
            websockets: false,
            block_exploits: false,
            certificate: None,
            force_https: false,
            hsts: false,
            custom_config: None,
            enabled: true,
        }
    }

    /// Whether traffic reaches this host at all.
    pub fn routes(&self) -> bool {
        self.enabled
    }

    /// Whether this host terminates TLS in Gravoxy.
    pub fn terminates_tls(&self) -> bool {
        self.certificate.is_some() || self.force_https
    }
}

/// The immutable content of one revision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevisionPayload {
    /// Every HTTP(S) host in the revision, enabled or not.
    pub hosts: Vec<ProxyHost>,
    /// TCP/UDP stream routes in the revision.
    #[serde(default)]
    pub streams: Vec<StreamRoute>,
    /// Snapshotted access lists referenced by hosts in this revision.
    #[serde(default)]
    pub access_lists: Vec<AccessList>,
}

impl RevisionPayload {
    /// Build a payload from a host list with no streams or access lists.
    pub fn new(hosts: Vec<ProxyHost>) -> Self {
        Self {
            hosts,
            streams: Vec::new(),
            access_lists: Vec::new(),
        }
    }

    /// Find a host by its canonical hostname.
    pub fn find(&self, hostname: &str) -> Option<&ProxyHost> {
        self.hosts.iter().find(|h| h.hostname.as_str() == hostname)
    }
}

/// A stored revision. Immutable once constructed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Revision {
    /// Stable identifier of this revision.
    pub id: RevisionId,
    /// Revision this one was derived from. `None` only for the first revision.
    pub parent: Option<RevisionId>,
    /// Operator who saved it.
    pub actor: String,
    /// When it was written.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// Immutable content of the revision.
    pub payload: RevisionPayload,
}

/// Where a revision stands in the apply pipeline. Stored separately.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ApplyState {
    /// Written, never activated. Does not route traffic.
    Saved,
    /// Activation is in progress; the previous snapshot still serves.
    Applying {
        /// Revision serving while this one prepares.
        serving: Option<RevisionId>,
    },
    /// This revision is committed and serving.
    Active {
        /// When the snapshot pointer was swapped.
        #[serde(with = "time::serde::rfc3339")]
        activated_at: OffsetDateTime,
    },
    /// Preparation or commit failed; the previous snapshot keeps serving.
    Failed {
        /// Redacted reason shown to the operator.
        reason: String,
        /// Revision still serving, if any.
        serving: Option<RevisionId>,
    },
}

impl ApplyState {
    /// Whether new requests are served from this revision.
    pub fn is_active(&self) -> bool {
        matches!(self, Self::Active { .. })
    }

    /// Revision currently serving, seen from this revision's point of view.
    pub fn serving(&self) -> Option<&RevisionId> {
        match self {
            Self::Saved | Self::Active { .. } => None,
            Self::Applying { serving } | Self::Failed { serving, .. } => serving.as_ref(),
        }
    }
}

/// Everything a revision needs to be validated.
pub struct ValidationContext<'a> {
    /// Certificates already imported, by id.
    pub certificates: &'a [Certificate],
    /// Operator destination policy.
    pub policy: &'a UpstreamPolicy,
    /// Operator stream port policy.
    pub stream_ports: Option<&'a StreamPortPolicy>,
    /// Available access lists to verify references against.
    pub access_lists: &'a [AccessList],
    /// Resolver answers per upstream host, keyed by lower-case host.
    pub resolved: &'a dyn Fn(&str) -> Vec<std::net::IpAddr>,
    /// Validation instant, so tests are deterministic.
    pub now: OffsetDateTime,
}

/// Validate a candidate payload in full before it may be saved or activated.
///
/// # Errors
/// Returns 409 for conflicts and 422 for any invalid field, policy, or TLS check.
pub fn validate_payload(payload: &RevisionPayload, ctx: &ValidationContext<'_>) -> Result<()> {
    let mut seen: HashSet<&str> = HashSet::with_capacity(payload.hosts.len());
    for host in &payload.hosts {
        if !seen.insert(host.hostname.as_str()) {
            return Err(Error::new(
                Code::Conflict,
                format!("hostname {} appears more than once in this revision", host.hostname),
            ));
        }
    }

    for host in &payload.hosts {
        validate_host_entry(host, ctx)?;
    }

    if !payload.streams.is_empty() {
        let fallback = StreamPortPolicy::default();
        let stream_policy = ctx.stream_ports.unwrap_or(&fallback);
        validate_streams(&payload.streams, stream_policy, ctx.policy, ctx.resolved)?;
    }
    Ok(())
}

fn validate_host_entry(host: &ProxyHost, ctx: &ValidationContext<'_>) -> Result<()> {
    match host.host_type {
        HostType::Proxy => validate_proxy_targets(host, ctx)?,
        HostType::Redirect => {
            let Some(redirect) = &host.redirect else {
                return Err(invalid("redirect host requires redirect configuration"));
            };
            redirect.validate()?;
        }
        HostType::NotFound => {}
    }

    if let Some(acl_id) = &host.access_list {
        let exists = ctx.access_lists.iter().any(|acl| &acl.id == acl_id)
            || payload_has_acl(acl_id, ctx.access_lists);
        if !exists {
            return Err(Error::new(Code::NotFound, "access list does not exist"));
        }
    }

    if let Some(raw) = &host.custom_config {
        if !raw.trim().is_empty() {
            if host.host_type != HostType::Proxy {
                return Err(invalid("custom configuration is only supported on proxy hosts"));
            }
            crate::custom_config::parse_custom_config(raw)?;
        }
    }

    if host.terminates_tls() {
        let Some(cert_id) = &host.certificate else {
            return Err(invalid(
                "host forces HTTPS but has no certificate; import or select one",
            ));
        };
        let cert = find_certificate(ctx.certificates, cert_id)?;
        require_coverage(cert, host.hostname.as_str(), ctx.now)?;
        if cert.revoked {
            return Err(invalid("selected certificate is revoked"));
        }
    }
    Ok(())
}

fn payload_has_acl(id: &AccessListId, lists: &[AccessList]) -> bool {
    lists.iter().any(|item| &item.id == id)
}

fn validate_proxy_targets(host: &ProxyHost, ctx: &ValidationContext<'_>) -> Result<()> {
    if let Some(lb) = &host.load_balance {
        lb.validate(ctx.policy, ctx.resolved)?;
        return Ok(());
    }
    let Some(upstream) = &host.upstream else {
        return Err(invalid("proxy host requires an upstream or load balance pool"));
    };
    let resolved = match upstream.literal_ip() {
        Some(_) => Vec::new(),
        None => (ctx.resolved)(&upstream.host),
    };
    ctx.policy.check(upstream, &resolved)
}

fn find_certificate<'a>(certs: &'a [Certificate], id: &CertificateId) -> Result<&'a Certificate> {
    certs
        .iter()
        .find(|cert| &cert.id == id)
        .ok_or_else(|| Error::new(Code::NotFound, "certificate does not exist"))
}

/// Validate that `base` is still the active revision before accepting a save.
///
/// # Errors
/// Returns 409 when `base` is not the current active revision.
pub fn require_base(base: Option<&RevisionId>, active: Option<&RevisionId>) -> Result<()> {
    if base == active {
        return Ok(());
    }
    Err(Error::new(
        Code::Conflict,
        "this edit is based on an older revision; reload the latest version and review the difference",
    ))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use std::net::IpAddr;

    fn now() -> OffsetDateTime {
        OffsetDateTime::UNIX_EPOCH + time::Duration::days(10)
    }

    fn policy() -> UpstreamPolicy {
        UpstreamPolicy::new(&["203.0.113.0/24".to_string()], &[80, 443]).unwrap()
    }

    fn cert_covering(names: &[&str]) -> Certificate {
        Certificate {
            id: CertificateId::new("cert_abc123").unwrap(),
            label: "test".to_string(),
            dns_names: names.iter().map(|n| (*n).to_string()).collect(),
            not_before: OffsetDateTime::UNIX_EPOCH,
            not_after: OffsetDateTime::UNIX_EPOCH + time::Duration::days(90),
            revoked: false,
            fingerprint_sha256: "00".to_string(),
        }
    }

    fn ctx<'a>(
        certs: &'a [Certificate],
        policy: &'a UpstreamPolicy,
        resolver: &'a dyn Fn(&str) -> Vec<IpAddr>,
    ) -> ValidationContext<'a> {
        ValidationContext {
            certificates: certs,
            policy,
            stream_ports: None,
            access_lists: &[],
            resolved: resolver,
            now: now(),
        }
    }

    #[test]
    fn validate_should_accept_plain_redirect_and_404_hosts() {
        let pol = policy();
        let mut redirect = ProxyHost::proxy(
            Hostname::parse("old.example.com").unwrap(),
            Upstream::parse("http://203.0.113.10").unwrap(),
        );
        redirect.host_type = HostType::Redirect;
        redirect.upstream = None;
        redirect.redirect = Some(RedirectConfig {
            forward_scheme: crate::routing::RedirectScheme::Https,
            forward_domain: "new.example.com".to_string(),
            status_code: 301,
            preserve_path: true,
        });

        let mut not_found = ProxyHost::proxy(
            Hostname::parse("dead.example.com").unwrap(),
            Upstream::parse("http://203.0.113.10").unwrap(),
        );
        not_found.host_type = HostType::NotFound;
        not_found.upstream = None;

        let payload = RevisionPayload::new(vec![
            ProxyHost::proxy(
                Hostname::parse("app.example.com").unwrap(),
                Upstream::parse("http://203.0.113.10").unwrap(),
            ),
            redirect,
            not_found,
        ]);
        assert!(validate_payload(&payload, &ctx(&[], &pol, &|_| Vec::new())).is_ok());
    }

    #[test]
    fn validate_should_reject_duplicates_and_bad_policy() {
        let pol = policy();
        let dup = RevisionPayload::new(vec![
            ProxyHost::proxy(
                Hostname::parse("app.example.com").unwrap(),
                Upstream::parse("http://203.0.113.10").unwrap(),
            ),
            ProxyHost::proxy(
                Hostname::parse("APP.example.com.").unwrap(),
                Upstream::parse("http://203.0.113.11").unwrap(),
            ),
        ]);
        assert_eq!(
            validate_payload(&dup, &ctx(&[], &pol, &|_| Vec::new())).unwrap_err().code,
            Code::Conflict
        );

        let bad_up = RevisionPayload::new(vec![ProxyHost::proxy(
            Hostname::parse("app.example.com").unwrap(),
            Upstream::parse("http://198.51.100.10").unwrap(),
        )]);
        assert!(validate_payload(&bad_up, &ctx(&[], &pol, &|_| Vec::new())).is_err());
    }

    #[test]
    fn validate_should_check_certificates_and_resolver() {
        let pol = policy();
        let certs = vec![cert_covering(&["app.example.com"])];
        let mut h = ProxyHost::proxy(
            Hostname::parse("app.example.com").unwrap(),
            Upstream::parse("https://internal:443").unwrap(),
        );
        h.certificate = Some(certs[0].id.clone());
        h.force_https = true;
        let payload = RevisionPayload::new(vec![h]);

        let good = |_: &str| vec![IpAddr::from([203, 0, 113, 10])];
        let bad = |_: &str| vec![IpAddr::from([10, 0, 0, 5])];
        assert!(validate_payload(&payload, &ctx(&certs, &pol, &good)).is_ok());
        assert!(validate_payload(&payload, &ctx(&certs, &pol, &bad)).is_err());
    }

    #[test]
    fn base_and_apply_state_checks_work() {
        let rev = RevisionId::generate();
        let other = RevisionId::generate();
        assert!(require_base(Some(&rev), Some(&rev)).is_ok());
        assert_eq!(require_base(Some(&rev), Some(&other)).unwrap_err().code, Code::Conflict);
        assert!(require_base(Some(&rev), None).is_err());

        let applying = ApplyState::Applying { serving: Some(rev.clone()) };
        assert_eq!(applying.serving(), Some(&rev));
        assert!(!applying.is_active());
    }

    #[test]
    fn revision_and_active_state_serialize_timestamps_as_rfc3339() {
        let at = OffsetDateTime::UNIX_EPOCH + time::Duration::seconds(3661);
        let rev = Revision {
            id: RevisionId::generate(),
            parent: None,
            actor: "admin@example.com".to_string(),
            created_at: at,
            payload: RevisionPayload::new(Vec::new()),
        };
        let rev_json = serde_json::to_value(&rev).unwrap();
        assert_eq!(rev_json["created_at"], "1970-01-01T01:01:01Z");

        let state = ApplyState::Active { activated_at: at };
        let state_json = serde_json::to_value(&state).unwrap();
        assert_eq!(state_json["activated_at"], "1970-01-01T01:01:01Z");

        let decoded: Revision = serde_json::from_value(rev_json).unwrap();
        assert_eq!(decoded.created_at, at);
    }
}
