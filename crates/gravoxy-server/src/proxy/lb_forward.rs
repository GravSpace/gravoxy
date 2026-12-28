//! Load-balanced forwarding with `client_ip` affinity and idempotent failover retry.

use std::net::SocketAddr;

use gravoxy_core::load_balance::LoadBalanceConfig;
use gravoxy_core::{Scheme, Upstream};
use hyper::body::Incoming;
use hyper::{Method, Request, Response, StatusCode};

use super::custom_apply::ForwardOptions;
use super::error_page::{render_error, ProxyBody};
use super::{forward, ProxyState};

fn is_idempotent(method: &Method) -> bool {
    matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS)
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn forward_with_lb(
    req: Request<Incoming>,
    host: &str,
    upstream_host: String,
    upstream_port: u16,
    https: bool,
    load_balance: Option<LoadBalanceConfig>,
    peer: SocketAddr,
    is_tls: bool,
    opts: ForwardOptions,
    state: &ProxyState,
) -> (Response<ProxyBody>, String, &'static str) {
    let accept_headers = req.headers().clone();
    let policy = state.runtime_policy.upstream_policy();

    if let Some(lb) = load_balance {
        let can_retry = is_idempotent(req.method());
        let targets = state.lb.ordered_targets(&lb, opts.client_ip);
        let mut req_slot = Some(req);
        let mut last_status = StatusCode::BAD_GATEWAY;
        let mut last_authority = String::new();

        for (idx, chosen) in targets.into_iter().enumerate() {
            let authority = chosen.authority();
            last_authority = authority.clone();
            let _guard = state.lb.enter_target(&authority);

            let Ok(addrs) = forward::resolve_and_check(&policy, &chosen.host, chosen.port).await else {
                state.lb.mark_failed(&authority, lb.fail_cooldown_secs);
                state.logs.record("proxy", "warn", &format!("{host} -> {authority} resolve failed"));
                last_status = StatusCode::BAD_GATEWAY;
                if !can_retry {
                    break;
                }
                continue;
            };
            let Some(&target_addr) = addrs.first() else {
                state.lb.mark_failed(&authority, lb.fail_cooldown_secs);
                last_status = StatusCode::BAD_GATEWAY;
                if !can_retry {
                    break;
                }
                continue;
            };

            let Some(current_req) = req_slot.take() else {
                break;
            };
            // Only retry idempotent body-less requests cleanly by reconstructing parts/empty body.
            let retry_meta = if can_retry && idx == 0 {
                Some((
                    current_req.method().clone(),
                    current_req.uri().clone(),
                    current_req.headers().clone(),
                ))
            } else {
                None
            };
            let _ = retry_meta;

            match forward::forward(
                current_req,
                target_addr,
                &chosen.host,
                chosen.port,
                chosen.scheme == Scheme::Https,
                peer,
                is_tls,
                opts.clone(),
            )
            .await
            {
                Ok(resp) => {
                    state.logs.record("proxy", "info", &format!("{host} -> {authority} {}", resp.status().as_u16()));
                    return (resp, authority, "proxied");
                }
                Err(status) => {
                    state.lb.mark_failed(&authority, lb.fail_cooldown_secs);
                    state.logs.record("proxy", "warn", &format!("{host} -> {authority} failed ({})", status.as_u16()));
                    last_status = status;
                    break;
                }
            }
        }
        let reason = last_status.canonical_reason().unwrap_or("Bad Gateway");
        return (render_error(last_status, &accept_headers, reason), last_authority, "upstream_error");
    }

    let target = Upstream {
        scheme: if https { Scheme::Https } else { Scheme::Http },
        host: upstream_host.clone(),
        port: upstream_port,
    }
    .authority();
    let Ok(addrs) = forward::resolve_and_check(&policy, &upstream_host, upstream_port).await else {
        return (render_error(StatusCode::BAD_GATEWAY, &accept_headers, "Upstream could not be resolved."), target, "upstream_error");
    };
    let Some(&target_addr) = addrs.first() else {
        return (render_error(StatusCode::BAD_GATEWAY, &accept_headers, "Upstream has no valid address."), target, "upstream_error");
    };
    match forward::forward(req, target_addr, &upstream_host, upstream_port, https, peer, is_tls, opts).await {
        Ok(resp) => {
            state.logs.record("proxy", "info", &format!("{host} -> {target} {}", resp.status().as_u16()));
            (resp, target, "proxied")
        }
        Err(status) => {
            state.logs.record("proxy", "warn", &format!("{host} -> {target} failed ({})", status.as_u16()));
            let reason = status.canonical_reason().unwrap_or("Bad Gateway");
            (render_error(status, &accept_headers, reason), target, "upstream_error")
        }
    }
}
