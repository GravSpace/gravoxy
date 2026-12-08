//! Origin verification for browser-initiated requests (SEC-02).

use axum::http::{header, HeaderMap};

/// Validate whether a browser `Origin` header is allowed for a mutation or sign-in.
///
/// Requests without an `Origin` header (e.g. non-browser CLI callers) pass this check and
/// remain protected by session cookies, CSRF headers, and loopback gates where applicable.
///
/// When `explicit` is true (`GRAVOXY_ALLOWED_ORIGINS` was explicitly set), only listed
/// origins are permitted. Otherwise, loopback aliases and HTTP/HTTPS same-origin requests
/// whose `Origin` authority matches `Host` or a reverse-proxy `X-Forwarded-Host` (with
/// matching `X-Forwarded-Proto`) are accepted, while cross-origin and `"null"` origins fail.
pub(crate) fn check_origin(headers: &HeaderMap, allowed: &[String], explicit: bool) -> bool {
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

    if !explicit && is_same_host_origin(headers, origin) {
        return true;
    }

    tracing::warn!(origin, "rejected request origin");
    false
}

fn is_same_host_origin(headers: &HeaderMap, origin: &str) -> bool {
    let Some((scheme, authority)) = parse_http_origin(origin) else {
        return false;
    };

    if let Some(host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) {
        if authority_matches(scheme, authority, host.trim()) {
            return true;
        }
    }

    if let Some(xf_host) = first_header_token(headers, "x-forwarded-host") {
        let proto_ok = match first_header_token(headers, "x-forwarded-proto") {
            Some(proto) => proto.eq_ignore_ascii_case(scheme),
            None => true,
        };
        if proto_ok && authority_matches(scheme, authority, xf_host) {
            return true;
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
