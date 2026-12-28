//! Thin proxy telemetry bridge and runtime unknown-host responder.

use std::borrow::Cow;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Instant;

use hyper::header::{HeaderValue, LOCATION, ORIGIN, REFERER, USER_AGENT};
use hyper::{HeaderMap, Response, StatusCode};
use time::OffsetDateTime;

use crate::analytics::privacy::{resolve_client_ip, truncate_utf8};
use crate::analytics::raw::RawAccessEvent;
use crate::store::settings::UnknownHostBehavior;

use super::error_page::ProxyBody;
use super::{http_helpers, ProxyState};

/// Lightweight snapshot of request metadata captured before forwarding.
pub struct RequestMeta {
    pub started: Instant,
    pub is_tls: bool,
    pub client_ip: IpAddr,
    pub method: Cow<'static, str>,
    pub host: Arc<str>,
    pub path_and_query: String,
    pub user_agent: Option<String>,
    pub referer: Option<String>,
    pub origin: Option<String>,
}

fn method_cow(method: &hyper::Method) -> Cow<'static, str> {
    match method.as_str() {
        "GET" => Cow::Borrowed("GET"),
        "POST" => Cow::Borrowed("POST"),
        "PUT" => Cow::Borrowed("PUT"),
        "DELETE" => Cow::Borrowed("DELETE"),
        "HEAD" => Cow::Borrowed("HEAD"),
        "OPTIONS" => Cow::Borrowed("OPTIONS"),
        "PATCH" => Cow::Borrowed("PATCH"),
        other => Cow::Owned(truncate_utf8(other, 16)),
    }
}

fn normalize_host(raw: &str) -> Arc<str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Arc::from("");
    }
    if trimmed.bytes().all(|b| !b.is_ascii_uppercase()) {
        if trimmed.len() <= 128 {
            return Arc::from(trimmed);
        }
        return Arc::from(truncate_utf8(trimmed, 128));
    }
    let lower = trimmed.to_ascii_lowercase();
    Arc::from(truncate_utf8(&lower, 128))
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
        let client_ip = state
            .runtime_policy
            .with_trusted_proxies(|trusted| resolve_client_ip(peer.ip(), raw_headers, trusted));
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
            method: method_cow(method),
            host: normalize_host(host),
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
    pub upstream: Option<Arc<str>>,
    pub resp_bytes: usize,
    pub acl_id: Option<String>,
}

/// Emit a raw event into the non-blocking sink; parsing runs on the background writer.
pub fn emit(state: &ProxyState, meta: &RequestMeta, out: EmitOutcome<'_>) {
    if !state.runtime_settings.access_log_enabled() {
        return;
    }

    state.analytics.record_with(|| RawAccessEvent {
        ts: OffsetDateTime::now_utc().unix_timestamp(),
        client_ip: meta.client_ip,
        anonymize_ip: state.runtime_settings.anonymize_ip(),
        actor: out.actor.to_string(),
        host: Arc::clone(&meta.host),
        method: meta.method.clone(),
        path_and_query: meta.path_and_query.clone(),
        status: out.status,
        outcome: out.outcome,
        scheme: if meta.is_tls { "https" } else { "http" },
        upstream: out.upstream,
        latency_ms: i64::try_from(meta.started.elapsed().as_millis()).unwrap_or(i64::MAX),
        resp_bytes: i64::try_from(out.resp_bytes).unwrap_or(i64::MAX),
        user_agent: meta.user_agent.clone(),
        referer: meta.referer.clone(),
        origin: meta.origin.clone(),
        acl_id: out.acl_id,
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
