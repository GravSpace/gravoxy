//! Backward-compatible snapshot checksum verification for pre-`hsts` snapshots.
//!
//! Snapshots written before `Route::hsts` existed omit the `"hsts"` key when
//! serialized. Because `Route::hsts` is `#[serde(default)]` without
//! `skip_serializing_if`, re-serializing such a snapshot emits `"hsts":false`
//! and fails the current SHA-256 checksum. This helper verifies the original
//! byte-for-byte pre-`hsts` struct layout ONLY when the raw JSON on disk omits
//! `"hsts"` on every route, preserving tamper rejection for every field.

use serde::Serialize;
use sha2::{Digest, Sha256};
use time::OffsetDateTime;

use crate::access_list::AccessList;
use crate::error::{invalid, Result};
use crate::hostname::Hostname;
use crate::ids::{AccessListId, CertificateId, RevisionId};
use crate::load_balance::LoadBalanceConfig;
use crate::routing::{HostType, RedirectConfig};
use crate::stream::StreamRoute;
use crate::upstream::Scheme;

use super::{Route, Snapshot};

/// Mirror of `Route` prior to adding `hsts`, preserving exact serde field order.
#[derive(Serialize)]
struct LegacyRoutePreHsts<'a> {
    hostname: &'a Hostname,
    host_type: HostType,
    scheme: Scheme,
    upstream_host: &'a str,
    upstream_port: u16,
    load_balance: &'a Option<LoadBalanceConfig>,
    redirect: &'a Option<RedirectConfig>,
    access_list: &'a Option<AccessListId>,
    websockets: bool,
    block_exploits: bool,
    certificate: &'a Option<CertificateId>,
    force_https: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    custom_config: &'a Option<String>,
}

impl<'a> From<&'a Route> for LegacyRoutePreHsts<'a> {
    fn from(route: &'a Route) -> Self {
        Self {
            hostname: &route.hostname,
            host_type: route.host_type,
            scheme: route.scheme,
            upstream_host: &route.upstream_host,
            upstream_port: route.upstream_port,
            load_balance: &route.load_balance,
            redirect: &route.redirect,
            access_list: &route.access_list,
            websockets: route.websockets,
            block_exploits: route.block_exploits,
            certificate: &route.certificate,
            force_https: route.force_https,
            custom_config: &route.custom_config,
        }
    }
}

#[derive(Serialize)]
struct LegacyBodyV1<'a> {
    version: u32,
    revision: &'a RevisionId,
    built_at: OffsetDateTime,
    routes: std::collections::BTreeMap<&'a str, LegacyRoutePreHsts<'a>>,
}

#[derive(Serialize)]
struct LegacyBodyV2<'a> {
    version: u32,
    revision: &'a RevisionId,
    built_at: OffsetDateTime,
    routes: std::collections::BTreeMap<&'a str, LegacyRoutePreHsts<'a>>,
    streams: &'a [StreamRoute],
    access_lists: &'a std::collections::BTreeMap<String, AccessList>,
}

/// Returns `true` if `raw_json` represents an unmodified pre-`hsts` snapshot
/// whose checksum matches the legacy serialized layout byte-for-byte.
pub(super) fn verify_legacy_pre_hsts(snapshot: &Snapshot, raw_json: &[u8]) -> Result<()> {
    let raw: serde_json::Value = serde_json::from_slice(raw_json)
        .map_err(|_| invalid("snapshot checksum does not match its contents"))?;
    let Some(raw_routes) = raw.get("routes").and_then(serde_json::Value::as_object) else {
        return Err(invalid("snapshot checksum does not match its contents"));
    };

    // Only accept the pre-`hsts` layout when every route in the raw JSON omits `hsts`
    // and matches the deserialized route count (rejects injecting or stripping `hsts`).
    let all_omit_hsts = raw_routes.len() == snapshot.routes.len()
        && raw_routes
            .values()
            .all(|val| val.as_object().is_some_and(|obj| !obj.contains_key("hsts")));
    if !all_omit_hsts {
        return Err(invalid("snapshot checksum does not match its contents"));
    }

    let routes = snapshot
        .routes
        .iter()
        .map(|(k, v)| (k.as_str(), LegacyRoutePreHsts::from(v)))
        .collect();
    let encoded = if snapshot.version == 1 {
        serde_json::to_vec(&LegacyBodyV1 {
            version: snapshot.version,
            revision: &snapshot.revision,
            built_at: snapshot.built_at,
            routes,
        })
        .unwrap_or_default()
    } else {
        serde_json::to_vec(&LegacyBodyV2 {
            version: snapshot.version,
            revision: &snapshot.revision,
            built_at: snapshot.built_at,
            routes,
            streams: &snapshot.streams,
            access_lists: &snapshot.access_lists,
        })
        .unwrap_or_default()
    };

    if hex::encode(Sha256::digest(&encoded)) == snapshot.checksum {
        Ok(())
    } else {
        Err(invalid("snapshot checksum does not match its contents"))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::hostname::Hostname;
    use crate::revision::{ProxyHost, RevisionPayload};
    use crate::upstream::Upstream;

    fn build_legacy_json(version: u32, hsts_value: Option<bool>, custom_config: Option<&str>) -> Vec<u8> {
        let mut h = ProxyHost::proxy(
            Hostname::parse("app.example.com").unwrap(),
            Upstream::parse("http://203.0.113.10:8080").unwrap(),
        );
        h.custom_config = custom_config.map(str::to_string);
        let mut snap = Snapshot::build(
            &RevisionId::new("rev_abcdef012345").unwrap(),
            &RevisionPayload::new(vec![h]),
            OffsetDateTime::UNIX_EPOCH,
        );
        snap.version = version;

        let routes = snap
            .routes
            .iter()
            .map(|(k, v)| (k.as_str(), LegacyRoutePreHsts::from(v)))
            .collect();
        let encoded = if version == 1 {
            serde_json::to_vec(&LegacyBodyV1 {
                version,
                revision: &snap.revision,
                built_at: snap.built_at,
                routes,
            })
            .unwrap()
        } else {
            serde_json::to_vec(&LegacyBodyV2 {
                version,
                revision: &snap.revision,
                built_at: snap.built_at,
                routes,
                streams: &snap.streams,
                access_lists: &snap.access_lists,
            })
            .unwrap()
        };
        snap.checksum = hex::encode(Sha256::digest(&encoded));

        let mut value = serde_json::to_value(&snap).unwrap();
        let route_obj = value["routes"]["app.example.com"].as_object_mut().unwrap();
        match hsts_value {
            Some(v) => {
                route_obj.insert("hsts".to_string(), serde_json::Value::Bool(v));
            }
            None => {
                route_obj.remove("hsts");
            }
        }
        serde_json::to_vec(&value).unwrap()
    }

    #[test]
    fn legacy_v2_without_hsts_should_pass_verify_json_bytes() {
        let raw = build_legacy_json(2, None, None);
        let snap: Snapshot = serde_json::from_slice(&raw).unwrap();
        assert!(snap.verify().is_err(), "strict verify expects current schema");
        assert!(snap.verify_json_bytes(&raw).is_ok());
    }

    #[test]
    fn legacy_v1_without_hsts_should_pass_verify_json_bytes() {
        let raw = build_legacy_json(1, None, None);
        let snap: Snapshot = serde_json::from_slice(&raw).unwrap();
        assert!(snap.verify_json_bytes(&raw).is_ok());
    }

    #[test]
    fn legacy_without_hsts_with_custom_config_should_pass() {
        let raw = build_legacy_json(2, None, Some("add_header X-Test 1;"));
        let snap: Snapshot = serde_json::from_slice(&raw).unwrap();
        assert!(snap.verify_json_bytes(&raw).is_ok());
    }

    #[test]
    fn legacy_with_injected_hsts_should_be_rejected() {
        let injected_true = build_legacy_json(2, Some(true), None);
        let snap_true: Snapshot = serde_json::from_slice(&injected_true).unwrap();
        assert!(snap_true.verify_json_bytes(&injected_true).is_err());

        let injected_false = build_legacy_json(2, Some(false), None);
        let snap_false: Snapshot = serde_json::from_slice(&injected_false).unwrap();
        assert!(snap_false.verify_json_bytes(&injected_false).is_err());
    }

    #[test]
    fn legacy_with_tampered_upstream_should_be_rejected() {
        let raw = build_legacy_json(2, None, None);
        let tampered = String::from_utf8(raw)
            .unwrap()
            .replace("203.0.113.10", "198.51.100.10")
            .into_bytes();
        let snap: Snapshot = serde_json::from_slice(&tampered).unwrap();
        assert!(snap.verify_json_bytes(&tampered).is_err());
    }

    #[test]
    fn current_snapshot_with_hsts_stripped_should_be_rejected() {
        let mut h = ProxyHost::proxy(
            Hostname::parse("app.example.com").unwrap(),
            Upstream::parse("http://203.0.113.10:8080").unwrap(),
        );
        h.hsts = true;
        let snap = Snapshot::build(
            &RevisionId::new("rev_012345abcdef").unwrap(),
            &RevisionPayload::new(vec![h]),
            OffsetDateTime::UNIX_EPOCH,
        );
        let mut value = serde_json::to_value(&snap).unwrap();
        value["routes"]["app.example.com"]
            .as_object_mut()
            .unwrap()
            .remove("hsts");
        let stripped = serde_json::to_vec(&value).unwrap();
        let decoded: Snapshot = serde_json::from_slice(&stripped).unwrap();
        assert!(decoded.verify_json_bytes(&stripped).is_err());
    }
}
