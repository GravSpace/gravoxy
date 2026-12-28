//! Runtime application of validated per-host custom configuration directives.

use std::net::IpAddr;
use std::time::Duration;

use gravoxy_core::access_list::evaluate_ip;
use gravoxy_core::custom_config::{parse_custom_config, CustomDirectives, DirectiveScope, RewriteRule};
use hyper::header::{HeaderName, HeaderValue};
use hyper::{HeaderMap, Uri};

/// Effective transport options passed to `forward::forward` for a single request.
#[derive(Debug, Clone)]
pub struct ForwardOptions {
    pub strip_auth: bool,
    pub websockets: bool,
    pub hsts: bool,
    pub connect_timeout: Duration,
    pub send_timeout: Duration,
    pub read_timeout: Duration,
    pub max_request_bytes: usize,
    pub max_response_bytes: usize,
    pub directives: Option<DirectiveScope>,
    pub rewritten_path: Option<String>,
    pub host_header: String,
    pub original_uri: String,
    pub client_ip: IpAddr,
}

impl ForwardOptions {
    pub fn defaults(
        strip_auth: bool,
        websockets: bool,
        hsts: bool,
        host_header: String,
        original_uri: String,
        client_ip: IpAddr,
    ) -> Self {
        Self {
            strip_auth,
            websockets,
            hsts,
            connect_timeout: Duration::from_secs(30),
            send_timeout: Duration::from_secs(30),
            read_timeout: Duration::from_secs(30),
            max_request_bytes: 16 * 1024 * 1024,
            max_response_bytes: 16 * 1024 * 1024,
            directives: None,
            rewritten_path: None,
            host_header,
            original_uri,
            client_ip,
        }
    }

    pub fn with_directives(mut self, scope: DirectiveScope, rewritten_path: Option<String>) -> Self {
        if let Some(secs) = scope.connect_timeout_secs {
            self.connect_timeout = Duration::from_secs(secs);
        }
        if let Some(secs) = scope.send_timeout_secs {
            self.send_timeout = Duration::from_secs(secs);
        }
        if let Some(secs) = scope.read_timeout_secs {
            self.read_timeout = Duration::from_secs(secs);
        }
        // `client_max_body_size` enforces incoming request body limit (Nginx semantics).
        if let Some(max) = scope.max_body_bytes {
            self.max_request_bytes = max;
        }
        if let Some(max) = scope.max_response_bytes {
            self.max_response_bytes = max;
        }
        self.directives = Some(scope);
        self.rewritten_path = rewritten_path;
        self
    }
}

/// Resolve custom directives using the pre-parsed snapshot cache when available.
pub fn resolve_scope(
    cached: Option<&CustomDirectives>,
    raw: Option<&str>,
    path_and_query: &str,
) -> Option<DirectiveScope> {
    if let Some(parsed) = cached {
        return Some(parsed.resolve_for_path(path_and_query));
    }
    let text = raw?.trim();
    if text.is_empty() {
        return None;
    }
    let parsed = parse_custom_config(text).ok()?;
    Some(parsed.resolve_for_path(path_and_query))
}

/// Check optional `allow`/`deny` rules from custom directives.
pub fn ip_allowed(scope: &DirectiveScope, client_ip: std::net::IpAddr) -> bool {
    if scope.ip_rules.is_empty() {
        return true;
    }
    evaluate_ip(client_ip, &scope.ip_rules).unwrap_or(false)
}

/// Apply literal prefix rewrite while preserving query string.
pub fn apply_rewrite(rule: &RewriteRule, path_and_query: &str) -> Option<String> {
    let (path, query) = match path_and_query.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (path_and_query, None),
    };
    let rest = if rule.prefix == "/" {
        path.strip_prefix('/')?
    } else if path == rule.prefix {
        ""
    } else {
        path.strip_prefix(&rule.prefix)?
    };
    let base = rule.replacement.trim_end_matches('/');
    let mut out = if rest.is_empty() {
        if base.is_empty() { "/".to_string() } else { base.to_string() }
    } else if rest.starts_with('/') {
        format!("{base}{rest}")
    } else {
        format!("{base}/{rest}")
    };
    if let Some(q) = query {
        out.push('?');
        out.push_str(q);
    }
    out.parse::<Uri>().ok()?;
    Some(out)
}

/// Apply `proxy_set_header` directives with safe variable expansion using resolved `client_ip`.
pub fn apply_request_headers(
    headers: &mut HeaderMap,
    scope: &DirectiveScope,
    client_ip: IpAddr,
    is_tls: bool,
    host_header: &str,
    original_uri: &str,
) {
    let scheme = if is_tls { "https" } else { "http" };
    let ip_str = client_ip.to_string();
    for (name, raw_val) in &scope.request_headers_set {
        let Ok(hdr_name) = HeaderName::from_bytes(name.as_bytes()) else { continue };
        let expanded = raw_val
            .replace("$remote_addr", &ip_str)
            .replace("$scheme", scheme)
            .replace("$host", host_header)
            .replace("$request_uri", original_uri);
        if let Ok(hdr_val) = HeaderValue::from_str(&expanded) {
            headers.insert(hdr_name, hdr_val);
        }
    }
}

/// Apply `remove_header` and `add_header` directives on the upstream response.
pub fn apply_response_headers(headers: &mut HeaderMap, scope: &DirectiveScope) {
    for name in &scope.remove_headers {
        if let Ok(hdr_name) = HeaderName::from_bytes(name.as_bytes()) {
            headers.remove(hdr_name);
        }
    }
    for (name, raw_val) in &scope.response_headers_add {
        let Ok(hdr_name) = HeaderName::from_bytes(name.as_bytes()) else { continue };
        if let Ok(hdr_val) = HeaderValue::from_str(raw_val) {
            headers.insert(hdr_name, hdr_val);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn apply_rewrite_should_swap_prefix_and_keep_query() {
        let rule = RewriteRule {
            prefix: "/api".to_string(),
            replacement: "/v2".to_string(),
        };
        assert_eq!(
            apply_rewrite(&rule, "/api/users?active=1").as_deref(),
            Some("/v2/users?active=1")
        );
        assert_eq!(apply_rewrite(&rule, "/api").as_deref(), Some("/v2"));
        assert_eq!(apply_rewrite(&rule, "/other").as_deref(), None);
    }

    #[test]
    fn apply_response_headers_should_remove_and_add() {
        let scope = DirectiveScope {
            remove_headers: vec!["server".to_string()],
            response_headers_add: vec![("x-proxy".to_string(), "gravoxy".to_string())],
            ..DirectiveScope::default()
        };
        let mut headers = HeaderMap::new();
        headers.insert("server", HeaderValue::from_static("upstream"));
        apply_response_headers(&mut headers, &scope);
        assert!(!headers.contains_key("server"));
        assert_eq!(headers.get("x-proxy").unwrap(), "gravoxy");
    }
}
