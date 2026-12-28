use crate::access_list::{IpAction, IpRule};
use crate::error::{invalid, Result};
use crate::policy::Network;

use super::{
    DirectiveScope, InlineRedirect, RateLimitRule, RewriteRule, MAX_BODY_SIZE_CAP, MIN_BODY_SIZE,
};

pub(super) const FORBIDDEN_REQUEST_HEADERS: &[&str] = &[
    "host",
    "connection",
    "keep-alive",
    "transfer-encoding",
    "upgrade",
    "te",
    "trailer",
    "proxy-authorization",
    "proxy-authenticate",
    "content-length",
    "set-cookie",
];

pub(super) const FORBIDDEN_RESPONSE_HEADERS: &[&str] = &[
    "connection",
    "keep-alive",
    "transfer-encoding",
    "upgrade",
    "te",
    "trailer",
    "content-length",
    "proxy-authorization",
    "proxy-authenticate",
    "set-cookie",
    "strict-transport-security",
    "content-security-policy",
    "x-frame-options",
    "x-content-type-options",
];

pub(super) const FORBIDDEN_REMOVE_HEADERS: &[&str] = &[
    "content-length",
    "transfer-encoding",
    "set-cookie",
    "strict-transport-security",
    "content-security-policy",
    "x-frame-options",
    "x-content-type-options",
];

pub(super) fn validate_location_prefix(prefix: &str, line_no: usize) -> Result<String> {
    if !prefix.starts_with('/')
        || prefix.contains('?')
        || prefix.contains('#')
        || prefix.contains("..")
        || prefix.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(invalid(format!(
            "line {line_no}: invalid location prefix '{prefix}'"
        )));
    }
    let normalized = if prefix.len() > 1 {
        prefix.trim_end_matches('/')
    } else {
        prefix
    };
    Ok(normalized.to_string())
}

pub(super) fn apply_directive(scope: &mut DirectiveScope, line: &str, line_no: usize) -> Result<()> {
    let (name, rest) = split_first(line);
    match name {
        "proxy_set_header" => {
            let (hdr, val) = parse_header_pair(rest, FORBIDDEN_REQUEST_HEADERS, line_no)?;
            upsert_header(&mut scope.request_headers_set, hdr, val);
        }
        "add_header" => {
            let (hdr, val) = parse_header_pair(rest, FORBIDDEN_RESPONSE_HEADERS, line_no)?;
            upsert_header(&mut scope.response_headers_add, hdr, val);
        }
        "remove_header" => {
            let hdr = validate_header_name(rest.trim(), FORBIDDEN_REMOVE_HEADERS, line_no)?;
            if !scope.remove_headers.contains(&hdr) {
                scope.remove_headers.push(hdr);
            }
        }
        "client_max_body_size" => {
            scope.max_body_bytes = Some(parse_body_size(rest.trim(), line_no)?);
        }
        "proxy_max_response_size" => {
            scope.max_response_bytes = Some(parse_body_size(rest.trim(), line_no)?);
        }
        "proxy_connect_timeout" => {
            scope.connect_timeout_secs = Some(parse_timeout(rest.trim(), 120, line_no)?);
        }
        "proxy_read_timeout" => {
            scope.read_timeout_secs = Some(parse_timeout(rest.trim(), 300, line_no)?);
        }
        "proxy_send_timeout" => {
            scope.send_timeout_secs = Some(parse_timeout(rest.trim(), 300, line_no)?);
        }
        "rate_limit" => {
            scope.rate_limit = Some(parse_rate_limit(rest.trim(), line_no)?);
        }
        "allow" => push_ip_rules(&mut scope.ip_rules, IpAction::Allow, rest.trim(), line_no)?,
        "deny" => push_ip_rules(&mut scope.ip_rules, IpAction::Deny, rest.trim(), line_no)?,
        "rewrite" => {
            let (prefix, replacement) = split_first(rest);
            let p = validate_location_prefix(prefix, line_no)?;
            let r = validate_rewrite_target(replacement.trim(), line_no)?;
            scope.rewrite = Some(RewriteRule { prefix: p, replacement: r });
        }
        "redirect" => {
            let (code_raw, target_raw) = split_first(rest);
            scope.redirect = Some(parse_redirect(code_raw, target_raw.trim(), line_no)?);
        }
        _ => {
            return Err(invalid(format!(
                "line {line_no}: unsupported directive '{name}'"
            )));
        }
    }
    Ok(())
}

pub(super) fn upsert_header(list: &mut Vec<(String, String)>, name: String, value: String) {
    if let Some((_, existing)) = list.iter_mut().find(|(k, _)| k == &name) {
        *existing = value;
    } else {
        list.push((name, value));
    }
}

fn split_first(s: &str) -> (&str, &str) {
    let s = s.trim();
    match s.find(|c: char| c.is_whitespace()) {
        Some(idx) => (&s[..idx], s[idx..].trim_start()),
        None => (s, ""),
    }
}

fn validate_header_name(raw: &str, forbidden: &[&str], line_no: usize) -> Result<String> {
    if raw.is_empty()
        || raw.len() > 64
        || !raw.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
    {
        return Err(invalid(format!("line {line_no}: invalid header name '{raw}'")));
    }
    let lower = raw.to_ascii_lowercase();
    if forbidden.contains(&lower.as_str()) {
        return Err(invalid(format!(
            "line {line_no}: header '{raw}' cannot be modified by custom config"
        )));
    }
    Ok(lower)
}

fn parse_header_pair(rest: &str, forbidden: &[&str], line_no: usize) -> Result<(String, String)> {
    let (name_raw, value_raw) = split_first(rest);
    let name = validate_header_name(name_raw, forbidden, line_no)?;
    let value = value_raw.trim();
    let value = value
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(value);
    if value.is_empty() || value.len() > 1024 {
        return Err(invalid(format!(
            "line {line_no}: header value must be 1 to 1024 characters"
        )));
    }
    if value.bytes().any(|b| !(b == b'\t' || (32..=126).contains(&b))) {
        return Err(invalid(format!(
            "line {line_no}: header value contains invalid control characters"
        )));
    }
    Ok((name, value.to_string()))
}

fn parse_body_size(raw: &str, line_no: usize) -> Result<usize> {
    let lower = raw.to_ascii_lowercase();
    let (num_str, mult): (&str, usize) = if let Some(n) = lower.strip_suffix("mb").or_else(|| lower.strip_suffix('m')) {
        (n.trim(), 1024 * 1024)
    } else if let Some(n) = lower.strip_suffix("kb").or_else(|| lower.strip_suffix('k')) {
        (n.trim(), 1024)
    } else if let Some(n) = lower.strip_suffix('b') {
        (n.trim(), 1)
    } else {
        (lower.as_str(), 1)
    };
    let value = num_str
        .parse::<usize>()
        .ok()
        .and_then(|n| n.checked_mul(mult))
        .ok_or_else(|| invalid(format!("line {line_no}: invalid body size '{raw}'")))?;
    if !(MIN_BODY_SIZE..=MAX_BODY_SIZE_CAP).contains(&value) {
        return Err(invalid(format!(
            "line {line_no}: size must be between 1k and 64m"
        )));
    }
    Ok(value)
}

fn parse_timeout(raw: &str, max_secs: u64, line_no: usize) -> Result<u64> {
    let num = raw.trim().strip_suffix('s').unwrap_or(raw.trim()).trim();
    let secs = num
        .parse::<u64>()
        .map_err(|_| invalid(format!("line {line_no}: invalid timeout '{raw}'")))?;
    if secs == 0 || secs > max_secs {
        return Err(invalid(format!(
            "line {line_no}: timeout must be between 1s and {max_secs}s"
        )));
    }
    Ok(secs)
}

fn parse_rate_limit(raw: &str, line_no: usize) -> Result<RateLimitRule> {
    let (count_raw, unit_raw) = raw
        .split_once('/')
        .ok_or_else(|| invalid(format!("line {line_no}: rate_limit must use <count>/<s|m|h>")))?;
    let max_requests = count_raw
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|n| *n > 0 && *n <= 100_000)
        .ok_or_else(|| invalid(format!("line {line_no}: invalid rate_limit count '{count_raw}'")))?;
    let window_secs = match unit_raw.trim().to_ascii_lowercase().as_str() {
        "s" | "sec" => 1,
        "m" | "min" => 60,
        "h" | "hr" => 3600,
        _ => return Err(invalid(format!("line {line_no}: rate_limit unit must be s, m, or h"))),
    };
    Ok(RateLimitRule { max_requests, window_secs })
}

fn push_ip_rules(rules: &mut Vec<IpRule>, action: IpAction, raw: &str, line_no: usize) -> Result<()> {
    if raw.eq_ignore_ascii_case("all") {
        rules.push(IpRule { action, cidr: "0.0.0.0/0".to_string() });
        rules.push(IpRule { action, cidr: "::/0".to_string() });
        return Ok(());
    }
    Network::parse(raw).map_err(|_| invalid(format!("line {line_no}: invalid IP or CIDR '{raw}'")))?;
    rules.push(IpRule { action, cidr: raw.to_string() });
    Ok(())
}

fn validate_rewrite_target(target: &str, line_no: usize) -> Result<String> {
    let lower = target.to_ascii_lowercase();
    if !target.starts_with('/')
        || target.starts_with("//")
        || target.contains("://")
        || target.contains("..")
        || lower.contains("%2e%2e")
        || lower.contains("%252e%252e")
        || lower.contains("%00")
        || target.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(invalid(format!(
            "line {line_no}: invalid rewrite replacement '{target}'"
        )));
    }
    Ok(target.to_string())
}

fn parse_redirect(code_raw: &str, target: &str, line_no: usize) -> Result<InlineRedirect> {
    let status = code_raw
        .parse::<u16>()
        .ok()
        .filter(|c| matches!(c, 301 | 302 | 307 | 308))
        .ok_or_else(|| invalid(format!("line {line_no}: redirect status must be 301, 302, 307, or 308")))?;
    let safe_relative = target.starts_with('/') && !target.starts_with("//");
    let safe_scheme = safe_relative || target.starts_with("http://") || target.starts_with("https://");
    if target.is_empty()
        || !safe_scheme
        || target.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(invalid(format!("line {line_no}: invalid redirect target '{target}'")));
    }
    Ok(InlineRedirect { status, target: target.to_string() })
}
