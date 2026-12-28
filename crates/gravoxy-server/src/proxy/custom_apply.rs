//! Runtime application and preflight checks for validated custom directives.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use gravoxy_core::access_list::evaluate_ip;
use gravoxy_core::custom_config::{
    parse_custom_config, CustomDirectives, DirectiveScope, RewriteFlag, RewriteRule,
};
use hyper::header::{HeaderValue, ALLOW, CONTENT_TYPE, LOCATION};
use hyper::{HeaderMap, Response, StatusCode, Uri};

use super::compiled_custom::CompiledScope;
use super::custom_headers::apply_response_headers;
use super::decision;
use super::error_page::{full_body, render_error, ProxyBody};
use super::http_helpers::text;
use super::rate_limit::RateLimiter;

/// Effective transport options passed to `forward::forward` for a single request.
#[derive(Debug, Clone)]
pub struct ForwardOptions {
    pub strip_auth: bool,
    pub websockets: bool,
    pub hsts: bool,
    pub client_body_timeout: Duration,
    pub connect_timeout: Duration,
    pub send_timeout: Duration,
    pub read_timeout: Duration,
    pub max_request_bytes: usize,
    pub max_response_bytes: Option<usize>,
    pub compiled: Option<Arc<CompiledScope>>,
    pub directives: Option<DirectiveScope>,
    pub rewritten_path: Option<String>,
    pub host_header: Arc<str>,
    pub server_name: Arc<str>,
    pub original_uri: String,
    pub request_method: String,
    pub user_agent: String,
    pub client_ip: IpAddr,
    pub client_port: u16,
}

impl ForwardOptions {
    #[allow(clippy::too_many_arguments)]
    pub fn defaults(
        strip_auth: bool,
        websockets: bool,
        hsts: bool,
        host_header: Arc<str>,
        server_name: Arc<str>,
        original_uri: String,
        request_method: String,
        user_agent: String,
        client_ip: IpAddr,
        client_port: u16,
    ) -> Self {
        Self {
            strip_auth,
            websockets,
            hsts,
            client_body_timeout: Duration::from_secs(30),
            connect_timeout: Duration::from_secs(30),
            send_timeout: Duration::from_secs(30),
            read_timeout: Duration::from_secs(30),
            max_request_bytes: 16 * 1024 * 1024,
            max_response_bytes: None,
            compiled: None,
            directives: None,
            rewritten_path: None,
            host_header,
            server_name,
            original_uri,
            request_method,
            user_agent,
            client_ip,
            client_port,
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
        self.client_body_timeout = Duration::from_secs(secs);
    }
        if let Some(secs) = scope.client_body_timeout_secs {
            self.client_body_timeout = Duration::from_secs(secs);
        }
        if let Some(max) = scope.max_body_bytes {
            self.max_request_bytes = max;
        }
        if let Some(max) = scope.max_response_bytes {
            self.max_response_bytes = Some(max);
        }
        self.directives = Some(scope);
        self.rewritten_path = rewritten_path;
        self
    }

    pub fn with_compiled_scope(mut self, scope: Arc<CompiledScope>) -> Self {
        if let Some(d) = scope.connect_timeout {
            self.connect_timeout = d;
        }
        if let Some(d) = scope.send_timeout {
            self.send_timeout = d;
        }
        if let Some(d) = scope.read_timeout {
            self.read_timeout = d;
            self.client_body_timeout = d;
        }
        if let Some(d) = scope.client_body_timeout {
            self.client_body_timeout = d;
        }
        if let Some(max) = scope.max_body_bytes {
            self.max_request_bytes = max;
        }
        if let Some(max) = scope.max_response_bytes {
            self.max_response_bytes = Some(max);
        }
        self.compiled = Some(scope);
        self
    }
}

/// Outcome of evaluating custom directives before connecting to an upstream.
pub enum PreflightOutcome {
    Continue(Box<ForwardOptions>),
    Respond { response: Response<ProxyBody>, outcome: &'static str, log_msg: Option<String> },
}

/// Resolve custom directives and their optional location key for rate-limit scoping.
pub fn resolve_scope(
    cached: Option<&CustomDirectives>,
    raw: Option<&str>,
    path_and_query: &str,
) -> Option<(DirectiveScope, Option<String>)> {
    if let Some(parsed) = cached {
        let loc_key = parsed.match_location(path_and_query).map(|l| l.prefix.clone());
        return Some((parsed.resolve_for_path(path_and_query), loc_key));
    }
    let text_raw = raw?.trim();
    if text_raw.is_empty() {
        return None;
    }
    let parsed = parse_custom_config(text_raw).ok()?;
    let loc_key = parsed.match_location(path_and_query).map(|l| l.prefix.clone());
    Some((parsed.resolve_for_path(path_and_query), loc_key))
}

/// Evaluate rate-limit, IP rules, method allowlist, `return`, `redirect`, and `rewrite`.
#[allow(clippy::too_many_arguments)]
pub fn evaluate_preflight(
    opts: ForwardOptions,
    scope: DirectiveScope,
    loc_key: Option<String>,
    accept_headers: &HeaderMap,
    block_exploits: bool,
    rate_limiter: &RateLimiter,
) -> PreflightOutcome {
    let host = &opts.server_name;
    let client_ip = opts.client_ip;
    let path_and_query = &opts.original_uri;

    if let Some(rule) = scope.rate_limit {
        let bucket_key = match &loc_key {
            Some(prefix) => format!("{host}::{prefix}"),
            None => host.to_string(),
        };
        if !rate_limiter.allow(&bucket_key, client_ip, rule) {
            let mut resp = render_error(StatusCode::TOO_MANY_REQUESTS, accept_headers, "Too many requests.");
            apply_response_headers(resp.headers_mut(), &scope, StatusCode::TOO_MANY_REQUESTS);
            return PreflightOutcome::Respond {
                response: resp,
                outcome: "rate_limited",
                log_msg: Some(format!("{host} rate limit exceeded (ip={client_ip})")),
            };
        }
    }

    if !ip_allowed(&scope, client_ip) {
        let mut resp = text(StatusCode::FORBIDDEN, "forbidden");
        apply_response_headers(resp.headers_mut(), &scope, StatusCode::FORBIDDEN);
        return PreflightOutcome::Respond {
            response: resp,
            outcome: "blocked_acl",
            log_msg: Some(format!("{host} denied by custom config IP rule (ip={client_ip})")),
        };
    }

    if !scope.allow_methods.is_empty()
        && !scope.allow_methods.iter().any(|m| m.eq_ignore_ascii_case(&opts.request_method))
    {
        let mut resp = text(StatusCode::METHOD_NOT_ALLOWED, "method not allowed");
        if let Ok(allow) = HeaderValue::from_str(&scope.allow_methods.join(", ")) {
            resp.headers_mut().insert(ALLOW, allow);
        }
        apply_response_headers(resp.headers_mut(), &scope, StatusCode::METHOD_NOT_ALLOWED);
        return PreflightOutcome::Respond { response: resp, outcome: "method_blocked", log_msg: None };
    }

    if let Some(ret) = &scope.return_rule {
        let code = StatusCode::from_u16(ret.status).unwrap_or(StatusCode::OK);
        let resp = if code.is_redirection() {
            build_redirect_response(code, ret.value.as_deref().unwrap_or("/"), &scope)
        } else {
            let body = ret.value.as_deref().unwrap_or("");
            let mut r = Response::new(full_body(body.to_string()));
            *r.status_mut() = code;
            if code != StatusCode::NO_CONTENT && !body.is_empty() {
                r.headers_mut().insert(CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8"));
            }
            apply_response_headers(r.headers_mut(), &scope, code);
            r
        };
        let outcome = if code.is_redirection() { "redirect" } else { "inline_return" };
        return PreflightOutcome::Respond { response: resp, outcome, log_msg: None };
    }

    if let Some(redir) = &scope.redirect {
        let code = StatusCode::from_u16(redir.status).unwrap_or(StatusCode::MOVED_PERMANENTLY);
        return PreflightOutcome::Respond {
            response: build_redirect_response(code, &redir.target, &scope),
            outcome: "redirect",
            log_msg: None,
        };
    }

    let rewritten = match scope.rewrite.as_ref() {
        Some(rule) => match apply_rewrite(rule, path_and_query) {
            Some(target) if matches!(rule.flag, RewriteFlag::Permanent | RewriteFlag::Redirect) => {
                let code = if rule.flag == RewriteFlag::Permanent {
                    StatusCode::MOVED_PERMANENTLY
                } else {
                    StatusCode::FOUND
                };
                return PreflightOutcome::Respond {
                    response: build_redirect_response(code, &target, &scope),
                    outcome: "redirect",
                    log_msg: None,
                };
            }
            other => other,
        },
        None => None,
    };

    if block_exploits && rewritten.as_deref().is_some_and(decision::looks_like_exploit) {
        let mut resp = text(StatusCode::FORBIDDEN, "forbidden");
        apply_response_headers(resp.headers_mut(), &scope, StatusCode::FORBIDDEN);
        return PreflightOutcome::Respond { response: resp, outcome: "blocked_exploit", log_msg: None };
    }

    PreflightOutcome::Continue(Box::new(opts.with_directives(scope, rewritten)))
}

fn build_redirect_response(code: StatusCode, target: &str, scope: &DirectiveScope) -> Response<ProxyBody> {
    let mut resp = text(code, "");
    if let Ok(value) = HeaderValue::from_str(target) {
        resp.headers_mut().insert(LOCATION, value);
    }
    apply_response_headers(resp.headers_mut(), scope, code);
    resp
}

/// Check optional `allow`/`deny` rules from custom directives.
pub fn ip_allowed(scope: &DirectiveScope, client_ip: IpAddr) -> bool {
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

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn apply_rewrite_should_swap_prefix_and_keep_query() {
        let rule = RewriteRule {
            prefix: "/api".to_string(),
            replacement: "/v2".to_string(),
            flag: RewriteFlag::Break,
        };
        assert_eq!(apply_rewrite(&rule, "/api/users?active=1").as_deref(), Some("/v2/users?active=1"));
        assert_eq!(apply_rewrite(&rule, "/api").as_deref(), Some("/v2"));
        assert_eq!(apply_rewrite(&rule, "/other").as_deref(), None);
    }

    #[test]
    fn preflight_should_enforce_methods_return_and_rewrite_redirect() {
        let limiter = RateLimiter::default();
        let make_opts = |method: &str, uri: &str| {
            ForwardOptions::defaults(
                false, false, false,
                Arc::from("app.example.com"),
                Arc::from("app.example.com"),
                uri.to_string(),
                method.to_string(),
                "Test/1.0".to_string(),
                "203.0.113.5".parse().unwrap(),
                40000,
            )
        };

        let method_scope = DirectiveScope { allow_methods: vec!["GET".to_string()], ..DirectiveScope::default() };
        match evaluate_preflight(make_opts("POST", "/"), method_scope, None, &HeaderMap::new(), false, &limiter) {
            PreflightOutcome::Respond { response, outcome, .. } => {
                assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
                assert_eq!(response.headers().get(ALLOW).unwrap(), "GET");
                assert_eq!(outcome, "method_blocked");
            }
            PreflightOutcome::Continue(_) => panic!("expected 405"),
        }

        let ret_scope = DirectiveScope {
            return_rule: Some(gravoxy_core::custom_config::InlineReturn {
                status: 503,
                value: Some("maintenance".to_string()),
            }),
            response_headers_add: vec![("x-maint".to_string(), "1".to_string())],
            response_headers_always: vec!["x-maint".to_string()],
            ..DirectiveScope::default()
        };
        match evaluate_preflight(make_opts("GET", "/"), ret_scope, None, &HeaderMap::new(), false, &limiter) {
            PreflightOutcome::Respond { response, outcome, .. } => {
                assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
                assert_eq!(response.headers().get("x-maint").unwrap(), "1");
                assert_eq!(outcome, "inline_return");
            }
            PreflightOutcome::Continue(_) => panic!("expected 503"),
        }

        let rw_scope = DirectiveScope {
            rewrite: Some(RewriteRule {
                prefix: "/old".to_string(),
                replacement: "/new".to_string(),
                flag: RewriteFlag::Permanent,
            }),
            ..DirectiveScope::default()
        };
        match evaluate_preflight(make_opts("GET", "/old/page?a=1"), rw_scope, None, &HeaderMap::new(), false, &limiter) {
            PreflightOutcome::Respond { response, outcome, .. } => {
                assert_eq!(response.status(), StatusCode::MOVED_PERMANENTLY);
                assert_eq!(response.headers().get(LOCATION).unwrap(), "/new/page?a=1");
                assert_eq!(outcome, "redirect");
            }
            PreflightOutcome::Continue(_) => panic!("expected 301"),
        }
    }
}
