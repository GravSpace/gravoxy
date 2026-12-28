//! The proxy data plane.
//!
//! Reads routing decisions from an immutable [`Snapshot`] held in an `ArcSwap`,
//! handles ACME HTTP-01 challenges, Access Lists, Redirects, 404 hosts,
//! Load-Balanced upstreams, WebSocket upgrades, and TCP/UDP streams.

pub mod access_control;
pub mod decision;
pub mod forward;
pub mod load_balancer;
pub mod log_sink;
pub mod stream;
pub mod telemetry;
#[cfg(test)]
mod tests;

use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::{Context, Result};
use bytes::Bytes;
use gravoxy_core::load_balance::LoadBalanceConfig;
use gravoxy_core::policy::Network;
use gravoxy_core::{Scheme, Upstream, UpstreamPolicy};
use http_body_util::Full;
use hyper::body::{Body, Incoming};
use hyper::header::{HeaderValue, HOST, LOCATION, WWW_AUTHENTICATE};
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use tokio::net::TcpListener;
use tokio::sync::watch;

use crate::acme::ChallengeRegistry;
use crate::analytics::geo::GeoResolver;
use crate::analytics::AnalyticsSink;
use crate::runtime_settings::RuntimeSettings;
use crate::snapshot_store::SnapshotStore;

use access_control::{evaluate_access, AccessVerdict};
pub use decision::{decide_request, Decision};
use load_balancer::LbRuntime;
use log_sink::LogSink;
use telemetry::{EmitOutcome, RequestMeta};

/// Shared proxy state.
#[derive(Clone)]
pub struct ProxyState {
    pub snapshots: Arc<SnapshotStore>,
    pub policy: Arc<UpstreamPolicy>,
    pub tls: Option<Arc<crate::tls_listener::SniResolver>>,
    pub challenges: ChallengeRegistry,
    pub lb: Arc<LbRuntime>,
    pub logs: LogSink,
    pub analytics: AnalyticsSink,
    pub runtime_settings: Arc<RuntimeSettings>,
    pub trusted_proxies: Arc<Vec<Network>>,
    pub geo: Arc<GeoResolver>,
}

fn looks_like_tls(first_byte: u8) -> bool {
    first_byte == 0x16
}

/// Run the public listener until `shutdown` fires.
pub async fn serve(
    addr: SocketAddr,
    state: ProxyState,
    mut shutdown: watch::Receiver<bool>,
) -> Result<()> {
    let listener = TcpListener::bind(addr)
        .await
        .with_context(|| format!("bind proxy listener {addr}"))?;
    tracing::info!(%addr, "proxy listener ready");

    loop {
        tokio::select! {
            accepted = listener.accept() => {
                let Ok((stream, peer)) = accepted else { continue };
                let state = state.clone();
                tokio::spawn(async move {
                    if let Err(err) = handle_connection(stream, peer, state).await {
                        tracing::debug!(error = %err, %peer, "connection ended with an error");
                    }
                });
            }
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    tracing::info!("proxy listener shutting down");
                    return Ok(());
                }
            }
        }
    }
}

async fn handle_connection(
    stream: tokio::net::TcpStream,
    peer: SocketAddr,
    state: ProxyState,
) -> Result<()> {
    let mut probe = [0u8; 1];
    let n = stream.peek(&mut probe).await.context("peek connection")?;
    if n == 0 {
        return Ok(());
    }

    if looks_like_tls(probe[0]) {
        let Some(resolver) = state.tls.clone() else {
            return Ok(());
        };
        let config = crate::tls_listener::server_config(resolver)?;
        let acceptor = tokio_rustls::TlsAcceptor::from(config);
        let tls_stream = match acceptor.accept(stream).await {
            Ok(stream) => stream,
            Err(err) => {
                tracing::debug!(error = %err, %peer, "TLS handshake refused");
                return Ok(());
            }
        };
        let sni = tls_stream.get_ref().1.server_name().map(str::to_string);
        serve_http(TokioIo::new(tls_stream), peer, state, true, sni).await
    } else {
        serve_http(TokioIo::new(stream), peer, state, false, None).await
    }
}

async fn serve_http<I>(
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
) -> Option<Response<Full<Bytes>>> {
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
) -> Response<Full<Bytes>> {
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
            forward::text(
                StatusCode::SERVICE_UNAVAILABLE,
                "gravoxy: no valid routing snapshot is loaded",
            )
        }
        Decision::UnknownHost => {
            let (resp, outcome) = telemetry::unknown_host_response(&state, &path_and_query);
            telemetry::emit_status(&state, &meta, resp.status().as_u16(), outcome, "anonymous", None);
            resp
        }
        Decision::HostNotFound => {
            telemetry::emit_status(&state, &meta, 404, "not_found", "anonymous", None);
            forward::text(StatusCode::NOT_FOUND, "not found")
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
        } => {
            let mut strip_auth = false;
            let mut actor = "anonymous".to_string();
            let acl_used = access_list.clone();
            if let (Some(snap), Some(acl_id)) = (snapshot.as_ref(), access_list.as_deref()) {
                if let Some(acl) = snap.access_lists.get(acl_id) {
                    let client_ip = meta.client_ip(&state);
                    match evaluate_access(acl, client_ip, req.headers()) {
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

            let (resp, target, outcome) = forward_with_lb(
                req,
                &host,
                upstream_host,
                upstream_port,
                https,
                load_balance,
                peer,
                is_tls,
                strip_auth,
                websockets,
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

#[allow(clippy::too_many_arguments)]
async fn forward_with_lb(
    req: Request<Incoming>,
    host: &str,
    upstream_host: String,
    upstream_port: u16,
    https: bool,
    load_balance: Option<LoadBalanceConfig>,
    peer: SocketAddr,
    is_tls: bool,
    strip_auth: bool,
    websockets: bool,
    state: &ProxyState,
) -> (Response<Full<Bytes>>, String, &'static str) {
    if let Some(lb) = load_balance {
        let targets = state.lb.ordered_targets(&lb, peer.ip());
        if let Some(chosen) = targets.into_iter().next() {
            let authority = chosen.authority();
            let _guard = state.lb.enter_target(&authority);
            if forward::resolve_and_check(&state.policy, &chosen.host, chosen.port)
                .await
                .is_err()
            {
                return (
                    forward::text(StatusCode::BAD_GATEWAY, "bad gateway"),
                    authority,
                    "upstream_error",
                );
            }
            return match forward::forward(
                req,
                &chosen.host,
                chosen.port,
                chosen.scheme == Scheme::Https,
                peer,
                is_tls,
                strip_auth,
                websockets,
            )
            .await
            {
                Ok(resp) => {
                    state.logs.record("proxy", "info", &format!("{host} -> {authority} {}", resp.status().as_u16()));
                    (resp, authority, "proxied")
                }
                Err(status) => {
                    state.lb.mark_failed(&authority, lb.fail_cooldown_secs);
                    state.logs.record("proxy", "warn", &format!("{host} -> {authority} failed ({})", status.as_u16()));
                    (
                        forward::text(status, status.canonical_reason().unwrap_or("bad gateway")),
                        authority,
                        "upstream_error",
                    )
                }
            };
        }
    }

    let target = Upstream {
        scheme: if https { Scheme::Https } else { Scheme::Http },
        host: upstream_host.clone(),
        port: upstream_port,
    }
    .authority();
    if forward::resolve_and_check(&state.policy, &upstream_host, upstream_port)
        .await
        .is_err()
    {
        return (
            forward::text(StatusCode::BAD_GATEWAY, "bad gateway"),
            target,
            "upstream_error",
        );
    }
    match forward::forward(
        req,
        &upstream_host,
        upstream_port,
        https,
        peer,
        is_tls,
        strip_auth,
        websockets,
    )
    .await
    {
        Ok(resp) => {
            state.logs.record("proxy", "info", &format!("{host} -> {target} {}", resp.status().as_u16()));
            (resp, target, "proxied")
        }
        Err(status) => {
            state.logs.record("proxy", "warn", &format!("{host} -> {target} failed ({})", status.as_u16()));
            (
                forward::text(status, status.canonical_reason().unwrap_or("bad gateway")),
                target,
                "upstream_error",
            )
        }
    }
}
