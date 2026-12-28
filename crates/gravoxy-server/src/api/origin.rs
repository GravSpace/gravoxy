//! Origin verification for browser-initiated requests (SEC-02).

use std::net::{IpAddr, SocketAddr};

use axum::body::Body;
use axum::extract::{ConnectInfo, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, Request};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use gravoxy_core::error::{Code, Error};
use gravoxy_core::policy::Network;

use crate::config::CookieSecureMode;

use super::{correlated, new_correlation, AppState};

pub(crate) fn is_trusted_proxy(peer_ip: IpAddr, trusted: &[Network]) -> bool {
    !trusted.is_empty() && trusted.iter().any(|net| net.contains(peer_ip))
}

pub(crate) fn has_forwarding_headers(headers: &HeaderMap) -> bool {
    ["forwarded", "x-forwarded-for", "x-forwarded-host", "x-forwarded-proto", "x-real-ip", "cf-connecting-ip"]
        .iter()
        .any(|name| headers.contains_key(*name))
}

pub(crate) fn should_set_secure_cookie(
    mode: CookieSecureMode,
    admin_is_loopback: bool,
    peer_ip: IpAddr,
    headers: &HeaderMap,
    trusted: &[Network],
) -> bool {
    match mode {
        CookieSecureMode::Always => true,
        CookieSecureMode::Never => false,
        CookieSecureMode::Auto => {
            if !admin_is_loopback {
                return true;
            }
            is_trusted_proxy(peer_ip, trusted)
                && first_header_token(headers, "x-forwarded-proto")
                    .is_some_and(|p| p.eq_ignore_ascii_case("https"))
        }
    }
}

pub(crate) async fn security_headers(req: Request<Body>, next: Next) -> Response {
    let mut resp = next.run(req).await;
    let h = resp.headers_mut();
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("strict-origin-when-cross-origin"));
    h.insert(
        header::HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static("camera=(), microphone=(), geolocation=()"),
    );
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; script-src 'self'; font-src 'self' data:; connect-src 'self'; frame-ancestors 'none'; base-uri 'self'",
        ),
    );
    resp
}

/// Enforce `Origin` validation uniformly on all state-changing API routes,
/// honoring `X-Forwarded-Host`/`X-Forwarded-Proto` only from trusted proxies (S1).
pub(crate) async fn origin_guard(
    State(state): State<AppState>,
    req: Request<Body>,
    next: Next,
) -> Response {
    let method = req.method();
    if method != Method::GET && method != Method::HEAD && method != Method::OPTIONS {
        let peer_ip = req
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .map(|c| c.0.ip());
        let trust_forwarded = peer_ip.is_some_and(|ip| {
            is_trusted_proxy(ip, &state.runtime_policy.trusted_proxies())
        });
        let (allowed_origins, explicit_origins) = state.runtime_policy.origin_policy();
        if !check_origin(req.headers(), &allowed_origins, explicit_origins, trust_forwarded) {
            let correlation = new_correlation();
            return correlated(
                Error::new(Code::Forbidden, "request origin is not allowed"),
                &correlation,
            )
            .into_response();
        }
    }
    next.run(req).await
}

/// Validate whether a browser `Origin` header is allowed for a mutation or sign-in.
///
/// Requests without an `Origin` header (e.g. non-browser CLI callers) pass this check and
/// remain protected by session cookies, CSRF headers, and loopback gates where applicable.
///
/// When `explicit` is true (`GRAVOXY_ALLOWED_ORIGINS` was explicitly set), only listed
/// origins are permitted. Otherwise, HTTP/HTTPS same-origin requests matching `Host` are
/// accepted; `X-Forwarded-Host`/`X-Forwarded-Proto` are honored only when `trust_forwarded`
/// is true (peer is inside `GRAVOXY_TRUSTED_PROXIES`).
pub(crate) fn check_origin(
    headers: &HeaderMap,
    allowed: &[String],
    explicit: bool,
    trust_forwarded: bool,
) -> bool {
    let Some(raw_origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else {
        return true;
    };
    let origin = raw_origin.trim().trim_end_matches('/');
    if origin.is_empty() || origin.eq_ignore_ascii_case("null") {
        tracing::warn!(origin = raw_origin, "rejected empty or null origin");
        return false;
    }

    if allowed.iter().any(|candidate| {
        candidate
            .trim()
            .trim_end_matches('/')
            .eq_ignore_ascii_case(origin)
    }) {
        return true;
    }

    if !explicit && is_same_host_origin(headers, origin, trust_forwarded) {
        return true;
    }

    tracing::warn!(origin, "rejected request origin");
    false
}

fn is_same_host_origin(headers: &HeaderMap, origin: &str, trust_forwarded: bool) -> bool {
    let Some((scheme, authority)) = parse_http_origin(origin) else {
        return false;
    };

    if let Some(host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) {
        if authority_matches(scheme, authority, host.trim()) {
            return true;
        }
    }

    if trust_forwarded {
        if let Some(xf_host) = first_header_token(headers, "x-forwarded-host") {
            let proto_ok = match first_header_token(headers, "x-forwarded-proto") {
                Some(proto) => proto.eq_ignore_ascii_case(scheme),
                None => true,
            };
            if proto_ok && authority_matches(scheme, authority, xf_host) {
                return true;
            }
        }
    }

    false
}

fn first_header_token<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .and_then(|raw| raw.split(',').next())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn parse_http_origin(origin: &str) -> Option<(&str, &str)> {
    let (scheme, authority) = origin.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    if authority.is_empty()
        || authority.contains(['/', '?', '#', '@'])
        || authority.chars().any(char::is_whitespace)
    {
        return None;
    }
    Some((scheme, authority))
}

fn authority_matches(scheme: &str, origin_auth: &str, host_header: &str) -> bool {
    if host_header.is_empty()
        || host_header.contains(['/', '?', '#', '@'])
        || host_header.chars().any(char::is_whitespace)
    {
        return false;
    }
    if origin_auth.eq_ignore_ascii_case(host_header) {
        return true;
    }
    strip_default_port(scheme, origin_auth)
        .eq_ignore_ascii_case(strip_default_port(scheme, host_header))
}

fn strip_default_port<'a>(scheme: &str, authority: &'a str) -> &'a str {
    let default_suffix = if scheme.eq_ignore_ascii_case("https") {
        ":443"
    } else {
        ":80"
    };
    authority.strip_suffix(default_suffix).unwrap_or(authority)
}
