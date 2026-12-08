//! Upstream connection, header sanitization, WebSocket upgrades, and HTTP/TLS forwarding.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use bytes::Bytes;
use gravoxy_core::UpstreamPolicy;
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper::header::{HeaderValue, AUTHORIZATION, CONNECTION, HOST, UPGRADE};
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;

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

const UPSTREAM_TIMEOUT: Duration = Duration::from_secs(30);

/// Resolve the upstream and require every address to pass the policy.
pub async fn resolve_and_check(
    policy: &UpstreamPolicy,
    host: &str,
    port: u16,
) -> Result<()> {
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = bare.parse::<std::net::IpAddr>() {
        return policy.check_address_on_port(ip, Some(port)).map_err(|e| anyhow::anyhow!(e));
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
    Ok(())
}

/// Forward an incoming HTTP request (or WebSocket upgrade) to a validated upstream.
#[allow(clippy::too_many_arguments)]
pub async fn forward(
    req: Request<Incoming>,
    upstream_host: &str,
    upstream_port: u16,
    https: bool,
    peer: SocketAddr,
    is_tls_client: bool,
    strip_auth: bool,
    websockets: bool,
) -> std::result::Result<Response<Full<Bytes>>, StatusCode> {
    let target = format!("{upstream_host}:{upstream_port}");
    let stream = match tokio::time::timeout(
        UPSTREAM_TIMEOUT,
        tokio::net::TcpStream::connect(&target),
    )
    .await
    {
        Ok(Ok(stream)) => stream,
        Ok(Err(err)) => {
            tracing::warn!(error = %err, %target, "upstream connect failed");
            return Err(StatusCode::BAD_GATEWAY);
        }
        Err(_) => {
            tracing::warn!(%target, "upstream connect timed out");
            return Err(StatusCode::GATEWAY_TIMEOUT);
        }
    };

    if https {
        return upstream_tls(req, stream, upstream_host, peer, is_tls_client, strip_auth, websockets).await;
    }

    send_request_on_io(
        req,
        TokioIo::new(stream),
        &target,
        peer,
        is_tls_client,
        strip_auth,
        websockets,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn upstream_tls(
    req: Request<Incoming>,
    stream: tokio::net::TcpStream,
    upstream_host: &str,
    peer: SocketAddr,
    is_tls_client: bool,
    strip_auth: bool,
    websockets: bool,
) -> std::result::Result<Response<Full<Bytes>>, StatusCode> {
    use rustls::pki_types::ServerName;

    let roots = rustls::RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let config = Arc::new(
        rustls::ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth(),
    );
    let server_name =
        match ServerName::try_from(upstream_host.trim_matches(['[', ']']).to_string()) {
            Ok(name) => name,
            Err(_) => return Err(StatusCode::BAD_GATEWAY),
        };

    let connector = tokio_rustls::TlsConnector::from(config);
    let tls_stream = match connector.connect(server_name, stream).await {
        Ok(stream) => stream,
        Err(err) => {
            tracing::warn!(error = %err, "upstream TLS handshake failed");
            return Err(StatusCode::BAD_GATEWAY);
        }
    };

    send_request_on_io(
        req,
        TokioIo::new(tls_stream),
        upstream_host,
        peer,
        is_tls_client,
        strip_auth,
        websockets,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn send_request_on_io<I>(
    mut req: Request<Incoming>,
    io: I,
    host_authority: &str,
    peer: SocketAddr,
    is_tls_client: bool,
    strip_auth: bool,
    websockets: bool,
) -> std::result::Result<Response<Full<Bytes>>, StatusCode>
where
    I: hyper::rt::Read + hyper::rt::Write + Unpin + Send + 'static,
{
    let is_ws = websockets && is_websocket_upgrade(&req);
    let client_upgrade = if is_ws {
        Some(hyper::upgrade::on(&mut req))
    } else {
        None
    };

    let (mut parts, body) = req.into_parts();
    parts.uri = origin_form(&parts.uri)
        .parse()
        .map_err(|_| StatusCode::BAD_REQUEST)?;
    set_host(&mut parts.headers, host_authority);
    sanitize_headers_with_opts(&mut parts.headers, peer, is_tls_client, strip_auth, is_ws);

    let (mut sender, conn) = hyper::client::conn::http1::handshake(io)
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    tokio::spawn(async move {
        if let Err(err) = conn.with_upgrades().await {
            tracing::debug!(error = %err, "upstream connection closed");
        }
    });

    let mut response = tokio::time::timeout(
        UPSTREAM_TIMEOUT,
        sender.send_request(Request::from_parts(parts, body)),
    )
    .await
    .map_err(|_| StatusCode::GATEWAY_TIMEOUT)?
    .map_err(|_| StatusCode::BAD_GATEWAY)?;

    if response.status() == StatusCode::SWITCHING_PROTOCOLS {
        if let Some(down_upgrade) = client_upgrade {
            let up_upgrade = hyper::upgrade::on(&mut response);
            let status = response.status();
            let headers = response.headers().clone();
            tokio::spawn(async move {
                if let (Ok(down), Ok(up)) = tokio::join!(down_upgrade, up_upgrade) {
                    let mut down_io = TokioIo::new(down);
                    let mut up_io = TokioIo::new(up);
                    let _ = tokio::io::copy_bidirectional(&mut down_io, &mut up_io).await;
                }
            });
            let mut resp = Response::new(Full::new(Bytes::new()));
            *resp.status_mut() = status;
            resp.headers_mut().extend(headers);
            return Ok(resp);
        }
    }

    Ok(collect_response(response).await)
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

async fn collect_response(response: Response<Incoming>) -> Response<Full<Bytes>> {
    let (parts, body) = response.into_parts();
    let bytes = match body.collect().await {
        Ok(collected) => collected.to_bytes(),
        Err(err) => {
            tracing::warn!(error = %err, "reading upstream body failed");
            return text(StatusCode::BAD_GATEWAY, "bad gateway");
        }
    };
    if bytes.len() > 16 * 1024 * 1024 {
        return text(StatusCode::BAD_GATEWAY, "bad gateway");
    }
    let mut response = Response::new(Full::new(bytes));
    *response.status_mut() = parts.status;
    *response.version_mut() = parts.version;
    response.headers_mut().extend(parts.headers);
    response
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

pub(crate) fn text(status: StatusCode, body: &str) -> Response<Full<Bytes>> {
    let mut response = Response::new(Full::new(Bytes::from(body.to_string())));
    *response.status_mut() = status;
    response.headers_mut().insert(
        hyper::header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    response
}
