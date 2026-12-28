use crate::access_list::IpAction;
use crate::error::{invalid, Result};

use super::validators::{
    parse_add_header, parse_allow_methods, parse_body_size, parse_header_pair, parse_method,
    parse_mime_type, parse_on_off, parse_rate_limit, parse_redirect, parse_return,
    parse_rewrite_flag, parse_timeout, parse_tries, parse_try_files, push_ip_rules, split_first,
    validate_header_name, validate_location_prefix, validate_rewrite_target,
    FORBIDDEN_REMOVE_HEADERS, FORBIDDEN_REQUEST_HEADERS,
};
use super::{DirectiveScope, RewriteRule};

pub(super) fn parse_location_header(rest: &str, line_no: usize) -> Result<(String, bool)> {
    let target = rest
        .strip_suffix('{')
        .map(str::trim)
        .ok_or_else(|| invalid(format!("line {line_no}: location block must end with '{{'")))?;
    let (exact, path_raw) = if let Some(after_eq) = target.strip_prefix('=') {
        (true, after_eq.trim())
    } else {
        (false, target)
    };
    let prefix = validate_location_prefix(path_raw, line_no)?;
    Ok((prefix, exact))
}

pub(super) fn apply_directive(scope: &mut DirectiveScope, line: &str, line_no: usize) -> Result<()> {
    let (name, rest) = split_first(line);
    match name {
        "proxy_set_header" => {
            let (hdr, val) = parse_header_pair(rest, FORBIDDEN_REQUEST_HEADERS, true, line_no)?;
            upsert_header(&mut scope.request_headers_set, hdr, val);
        }
        "add_header" => {
            let (hdr, val, always) = parse_add_header(rest, line_no)?;
            set_always_flag(&mut scope.response_headers_always, &hdr, always);
            upsert_header(&mut scope.response_headers_add, hdr, val);
        }
        "remove_header" | "proxy_hide_header" => {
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
        "client_body_timeout" => {
            scope.client_body_timeout_secs = Some(parse_timeout(rest.trim(), 120, line_no)?);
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
            let (prefix, tail) = split_first(rest);
            let (replacement, flag_raw) = split_first(tail);
            let p = validate_location_prefix(prefix, line_no)?;
            let r = validate_rewrite_target(replacement.trim(), line_no)?;
            let flag = parse_rewrite_flag(flag_raw.trim(), line_no)?;
            scope.rewrite = Some(RewriteRule { prefix: p, replacement: r, flag });
        }
        "redirect" => {
            let (code_raw, target_raw) = split_first(rest);
            scope.redirect = Some(parse_redirect(code_raw, target_raw.trim(), line_no)?);
            scope.return_rule = None;
        }
        "return" => {
            let (code_raw, value_raw) = split_first(rest);
            scope.return_rule = Some(parse_return(code_raw, value_raw.trim(), line_no)?);
            scope.redirect = None;
        }
        "server_tokens" => scope.server_tokens = Some(parse_on_off(rest, name, line_no)?),
        "proxy_pass_request_headers" => {
            scope.pass_request_headers = Some(parse_on_off(rest, name, line_no)?);
        }
        "proxy_pass_request_body" => {
            scope.pass_request_body = Some(parse_on_off(rest, name, line_no)?);
        }
        "proxy_method" => scope.proxy_method = Some(parse_method(rest, line_no)?),
        "allow_methods" => scope.allow_methods = parse_allow_methods(rest, line_no)?,
        "try_files" => scope.try_files_fallback = Some(parse_try_files(rest, line_no)?),
        "default_type" => scope.default_type = Some(parse_mime_type(rest, line_no)?),
        "proxy_intercept_errors" => {
            scope.intercept_errors = Some(parse_on_off(rest, name, line_no)?);
        }
        "proxy_next_upstream_tries" => {
            scope.next_upstream_tries = Some(parse_tries(rest, line_no)?);
        }
        _ => {
            return Err(invalid(format!("line {line_no}: unsupported directive '{name}'")));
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

fn set_always_flag(list: &mut Vec<String>, name: &str, always: bool) {
    if always {
        if !list.iter().any(|h| h == name) {
            list.push(name.to_string());
        }
    } else {
        list.retain(|h| h != name);
    }
}

pub(super) fn merge_scope(merged: &mut DirectiveScope, d: &DirectiveScope) {
    for (k, v) in &d.request_headers_set {
        upsert_header(&mut merged.request_headers_set, k.clone(), v.clone());
    }
    for (k, v) in &d.response_headers_add {
        let always = d.response_headers_always.iter().any(|h| h == k);
        set_always_flag(&mut merged.response_headers_always, k, always);
        upsert_header(&mut merged.response_headers_add, k.clone(), v.clone());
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
