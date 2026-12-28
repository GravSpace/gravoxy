//! Client IP trust handling, masking, query redaction, and safe truncation.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use gravoxy_core::policy::Network;
use hyper::HeaderMap;

const SENSITIVE_QUERY_KEYS: &[&str] = &[
    "token",
    "access_token",
    "refresh_token",
    "id_token",
    "key",
    "api_key",
    "apikey",
    "secret",
    "password",
    "passwd",
    "pwd",
    "code",
    "auth",
    "authorization",
    "sig",
    "signature",
    "session",
    "sid",
    "csrf",
    "jwt",
];

/// Resolve client IP using forwarding headers **only** when `peer_ip` matches
/// an operator-configured trusted proxy CIDR (SEC-04).
pub fn resolve_client_ip(peer_ip: IpAddr, headers: &HeaderMap, trusted: &[Network]) -> IpAddr {
    if trusted.is_empty() || !trusted.iter().any(|net| net.contains(peer_ip)) {
        return peer_ip;
    }

    if let Some(ip) = header_ip(headers, "cf-connecting-ip") {
        return ip;
    }
    if let Some(xff) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()) {
        for part in xff.split(',') {
            if let Ok(ip) = part.trim().parse::<IpAddr>() {
                return ip;
            }
        }
    }
    if let Some(ip) = header_ip(headers, "x-real-ip") {
        return ip;
    }
    peer_ip
}

fn header_ip(headers: &HeaderMap, name: &str) -> Option<IpAddr> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<IpAddr>().ok())
}

/// Classify IP address into `loopback`, `private`, or `public`.
pub fn classify_ip_scope(ip: IpAddr) -> &'static str {
    match ip {
        IpAddr::V4(v4) if v4.is_loopback() => "loopback",
        IpAddr::V4(v4) if is_private_v4(v4) => "private",
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => classify_ip_scope(IpAddr::V4(v4)),
            None if v6.is_loopback() => "loopback",
            None if is_private_v6(v6) => "private",
            None => "public",
        },
        IpAddr::V4(_) => "public",
    }
}

fn is_private_v4(ip: Ipv4Addr) -> bool {
    ip.is_private() || ip.is_link_local() || ip.is_unspecified()
}

fn is_private_v6(ip: Ipv6Addr) -> bool {
    let seg0 = ip.segments()[0];
    ip.is_unspecified() || (seg0 & 0xfe00) == 0xfc00 || (seg0 & 0xffc0) == 0xfe80
}

/// Format an IP address, optionally masking host bits (`/24` IPv4, `/48` IPv6).
pub fn format_stored_ip(ip: IpAddr, anonymize: bool) -> String {
    if !anonymize {
        return ip.to_string();
    }
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, c, _] = v4.octets();
            format!("{a}.{b}.{c}.0/24")
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                let [a, b, c, _] = v4.octets();
                return format!("{a}.{b}.{c}.0/24");
            }
            let [a, b, c, ..] = v6.segments();
            format!("{a:x}:{b:x}:{c:x}::/48")
        }
    }
}

/// Redact sensitive query parameter values and cap length.
pub fn redact_query(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parts: Vec<String> = trimmed
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|pair| match pair.split_once('=') {
            Some((k, v)) => {
                let key_l = k.to_ascii_lowercase();
                if SENSITIVE_QUERY_KEYS.iter().any(|s| *s == key_l) {
                    format!("{k}=[REDACTED]")
                } else {
                    format!("{k}={v}")
                }
            }
            None => pair.to_string(),
        })
        .collect();
    if parts.is_empty() {
        None
    } else {
        Some(truncate_utf8(&parts.join("&"), 256))
    }
}

/// Extract normalized host from a `Referer` header URL.
pub fn extract_referer_host(referer: &str) -> Option<String> {
    let trimmed = referer.trim();
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next()?.trim();
    if authority.is_empty() {
        return None;
    }
    let host = match authority.rsplit_once(':') {
        Some((h, _)) if !h.contains(':') => h,
        _ => authority,
    };
    let clean = host.trim_end_matches('.').to_ascii_lowercase();
    (!clean.is_empty()).then(|| truncate_utf8(&clean, 128))
}

/// Split `path_and_query` into `(path, redacted_query)` with safe length caps.
pub fn split_path_query(path_and_query: &str) -> (String, Option<String>) {
    let no_frag = path_and_query.split('#').next().unwrap_or(path_and_query);
    let (path, query) = match no_frag.split_once('?') {
        Some((p, q)) => (p, redact_query(q)),
        None => (no_frag, None),
    };
    let clean_path = if path.is_empty() { "/" } else { path };
    (truncate_utf8(clean_path, 256), query)
}

/// Truncate UTF-8 text cleanly on a character boundary.
pub fn truncate_utf8(input: &str, max_bytes: usize) -> String {
    if input.len() <= max_bytes {
        return input.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !input.is_char_boundary(end) {
        end -= 1;
    }
    input[..end].to_string()
}

/// Neutralize CSV formula injection (CWE-1236) before quoting a cell.
pub fn csv_escape(value: &str) -> String {
    let first = value.chars().next();
    let safe = matches!(first, Some('=' | '+' | '-' | '@' | '\t' | '\r'));
    let mut out = String::with_capacity(value.len() + 4);
    out.push('"');
    if safe {
        out.push('\'');
    }
    for ch in value.chars() {
        if ch == '"' {
            out.push('"');
        }
        out.push(ch);
    }
    out.push('"');
    out
}
