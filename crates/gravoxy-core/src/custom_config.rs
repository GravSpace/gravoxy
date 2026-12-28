//! Safe declarative per-host custom configuration (NPM-inspired DSL).
//!
//! Gravoxy is a Rust reverse proxy, not Nginx: only an explicit allowlist of
//! validated directives is accepted. Header injection (CRLF/control chars),
//! hop-by-hop overrides, nested locations, filesystem paths, and unsafe
//! redirects are rejected.

use serde::{Deserialize, Serialize};

use crate::access_list::IpRule;
use crate::error::{invalid, Result};

#[path = "custom_config_parse.rs"]
mod parse;
#[path = "custom_config_validators.rs"]
mod validators;

use parse::{apply_directive, merge_scope, parse_location_header};

/// Maximum byte length of a per-host custom configuration.
pub const MAX_CUSTOM_CONFIG_BYTES: usize = 8 * 1024;
/// Maximum line count of a per-host custom configuration.
pub const MAX_CUSTOM_CONFIG_LINES: usize = 120;
/// Maximum directives permitted per host or location scope.
pub const MAX_DIRECTIVES_PER_SCOPE: usize = 32;
/// Maximum number of `location` blocks per host.
pub const MAX_LOCATIONS: usize = 16;
/// Hard ceiling for `client_max_body_size` / `proxy_max_response_size` (64 MiB).
pub const MAX_BODY_SIZE_CAP: usize = 64 * 1024 * 1024;
/// Lower bound for size limits (1 KiB).
pub const MIN_BODY_SIZE: usize = 1024;

/// Flag controlling whether `rewrite` runs internally or returns a redirect.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RewriteFlag {
    /// Internal prefix rewrite before forwarding (default).
    #[default]
    Break,
    /// External `301 Moved Permanently` redirect.
    Permanent,
    /// External `302 Found` redirect.
    Redirect,
}

/// Literal prefix rewrite rule (`rewrite <prefix> <replacement> [flag];`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RewriteRule {
    /// Leading path prefix to match.
    pub prefix: String,
    /// Replacement prefix substituted for `prefix`.
    pub replacement: String,
    /// Behavior flag (`break`, `permanent`, or `redirect`).
    #[serde(default)]
    pub flag: RewriteFlag,
}

/// Redirect rule (`redirect <code> <target>;`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InlineRedirect {
    /// HTTP redirect status (`301`, `302`, `307`, or `308`).
    pub status: u16,
    /// Target URL (`http://`, `https://`, or relative `/path`).
    pub target: String,
}

/// Inline response rule (`return <code> [target|text];`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InlineReturn {
    /// HTTP status code (`200`, `204`, `301/302/307/308`, `400..=503` allowlist).
    pub status: u16,
    /// Redirect target (for 3xx) or optional plain-text body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

/// Per-client rate limit rule (`rate_limit <count>/<s|m|h>;`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RateLimitRule {
    /// Maximum requests allowed within `window_secs`.
    pub max_requests: u32,
    /// Window length in seconds (`1`, `60`, or `3600`).
    pub window_secs: u64,
}

/// Directives permitted at host scope or inside a single `location` block.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectiveScope {
    /// Request headers added/overridden (empty value strips the header).
    pub request_headers_set: Vec<(String, String)>,
    /// Response headers added/replaced (`add_header`).
    pub response_headers_add: Vec<(String, String)>,
    /// Lowercase response header names marked `always` (`add_header ... always;`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub response_headers_always: Vec<String>,
    /// Response header names stripped (`remove_header` / `proxy_hide_header`).
    pub remove_headers: Vec<String>,
    /// Maximum incoming request body size in bytes (`client_max_body_size`).
    pub max_body_bytes: Option<usize>,
    /// Maximum upstream response body size in bytes (`proxy_max_response_size`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_response_bytes: Option<usize>,
    /// Incoming request body read timeout in seconds (`client_body_timeout`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_body_timeout_secs: Option<u64>,
    /// Upstream connect timeout in seconds (`proxy_connect_timeout`).
    pub connect_timeout_secs: Option<u64>,
    /// Upstream read timeout in seconds (`proxy_read_timeout`).
    pub read_timeout_secs: Option<u64>,
    /// Upstream send timeout in seconds (`proxy_send_timeout`).
    pub send_timeout_secs: Option<u64>,
    /// Optional per-client rate limit (`rate_limit`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate_limit: Option<RateLimitRule>,
    /// Extra IP/CIDR allow/deny rules (`allow`/`deny`).
    pub ip_rules: Vec<IpRule>,
    /// Optional literal prefix rewrite rule (`rewrite`).
    pub rewrite: Option<RewriteRule>,
    /// Optional inline redirect rule (`redirect`).
    pub redirect: Option<InlineRedirect>,
    /// Optional inline return rule (`return`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub return_rule: Option<InlineReturn>,
    /// Control `Server` / `X-Powered-By` response headers (`server_tokens`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_tokens: Option<bool>,
    /// Forward original client request headers (`proxy_pass_request_headers`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pass_request_headers: Option<bool>,
    /// Forward incoming request body (`proxy_pass_request_body`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pass_request_body: Option<bool>,
    /// Override upstream HTTP method (`proxy_method`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy_method: Option<String>,
    /// Restrict permitted HTTP methods (`allow_methods`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allow_methods: Vec<String>,
    /// SPA fallback path on upstream 404 for GET/HEAD (`try_files`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub try_files_fallback: Option<String>,
    /// Fallback `Content-Type` header when absent (`default_type`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_type: Option<String>,
    /// Replace upstream 502/503/504 with Gravoxy error page (`proxy_intercept_errors`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intercept_errors: Option<bool>,
    /// Cap LB failover attempts on pre-send errors (`proxy_next_upstream_tries`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_upstream_tries: Option<u8>,
}

/// Exact or prefix-matched location override inside a host's custom config.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocationBlock {
    /// Normalized leading path (e.g. `/api` or `/health`).
    pub prefix: String,
    /// When `true`, matches only the exact path (`location = /path`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exact: bool,
    /// Directives scoped to requests matching this location.
    pub directives: DirectiveScope,
}

/// Parsed and validated custom configuration for one Proxy host.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomDirectives {
    /// Host-level default directives.
    pub root: DirectiveScope,
    /// Single-level `location` overrides.
    pub locations: Vec<LocationBlock>,
}

impl CustomDirectives {
    /// Return the best matching location block (exact beats longest prefix).
    pub fn match_location(&self, path: &str) -> Option<&LocationBlock> {
        let clean = path.split(['?', '#']).next().unwrap_or(path);
        if let Some(exact) = self.locations.iter().find(|loc| loc.exact && clean == loc.prefix) {
            return Some(exact);
        }
        self.locations
            .iter()
            .filter(|loc| !loc.exact && path_matches_prefix(clean, &loc.prefix))
            .max_by_key(|loc| loc.prefix.len())
    }

    /// Merge host-level defaults with the best matching `location` block, if any.
    pub fn resolve_for_path(&self, path: &str) -> DirectiveScope {
        let Some(loc) = self.match_location(path) else {
            return self.root.clone();
        };
        let mut merged = self.root.clone();
        merge_scope(&mut merged, &loc.directives);
        merged
    }
}

fn path_matches_prefix(clean: &str, prefix: &str) -> bool {
    if prefix == "/" {
        return clean.starts_with('/');
    }
    clean == prefix || clean.starts_with(&format!("{prefix}/"))
}

/// Parse and strictly validate a per-host custom configuration block.
///
/// # Errors
/// Returns 422 with a line-referenced message on any invalid or forbidden directive.
pub fn parse_custom_config(raw: &str) -> Result<CustomDirectives> {
    if raw.len() > MAX_CUSTOM_CONFIG_BYTES {
        return Err(invalid(format!(
            "custom config exceeds maximum size of {MAX_CUSTOM_CONFIG_BYTES} bytes"
        )));
    }
    if raw.contains('\0') {
        return Err(invalid("custom config must not contain null bytes"));
    }

    let lines: Vec<&str> = raw.lines().collect();
    if lines.len() > MAX_CUSTOM_CONFIG_LINES {
        return Err(invalid(format!(
            "custom config exceeds maximum of {MAX_CUSTOM_CONFIG_LINES} lines"
        )));
    }

    let mut out = CustomDirectives::default();
    let mut root_count = 0usize;
    let mut current_loc: Option<(String, bool, DirectiveScope, usize)> = None;

    for (idx, raw_line) in lines.iter().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "}" {
            let Some((prefix, exact, directives, _)) = current_loc.take() else {
                return Err(invalid(format!("line {line_no}: unexpected '}}'")));
            };
            out.locations.push(LocationBlock { prefix, exact, directives });
            continue;
        }
        if let Some(rest) = line.strip_prefix("location ") {
            if current_loc.is_some() {
                return Err(invalid(format!("line {line_no}: nested location blocks are not supported")));
            }
            if out.locations.len() >= MAX_LOCATIONS {
                return Err(invalid(format!("line {line_no}: maximum of {MAX_LOCATIONS} location blocks exceeded")));
            }
            let (prefix, exact) = parse_location_header(rest, line_no)?;
            current_loc = Some((prefix, exact, DirectiveScope::default(), 0));
            continue;
        }

        let (scope, count) = match current_loc.as_mut() {
            Some((_, _, d, c)) => (d, c),
            None => (&mut out.root, &mut root_count),
        };
        if *count >= MAX_DIRECTIVES_PER_SCOPE {
            return Err(invalid(format!(
                "line {line_no}: maximum of {MAX_DIRECTIVES_PER_SCOPE} directives per scope exceeded"
            )));
        }
        let cleaned = line.strip_suffix(';').unwrap_or(line).trim();
        apply_directive(scope, cleaned, line_no)?;
        *count += 1;
    }

    if current_loc.is_some() {
        return Err(invalid("unclosed location block: missing '}'"));
    }
    Ok(out)
}

#[cfg(test)]
#[path = "custom_config_tests.rs"]
mod tests;
