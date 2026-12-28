use crate::access_list::{IpAction, IpRule};
use crate::error::{invalid, Result};
use crate::policy::Network;

use super::{InlineRedirect, InlineReturn, RateLimitRule, RewriteFlag, MAX_BODY_SIZE_CAP, MIN_BODY_SIZE};

pub(super) const FORBIDDEN_REQUEST_HEADERS: &[&str] = &[
    "host", "connection", "keep-alive", "transfer-encoding", "upgrade",
    "te", "trailer", "proxy-authorization", "proxy-authenticate", "content-length", "set-cookie",
];

pub(super) const FORBIDDEN_RESPONSE_HEADERS: &[&str] = &[
    "connection", "keep-alive", "transfer-encoding", "upgrade", "te", "trailer",
    "content-length", "proxy-authorization", "proxy-authenticate", "set-cookie",
    "strict-transport-security", "content-security-policy", "x-frame-options", "x-content-type-options",
];

pub(super) const FORBIDDEN_REMOVE_HEADERS: &[&str] = &[
    "content-length", "transfer-encoding", "set-cookie",
    "strict-transport-security", "content-security-policy", "x-frame-options", "x-content-type-options",
];

const ALLOWED_METHODS: &[&str] = &["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"];

pub(super) fn split_first(s: &str) -> (&str, &str) {
    let s = s.trim();
    match s.find(|c: char| c.is_whitespace()) {
        Some(idx) => (&s[..idx], s[idx..].trim_start()),
        None => (s, ""),
    }
}

pub(super) fn validate_location_prefix(prefix: &str, line_no: usize) -> Result<String> {
    if !prefix.starts_with('/')
        || prefix.contains('?')
        || prefix.contains('#')
        || prefix.contains("..")
        || prefix.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(invalid(format!("line {line_no}: invalid location prefix '{prefix}'")));
    }
    let normalized = if prefix.len() > 1 { prefix.trim_end_matches('/') } else { prefix };
    Ok(normalized.to_string())
}

pub(super) fn validate_header_name(raw: &str, forbidden: &[&str], line_no: usize) -> Result<String> {
    if raw.len() > 64 || raw.is_empty()
        || !raw.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
    {
        return Err(invalid(format!("line {line_no}: invalid header name '{raw}'")));
    }
    let lower = raw.to_ascii_lowercase();
    if forbidden.contains(&lower.as_str()) {
        return Err(invalid(format!("line {line_no}: header '{raw}' cannot be modified by custom config")));
    }
    Ok(lower)
}

pub(super) fn parse_header_pair(
    rest: &str,
    forbidden: &[&str],
    allow_empty: bool,
    line_no: usize,
) -> Result<(String, String)> {
    let (name_raw, value_raw) = split_first(rest);
    let name = validate_header_name(name_raw, forbidden, line_no)?;
    let raw_trimmed = value_raw.trim();
    let is_empty_quoted = raw_trimmed == "\"\"";
    let value = raw_trimmed
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(raw_trimmed);
    if value.is_empty() {
        if allow_empty && is_empty_quoted {
            return Ok((name, String::new()));
        }
        return Err(invalid(format!("line {line_no}: header value must be 1 to 1024 characters")));
    }
    validate_header_value(value, line_no)?;
    Ok((name, value.to_string()))
}

pub(super) fn parse_add_header(rest: &str, line_no: usize) -> Result<(String, String, bool)> {
    let (name_raw, value_tail) = split_first(rest);
    let name = validate_header_name(name_raw, FORBIDDEN_RESPONSE_HEADERS, line_no)?;
    let trimmed = value_tail.trim();
    let (value_raw, always) = trimmed
        .strip_suffix("always")
        .filter(|prefix| prefix.ends_with(char::is_whitespace))
        .map_or((trimmed, false), |prefix| (prefix.trim_end(), true));
    let value = value_raw
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(value_raw);
    if value.is_empty() {
        return Err(invalid(format!("line {line_no}: header value must be 1 to 1024 characters")));
    }
    validate_header_value(value, line_no)?;
    Ok((name, value.to_string(), always))
}

fn validate_header_value(value: &str, line_no: usize) -> Result<()> {
    if value.len() > 1024 {
        return Err(invalid(format!("line {line_no}: header value must be 1 to 1024 characters")));
    }
    if value.bytes().any(|b| !(b == b'\t' || (32..=126).contains(&b))) {
        return Err(invalid(format!("line {line_no}: header value contains invalid control characters")));
    }
    Ok(())
}

pub(super) fn parse_body_size(raw: &str, line_no: usize) -> Result<usize> {
    let lower = raw.to_ascii_lowercase();
    let (num_str, mult): (&str, usize) =
        if let Some(n) = lower.strip_suffix("mb").or_else(|| lower.strip_suffix('m')) {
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
        return Err(invalid(format!("line {line_no}: size must be between 1k and 64m")));
    }
    Ok(value)
}

pub(super) fn parse_timeout(raw: &str, max_secs: u64, line_no: usize) -> Result<u64> {
    let num = raw.trim().strip_suffix('s').unwrap_or(raw.trim()).trim();
    let secs = num
        .parse::<u64>()
        .map_err(|_| invalid(format!("line {line_no}: invalid timeout '{raw}'")))?;
    if secs == 0 || secs > max_secs {
        return Err(invalid(format!("line {line_no}: timeout must be between 1s and {max_secs}s")));
    }
    Ok(secs)
}

pub(super) fn parse_rate_limit(raw: &str, line_no: usize) -> Result<RateLimitRule> {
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

pub(super) fn push_ip_rules(rules: &mut Vec<IpRule>, action: IpAction, raw: &str, line_no: usize) -> Result<()> {
    if raw.eq_ignore_ascii_case("all") {
        rules.push(IpRule { action, cidr: "0.0.0.0/0".to_string() });
        rules.push(IpRule { action, cidr: "::/0".to_string() });
        return Ok(());
    }
    Network::parse(raw).map_err(|_| invalid(format!("line {line_no}: invalid IP or CIDR '{raw}'")))?;
    rules.push(IpRule { action, cidr: raw.to_string() });
    Ok(())
}

pub(super) fn validate_rewrite_target(target: &str, line_no: usize) -> Result<String> {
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
        return Err(invalid(format!("line {line_no}: invalid rewrite replacement '{target}'")));
    }
    Ok(target.to_string())
}

pub(super) fn parse_rewrite_flag(raw: &str, line_no: usize) -> Result<RewriteFlag> {
    match raw.to_ascii_lowercase().as_str() {
        "" | "break" => Ok(RewriteFlag::Break),
        "permanent" => Ok(RewriteFlag::Permanent),
        "redirect" => Ok(RewriteFlag::Redirect),
        _ => Err(invalid(format!("line {line_no}: rewrite flag must be break, permanent, or redirect"))),
    }
}

fn validate_redirect_target(target: &str, line_no: usize) -> Result<String> {
    let safe_relative = target.starts_with('/') && !target.starts_with("//");
    let safe_scheme = safe_relative || target.starts_with("http://") || target.starts_with("https://");
    if target.is_empty() || !safe_scheme || target.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(invalid(format!("line {line_no}: invalid redirect target '{target}'")));
    }
    Ok(target.to_string())
}

pub(super) fn parse_redirect(code_raw: &str, target: &str, line_no: usize) -> Result<InlineRedirect> {
    let status = code_raw
        .parse::<u16>()
        .ok()
        .filter(|c| matches!(c, 301 | 302 | 307 | 308))
        .ok_or_else(|| invalid(format!("line {line_no}: redirect status must be 301, 302, 307, or 308")))?;
    Ok(InlineRedirect { status, target: validate_redirect_target(target, line_no)? })
}

pub(super) fn parse_return(code_raw: &str, value_raw: &str, line_no: usize) -> Result<InlineReturn> {
    let status = code_raw
        .parse::<u16>()
        .ok()
        .filter(|c| matches!(c, 200 | 204 | 301 | 302 | 307 | 308 | 400 | 401 | 403 | 404 | 405 | 410 | 429 | 451 | 500 | 502 | 503))
        .ok_or_else(|| invalid(format!("line {line_no}: unsupported return status '{code_raw}'")))?;
    if matches!(status, 301 | 302 | 307 | 308) {
        return Ok(InlineReturn { status, value: Some(validate_redirect_target(value_raw, line_no)?) });
    }
    if value_raw.is_empty() {
        return Ok(InlineReturn { status, value: None });
    }
    if status == 204 {
        return Err(invalid(format!("line {line_no}: return 204 must not include a body")));
    }
    let text = value_raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(value_raw);
    if text.len() > 1024 || text.bytes().any(|b| b < 32 && b != b'\t' || b == 127) {
        return Err(invalid(format!("line {line_no}: return body must be <= 1024 printable chars")));
    }
    Ok(InlineReturn { status, value: Some(text.to_string()) })
}

pub(super) fn parse_on_off(raw: &str, name: &str, line_no: usize) -> Result<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "on" | "true" => Ok(true),
        "off" | "false" => Ok(false),
        _ => Err(invalid(format!("line {line_no}: {name} must be on or off"))),
    }
}

pub(super) fn parse_method(raw: &str, line_no: usize) -> Result<String> {
    let upper = raw.trim().to_ascii_uppercase();
    if ALLOWED_METHODS.contains(&upper.as_str()) { return Ok(upper); }
    Err(invalid(format!("line {line_no}: unsupported HTTP method '{raw}'")))
}

pub(super) fn parse_allow_methods(raw: &str, line_no: usize) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for token in raw.split_whitespace() {
        let method = parse_method(token, line_no)?;
        if !out.contains(&method) {
            out.push(method);
        }
    }
    if out.is_empty() {
        return Err(invalid(format!("line {line_no}: allow_methods requires at least one HTTP method")));
    }
    Ok(out)
}

pub(super) fn parse_try_files(raw: &str, line_no: usize) -> Result<String> {
    let tokens: Vec<&str> = raw.split_whitespace().collect();
    if tokens.len() < 2 {
        return Err(invalid(format!("line {line_no}: try_files expects '$uri [$uri/] /fallback'")));
    }
    for t in &tokens[..tokens.len() - 1] {
        if *t != "$uri" && *t != "$uri/" {
            return Err(invalid(format!("line {line_no}: try_files only supports $uri, $uri/, and a final /path fallback")));
        }
    }
    let fallback = tokens[tokens.len() - 1];
    validate_rewrite_target(fallback, line_no)
}

pub(super) fn parse_mime_type(raw: &str, line_no: usize) -> Result<String> {
    let val = raw.trim().trim_matches('"');
    let valid_chars = val.bytes().all(|b| b.is_ascii_alphanumeric() || b"/+-.;= ".contains(&b));
    if val.is_empty() || val.len() > 128 || !val.contains('/') || !valid_chars {
        return Err(invalid(format!("line {line_no}: invalid MIME type '{raw}'")));
    }
    Ok(val.to_string())
}

pub(super) fn parse_tries(raw: &str, line_no: usize) -> Result<u8> {
    let n = raw.trim().parse::<u8>().map_err(|_| invalid(format!("line {line_no}: invalid tries count '{raw}'")))?;
    if !(1..=5).contains(&n) {
        return Err(invalid(format!("line {line_no}: proxy_next_upstream_tries must be between 1 and 5")));
    }
    Ok(n)
}
