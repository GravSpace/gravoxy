//! The Pingora-backed proxy data plane.
//!
//! Reads routing decisions from an immutable [`Snapshot`] held in an `ArcSwap`,
//! handles ACME HTTP-01 challenges, Access Lists, Redirects, 404 hosts,
//! Load-Balanced upstreams with keep-alive pooling, WebSocket upgrades,
//! dynamic SNI TLS (OpenSSL), and hot-reloadable TCP/UDP streams.

pub mod access_control;
pub mod compiled_custom;
pub mod custom_apply;
pub mod custom_headers;
pub mod decision;
pub mod dns_cache;
pub mod error_page;
pub mod health_check;
pub mod http_helpers;
pub mod load_balancer;
pub mod log_sink;
pub mod pingora;
pub mod rate_limit;
pub mod stream;
pub mod telemetry;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use http::{Response, StatusCode};

use crate::acme::ChallengeRegistry;
use crate::analytics::geo::GeoResolver;
use crate::analytics::AnalyticsSink;
use crate::runtime_policy::RuntimePolicy;
use crate::runtime_settings::RuntimeSettings;
use crate::snapshot_store::SnapshotStore;

use dns_cache::DnsCache;
use error_page::ProxyBody;
use load_balancer::LbRuntime;
use log_sink::LogSink;
use rate_limit::RateLimiter;

/// Shared proxy state passed into Pingora request handlers.
#[derive(Clone)]
pub struct ProxyState {
    pub snapshots: Arc<SnapshotStore>,
    pub challenges: ChallengeRegistry,
    pub lb: Arc<LbRuntime>,
    pub dns_cache: Arc<DnsCache>,
    pub rate_limiter: Arc<RateLimiter>,
    pub logs: LogSink,
    pub analytics: AnalyticsSink,
    pub runtime_settings: Arc<RuntimeSettings>,
    pub runtime_policy: Arc<RuntimePolicy>,
    pub geo: Arc<GeoResolver>,
}

pub(crate) fn match_acme_challenge(
    path_and_query: &str,
    challenges: &ChallengeRegistry,
    logs: &LogSink,
    is_tls: bool,
) -> Option<Response<ProxyBody>> {
    let token = path_and_query.strip_prefix("/.well-known/acme-challenge/")?;
    let clean_token = token.split(['?', '#']).next().unwrap_or(token).trim();
    if clean_token.is_empty() {
        return None;
    }
    if let Some(key_auth) = challenges.get(clean_token) {
        logs.record(
            "acme",
            "info",
            &format!("served http-01 challenge token (tls={is_tls})"),
        );
        return Some(http_helpers::text(StatusCode::OK, &key_auth));
    }
    logs.record(
        "acme",
        "warn",
        &format!("received http-01 request for unknown token (tls={is_tls})"),
    );
    None
}
