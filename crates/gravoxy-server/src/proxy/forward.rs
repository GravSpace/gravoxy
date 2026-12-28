//! Upstream connection, header sanitization, WebSocket upgrades, and HTTP/TLS forwarding.

use std::net::SocketAddr;
use std::sync::{Arc, OnceLock};

use anyhow::{Context, Result};
use bytes::Bytes;
use gravoxy_core::UpstreamPolicy;
use http_body_util::{BodyExt, Limited};
use hyper::body::Incoming;
use hyper::header::{HeaderValue, AUTHORIZATION, CONNECTION, CONTENT_LENGTH, HOST, UPGRADE};
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use tokio::sync::Semaphore;

use super::custom_apply::{apply_request_headers, apply_response_headers, ForwardOptions};
use super::error_page::{full_body, plain, ProxyBody};

const MAX_WS_CONNS: usize = 512;
const WS_IDLE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(300);

fn ws_semaphore() -> &'static Arc<Semaphore> {
    static WS_SEM: OnceLock<Arc<Semaphore>> = OnceLock::new();
    WS_SEM.get_or_init(|| Arc::new(Semaphore::new(MAX_WS_CONNS)))
}

pub(crate) const FORWARDING_HEADERS: &[&str] = &[
    "forwarded",
    "x-forwarded-for",
    "x-forwarded-host",
    "x-forwarded-proto",
    "x-forwarded-port",
    "x-real-ip",
];

pub(crate) const HOP_BY_HOP: &[&str] = &[
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

/// Resolve the upstream and require every address to pass the policy.
/// Returns the validated `SocketAddr` list so callers connect directly by IP (H1).
pub async fn resolve_and_check(
    policy: &UpstreamPolicy,
    host: &str,
    port: u16,
) -> Result<Vec<SocketAddr>> {
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = bare.parse::<std::net::IpAddr>() {
        policy
            .check_address_on_port(ip, Some(port))
            .map_err(|e| anyhow::anyhow!(e))?;
        return Ok(vec![SocketAddr::new(ip, port)]);
    }
    let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host, port))
        .await
        .with_context(|| format!("resolve {host}"))?
        .collect();
    if addrs.is_empty() {
        anyhow::bail!("upstream has no address");
    }
    for addr in &addrs {
        policy
            .check_address_on_port(addr.ip(), Some(port))
            .map_err(|e| anyhow::anyhow!(e))?;
    }
    Ok(addrs)
}

fn shared_tls_client_config() -> Arc<rustls::ClientConfig> {
    static CLIENT_TLS: OnceLock<Arc<rustls::ClientConfig>> = OnceLock::new();
    Arc::clone(CLIENT_TLS.get_or_init(|| {
        let roots = rustls::RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
        };
        Arc::new(
            rustls::ClientConfig::builder()
                .with_root_certificates(roots)
                .with_no_client_auth(),
        )
    }))
}

/// Forward an incoming HTTP request (or WebSocket upgrade) to a pinned validated `SocketAddr`.
#[allow(clippy::too_many_arguments)]
pub async fn forward(
    req: Request<Incoming>,
    target_addr: SocketAddr,
    upstream_host: &str,
    upstream_port: u16,
    https: bool,
    peer: SocketAddr,
    is_tls_client: bool,
    opts: ForwardOptions,
) -> std::result::Result<Response<ProxyBody>, StatusCode> {
    let target = format!("{upstream_host}:{upstream_port}");
    let stream = match tokio::time::timeout(
        opts.connect_timeout,
        tokio::net::TcpStream::connect(target_addr),
    )
    .await
    {
        Ok(Ok(stream)) => stream,
        Ok(Err(err)) => {
            tracing::warn!(error = %err, %target, %target_addr, "upstream connect failed");
            return Err(StatusCode::BAD_GATEWAY);
        }
        Err(_) => {
            tracing::warn!(%target, %target_addr, "upstream connect timed out");
            return Err(StatusCode::GATEWAY_TIMEOUT);
        }
    };

    if https {
        return upstream_tls(req, stream, upstream_host, peer, is_tls_client, opts).await;
    }

    send_request_on_io(req, TokioIo::new(stream), &target, peer, is_tls_client, opts).await
}

async fn upstream_tls(
    req: Request<Incoming>,
    stream: tokio::net::TcpStream,
    upstream_host: &str,
    peer: SocketAddr,
    is_tls_client: bool,
    opts: ForwardOptions,
) -> std::result::Result<Response<ProxyBody>, StatusCode> {
    use rustls::pki_types::ServerName;

    let server_name =
        match ServerName::try_from(upstream_host.trim_matches(['[', ']']).to_string()) {
            Ok(name) => name,
            Err(_) => return Err(StatusCode::BAD_GATEWAY),
        };

    let connector = tokio_rustls::TlsConnector::from(shared_tls_client_config());
    let tls_stream = match tokio::time::timeout(
        opts.connect_timeout,
        connector.connect(server_name, stream),
    )
    .await
    {
        Ok(Ok(stream)) => stream,
        Ok(Err(err)) => {
            tracing::warn!(error = %err, "upstream TLS handshake failed");
            return Err(StatusCode::BAD_GATEWAY);
        }
        Err(_) => return Err(StatusCode::GATEWAY_TIMEOUT),
    };

    send_request_on_io(req, TokioIo::new(tls_stream), upstream_host, peer, is_tls_client, opts).await
}

async fn send_request_on_io<I>(
    mut req: Request<Incoming>,
    io: I,
    host_authority: &str,
    peer: SocketAddr,
    is_tls_client: bool,
    opts: ForwardOptions,
) -> std::result::Result<Response<ProxyBody>, StatusCode>
where
    I: hyper::rt::Read + hyper::rt::Write + Unpin + Send + 'static,
{
    // Fast-path Content-Length rejection for oversized incoming request bodies (S5 Opsi A).
    if let Some(len) = req
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<usize>().ok())
    {
        if len > opts.max_request_bytes {
            return Err(StatusCode::PAYLOAD_TOO_LARGE);
        }
    }

    let is_ws = opts.websockets && is_websocket_upgrade(&req);
    let client_upgrade = if is_ws {
        Some(hyper::upgrade::on(&mut req))
    } else {
        None
    };

    let (mut parts, body) = req.into_parts();
    let req_bytes = match tokio::time::timeout(
        opts.read_timeout,
        Limited::new(body, opts.max_request_bytes).collect(),
    )
    .await
    {
        Ok(Ok(collected)) => collected.to_bytes(),
        Ok(Err(_)) => return Err(StatusCode::PAYLOAD_TOO_LARGE),
        Err(_) => return Err(StatusCode::REQUEST_TIMEOUT),
    };

    let uri_str = opts
        .rewritten_path
        .as_deref()
        .map(ToString::to_string)
        .unwrap_or_else(|| origin_form(&parts.uri));
    parts.uri = uri_str.parse().map_err(|_| StatusCode::BAD_REQUEST)?;
    set_host(&mut parts.headers, host_authority);
    sanitize_headers_with_opts(&mut parts.headers, peer, is_tls_client, opts.strip_auth, is_ws);
    set_forwarded_host(&mut parts.headers, &opts.host_header);
    if let Some(scope) = &opts.directives {
        apply_request_headers(
            &mut parts.headers,
            scope,
            opts.client_ip,
            is_tls_client,
            &opts.host_header,
            &opts.original_uri,
        );
    }

    let (mut sender, conn) = hyper::client::conn::http1::handshake(io)
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    tokio::spawn(async move {
        if let Err(err) = conn.with_upgrades().await {
            tracing::debug!(error = %err, "upstream connection closed");
        }
    });

    let mut response = tokio::time::timeout(
        opts.send_timeout,
        sender.send_request(Request::from_parts(parts, http_body_util::Full::new(req_bytes))),
    )
    .await
    .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?
    .map_err(|_| StatusCode::BAD_GATEWAY)?;

    if response.status() == StatusCode::SWITCHING_PROTOCOLS {
        if let Some(down_upgrade) = client_upgrade {
            let Ok(permit) = Arc::clone(ws_semaphore()).try_acquire_owned() else {
                return Err(StatusCode::SERVICE_UNAVAILABLE);
            };
            let up_upgrade = hyper::upgrade::on(&mut response);
            let status = response.status();
            let headers = response.headers().clone();
            tokio::spawn(async move {
                let _permit = permit;
                if let (Ok(down), Ok(up)) = tokio::join!(down_upgrade, up_upgrade) {
                    let mut down_io = TokioIo::new(down);
                    let mut up_io = TokioIo::new(up);
                    let _ = tokio::time::timeout(
                        WS_IDLE_TIMEOUT,
                        tokio::io::copy_bidirectional(&mut down_io, &mut up_io),
                    )
                    .await;
                }
            });
            let mut resp = Response::new(full_body(Bytes::new()));
            *resp.status_mut() = status;
            resp.headers_mut().extend(headers);
            return Ok(resp);
        }
    }

    Ok(stream_response(response, is_tls_client, &opts))
}

fn is_websocket_upgrade(req: &Request<Incoming>) -> bool {
    let upgrade = req
        .headers()
        .get(UPGRADE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("websocket"));
    let conn = req
        .headers()
        .get(CONNECTION)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.to_ascii_lowercase().contains("upgrade"));
    upgrade && conn
}

/// Stream upstream response directly without buffering the full body in RAM (SSE & large downloads).
fn stream_response(
    response: Response<Incoming>,
    is_tls_client: bool,
    opts: &ForwardOptions,
) -> Response<ProxyBody> {
    let (parts, body) = response.into_parts();
    let mut resp = Response::new(body.boxed());
    *resp.status_mut() = parts.status;
    *resp.version_mut() = parts.version;
    resp.headers_mut().extend(parts.headers);
    if opts.hsts && is_tls_client {
        resp.headers_mut().insert(
            hyper::header::STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static("max-age=31536000; includeSubDomains"),
        );
    }
    if let Some(scope) = &opts.directives {
        apply_response_headers(resp.headers_mut(), scope);
    }
    resp
}

pub(crate) fn origin_form(uri: &hyper::Uri) -> String {
    uri.path_and_query()
        .map(|pq| pq.as_str().to_string())
        .unwrap_or_else(|| "/".to_string())
}

pub(crate) fn set_host(headers: &mut hyper::HeaderMap, authority: &str) {
    if let Ok(value) = HeaderValue::from_str(authority) {
        headers.insert(HOST, value);
    }
}

/// Set `X-Forwarded-Host` from the sanitized client `Host` authority after stripping untrusted forwarding headers.
pub(crate) fn set_forwarded_host(headers: &mut hyper::HeaderMap, client_host: &str) {
    let trimmed = client_host.trim();
    if trimmed.is_empty() {
        return;
    }
    if let Ok(value) = HeaderValue::from_str(trimmed) {
        headers.insert("x-forwarded-host", value);
    }
}

#[cfg(test)]
pub(crate) fn sanitize_headers(headers: &mut hyper::HeaderMap, peer: SocketAddr) {
    sanitize_headers_with_opts(headers, peer, false, false, false);
}

pub(crate) fn sanitize_headers_with_opts(
    headers: &mut hyper::HeaderMap,
    peer: SocketAddr,
    is_tls_client: bool,
    strip_auth: bool,
    keep_ws_upgrade: bool,
) {
    for name in FORWARDING_HEADERS {
        headers.remove(*name);
    }
    for name in HOP_BY_HOP {
        if keep_ws_upgrade && (*name == "connection" || *name == "upgrade") {
            continue;
        }
        headers.remove(*name);
    }
    if strip_auth {
        headers.remove(AUTHORIZATION);
    }
    if let Ok(value) = HeaderValue::from_str(&peer.ip().to_string()) {
        headers.insert("x-forwarded-for", value);
    }
    headers.insert(
        "x-forwarded-proto",
        HeaderValue::from_static(if is_tls_client { "https" } else { "http" }),
    );
}

pub(crate) fn text(status: StatusCode, body: &str) -> Response<ProxyBody> {
    plain(status, body)
}
