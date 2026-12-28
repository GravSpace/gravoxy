//! Shared HTTP header sanitization and URI helpers used across the data plane.

#[cfg(test)]
use std::net::SocketAddr;

#[cfg(test)]
use http::header::{HeaderValue, AUTHORIZATION, HOST};
use http::header::{CONNECTION, UPGRADE};
use http::{HeaderMap, StatusCode, Uri};

use super::error_page::{plain, ProxyBody};
use http::Response;

/// Forwarding headers stripped from untrusted client requests before re-injecting.
pub(crate) const FORWARDING_HEADERS: &[&str] = &[
    "forwarded",
    "x-forwarded-for",
    "x-forwarded-host",
    "x-forwarded-proto",
    "x-forwarded-port",
    "x-real-ip",
];

/// Hop-by-hop headers stripped before forwarding upstream.
pub(crate) const HOP_BY_HOP: &[&str] = &[
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

/// Extract origin-form path and query from a URI, defaulting to `"/"`.
pub(crate) fn origin_form(uri: &Uri) -> String {
    uri.path_and_query()
        .map(|pq| pq.as_str().to_string())
        .unwrap_or_else(|| "/".to_string())
}

/// Set the outgoing `Host` header to the upstream authority.
#[cfg(test)]
pub(crate) fn set_host(headers: &mut HeaderMap, authority: &str) {
    if let Ok(value) = HeaderValue::from_str(authority) {
        headers.insert(HOST, value);
    }
}

/// Set `X-Forwarded-Host` from the sanitized client `Host` authority.
#[cfg(test)]
pub(crate) fn set_forwarded_host(headers: &mut HeaderMap, client_host: &str) {
    let trimmed = client_host.trim();
    if trimmed.is_empty() {
        return;
    }
    if let Ok(value) = HeaderValue::from_str(trimmed) {
        headers.insert("x-forwarded-host", value);
    }
}

/// Check whether request headers represent a WebSocket upgrade handshake.
pub(crate) fn is_websocket_upgrade(headers: &HeaderMap) -> bool {
    let upgrade = headers
        .get(UPGRADE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("websocket"));
    let conn = headers
        .get(CONNECTION)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.to_ascii_lowercase().contains("upgrade"));
    upgrade && conn
}

#[cfg(test)]
pub(crate) fn sanitize_headers(headers: &mut HeaderMap, peer: SocketAddr) {
    sanitize_headers_with_opts(headers, peer, false, false, false);
}

/// Strip untrusted forwarding and hop-by-hop headers, then inject peer forwarding metadata.
#[cfg(test)]
pub(crate) fn sanitize_headers_with_opts(
    headers: &mut HeaderMap,
    peer: SocketAddr,
    is_tls_client: bool,
    strip_auth: bool,
    keep_ws_upgrade: bool,
) {
    for name in FORWARDING_HEADERS {
        headers.remove(*name);
    }
    for name in HOP_BY_HOP {
        if keep_ws_upgrade && (*name == "connection" || *name == "upgrade") {
            continue;
        }
        headers.remove(*name);
    }
    if strip_auth {
        headers.remove(AUTHORIZATION);
    }
    if let Ok(value) = HeaderValue::from_str(&peer.ip().to_string()) {
        headers.insert("x-forwarded-for", value);
    }
    headers.insert(
        "x-forwarded-proto",
        HeaderValue::from_static(if is_tls_client { "https" } else { "http" }),
    );
}

/// Shorthand for a plain-text HTTP response.
pub(crate) fn text(status: StatusCode, body: &str) -> Response<ProxyBody> {
    plain(status, body)
}
