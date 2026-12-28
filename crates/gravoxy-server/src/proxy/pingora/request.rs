//! Pingora `request_filter` and streaming `request_body_filter` enforcement.

use std::sync::Arc;

use bytes::Bytes;
use http::header::{HeaderValue, CONTENT_LENGTH, HOST, USER_AGENT, WWW_AUTHENTICATE};
use http::StatusCode;
use pingora::prelude::Result;
use pingora::proxy::Session;

use crate::proxy::access_control::{evaluate_access_async, AccessVerdict};
use crate::proxy::custom_apply::{evaluate_preflight, resolve_scope, ForwardOptions, PreflightOutcome};
use crate::proxy::decision::{match_route, RouteDecision};
use crate::proxy::http_helpers::{is_websocket_upgrade, origin_form_str};
use crate::proxy::telemetry::RequestMeta;
use crate::proxy::ProxyState;
use crate::tls_listener::SniName;

use super::response::{respond_error, respond_plain, respond_redirect, write_proxy_response};
use super::{http_status_error, ProxyCtx};

/// Resolve the request authority from HTTP/1.1 `Host` or HTTP/2 `:authority`.
///
/// Rejects conflicting values per RFC 9113 by returning `Err(())`.
pub(super) fn resolve_authority(
    req_header: &pingora::http::RequestHeader,
) -> std::result::Result<Option<&str>, ()> {
    let hdr_host = req_header.headers.get(HOST).and_then(|v| v.to_str().ok());
    let uri_auth = req_header.uri.authority().map(|a| a.as_str());
    match (hdr_host, uri_auth) {
        (Some(h), Some(a)) if !h.eq_ignore_ascii_case(a) => Err(()),
        (Some(h), _) => Ok(Some(h)),
        (None, Some(a)) => Ok(Some(a)),
        (None, None) => Ok(None),
    }
}

/// Evaluate ACME HTTP-01, routing snapshot, ACL, custom directives, and body limits.
pub async fn handle_request_filter(
    state: &ProxyState,
    session: &mut Session,
    ctx: &mut ProxyCtx,
) -> Result<bool> {
    let req_header = session.req_header();
    let is_tls = session
        .digest()
        .is_some_and(|d| d.ssl_digest.is_some());
    let sni = session
        .digest()
        .and_then(|d| d.ssl_digest.as_ref())
        .and_then(|s| s.extension.get::<SniName>())
        .map(|s| s.0.as_str());
    let peer = session
        .client_addr()
        .and_then(|a| a.as_inet().copied())
        .unwrap_or_else(|| ([127, 0, 0, 1], 0).into());
    ctx.peer = peer;
    ctx.is_tls = is_tls;

    let path_and_query = origin_form_str(&req_header.uri);
    if let Some(resp) = crate::proxy::match_acme_challenge(
        path_and_query,
        &state.challenges,
        &state.logs,
        is_tls,
    ) {
        ctx.responded_early = true;
        ctx.outcome = "acme_http01";
        write_proxy_response(session, resp).await?;
        return Ok(true);
    }

    let host_header = match resolve_authority(req_header) {
        Ok(h) => h,
        Err(()) => {
            return respond_plain(session, ctx, StatusCode::BAD_REQUEST, "bad request authority", "ambiguous").await;
        }
    };
    let meta = RequestMeta::capture(
        state,
        peer,
        is_tls,
        &req_header.method,
        host_header.unwrap_or(""),
        path_and_query,
        &req_header.headers,
    );
    let client_ip = meta.client_ip;
    let loaded = state.snapshots.current_loaded();
    let snapshot = loaded.as_ref().map(|l| l.snapshot.as_ref());
    let decision = match_route(snapshot, host_header, path_and_query, is_tls, sni);
    ctx.meta = Some(meta);

    match decision {
        RouteDecision::NotReady => {
            let accept = session.req_header().headers.clone();
            respond_error(session, ctx, StatusCode::SERVICE_UNAVAILABLE, &accept, "No valid routing snapshot is loaded.", "not_ready").await
        }
        RouteDecision::UnknownHost => {
            let (resp, outcome) = crate::proxy::telemetry::unknown_host_response(state, path_and_query);
            ctx.status_override = Some(resp.status().as_u16());
            ctx.outcome = outcome;
            ctx.responded_early = true;
            write_proxy_response(session, resp).await?;
            Ok(true)
        }
        RouteDecision::HostNotFound => {
            let accept = session.req_header().headers.clone();
            respond_error(session, ctx, StatusCode::NOT_FOUND, &accept, "No route matches this host.", "not_found").await
        }
        RouteDecision::AmbiguousAuthority => {
            respond_plain(session, ctx, StatusCode::BAD_REQUEST, "bad request authority", "ambiguous").await
        }
        RouteDecision::ExploitBlocked => {
            if let Some(meta) = &ctx.meta {
                state.logs.record("proxy", "warn", &format!("blocked suspicious request host={} ip={client_ip} path={path_and_query}", meta.host));
            }
            ctx.actor = Some("denied".to_string());
            respond_plain(session, ctx, StatusCode::FORBIDDEN, "forbidden", "blocked_exploit").await
        }
        RouteDecision::Redirect { status, location } => {
            let code = StatusCode::from_u16(status).unwrap_or(StatusCode::MOVED_PERMANENTLY);
            respond_redirect(session, ctx, code, &location).await
        }
        RouteDecision::RedirectToHttps { host } => {
            let location = format!("https://{host}{path_and_query}");
            respond_redirect(session, ctx, StatusCode::PERMANENT_REDIRECT, &location).await
        }
        RouteDecision::Forward { route } => {
            let host = route.hostname.as_str();
            let compiled_route = loaded.as_ref().and_then(|l| l.routes.get(host));
            let host_arc: Arc<str> = compiled_route
                .map(|m| Arc::clone(&m.host))
                .unwrap_or_else(|| Arc::from(host));
            ctx.host = Some(Arc::clone(&host_arc));
            ctx.acl_id = route.access_list.as_ref().map(ToString::to_string);
            ctx.forwarded_host_header = session.req_header().headers.get(HOST).cloned();

            let mut strip_auth = false;
            if let (Some(snap), Some(acl_id)) = (snapshot, route.access_list.as_ref()) {
                if let Some(acl) = snap.access_lists.get(acl_id.as_str()) {
                    let acl_headers = session.req_header().headers.clone();
                    match evaluate_access_async(acl, client_ip, &acl_headers).await {
                        AccessVerdict::Allow { strip_auth: s, auth_user } => {
                            strip_auth = s;
                            if let Some(user) = auth_user {
                                ctx.actor = Some(user);
                            }
                        }
                        AccessVerdict::Forbidden { attempted_user } => {
                            ctx.actor = Some(attempted_user.unwrap_or_else(|| "denied".to_string()));
                            state.logs.record("proxy", "warn", &format!("{host} denied by access list (ip={client_ip})"));
                            return respond_plain(session, ctx, StatusCode::FORBIDDEN, "forbidden", "blocked_acl").await;
                        }
                        AccessVerdict::Unauthorized { attempted_user } => {
                            ctx.actor = Some(attempted_user.unwrap_or_else(|| "unauthorized".to_string()));
                            let mut resp = crate::proxy::http_helpers::text(StatusCode::UNAUTHORIZED, "unauthorized");
                            resp.headers_mut().insert(WWW_AUTHENTICATE, HeaderValue::from_static("Basic realm=\"Gravoxy\""));
                            ctx.status_override = Some(401);
                            ctx.outcome = "unauthorized";
                            ctx.responded_early = true;
                            write_proxy_response(session, resp).await?;
                            return Ok(true);
                        }
                    }
                }
            }

            let req_headers = &session.req_header().headers;
            let (compiled_scope, loc_key) = compiled_route
                .and_then(|m| m.custom.as_ref())
                .map(|c| {
                    let (s, k) = c.resolve_for_path(path_and_query);
                    (Some(Arc::clone(s)), k.filter(|_| s.has_preflight_rules).map(str::to_string))
                })
                .unwrap_or((None, None));
            let needs_var_ctx = compiled_scope.as_ref().is_some_and(|s| s.needs_var_ctx);
            let needs_method = compiled_scope
                .as_ref()
                .is_some_and(|s| s.needs_var_ctx || s.needs_method);
            let has_raw_fallback = compiled_scope.is_none() && route.custom_config.is_some();

            let user_agent = if needs_var_ctx || has_raw_fallback {
                req_headers
                    .get(USER_AGENT)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
                    .to_string()
            } else {
                String::new()
            };
            let method = if needs_method || has_raw_fallback {
                session.req_header().method.as_str().to_string()
            } else {
                String::new()
            };
            let host_header_arc = ctx
                .meta
                .as_ref()
                .map(|m| Arc::clone(&m.host))
                .unwrap_or_else(|| Arc::clone(&host_arc));
            let original_uri = if needs_var_ctx
                || has_raw_fallback
                || compiled_scope.as_ref().is_some_and(|s| s.has_preflight_rules)
            {
                path_and_query.to_string()
            } else {
                String::new()
            };
            let mut opts = ForwardOptions::defaults(
                strip_auth,
                route.websockets,
                route.hsts,
                host_header_arc,
                host_arc,
                original_uri,
                method,
                user_agent,
                client_ip,
                peer.port(),
            );
            if let Some(cscope) = compiled_scope {
                if cscope.has_preflight_rules {
                    if let Some(raw_scope) = cscope.preflight_scope.clone() {
                        match evaluate_preflight(opts, raw_scope, loc_key, req_headers, route.block_exploits, &state.rate_limiter) {
                            PreflightOutcome::Continue(next) => {
                                opts = next.with_compiled_scope(cscope);
                            }
                            PreflightOutcome::Respond { response, outcome, log_msg } => {
                                if let Some(msg) = log_msg {
                                    state.logs.record("proxy", "warn", &msg);
                                }
                                ctx.status_override = Some(response.status().as_u16());
                                ctx.outcome = outcome;
                                ctx.responded_early = true;
                                write_proxy_response(session, response).await?;
                                return Ok(true);
                            }
                        }
                    }
                } else {
                    opts = opts.with_compiled_scope(cscope);
                }
            } else if has_raw_fallback {
                if let Some((scope, loc_key)) = resolve_scope(
                    route.parsed_custom.as_ref(),
                    route.custom_config.as_deref(),
                    &opts.original_uri,
                ) {
                    match evaluate_preflight(opts, scope, loc_key, req_headers, route.block_exploits, &state.rate_limiter) {
                        PreflightOutcome::Continue(next) => opts = *next,
                        PreflightOutcome::Respond { response, outcome, log_msg } => {
                            if let Some(msg) = log_msg {
                                state.logs.record("proxy", "warn", &msg);
                            }
                            ctx.status_override = Some(response.status().as_u16());
                            ctx.outcome = outcome;
                            ctx.responded_early = true;
                            write_proxy_response(session, response).await?;
                            return Ok(true);
                        }
                    }
                }
            }

            let req_headers = &session.req_header().headers;
            let drop_body = opts
                .compiled
                .as_ref()
                .and_then(|c| c.pass_request_body)
                .or_else(|| opts.directives.as_ref().and_then(|d| d.pass_request_body))
                == Some(false);
            if !drop_body {
                if let Some(len) = req_headers
                    .get(CONTENT_LENGTH)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.parse::<usize>().ok())
                {
                    if len > opts.max_request_bytes {
                        return respond_plain(session, ctx, StatusCode::PAYLOAD_TOO_LARGE, "payload too large", "body_too_large").await;
                    }
                }
            }

            let ws = is_websocket_upgrade(req_headers);
            ctx.is_ws = opts.websockets && ws;
            ctx.can_retry_connect = matches!(
                session.req_header().method,
                http::Method::GET | http::Method::HEAD | http::Method::OPTIONS
            );

            if let Some(lb) = &route.load_balance {
                let tries = opts
                    .compiled
                    .as_ref()
                    .and_then(|c| c.next_upstream_tries)
                    .or_else(|| opts.directives.as_ref().and_then(|d| d.next_upstream_tries))
                    .map(usize::from)
                    .unwrap_or(usize::MAX);
                ctx.is_lb = true;
                ctx.single_authority = None;
                ctx.single_target = None;
                ctx.upstream_host_header = None;
                ctx.upstream_sni = None;
                ctx.lb_targets = state.lb.ordered_targets(lb, client_ip);
                ctx.lb_max_tries = tries;
                ctx.lb_cooldown_secs = lb.fail_cooldown_secs;
            } else {
                ctx.is_lb = false;
                ctx.lb_targets.clear();
                ctx.single_authority = compiled_route.map(|m| Arc::clone(&m.upstream_authority));
                ctx.upstream_host_header = compiled_route.and_then(|m| m.upstream_host_header.clone());
                ctx.upstream_sni = compiled_route.and_then(|m| m.upstream_sni.clone());
                ctx.single_target = Some(
                    compiled_route
                        .map(|m| Arc::clone(&m.upstream_target))
                        .unwrap_or_else(|| {
                            Arc::new(gravoxy_core::Upstream {
                                scheme: route.scheme,
                                host: route.upstream_host.clone(),
                                port: route.upstream_port,
                            })
                        }),
                );
                ctx.lb_max_tries = 1;
                ctx.lb_cooldown_secs = 0;
            }

            ctx.lb_idx = 0;
            ctx.opts = Some(opts);
            Ok(false)
        }
    }
}

/// Enforce `proxy_pass_request_body off` and streaming `client_max_body_size` cap.
pub fn handle_request_body_filter(body: &mut Option<Bytes>, ctx: &mut ProxyCtx) -> Result<()> {
    let Some(opts) = &ctx.opts else {
        return Ok(());
    };
    let drop_body = opts
        .compiled
        .as_ref()
        .and_then(|c| c.pass_request_body)
        .or_else(|| opts.directives.as_ref().and_then(|d| d.pass_request_body))
        == Some(false);
    if drop_body {
        *body = None;
        return Ok(());
    }
    if let Some(chunk) = body.as_ref() {
        ctx.req_body_bytes = ctx.req_body_bytes.saturating_add(chunk.len());
        if ctx.req_body_bytes > opts.max_request_bytes {
            ctx.outcome = "body_too_large";
            return Err(http_status_error(413, "request body too large"));
        }
    }
    Ok(())
}
