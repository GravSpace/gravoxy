//! The immutable routing snapshot the data plane reads.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use time::OffsetDateTime;

#[path = "snapshot_compat.rs"]
mod compat;

use crate::access_list::AccessList;
use crate::custom_config::{parse_custom_config, CustomDirectives};
use crate::error::{invalid, Result};
use crate::hostname::Hostname;
use crate::ids::{AccessListId, CertificateId, RevisionId};
use crate::load_balance::LoadBalanceConfig;
use crate::revision::RevisionPayload;
use crate::routing::{HostType, RedirectConfig};
use crate::stream::StreamRoute;
use crate::upstream::{Scheme, Upstream};

/// Snapshot format version. Accepts v1 and v2 on load.
pub const SNAPSHOT_VERSION: u32 = 2;

/// One routing entry the data plane compares a request against.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Route {
    /// Canonical hostname this route answers for.
    pub hostname: Hostname,
    /// Routing behavior (Proxy, Redirect, or NotFound).
    #[serde(default)]
    pub host_type: HostType,
    /// Primary transport to the upstream (for Proxy hosts).
    pub scheme: Scheme,
    /// Primary upstream host name or bracketed IP literal.
    pub upstream_host: String,
    /// Primary upstream destination port.
    pub upstream_port: u16,
    /// Multi-upstream load balance pool, if enabled.
    #[serde(default)]
    pub load_balance: Option<LoadBalanceConfig>,
    /// Redirect rules when `host_type == HostType::Redirect`.
    #[serde(default)]
    pub redirect: Option<RedirectConfig>,
    /// Access list reference checked before forwarding.
    #[serde(default)]
    pub access_list: Option<AccessListId>,
    /// Allow WebSocket upgrades.
    #[serde(default)]
    pub websockets: bool,
    /// Block simple exploit patterns.
    #[serde(default)]
    pub block_exploits: bool,
    /// Certificate that must serve this host, if it terminates TLS here.
    pub certificate: Option<CertificateId>,
    /// Redirect plain HTTP to HTTPS.
    pub force_https: bool,
    /// Emit `Strict-Transport-Security` on HTTPS responses.
    #[serde(default)]
    pub hsts: bool,
    /// Optional safe declarative custom configuration text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_config: Option<String>,
    /// Pre-parsed custom configuration directives cached at snapshot build/verify time.
    #[serde(skip)]
    pub parsed_custom: Option<CustomDirectives>,
}

impl Route {
    fn from_host(host: &crate::revision::ProxyHost) -> Self {
        let primary = host
            .load_balance
            .as_ref()
            .and_then(|lb| lb.targets.first().map(|t| &t.upstream))
            .or(host.upstream.as_ref());
        let (scheme, upstream_host, upstream_port) = match primary {
            Some(up) => (up.scheme, up.host.clone(), up.port),
            None => (Scheme::Http, String::new(), 0),
        };
        let parsed_custom = host
            .custom_config
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|s| parse_custom_config(s).ok());
        Self {
            hostname: host.hostname.clone(),
            host_type: host.host_type,
            scheme,
            upstream_host,
            upstream_port,
            load_balance: host.load_balance.clone(),
            redirect: host.redirect.clone(),
            access_list: host.access_list.clone(),
            websockets: host.websockets,
            block_exploits: host.block_exploits,
            certificate: host.certificate.clone(),
            force_https: host.force_https,
            hsts: host.hsts,
            custom_config: host.custom_config.clone(),
            parsed_custom,
        }
    }

    /// Primary upstream this route forwards to.
    pub fn upstream(&self) -> Upstream {
        Upstream {
            scheme: self.scheme,
            host: self.upstream_host.clone(),
            port: self.upstream_port,
        }
    }
}

/// An immutable, self-describing routing table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    /// Format version, checked on load.
    pub version: u32,
    /// The revision this snapshot was built from.
    pub revision: RevisionId,
    /// When the snapshot was built.
    pub built_at: OffsetDateTime,
    /// Routes keyed by canonical hostname, so lookup is exact and ordered.
    pub routes: BTreeMap<String, Route>,
    /// Active TCP/UDP stream routes.
    #[serde(default)]
    pub streams: Vec<StreamRoute>,
    /// Snapshotted access lists keyed by `AccessListId` string.
    #[serde(default)]
    pub access_lists: BTreeMap<String, AccessList>,
    /// SHA-256 over the canonical body, hex encoded. Checked on load.
    pub checksum: String,
}

#[derive(Serialize)]
struct SnapshotBodyV1<'a> {
    version: u32,
    revision: &'a RevisionId,
    built_at: OffsetDateTime,
    routes: &'a BTreeMap<String, Route>,
}

#[derive(Serialize)]
struct SnapshotBodyV2<'a> {
    version: u32,
    revision: &'a RevisionId,
    built_at: OffsetDateTime,
    routes: &'a BTreeMap<String, Route>,
    streams: &'a [StreamRoute],
    access_lists: &'a BTreeMap<String, AccessList>,
}

impl Snapshot {
    /// Build a snapshot from a validated payload. Disabled hosts and streams are omitted.
    pub fn build(revision: &RevisionId, payload: &RevisionPayload, built_at: OffsetDateTime) -> Self {
        let mut routes = BTreeMap::new();
        for host in &payload.hosts {
            if host.routes() {
                routes.insert(host.hostname.as_str().to_string(), Route::from_host(host));
            }
        }
        let streams: Vec<StreamRoute> = payload
            .streams
            .iter()
            .filter(|s| s.enabled)
            .cloned()
            .collect();
        let mut access_lists = BTreeMap::new();
        for acl in &payload.access_lists {
            access_lists.insert(acl.id.to_string(), acl.clone());
        }

        let mut snapshot = Self {
            version: SNAPSHOT_VERSION,
            revision: revision.clone(),
            built_at,
            routes,
            streams,
            access_lists,
            checksum: String::new(),
        };
        snapshot.checksum = snapshot.compute_checksum();
        snapshot
    }

    fn compute_checksum(&self) -> String {
        let encoded = if self.version == 1 {
            let body = SnapshotBodyV1 {
                version: self.version,
                revision: &self.revision,
                built_at: self.built_at,
                routes: &self.routes,
            };
            serde_json::to_vec(&body).unwrap_or_default()
        } else {
            let body = SnapshotBodyV2 {
                version: self.version,
                revision: &self.revision,
                built_at: self.built_at,
                routes: &self.routes,
                streams: &self.streams,
                access_lists: &self.access_lists,
            };
            serde_json::to_vec(&body).unwrap_or_default()
        };
        hex::encode(Sha256::digest(&encoded))
    }

    /// Exact-match lookup.
    pub fn lookup(&self, hostname: &str) -> Option<&Route> {
        self.routes.get(hostname)
    }

    /// Populate cached `parsed_custom` fields after deserializing a snapshot from disk.
    pub fn hydrate_custom_configs(&mut self) {
        for route in self.routes.values_mut() {
            if route.parsed_custom.is_none() {
                route.parsed_custom = route
                    .custom_config
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .and_then(|s| parse_custom_config(s).ok());
            }
        }
    }

    fn verify_structure(&self) -> Result<()> {
        if self.version != 1 && self.version != SNAPSHOT_VERSION {
            return Err(invalid(format!(
                "snapshot version {} is not supported by this build",
                self.version
            )));
        }
        for (key, route) in &self.routes {
            if key != route.hostname.as_str() {
                return Err(invalid("snapshot route key does not match its hostname"));
            }
        }
        Ok(())
    }

    /// Verify a snapshot strictly against the current checksum format.
    ///
    /// # Errors
    /// Returns 422 when the version is unsupported, checksum mismatches, or keys mismatch.
    pub fn verify(&self) -> Result<()> {
        self.verify_structure()?;
        if self.compute_checksum() != self.checksum {
            return Err(invalid("snapshot checksum does not match its contents"));
        }
        Ok(())
    }

    /// Verify a snapshot read from disk, allowing unmodified pre-`hsts` snapshots.
    ///
    /// # Errors
    /// Returns 422 when structure is invalid or checksum fails both current and legacy checks.
    pub fn verify_json_bytes(&self, raw_json: &[u8]) -> Result<()> {
        self.verify_structure()?;
        if self.compute_checksum() == self.checksum {
            return Ok(());
        }
        compat::verify_legacy_pre_hsts(self, raw_json)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::hostname::Hostname;
    use crate::revision::ProxyHost;
    use crate::upstream::Upstream;

    fn revision_id() -> RevisionId {
        RevisionId::new("rev_abcdef012345").unwrap()
    }

    fn host(name: &str, upstream: &str, enabled: bool) -> ProxyHost {
        let mut h = ProxyHost::proxy(Hostname::parse(name).unwrap(), Upstream::parse(upstream).unwrap());
        h.enabled = enabled;
        h
    }

    fn payload() -> RevisionPayload {
        RevisionPayload::new(vec![
            host("app.example.com", "http://203.0.113.10:8080", true),
            host("off.example.com", "http://203.0.113.11", false),
        ])
    }

    #[test]
    fn build_and_verify_should_enforce_exact_lookup_and_integrity() {
        let snap = Snapshot::build(&revision_id(), &payload(), OffsetDateTime::UNIX_EPOCH);
        assert_eq!(snap.routes.len(), 1);
        assert!(snap.lookup("app.example.com").is_some());
        assert!(snap.lookup("APP.example.com").is_none());
        assert!(snap.lookup("off.example.com").is_none());
        assert!(snap.verify().is_ok());

        let encoded = serde_json::to_string(&snap).unwrap();
        let decoded: Snapshot = serde_json::from_str(&encoded).unwrap();
        assert_eq!(snap, decoded);

        let mut bad = snap.clone();
        bad.routes.get_mut("app.example.com").unwrap().upstream_port = 9999;
        assert!(bad.verify().is_err());

        let mut bad_ver = snap;
        bad_ver.version = 99;
        assert!(bad_ver.verify().is_err());
    }
}
