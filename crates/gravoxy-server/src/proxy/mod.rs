//! The proxy data plane.
//!
//! Reads routing decisions from an immutable [`Snapshot`] held in an `ArcSwap`,
//! handles ACME HTTP-01 challenges, Access Lists, Redirects, 404 hosts,
//! Load-Balanced upstreams, WebSocket upgrades, and TCP/UDP streams.

pub mod access_control;
pub mod custom_apply;
pub mod decision;
pub mod error_page;
pub mod forward;
pub mod health_check;
mod lb_forward;
pub mod listener;
pub mod load_balancer;
pub mod log_sink;
pub mod rate_limit;
pub mod stream;
pub mod telemetry;
#[cfg(test)]
mod tests;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use hyper::body::{Body, Incoming};
use hyper::header::{HeaderValue, HOST, LOCATION, WWW_AUTHENTICATE};
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode};

use crate::acme::ChallengeRegistry;
use crate::analytics::geo::GeoResolver;
use crate::analytics::AnalyticsSink;
use crate::runtime_policy::RuntimePolicy;
use crate::runtime_settings::RuntimeSettings;
use crate::snapshot_store::SnapshotStore;

use access_control::{evaluate_access_async, AccessVerdict};
use custom_apply::ForwardOptions;
pub use decision::{decide_request, Decision};
pub use listener::{serve_with_mode, ListenerMode};
use error_page::{render_error, ProxyBody};
use lb_forward::forward_with_lb;
use load_balancer::LbRuntime;
use log_sink::LogSink;
use rate_limit::RateLimiter;
use telemetry::{EmitOutcome, RequestMeta};

/// Shared proxy state.
#[derive(Clone)]
pub struct ProxyState {
    pub snapshots: Arc<SnapshotStore>,
    pub tls: Option<Arc<crate::tls_listener::SniResolver>>,
    pub challenges: ChallengeRegistry,
    pub lb: Arc<LbRuntime>,
    pub rate_limiter: Arc<RateLimiter>,
    pub logs: LogSink,
    pub analytics: AnalyticsSink,
    pub runtime_settings: Arc<RuntimeSettings>,
    pub runtime_policy: Arc<RuntimePolicy>,
    pub geo: Arc<GeoResolver>,
}

pub(crate) async fn serve_http<I>(
    io: I,
    peer: SocketAddr,
    state: ProxyState,
    is_tls: bool,
    sni: Option<String>,
) -> Result<()>
where
    I: hyper::rt::Read + hyper::rt::Write + Unpin + Send + 'static,
{
    let service = service_fn(move |req: Request<Incoming>| {
        let state = state.clone();
        let sni = sni.clone();
        async move {
            Ok::<_, std::convert::Infallible>(
                handle_request(req, peer, state, is_tls, sni.as_deref()).await,
            )
        }
    });

    hyper::server::conn::http1::Builder::new()
        .timer(hyper_util::rt::TokioTimer::new())
        .header_read_timeout(Duration::from_secs(10))
        .serve_connection(io, service)
        .with_upgrades()
        .await
        .context("serve connection")?;
    Ok(())
}

pub(crate) fn match_acme_challenge(
    path_and_query: &str,
    challenges: &ChallengeRegistry,
    logs: &LogSink,
    is_tls: bool,
) -> Option<Response<ProxyBody>> {
    let token = path_and_query.strip_prefix("/.well-known/acme-challenge/")?;
    let clean_token = token.split(['?', '#']).next().unwrap_or(token).trim();
    if clean_token.is_empty() {
        return None;
    }
    if let Some(key_auth) = challenges.get(clean_token) {
        logs.record(
            "acme",
            "info",
            &format!("served http-01 challenge token (tls={is_tls})"),
        );
        return Some(forward::text(StatusCode::OK, &key_auth));
    }
    logs.record(
        "acme",
        "warn",
        &format!("received http-01 request for unknown token (tls={is_tls})"),
    );
    None
}

async fn handle_request(
    req: Request<Incoming>,
    peer: SocketAddr,
    state: ProxyState,
    is_tls: bool,
    sni: Option<&str>,
) -> Response<ProxyBody> {
    let accept_headers = req.headers().clone();
    let path_and_query = forward::origin_form(req.uri());
    if let Some(resp) = match_acme_challenge(&path_and_query, &state.challenges, &state.logs, is_tls)
    {
        return resp;
    }

    let snapshot = state.snapshots.current();
    let host_header = req
        .headers()
        .get(HOST)
        .and_then(|value: &HeaderValue| value.to_str().ok())
        .map(str::to_string);
    let meta = RequestMeta::capture(
        peer,
        is_tls,
        req.method(),
        host_header.as_deref().unwrap_or(""),
        &path_and_query,
        req.headers(),
    );

    match decide_request(
        snapshot.as_ref(),
        host_header.as_deref(),
        &path_and_query,
        is_tls,
        sni,
    ) {
        Decision::NotReady => {
            telemetry::emit_status(&state, &meta, 503, "not_ready", "anonymous", None);
            render_error(
                StatusCode::SERVICE_UNAVAILABLE,
                &accept_headers,
                "No valid routing snapshot is loaded.",
            )
        }
        Decision::UnknownHost => {
            let (resp, outcome) = telemetry::unknown_host_response(&state, &path_and_query);
            telemetry::emit_status(&state, &meta, resp.status().as_u16(), outcome, "anonymous", None);
            resp
        }
        Decision::HostNotFound => {
            telemetry::emit_status(&state, &meta, 404, "not_found", "anonymous", None);
            render_error(StatusCode::NOT_FOUND, &accept_headers, "No route matches this host.")
        }
        Decision::AmbiguousAuthority => {
            telemetry::emit_status(&state, &meta, 400, "ambiguous", "anonymous", None);
            forward::text(StatusCode::BAD_REQUEST, "bad request authority")
        }
        Decision::ExploitBlocked => {
            let client_ip = meta.client_ip(&state);
            state.logs.record(
                "proxy",
                "warn",
                &format!("blocked suspicious request host={} ip={client_ip} path={}", meta.host, path_and_query),
            );
            telemetry::emit_status(&state, &meta, 403, "blocked_exploit", "denied", None);
            forward::text(StatusCode::FORBIDDEN, "forbidden")
        }
        Decision::Redirect { status, location } => {
            let code = StatusCode::from_u16(status).unwrap_or(StatusCode::MOVED_PERMANENTLY);
            telemetry::emit_status(&state, &meta, code.as_u16(), "redirect", "anonymous", None);
            let mut response = forward::text(code, "");
            if let Ok(value) = HeaderValue::from_str(&location) {
                response.headers_mut().insert(LOCATION, value);
            }
            response
        }
        Decision::RedirectToHttps { host } => {
            let location = format!("https://{host}{path_and_query}");
            telemetry::emit_status(&state, &meta, 308, "redirect", "anonymous", None);
            let mut response = forward::text(StatusCode::PERMANENT_REDIRECT, "");
            if let Ok(value) = HeaderValue::from_str(&location) {
                response.headers_mut().insert(LOCATION, value);
            }
            response
        }
        Decision::Forward {
            host,
            upstream_host,
            upstream_port,
            https,
            load_balance,
            access_list,
            websockets,
            block_exploits,
            hsts,
            custom_config,
            parsed_custom,
        } => {
            let mut strip_auth = false;
            let mut actor = "anonymous".to_string();
            let acl_used = access_list.clone();
            let client_ip = meta.client_ip(&state);
            if let (Some(snap), Some(acl_id)) = (snapshot.as_ref(), access_list.as_deref()) {
                if let Some(acl) = snap.access_lists.get(acl_id) {
                    match evaluate_access_async(acl, client_ip, req.headers()).await {
                        AccessVerdict::Allow {
                            strip_auth: s,
                            auth_user,
                        } => {
                            strip_auth = s;
                            if let Some(user) = auth_user {
                                actor = user;
                            }
                        }
                        AccessVerdict::Forbidden { attempted_user } => {
                            let who = attempted_user.as_deref().unwrap_or("denied");
                            state.logs.record("proxy", "warn", &format!("{host} denied by access list (ip={client_ip})"));
                            telemetry::emit_status(&state, &meta, 403, "blocked_acl", who, acl_used);
                            return forward::text(StatusCode::FORBIDDEN, "forbidden");
                        }
                        AccessVerdict::Unauthorized { attempted_user } => {
                            let who = attempted_user.as_deref().unwrap_or("unauthorized");
                            telemetry::emit_status(&state, &meta, 401, "unauthorized", who, acl_used);
                            let mut resp = forward::text(StatusCode::UNAUTHORIZED, "unauthorized");
                            resp.headers_mut().insert(
                                WWW_AUTHENTICATE,
                                HeaderValue::from_static("Basic realm=\"Gravoxy\""),
                            );
                            return resp;
                        }
                    }
                }
            }

            let mut opts = ForwardOptions::defaults(
                strip_auth,
                websockets,
                hsts,
                host_header.clone().unwrap_or_else(|| host.clone()),
                path_and_query.clone(),
                client_ip,
            );
            if let Some(scope) = custom_apply::resolve_scope(
                parsed_custom.as_deref(),
                custom_config.as_deref(),
                &path_and_query,
            ) {
                if let Some(rule) = scope.rate_limit {
                    if !state.rate_limiter.allow(&host, client_ip, rule) {
                        state.logs.record("proxy", "warn", &format!("{host} rate limit exceeded (ip={client_ip})"));
                        telemetry::emit_status(&state, &meta, 429, "rate_limited", &actor, acl_used);
                        return render_error(StatusCode::TOO_MANY_REQUESTS, &accept_headers, "Too many requests.");
                    }
                }
                if !custom_apply::ip_allowed(&scope, client_ip) {
                    state.logs.record("proxy", "warn", &format!("{host} denied by custom config IP rule (ip={client_ip})"));
                    telemetry::emit_status(&state, &meta, 403, "blocked_acl", "denied", acl_used);
                    return forward::text(StatusCode::FORBIDDEN, "forbidden");
                }
                if let Some(redir) = &scope.redirect {
                    let code = StatusCode::from_u16(redir.status).unwrap_or(StatusCode::MOVED_PERMANENTLY);
                    telemetry::emit_status(&state, &meta, code.as_u16(), "redirect", &actor, acl_used);
                    let mut resp = forward::text(code, "");
                    if let Ok(value) = HeaderValue::from_str(&redir.target) {
                        resp.headers_mut().insert(LOCATION, value);
                    }
                    custom_apply::apply_response_headers(resp.headers_mut(), &scope);
                    return resp;
                }
                let rewritten = scope.rewrite.as_ref().and_then(|r| custom_apply::apply_rewrite(r, &path_and_query));
                if block_exploits && rewritten.as_deref().is_some_and(decision::looks_like_exploit) {
                    telemetry::emit_status(&state, &meta, 403, "blocked_exploit", "denied", acl_used);
                    return forward::text(StatusCode::FORBIDDEN, "forbidden");
                }
                opts = opts.with_directives(scope, rewritten);
            }

            let (resp, target, outcome) = forward_with_lb(
                req,
                &host,
                upstream_host,
                upstream_port,
                https,
                load_balance,
                peer,
                is_tls,
                opts,
                &state,
            )
            .await;
            let resp_bytes = Body::size_hint(resp.body()).exact().unwrap_or(0) as usize;
            telemetry::emit(
                &state,
                &meta,
                EmitOutcome {
                    status: resp.status().as_u16(),
                    outcome,
                    actor: &actor,
                    upstream: Some(target),
                    resp_bytes,
                    acl_id: acl_used,
                },
            );
            resp
        }
    }
}


