//! Thin proxy telemetry bridge and runtime unknown-host responder.

use std::net::{IpAddr, SocketAddr};
use std::time::Instant;

use hyper::header::{HeaderValue, LOCATION, ORIGIN, REFERER, USER_AGENT};
use hyper::{HeaderMap, Response, StatusCode};
use time::OffsetDateTime;

use crate::analytics::privacy::{
    classify_ip_scope, extract_referer_host, format_stored_ip, resolve_client_ip, split_path_query,
    truncate_utf8,
};
use crate::analytics::ua::parse_user_agent;
use crate::analytics::AccessEvent;
use crate::store::settings::UnknownHostBehavior;

use super::error_page::ProxyBody;
use super::{http_helpers, ProxyState};

/// Lightweight snapshot of request metadata captured before forwarding.
pub struct RequestMeta {
    pub started: Instant,
    pub is_tls: bool,
    pub client_ip: IpAddr,
    pub method: String,
    pub host: String,
    pub path_and_query: String,
    pub user_agent: Option<String>,
    pub referer: Option<String>,
    pub origin: Option<String>,
}

impl RequestMeta {
    /// Capture only the metadata needed for analytics and security attribution.
    ///
    /// Resolves `client_ip` once against `trusted_proxies` without cloning headers.
    pub fn capture(
        state: &ProxyState,
        peer: SocketAddr,
        is_tls: bool,
        method: &hyper::Method,
        host: &str,
        path_and_query: &str,
        raw_headers: &HeaderMap,
    ) -> Self {
        let trusted = state.runtime_policy.trusted_proxies();
        let client_ip = resolve_client_ip(peer.ip(), raw_headers, &trusted);
        let log_enabled = state.runtime_settings.access_log_enabled();
        let (user_agent, referer, origin) = if log_enabled {
            (
                trimmed_header(raw_headers, &USER_AGENT),
                trimmed_header(raw_headers, &REFERER),
                trimmed_header(raw_headers, &ORIGIN),
            )
        } else {
            (None, None, None)
        };
        Self {
            started: Instant::now(),
            is_tls,
            client_ip,
            method: truncate_utf8(method.as_str(), 16),
            host: truncate_utf8(host.trim().to_ascii_lowercase().as_str(), 128),
            path_and_query: path_and_query.to_string(),
            user_agent,
            referer,
            origin,
        }
    }
}

fn trimmed_header(headers: &HeaderMap, name: &hyper::header::HeaderName) -> Option<String> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Outcome metadata for one emitted proxy access event.
pub struct EmitOutcome<'a> {
    pub status: u16,
    pub outcome: &'static str,
    pub actor: &'a str,
    pub upstream: Option<String>,
    pub resp_bytes: usize,
    pub acl_id: Option<String>,
}

/// Emit a redacted [`AccessEvent`] into the non-blocking sink if access logging is enabled.
pub fn emit(state: &ProxyState, meta: &RequestMeta, out: EmitOutcome<'_>) {
    if !state.runtime_settings.access_log_enabled() {
        return;
    }

    state.analytics.record_with(|| {
        let now = OffsetDateTime::now_utc();
        let real_ip = meta.client_ip;
        let ip_scope = classify_ip_scope(real_ip);
        let anonymize = state.runtime_settings.anonymize_ip();
        let stored_ip = format_stored_ip(real_ip, anonymize);
        let geo = state.geo.lookup(real_ip);

        let (path, query_redacted) = split_path_query(&meta.path_and_query);
        let ua_raw = meta.user_agent.as_deref();
        let agent = parse_user_agent(ua_raw);

        let referer = meta.referer.as_deref().map(|s| truncate_utf8(s, 384));
        let referer_host = referer.as_deref().and_then(extract_referer_host);
        let origin = meta.origin.as_deref().map(|s| truncate_utf8(s, 192));

        AccessEvent {
            ts: now.unix_timestamp(),
            // Deferred to background writer `flush_batch` to keep RFC3339 off the hot path.
            created_at: String::new(),
            client_ip: stored_ip,
            ip_scope,
            country: geo.country,
            city: geo.city,
            asn: geo.asn,
            asn_org: geo.asn_org,
            actor: truncate_utf8(out.actor, 64),
            host: if meta.host.is_empty() {
                "(none)".to_string()
            } else {
                meta.host.clone()
            },
            method: meta.method.clone(),
            path,
            query_redacted,
            status: out.status,
            outcome: out.outcome,
            scheme: if meta.is_tls { "https" } else { "http" },
            upstream: out.upstream,
            latency_ms: i64::try_from(meta.started.elapsed().as_millis()).unwrap_or(i64::MAX),
            resp_bytes: i64::try_from(out.resp_bytes).unwrap_or(i64::MAX),
            origin,
            referer_host,
            referer,
            user_agent: ua_raw.map(|s| truncate_utf8(s, 384)),
            agent_kind: agent.kind,
            agent_name: agent.name,
            os_name: agent.os,
            acl_id: out.acl_id,
        }
    });
}

/// Apply the persisted `default_unknown_host` setting without hitting DB.
pub fn unknown_host_response(state: &ProxyState, path_and_query: &str) -> (Response<ProxyBody>, &'static str) {
    let (behavior, redirect_url) = state.runtime_settings.unknown_host_action();
    match behavior {
        UnknownHostBehavior::Unavailable => (
            http_helpers::text(StatusCode::SERVICE_UNAVAILABLE, "service unavailable"),
            "unknown_unavailable",
        ),
        UnknownHostBehavior::Redirect if !redirect_url.is_empty() => {
            let base = redirect_url.trim_end_matches('/');
            let suffix = if path_and_query != "/" { path_and_query } else { "" };
            let target = format!("{base}{suffix}");
            let mut resp = http_helpers::text(StatusCode::TEMPORARY_REDIRECT, "");
            if let Ok(val) = HeaderValue::from_str(&target) {
                resp.headers_mut().insert(LOCATION, val);
                return (resp, "redirect");
            }
            (http_helpers::text(StatusCode::NOT_FOUND, "not found"), "not_found")
        }
        _ => (http_helpers::text(StatusCode::NOT_FOUND, "not found"), "not_found"),
    }
}
