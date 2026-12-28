//! Revision payload deserialization and validation helpers.

use gravoxy_core::error::Error;
use gravoxy_core::ids::{AccessListId, CertificateId, StreamId};
use gravoxy_core::load_balance::{LbStrategy, LoadBalanceConfig, UpstreamTarget};
use gravoxy_core::revision::{validate_payload, ProxyHost, RevisionPayload, ValidationContext};
use gravoxy_core::routing::{HostType, RedirectConfig};
use gravoxy_core::stream::StreamRoute;
use gravoxy_core::{Hostname, Upstream};
use serde::Deserialize;
use time::OffsetDateTime;

use crate::store;
use crate::store::access_lists::list_access_lists;

use super::super::{correlated, internal, ApiError, AppState};

#[derive(Deserialize)]
pub struct CreateRevisionBody {
    pub base: Option<String>,
    pub hosts: Vec<HostInput>,
    #[serde(default)]
    pub streams: Vec<StreamInput>,
}

#[derive(Deserialize)]
pub(crate) struct TargetInput {
    pub upstream: String,
    #[serde(default = "default_weight")]
    pub weight: u16,
}

const fn default_weight() -> u16 {
    1
}

#[derive(Deserialize)]
pub(crate) struct LoadBalanceInput {
    #[serde(default)]
    pub strategy: LbStrategy,
    pub targets: Vec<TargetInput>,
    #[serde(default = "default_cooldown")]
    pub fail_cooldown_secs: u64,
}

const fn default_cooldown() -> u64 {
    15
}

#[derive(Deserialize)]
pub(crate) struct HostInput {
    pub hostname: String,
    #[serde(default)]
    pub host_type: HostType,
    #[serde(default)]
    pub upstream: String,
    #[serde(default)]
    pub load_balance: Option<LoadBalanceInput>,
    #[serde(default)]
    pub redirect: Option<RedirectConfig>,
    #[serde(default)]
    pub access_list: Option<String>,
    #[serde(default)]
    pub websockets: bool,
    #[serde(default)]
    pub block_exploits: bool,
    pub certificate: Option<String>,
    #[serde(default)]
    pub force_https: bool,
    #[serde(default)]
    pub hsts: bool,
    #[serde(default)]
    pub custom_config: Option<String>,
    #[serde(default = "true_by_default")]
    pub enabled: bool,
}

#[derive(Deserialize)]
pub(crate) struct StreamInput {
    pub listen_port: u16,
    pub upstream_host: String,
    pub upstream_port: u16,
    #[serde(default = "true_by_default")]
    pub tcp: bool,
    #[serde(default)]
    pub udp: bool,
    #[serde(default = "true_by_default")]
    pub enabled: bool,
}

const fn true_by_default() -> bool {
    true
}

#[cfg(test)]
pub(crate) fn build_payload(hosts: &[HostInput]) -> Result<RevisionPayload, Error> {
    build_payload_with_streams(hosts, &[], Vec::new())
}

pub(crate) fn build_payload_with_streams(
    hosts: &[HostInput],
    streams: &[StreamInput],
    access_lists: Vec<gravoxy_core::AccessList>,
) -> Result<RevisionPayload, Error> {
    let mut out = Vec::with_capacity(hosts.len());
    for input in hosts {
        let hostname = Hostname::parse(&input.hostname)?;
        let load_balance = match &input.load_balance {
            Some(lb) => {
                let mut targets = Vec::with_capacity(lb.targets.len());
                for t in &lb.targets {
                    targets.push(UpstreamTarget {
                        upstream: Upstream::parse(&t.upstream)?,
                        weight: t.weight,
                    });
                }
                Some(LoadBalanceConfig {
                    strategy: lb.strategy,
                    targets,
                    fail_cooldown_secs: lb.fail_cooldown_secs,
                })
            }
            None => None,
        };
        let upstream = if !input.upstream.trim().is_empty() {
            Some(Upstream::parse(&input.upstream)?)
        } else {
            None
        };
        let mut host = ProxyHost::proxy(
            hostname,
            upstream.clone().unwrap_or_else(|| Upstream {
                scheme: gravoxy_core::Scheme::Http,
                host: "placeholder.invalid".to_string(),
                port: 80,
            }),
        );
        host.host_type = input.host_type;
        host.upstream = upstream;
        host.load_balance = load_balance;
        host.redirect = input.redirect.clone();
        host.access_list = input
            .access_list
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(AccessListId::new)
            .transpose()?;
        host.websockets = input.websockets;
        host.block_exploits = input.block_exploits;
        host.certificate = input
            .certificate
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(CertificateId::new)
            .transpose()?;
        host.force_https = input.force_https;
        host.hsts = input.hsts;
        host.custom_config = input
            .custom_config
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(ToString::to_string);
        host.enabled = input.enabled;
        out.push(host);
    }

    let stream_routes = streams
        .iter()
        .map(|s| StreamRoute {
            id: StreamId::generate(),
            listen_port: s.listen_port,
            upstream_host: s.upstream_host.trim().to_ascii_lowercase(),
            upstream_port: s.upstream_port,
            tcp: s.tcp,
            udp: s.udp,
            enabled: s.enabled,
        })
        .collect();

    Ok(RevisionPayload {
        hosts: out,
        streams: stream_routes,
        access_lists,
    })
}

pub(crate) async fn revalidate(
    state: &AppState,
    payload: &RevisionPayload,
    now: OffsetDateTime,
    correlation: &str,
) -> Result<(), ApiError> {
    let certificates = store::list_certificates(&state.db).await.map_err(internal)?;
    let acls = if payload.access_lists.is_empty() {
        list_access_lists(&state.db).await.map_err(internal)?
    } else {
        payload.access_lists.clone()
    };
    let resolver = state.resolver.clone();
    let policy_snap = state.runtime_policy.snapshot();
    let ctx = ValidationContext {
        certificates: &certificates,
        policy: &policy_snap.upstream_policy,
        stream_ports: Some(&policy_snap.stream_ports),
        access_lists: &acls,
        resolved: resolver.as_ref(),
        now,
    };
    validate_payload(payload, &ctx).map_err(|err| correlated(err, correlation))
}
