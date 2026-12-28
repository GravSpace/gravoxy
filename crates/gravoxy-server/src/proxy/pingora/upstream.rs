//! Upstream peer selection (DNS cache + SSRF IP pinning + LB failover) and request header filtering.

use std::io::Write;
use std::sync::Arc;

use gravoxy_core::Scheme;
use http::header::{HeaderName, AUTHORIZATION, CONTENT_LENGTH, HOST};
use http::HeaderValue;
use pingora::http::RequestHeader;
use pingora::prelude::*;

const X_FORWARDED_FOR: HeaderName = HeaderName::from_static("x-forwarded-for");
const X_FORWARDED_PROTO: HeaderName = HeaderName::from_static("x-forwarded-proto");
const X_FORWARDED_HOST: HeaderName = HeaderName::from_static("x-forwarded-host");

use crate::proxy::compiled_custom::CompiledReqHeader;
use crate::proxy::custom_headers::{
    expand_vars, RequestVarContext, PRESERVED_WHEN_HEADERS_OFF,
};
use crate::proxy::http_helpers::{FORWARDING_HEADER_NAMES, HOP_BY_HOP_NAMES};
use crate::proxy::ProxyState;

use super::{http_status_error, ProxyCtx};

/// Pick the next validated upstream peer using [`DnsCache`] IP pinning and LB ordering.
pub async fn select_upstream_peer(
    state: &ProxyState,
    ctx: &mut ProxyCtx,
) -> Result<Box<HttpPeer>> {
    let opts = ctx
        .opts
        .as_ref()
        .ok_or_else(|| http_status_error(502, "missing forward options"))?;
    let policy_gen = state.runtime_policy.generation();
    let total_targets = if ctx.is_lb {
        ctx.lb_targets.len()
    } else {
        usize::from(ctx.single_target.is_some())
    };
    let max_idx = total_targets.min(ctx.lb_max_tries);

    while ctx.lb_idx < max_idx {
        let target = if ctx.is_lb {
            &ctx.lb_targets[ctx.lb_idx]
        } else {
            let Some(single) = ctx.single_target.as_deref() else {
                break;
            };
            single
        };
        let authority: Arc<str> = if ctx.is_lb {
            Arc::from(target.authority())
        } else {
            ctx.single_authority
                .as_ref()
                .map(Arc::clone)
                .unwrap_or_else(|| Arc::from(target.authority()))
        };
        ctx.upstream_authority = Some(Arc::clone(&authority));

        let cached_addr = state
            .dns_cache
            .get_first_cached(&target.host, target.port, policy_gen);
        let resolved_addr = match cached_addr {
            Some(addr) => Ok(addr),
            None => {
                let policy = state.runtime_policy.upstream_policy();
                state
                    .dns_cache
                    .resolve_and_check(&policy, policy_gen, &target.host, target.port)
                    .await
                    .and_then(|addrs| {
                        addrs
                            .first()
                            .copied()
                            .ok_or_else(|| anyhow::anyhow!("upstream has no address"))
                    })
            }
        };

        match resolved_addr {
            Ok(addr) => {
                let is_https = target.scheme == Scheme::Https;
                let sni = if is_https {
                    ctx.upstream_sni
                        .as_deref()
                        .unwrap_or_else(|| target.host.trim_matches(['[', ']']))
                        .to_string()
                } else {
                    String::new()
                };
                let mut peer = HttpPeer::new(addr, is_https, sni);
                peer.options.connection_timeout = Some(opts.connect_timeout);
                peer.options.read_timeout = Some(opts.read_timeout);
                peer.options.write_timeout = Some(opts.send_timeout);
                peer.options.idle_timeout = Some(std::time::Duration::from_secs(60));
                peer.options.verify_cert = is_https;
                peer.options.verify_hostname = is_https;
                if ctx.is_lb {
                    ctx.lb_guard = Some(state.lb.enter_target(&authority));
                }
                return Ok(Box::new(peer));
            }
            Err(err) => {
                state.logs.record(
                    "proxy",
                    "warn",
                    &format!("{} -> {authority} resolve/policy failed: {err}", ctx.host_str()),
                );
            }
        }

        if ctx.lb_cooldown_secs > 0 {
            state.lb.mark_failed(&authority, ctx.lb_cooldown_secs);
        }
        ctx.lb_idx = ctx.lb_idx.saturating_add(1);
    }

    ctx.outcome = "upstream_error";
    Err(http_status_error(502, "upstream unavailable"))
}

/// Sanitize forwarding/hop-by-hop headers and apply custom request directives before sending upstream.
pub fn filter_upstream_request(upstream_request: &mut RequestHeader, ctx: &ProxyCtx) {
    let Some(opts) = &ctx.opts else {
        return;
    };
    let authority = ctx
        .upstream_authority
        .as_deref()
        .unwrap_or(&opts.host_header);

    if let Some(rewritten) = &opts.rewritten_path {
        if let Ok(uri) = rewritten.parse::<http::Uri>() {
            upstream_request.set_uri(uri);
        }
    }

    let mut strip_req_body_len = false;
    if let Some(val) = &ctx.upstream_host_header {
        let _ = upstream_request.insert_header(HOST, val.clone());
    } else if let Ok(val) = HeaderValue::from_str(authority) {
        let _ = upstream_request.insert_header(HOST, val);
    }
    for name in &FORWARDING_HEADER_NAMES {
        upstream_request.remove_header(name);
    }
    for name in &HOP_BY_HOP_NAMES {
        if ctx.is_ws && (name.as_str() == "connection" || name.as_str() == "upgrade") {
            continue;
        }
        upstream_request.remove_header(name);
    }
    if opts.strip_auth {
        upstream_request.remove_header(&AUTHORIZATION);
    }
    let mut ip_buf = [0u8; 45];
    let mut ip_cursor = std::io::Cursor::new(&mut ip_buf[..]);
    if write!(ip_cursor, "{}", ctx.peer.ip()).is_ok() {
        let len = ip_cursor.position() as usize;
        if let Ok(val) = HeaderValue::from_bytes(&ip_buf[..len]) {
            let _ = upstream_request.insert_header(X_FORWARDED_FOR, val);
        }
    }
    let _ = upstream_request.insert_header(
        X_FORWARDED_PROTO,
        HeaderValue::from_static(if ctx.is_tls { "https" } else { "http" }),
    );
    if let Some(val) = &ctx.forwarded_host_header {
        let _ = upstream_request.insert_header(X_FORWARDED_HOST, val.clone());
    } else {
        let client_host = opts.host_header.trim();
        if !client_host.is_empty() {
            if let Ok(val) = HeaderValue::from_str(client_host) {
                let _ = upstream_request.insert_header(X_FORWARDED_HOST, val);
            }
        }
    }

    if let Some(cscope) = &opts.compiled {
        strip_req_body_len = cscope.pass_request_body == Some(false);
        if let Some(method) = &cscope.proxy_method {
            if *method != upstream_request.method {
                upstream_request.set_method(method.clone());
            }
        }
        if cscope.pass_request_headers == Some(false) {
            let drop_names: Vec<HeaderName> = upstream_request
                .headers
                .keys()
                .filter(|k| !PRESERVED_WHEN_HEADERS_OFF.contains(&k.as_str()))
                .cloned()
                .collect();
            for name in drop_names {
                upstream_request.remove_header(&name);
            }
        }
        let var_ctx = cscope.needs_var_ctx.then(|| RequestVarContext {
            client_ip: opts.client_ip,
            client_port: opts.client_port,
            is_tls: ctx.is_tls,
            host_header: &opts.host_header,
            server_name: &opts.server_name,
            original_uri: &opts.original_uri,
            method: &opts.request_method,
            user_agent: &opts.user_agent,
        });
        for item in &cscope.request_headers_set {
            match item {
                CompiledReqHeader::Remove(name) => {
                    upstream_request.remove_header(name);
                }
                CompiledReqHeader::Static(name, val) => {
                    let _ = upstream_request.insert_header(name.clone(), val.clone());
                }
                CompiledReqHeader::Template(name, raw_val) => {
                    if let Some(ref vctx) = var_ctx {
                        let expanded = expand_vars(raw_val, vctx);
                        if let Ok(hdr_val) = HeaderValue::from_str(&expanded) {
                            let _ = upstream_request.insert_header(name.clone(), hdr_val);
                        }
                    }
                }
            }
        }
    }
    if strip_req_body_len {
        upstream_request.remove_header(&CONTENT_LENGTH);
    }
}

/// Mark failed LB target in cooldown and retry next target for idempotent requests.
pub fn handle_fail_to_connect(
    state: &ProxyState,
    ctx: &mut ProxyCtx,
    mut e: Box<Error>,
) -> Box<Error> {
    ctx.lb_guard = None;
    if let Some(authority) = &ctx.upstream_authority {
        if ctx.lb_cooldown_secs > 0 {
            state.lb.mark_failed(authority, ctx.lb_cooldown_secs);
        }
        state.logs.record(
            "proxy",
            "warn",
            &format!("{} -> {authority} connect failed: {e}", ctx.host_str()),
        );
    }

    let max_idx = ctx.lb_targets.len().min(ctx.lb_max_tries);
    let next = ctx.lb_idx.saturating_add(1);
    if ctx.can_retry_connect && next < max_idx {
        ctx.lb_idx = next;
        e.set_retry(true);
    } else {
        ctx.outcome = "upstream_error";
    }
    e
}
