//! Request/response header, variable expansion, and method helpers for custom directives.

use std::net::IpAddr;

use gravoxy_core::custom_config::DirectiveScope;
use hyper::header::{HeaderName, HeaderValue, CONTENT_TYPE};
use hyper::{HeaderMap, Method, StatusCode};

pub(crate) const PRESERVED_WHEN_HEADERS_OFF: &[&str] = &[
    "host",
    "content-length",
    "content-type",
    "transfer-encoding",
    "x-forwarded-for",
    "x-forwarded-host",
    "x-forwarded-proto",
];

/// Request metadata used for safe Nginx-style variable expansion in `proxy_set_header`.
#[derive(Debug, Clone)]
pub struct RequestVarContext<'a> {
    pub client_ip: IpAddr,
    pub client_port: u16,
    pub is_tls: bool,
    pub host_header: &'a str,
    pub server_name: &'a str,
    pub original_uri: &'a str,
    pub method: &'a str,
    pub user_agent: &'a str,
}

/// Apply `proxy_pass_request_headers off` and `proxy_set_header` (empty value removes the header).
#[cfg(test)]
pub fn apply_request_headers(
    headers: &mut HeaderMap,
    scope: &DirectiveScope,
    ctx: &RequestVarContext<'_>,
) {
    if scope.pass_request_headers == Some(false) {
        let drop_names: Vec<HeaderName> = headers
            .keys()
            .filter(|k| !PRESERVED_WHEN_HEADERS_OFF.contains(&k.as_str()))
            .cloned()
            .collect();
        for name in drop_names {
            headers.remove(name);
        }
    }
    for (name, raw_val) in &scope.request_headers_set {
        let Ok(hdr_name) = HeaderName::from_bytes(name.as_bytes()) else { continue };
        if raw_val.is_empty() {
            headers.remove(hdr_name);
            continue;
        }
        let expanded = expand_vars(raw_val, ctx);
        if let Ok(hdr_val) = HeaderValue::from_str(&expanded) {
            headers.insert(hdr_name, hdr_val);
        }
    }
}

/// Override the outgoing upstream HTTP method when `proxy_method` is configured.
pub fn apply_proxy_method(method: &mut Method, scope: &DirectiveScope) {
    if let Some(raw) = &scope.proxy_method {
        if let Ok(parsed) = Method::from_bytes(raw.as_bytes()) {
            *method = parsed;
        }
    }
}

/// Apply `server_tokens`, `remove_header`/`proxy_hide_header`, `add_header [always]`, and `default_type`.
pub fn apply_response_headers(headers: &mut HeaderMap, scope: &DirectiveScope, status: StatusCode) {
    if scope.server_tokens == Some(false) {
        headers.remove("server");
        headers.remove("x-powered-by");
    }
    for name in &scope.remove_headers {
        if let Ok(hdr_name) = HeaderName::from_bytes(name.as_bytes()) {
            headers.remove(hdr_name);
        }
    }
    let is_error = status.is_client_error() || status.is_server_error();
    for (name, raw_val) in &scope.response_headers_add {
        if is_error && !scope.response_headers_always.iter().any(|h| h == name) {
            continue;
        }
        let Ok(hdr_name) = HeaderName::from_bytes(name.as_bytes()) else { continue };
        if let Ok(hdr_val) = HeaderValue::from_str(raw_val) {
            headers.insert(hdr_name, hdr_val);
        }
    }
    if let Some(mime) = &scope.default_type {
        if !headers.contains_key(CONTENT_TYPE) {
            if let Ok(val) = HeaderValue::from_str(mime) {
                headers.insert(CONTENT_TYPE, val);
            }
        }
    }
}

pub(crate) fn expand_vars(template: &str, ctx: &RequestVarContext<'_>) -> String {
    if !template.contains('$') {
        return template.to_string();
    }
    let (uri, args) = ctx
        .original_uri
        .split_once('?')
        .unwrap_or((ctx.original_uri, ""));
    let ip_str = ctx.client_ip.to_string();
    let port_str = ctx.client_port.to_string();
    let scheme = if ctx.is_tls { "https" } else { "http" };
    template
        .replace("$proxy_add_x_forwarded_for", &ip_str)
        .replace("$http_x_forwarded_for", &ip_str)
        .replace("$http_user_agent", ctx.user_agent)
        .replace("$request_method", ctx.method)
        .replace("$request_uri", ctx.original_uri)
        .replace("$query_string", args)
        .replace("$server_name", ctx.server_name)
        .replace("$remote_addr", &ip_str)
        .replace("$remote_port", &port_str)
        .replace("$scheme", scheme)
        .replace("$host", ctx.host_header)
        .replace("$uri", uri)
        .replace("$args", args)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn sample_ctx() -> RequestVarContext<'static> {
        RequestVarContext {
            client_ip: "203.0.113.7".parse().unwrap(),
            client_port: 54321,
            is_tls: true,
            host_header: "app.example.com:443",
            server_name: "app.example.com",
            original_uri: "/v1/items?page=2",
            method: "POST",
            user_agent: "GravoxyTest/1.0",
        }
    }

    #[test]
    fn apply_request_headers_should_expand_vars_and_strip_empty_and_unlisted() {
        let scope = DirectiveScope {
            pass_request_headers: Some(false),
            request_headers_set: vec![
                ("x-drop".to_string(), String::new()),
                ("x-info".to_string(), "$remote_addr:$remote_port $request_method $uri?$args $server_name $http_user_agent".to_string()),
            ],
            ..DirectiveScope::default()
        };
        let mut headers = HeaderMap::new();
        headers.insert("host", HeaderValue::from_static("up"));
        headers.insert("x-drop", HeaderValue::from_static("bye"));
        headers.insert("x-noise", HeaderValue::from_static("remove"));
        apply_request_headers(&mut headers, &scope, &sample_ctx());
        assert!(headers.get("host").is_some());
        assert!(headers.get("x-noise").is_none());
        assert!(headers.get("x-drop").is_none());
        assert_eq!(
            headers.get("x-info").unwrap(),
            "203.0.113.7:54321 POST /v1/items?page=2 app.example.com GravoxyTest/1.0"
        );
    }

    #[test]
    fn apply_response_headers_should_honor_always_server_tokens_and_default_type() {
        let scope = DirectiveScope {
            server_tokens: Some(false),
            default_type: Some("application/json".to_string()),
            response_headers_add: vec![
                ("x-ok-only".to_string(), "1".to_string()),
                ("x-always".to_string(), "2".to_string()),
            ],
            response_headers_always: vec!["x-always".to_string()],
            ..DirectiveScope::default()
        };
        let mut ok_headers = HeaderMap::new();
        ok_headers.insert("server", HeaderValue::from_static("nginx"));
        ok_headers.insert("x-powered-by", HeaderValue::from_static("php"));
        apply_response_headers(&mut ok_headers, &scope, StatusCode::OK);
        assert!(ok_headers.get("server").is_none());
        assert!(ok_headers.get("x-powered-by").is_none());
        assert_eq!(ok_headers.get("x-ok-only").unwrap(), "1");
        assert_eq!(ok_headers.get("x-always").unwrap(), "2");
        assert_eq!(ok_headers.get(CONTENT_TYPE).unwrap(), "application/json");

        let mut err_headers = HeaderMap::new();
        apply_response_headers(&mut err_headers, &scope, StatusCode::NOT_FOUND);
        assert!(err_headers.get("x-ok-only").is_none());
        assert_eq!(err_headers.get("x-always").unwrap(), "2");
    }
}
