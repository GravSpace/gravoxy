//! Safe declarative per-host custom configuration (NPM-inspired DSL).
//!
//! Gravoxy is a Rust reverse proxy, not Nginx: only an explicit allowlist of
//! validated directives is accepted. Header injection (CRLF/control chars),
//! hop-by-hop overrides, nested locations, and unsafe redirects are rejected.

use serde::{Deserialize, Serialize};

use crate::access_list::IpRule;
use crate::error::{invalid, Result};

#[path = "custom_config_parse.rs"]
mod parse;

use parse::{apply_directive, upsert_header, validate_location_prefix};

/// Maximum byte length of a per-host custom configuration.
pub const MAX_CUSTOM_CONFIG_BYTES: usize = 8 * 1024;
/// Maximum line count of a per-host custom configuration.
pub const MAX_CUSTOM_CONFIG_LINES: usize = 120;
/// Maximum directives permitted per host or location scope.
pub const MAX_DIRECTIVES_PER_SCOPE: usize = 32;
/// Maximum number of `location` blocks per host.
pub const MAX_LOCATIONS: usize = 16;
/// Hard ceiling for `client_max_body_size` (64 MiB).
pub const MAX_BODY_SIZE_CAP: usize = 64 * 1024 * 1024;
/// Lower bound for `client_max_body_size` (1 KiB).
pub const MIN_BODY_SIZE: usize = 1024;

/// Literal prefix rewrite rule (`rewrite <prefix> <replacement>;`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RewriteRule {
    /// Leading path prefix to match.
    pub prefix: String,
    /// Replacement prefix substituted for `prefix`.
    pub replacement: String,
}

/// Redirect rule (`redirect <code> <target>;`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InlineRedirect {
    /// HTTP redirect status (`301`, `302`, `307`, or `308`).
    pub status: u16,
    /// Target URL (`http://`, `https://`, or relative `/path`).
    pub target: String,
}

/// Per-client rate limit rule (`rate_limit <count>/<s|m|h>;`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RateLimitRule {
    /// Maximum requests allowed within `window_secs`.
    pub max_requests: u32,
    /// Fixed/sliding window length in seconds (`1`, `60`, or `3600`).
    pub window_secs: u64,
}

/// Directives permitted at host scope or inside a single `location /prefix { ... }` block.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectiveScope {
    /// Request headers added/overridden before forwarding (`proxy_set_header`).
    pub request_headers_set: Vec<(String, String)>,
    /// Response headers added/replaced before returning (`add_header`).
    pub response_headers_add: Vec<(String, String)>,
    /// Response header names stripped before returning (`remove_header`).
    pub remove_headers: Vec<String>,
    /// Maximum incoming request body size in bytes (`client_max_body_size`).
    pub max_body_bytes: Option<usize>,
    /// Maximum buffered upstream response size in bytes (`proxy_max_response_size`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_response_bytes: Option<usize>,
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
}

/// Prefix-matched location override inside a host's custom configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocationBlock {
    /// Normalized leading path prefix (e.g. `/api`).
    pub prefix: String,
    /// Directives scoped to requests matching `prefix`.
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
    /// Merge host-level defaults with the longest matching `location` prefix, if any.
    pub fn resolve_for_path(&self, path: &str) -> DirectiveScope {
        let matched = self
            .locations
            .iter()
            .filter(|loc| path_matches_prefix(path, &loc.prefix))
            .max_by_key(|loc| loc.prefix.len());
        let Some(loc) = matched else {
            return self.root.clone();
        };
        let mut merged = self.root.clone();
        let d = &loc.directives;
        for (k, v) in &d.request_headers_set {
            upsert_header(&mut merged.request_headers_set, k.clone(), v.clone());
        }
        for (k, v) in &d.response_headers_add {
            upsert_header(&mut merged.response_headers_add, k.clone(), v.clone());
        }
        for name in &d.remove_headers {
            if !merged.remove_headers.contains(name) {
                merged.remove_headers.push(name.clone());
            }
        }
        if d.max_body_bytes.is_some() {
            merged.max_body_bytes = d.max_body_bytes;
        }
        if d.max_response_bytes.is_some() {
            merged.max_response_bytes = d.max_response_bytes;
        }
        if d.connect_timeout_secs.is_some() {
            merged.connect_timeout_secs = d.connect_timeout_secs;
        }
        if d.read_timeout_secs.is_some() {
            merged.read_timeout_secs = d.read_timeout_secs;
        }
        if d.send_timeout_secs.is_some() {
            merged.send_timeout_secs = d.send_timeout_secs;
        }
        if d.rate_limit.is_some() {
            merged.rate_limit = d.rate_limit;
        }
        if !d.ip_rules.is_empty() {
            merged.ip_rules = d.ip_rules.clone();
        }
        if d.rewrite.is_some() {
            merged.rewrite = d.rewrite.clone();
        }
        if d.redirect.is_some() {
            merged.redirect = d.redirect.clone();
        }
        merged
    }
}

fn path_matches_prefix(path: &str, prefix: &str) -> bool {
    let clean = path.split(['?', '#']).next().unwrap_or(path);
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
    let mut current_loc: Option<(String, DirectiveScope, usize)> = None;

    for (idx, raw_line) in lines.iter().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        if line == "}" {
            let Some((prefix, directives, _)) = current_loc.take() else {
                return Err(invalid(format!("line {line_no}: unexpected '}}'")));
            };
            out.locations.push(LocationBlock { prefix, directives });
            continue;
        }

        if let Some(rest) = line.strip_prefix("location ") {
            if current_loc.is_some() {
                return Err(invalid(format!(
                    "line {line_no}: nested location blocks are not supported"
                )));
            }
            if out.locations.len() >= MAX_LOCATIONS {
                return Err(invalid(format!(
                    "line {line_no}: maximum of {MAX_LOCATIONS} location blocks exceeded"
                )));
            }
            let prefix = rest
                .strip_suffix('{')
                .map(str::trim)
                .ok_or_else(|| invalid(format!("line {line_no}: location block must end with '{{'")))?;
            let prefix = validate_location_prefix(prefix, line_no)?;
            current_loc = Some((prefix, DirectiveScope::default(), 0));
            continue;
        }

        let (scope, count) = match current_loc.as_mut() {
            Some((_, d, c)) => (d, c),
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
