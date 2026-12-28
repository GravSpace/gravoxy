//! Pre-compiled per-route metadata and custom directives built once at snapshot swap time.
//!
//! Eliminates per-request `DirectiveScope` cloning, `location` merging, `HeaderName`/`HeaderValue`
//! re-parsing, `always`-flag linear scans, and upstream `authority()` formatting on the hot path.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use gravoxy_core::custom_config::{parse_custom_config, CustomDirectives, DirectiveScope};
use gravoxy_core::snapshot::{Route, Snapshot};
use gravoxy_core::{Scheme, Upstream};
use http::header::{HeaderName, HeaderValue};
use http::Method;

/// Pre-compiled request header operation for `proxy_set_header`.
#[derive(Debug)]
pub enum CompiledReqHeader {
    Remove(HeaderName),
    Static(HeaderName, HeaderValue),
    Template(HeaderName, String),
}

/// Pre-compiled response header entry for `add_header [always]`.
#[derive(Debug)]
pub struct CompiledRespHeader {
    pub name: HeaderName,
    pub value: HeaderValue,
    pub always: bool,
}

/// Pre-compiled, merged directive scope ready for zero-parse execution.
#[derive(Debug)]
pub struct CompiledScope {
    pub request_headers_set: Vec<CompiledReqHeader>,
    pub response_headers_add: Vec<CompiledRespHeader>,
    pub remove_headers: Vec<HeaderName>,
    pub default_type: Option<HeaderValue>,
    pub proxy_method: Option<Method>,
    pub max_body_bytes: Option<usize>,
    pub max_response_bytes: Option<usize>,
    pub client_body_timeout: Option<Duration>,
    pub connect_timeout: Option<Duration>,
    pub send_timeout: Option<Duration>,
    pub read_timeout: Option<Duration>,
    pub server_tokens: Option<bool>,
    pub pass_request_headers: Option<bool>,
    pub pass_request_body: Option<bool>,
    pub next_upstream_tries: Option<u8>,
    /// True iff any `proxy_set_header` template contains `$` variable expansion.
    pub needs_var_ctx: bool,
    /// True iff `allow_methods` is non-empty and needs the request method string.
    pub needs_method: bool,
    /// True iff any preflight rule (rate limit, IP rule, method cap, return, redirect, rewrite) exists.
    pub has_preflight_rules: bool,
    /// Original merged scope, only cloned on the slow path when `has_preflight_rules` is true.
    pub preflight_scope: Option<DirectiveScope>,
}

/// Exact or prefix-matched pre-compiled location block.
#[derive(Debug)]
pub struct CompiledLocation {
    pub prefix: String,
    pub exact: bool,
    pub scope: Arc<CompiledScope>,
}

/// Pre-compiled custom directives for one host route.
#[derive(Debug)]
pub struct CompiledCustomDirectives {
    pub root: Arc<CompiledScope>,
    pub locations: Vec<CompiledLocation>,
}

impl CompiledCustomDirectives {
    /// Return the pre-merged compiled scope and matched location prefix (if any).
    pub fn resolve_for_path(&self, path_and_query: &str) -> (&Arc<CompiledScope>, Option<&str>) {
        let clean = path_and_query.split(['?', '#']).next().unwrap_or(path_and_query);
        if let Some(exact) = self.locations.iter().find(|l| l.exact && clean == l.prefix) {
            return (&exact.scope, Some(exact.prefix.as_str()));
        }
        self.locations
            .iter()
            .filter(|l| !l.exact && path_matches_prefix(clean, &l.prefix))
            .max_by_key(|l| l.prefix.len())
            .map(|l| (&l.scope, Some(l.prefix.as_str())))
            .unwrap_or((&self.root, None))
    }
}

/// Pre-compiled hot-path metadata cached per route hostname inside `SnapshotStore`.
#[derive(Debug)]
pub struct CompiledRouteMeta {
    pub host: Arc<str>,
    pub upstream_authority: Arc<str>,
    pub upstream_host_header: Option<HeaderValue>,
    pub upstream_target: Arc<Upstream>,
    pub upstream_sni: Option<Arc<str>>,
    pub custom: Option<CompiledCustomDirectives>,
}

/// Build the immutable hostname -> [`CompiledRouteMeta`] lookup table for a snapshot.
pub fn compile_snapshot_routes(snapshot: &Snapshot) -> HashMap<String, CompiledRouteMeta> {
    let mut map = HashMap::with_capacity(snapshot.routes.len());
    for (host, route) in &snapshot.routes {
        map.insert(host.clone(), compile_route(route));
    }
    map
}

fn compile_route(route: &Route) -> CompiledRouteMeta {
    let host: Arc<str> = Arc::from(route.hostname.as_str());
    let authority = format_authority(&route.upstream_host, route.upstream_port);
    let upstream_host_header = HeaderValue::from_str(&authority).ok();
    let upstream_authority: Arc<str> = Arc::from(authority);
    let upstream_target = Arc::new(Upstream {
        scheme: route.scheme,
        host: route.upstream_host.clone(),
        port: route.upstream_port,
    });
    let upstream_sni = (route.scheme == Scheme::Https)
        .then(|| Arc::from(route.upstream_host.trim_matches(['[', ']'])));
    let custom = route
        .parsed_custom
        .as_ref()
        .map(compile_directives)
        .or_else(|| {
            route
                .custom_config
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .and_then(|s| parse_custom_config(s).ok())
                .as_ref()
                .map(compile_directives)
        });
    CompiledRouteMeta {
        host,
        upstream_authority,
        upstream_host_header,
        upstream_target,
        upstream_sni,
        custom,
    }
}

fn format_authority(host: &str, port: u16) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

/// Compile parsed custom directives, pre-merging each location block with `root`.
pub fn compile_directives(parsed: &CustomDirectives) -> CompiledCustomDirectives {
    let root = Arc::new(compile_scope(&parsed.root));
    let locations = parsed
        .locations
        .iter()
        .map(|loc| {
            let mut merged = parsed.root.clone();
            merge_scope_into(&mut merged, &loc.directives);
            CompiledLocation {
                prefix: loc.prefix.clone(),
                exact: loc.exact,
                scope: Arc::new(compile_scope(&merged)),
            }
        })
        .collect();
    CompiledCustomDirectives { root, locations }
}

fn compile_scope(scope: &DirectiveScope) -> CompiledScope {
    let mut request_headers_set = Vec::with_capacity(scope.request_headers_set.len());
    let mut needs_var_ctx = false;
    for (name, raw_val) in &scope.request_headers_set {
        let Ok(hdr_name) = HeaderName::from_bytes(name.as_bytes()) else {
            continue;
        };
        if raw_val.is_empty() {
            request_headers_set.push(CompiledReqHeader::Remove(hdr_name));
        } else if raw_val.contains('$') {
            needs_var_ctx = true;
            request_headers_set.push(CompiledReqHeader::Template(hdr_name, raw_val.clone()));
        } else if let Ok(hdr_val) = HeaderValue::from_str(raw_val) {
            request_headers_set.push(CompiledReqHeader::Static(hdr_name, hdr_val));
        }
    }

    let mut response_headers_add = Vec::with_capacity(scope.response_headers_add.len());
    for (name, raw_val) in &scope.response_headers_add {
        let (Ok(hdr_name), Ok(hdr_val)) = (
            HeaderName::from_bytes(name.as_bytes()),
            HeaderValue::from_str(raw_val),
        ) else {
            continue;
        };
        let always = scope.response_headers_always.iter().any(|h| h == name);
        response_headers_add.push(CompiledRespHeader {
            name: hdr_name,
            value: hdr_val,
            always,
        });
    }

    let remove_headers = scope
        .remove_headers
        .iter()
        .filter_map(|name| HeaderName::from_bytes(name.as_bytes()).ok())
        .collect();
    let default_type = scope
        .default_type
        .as_deref()
        .and_then(|mime| HeaderValue::from_str(mime).ok());
    let proxy_method = scope
        .proxy_method
        .as_deref()
        .and_then(|m| Method::from_bytes(m.as_bytes()).ok());
    let needs_method = !scope.allow_methods.is_empty();
    let has_preflight_rules = scope.rate_limit.is_some()
        || !scope.ip_rules.is_empty()
        || needs_method
        || scope.return_rule.is_some()
        || scope.redirect.is_some()
        || scope.rewrite.is_some();

    CompiledScope {
        request_headers_set,
        response_headers_add,
        remove_headers,
        default_type,
        proxy_method,
        max_body_bytes: scope.max_body_bytes,
        max_response_bytes: scope.max_response_bytes,
        client_body_timeout: scope.client_body_timeout_secs.map(Duration::from_secs),
        connect_timeout: scope.connect_timeout_secs.map(Duration::from_secs),
        send_timeout: scope.send_timeout_secs.map(Duration::from_secs),
        read_timeout: scope.read_timeout_secs.map(Duration::from_secs),
        server_tokens: scope.server_tokens,
        pass_request_headers: scope.pass_request_headers,
        pass_request_body: scope.pass_request_body,
        next_upstream_tries: scope.next_upstream_tries,
        needs_var_ctx,
        needs_method,
        has_preflight_rules,
        preflight_scope: has_preflight_rules.then(|| scope.clone()),
    }
}

fn path_matches_prefix(clean: &str, prefix: &str) -> bool {
    if prefix == "/" {
        return clean.starts_with('/');
    }
    clean == prefix
        || clean
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with('/'))
}

fn merge_scope_into(merged: &mut DirectiveScope, d: &DirectiveScope) {
    for (k, v) in &d.request_headers_set {
        if let Some(pos) = merged.request_headers_set.iter().position(|(ek, _)| ek == k) {
            merged.request_headers_set[pos].1 = v.clone();
        } else {
            merged.request_headers_set.push((k.clone(), v.clone()));
        }
    }
    for (k, v) in &d.response_headers_add {
        let always = d.response_headers_always.iter().any(|h| h == k);
        if always && !merged.response_headers_always.iter().any(|h| h == k) {
            merged.response_headers_always.push(k.clone());
        } else if !always {
            merged.response_headers_always.retain(|h| h != k);
        }
        if let Some(pos) = merged.response_headers_add.iter().position(|(ek, _)| ek == k) {
            merged.response_headers_add[pos].1 = v.clone();
        } else {
            merged.response_headers_add.push((k.clone(), v.clone()));
        }
    }
    for name in &d.remove_headers {
        if !merged.remove_headers.contains(name) {
            merged.remove_headers.push(name.clone());
        }
    }
    macro_rules! override_opt {
        ($field:ident) => {
            if d.$field.is_some() {
                merged.$field = d.$field.clone();
            }
        };
    }
    override_opt!(max_body_bytes);
    override_opt!(max_response_bytes);
    override_opt!(client_body_timeout_secs);
    override_opt!(connect_timeout_secs);
    override_opt!(read_timeout_secs);
    override_opt!(send_timeout_secs);
    override_opt!(rate_limit);
    override_opt!(rewrite);
    override_opt!(server_tokens);
    override_opt!(pass_request_headers);
    override_opt!(pass_request_body);
    override_opt!(proxy_method);
    override_opt!(try_files_fallback);
    override_opt!(default_type);
    override_opt!(intercept_errors);
    override_opt!(next_upstream_tries);
    if !d.ip_rules.is_empty() {
        merged.ip_rules = d.ip_rules.clone();
    }
    if !d.allow_methods.is_empty() {
        merged.allow_methods = d.allow_methods.clone();
    }
    if d.redirect.is_some() {
        merged.redirect = d.redirect.clone();
        merged.return_rule = None;
    }
    if d.return_rule.is_some() {
        merged.return_rule = d.return_rule.clone();
        merged.redirect = None;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn compile_directives_should_merge_locations_and_flag_static_vs_template() {
        let parsed = parse_custom_config(
            "server_tokens off;\n\
             proxy_set_header X-Root one;\n\
             add_header X-Policy strict always;\n\
             add_header X-Default ok;\n\
             remove_header Server;\n\
             location /api {\n\
               proxy_set_header X-Loc api;\n\
               add_header X-Default override always;\n\
             }\n\
             location /tpl {\n\
               proxy_set_header X-Client $remote_addr;\n\
             }",
        )
        .unwrap();

        let compiled = compile_directives(&parsed);
        assert!(!compiled.root.needs_var_ctx);
        assert!(!compiled.root.has_preflight_rules);
        assert_eq!(compiled.root.remove_headers.len(), 1);

        let (api, api_loc) = compiled.resolve_for_path("/api/small?x=1");
        assert_eq!(api_loc, Some("/api"));
        assert!(!api.needs_var_ctx);
        assert!(!api.needs_method);
        assert_eq!(api.request_headers_set.len(), 2);
        let default_hdr = api
            .response_headers_add
            .iter()
            .find(|h| h.name.as_str() == "x-default")
            .unwrap();
        assert_eq!(default_hdr.value, "override");
        assert!(default_hdr.always);

        let (tpl, tpl_loc) = compiled.resolve_for_path("/tpl/info");
        assert_eq!(tpl_loc, Some("/tpl"));
        assert!(tpl.needs_var_ctx);
    }

    #[test]
    fn compile_directives_should_flag_preflight_rules_only_when_present() {
        let parsed = parse_custom_config("allow_methods GET HEAD;\n").unwrap();
        let compiled = compile_directives(&parsed);
        assert!(compiled.root.needs_method);
        assert!(compiled.root.has_preflight_rules);
        assert!(compiled.root.preflight_scope.is_some());
    }
}
