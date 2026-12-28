//! Thin proxy telemetry bridge and runtime unknown-host responder.

use std::net::SocketAddr;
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
use super::{forward, ProxyState};

/// Lightweight snapshot of request metadata captured before forwarding.
pub struct RequestMeta {
    pub started: Instant,
    pub peer: SocketAddr,
    pub is_tls: bool,
    pub method: String,
    pub host: String,
    pub path_and_query: String,
    pub headers: HeaderMap,
}

impl RequestMeta {
    /// Capture only the metadata needed for analytics and security attribution.
    pub fn capture(
        peer: SocketAddr,
        is_tls: bool,
        method: &hyper::Method,
        host: &str,
        path_and_query: &str,
        raw_headers: &HeaderMap,
    ) -> Self {
        let mut headers = HeaderMap::new();
        for name in [
            USER_AGENT.as_str(),
            REFERER.as_str(),
            ORIGIN.as_str(),
            "cf-connecting-ip",
            "x-forwarded-for",
            "x-real-ip",
        ] {
            if let Some(val) = raw_headers.get(name) {
                if let Ok(key) = hyper::header::HeaderName::from_bytes(name.as_bytes()) {
                    headers.insert(key, val.clone());
                }
            }
        }
        Self {
            started: Instant::now(),
            peer,
            is_tls,
            method: truncate_utf8(method.as_str(), 16),
            host: truncate_utf8(host.trim().to_ascii_lowercase().as_str(), 128),
            path_and_query: path_and_query.to_string(),
            headers,
        }
    }

    /// Resolve the real client IP honoring `GRAVOXY_TRUSTED_PROXIES`.
    pub fn client_ip(&self, state: &ProxyState) -> std::net::IpAddr {
        let trusted = state.runtime_policy.trusted_proxies();
        resolve_client_ip(self.peer.ip(), &self.headers, &trusted)
    }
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

/// Shorthand for emitting a non-forwarded outcome without upstream or body bytes.
pub fn emit_status(
    state: &ProxyState,
    meta: &RequestMeta,
    status: u16,
    outcome: &'static str,
    actor: &str,
    acl_id: Option<String>,
) {
    emit(
        state,
        meta,
        EmitOutcome {
            status,
            outcome,
            actor,
            upstream: None,
            resp_bytes: 0,
            acl_id,
        },
    );
}

/// Emit a redacted [`AccessEvent`] into the non-blocking sink if access logging is enabled.
pub fn emit(state: &ProxyState, meta: &RequestMeta, out: EmitOutcome<'_>) {
    if !state.runtime_settings.access_log_enabled() {
        return;
    }

    let now = OffsetDateTime::now_utc();
    let real_ip = meta.client_ip(state);
    let ip_scope = classify_ip_scope(real_ip);
    let anonymize = state.runtime_settings.anonymize_ip();
    let stored_ip = format_stored_ip(real_ip, anonymize);
    let geo = state.geo.lookup(real_ip);

    let (path, query_redacted) = split_path_query(&meta.path_and_query);
    let ua_raw = meta
        .headers
        .get(USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let agent = parse_user_agent(ua_raw);

    let referer = meta
        .headers
        .get(REFERER)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| truncate_utf8(s, 384));
    let referer_host = referer.as_deref().and_then(extract_referer_host);
    let origin = meta
        .headers
        .get(ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| truncate_utf8(s, 192));

    let event = AccessEvent {
        ts: now.unix_timestamp(),
        created_at: now
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default(),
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
    };
    state.analytics.record(event);
}

/// Apply the persisted `default_unknown_host` setting without hitting DB.
pub fn unknown_host_response(state: &ProxyState, path_and_query: &str) -> (Response<ProxyBody>, &'static str) {
    let (behavior, redirect_url) = state.runtime_settings.unknown_host_action();
    match behavior {
        UnknownHostBehavior::Unavailable => (
            forward::text(StatusCode::SERVICE_UNAVAILABLE, "service unavailable"),
            "unknown_unavailable",
        ),
        UnknownHostBehavior::Redirect if !redirect_url.is_empty() => {
            let base = redirect_url.trim_end_matches('/');
            let suffix = if path_and_query != "/" { path_and_query } else { "" };
            let target = format!("{base}{suffix}");
            let mut resp = forward::text(StatusCode::TEMPORARY_REDIRECT, "");
            if let Ok(val) = HeaderValue::from_str(&target) {
                resp.headers_mut().insert(LOCATION, val);
                return (resp, "redirect");
            }
            (forward::text(StatusCode::NOT_FOUND, "not found"), "not_found")
        }
        _ => (forward::text(StatusCode::NOT_FOUND, "not found"), "not_found"),
    }
}
