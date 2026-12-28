//! Pingora response header/body filtering, error rendering, and early response writer.

use bytes::Bytes;
use http::header::{HeaderName, HeaderValue, ACCEPT, CONTENT_TYPE, LOCATION, STRICT_TRANSPORT_SECURITY};
use http::{HeaderMap, Response, StatusCode};
use http_body_util::BodyExt;
use pingora::http::ResponseHeader;
use pingora::prelude::*;
use pingora::proxy::{FailToProxy, Session};

use crate::proxy::custom_headers::apply_response_headers;
use crate::proxy::error_page::{render_error, ProxyBody};

use super::ProxyCtx;

const SERVER_HDR: HeaderName = HeaderName::from_static("server");
const X_POWERED_BY_HDR: HeaderName = HeaderName::from_static("x-powered-by");

/// Apply HSTS and custom response directives directly on Pingora's `ResponseHeader`.
pub fn filter_response(upstream_response: &mut ResponseHeader, ctx: &ProxyCtx) {
    let Some(opts) = &ctx.opts else {
        return;
    };
    if opts.hsts && ctx.is_tls {
        let _ = upstream_response.insert_header(
            STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static("max-age=31536000; includeSubDomains"),
        );
    }
    let Some(scope) = &opts.directives else {
        return;
    };
    let status = upstream_response.status;
    if scope.server_tokens == Some(false) {
        upstream_response.remove_header(&SERVER_HDR);
        upstream_response.remove_header(&X_POWERED_BY_HDR);
    }
    for name in &scope.remove_headers {
        upstream_response.remove_header(name.as_str());
    }
    let is_error = status.is_client_error() || status.is_server_error();
    for (name, raw_val) in &scope.response_headers_add {
        if is_error && !scope.response_headers_always.iter().any(|h| h == name) {
            continue;
        }
        if let (Ok(hdr_name), Ok(hdr_val)) = (
            HeaderName::from_bytes(name.as_bytes()),
            HeaderValue::from_str(raw_val),
        ) {
            let _ = upstream_response.insert_header(hdr_name, hdr_val);
        }
    }
    if let Some(mime) = &scope.default_type {
        if !upstream_response.headers.contains_key(CONTENT_TYPE) {
            if let Ok(val) = HeaderValue::from_str(mime) {
                let _ = upstream_response.insert_header(CONTENT_TYPE, val);
            }
        }
    }
}

/// Track streamed response bytes and enforce optional `proxy_max_response_size`.
pub fn filter_response_body(body: &mut Option<Bytes>, ctx: &mut ProxyCtx) -> Result<()> {
    let Some(chunk) = body.as_ref() else {
        return Ok(());
    };
    ctx.resp_bytes = ctx.resp_bytes.saturating_add(chunk.len());
    if let Some(limit) = ctx.opts.as_ref().and_then(|o| o.max_response_bytes) {
        if ctx.resp_bytes > limit {
            ctx.outcome = "upstream_error";
            return Err(Error::explain(
                ErrorType::HTTPStatus(502),
                "upstream response exceeded limit",
            ));
        }
    }
    Ok(())
}

/// Render branded Gravoxy error pages when upstream proxying fails.
pub async fn handle_fail_to_proxy(
    session: &mut Session,
    e: &Error,
    ctx: &mut ProxyCtx,
) -> FailToProxy {
    let code = match e.etype() {
        ErrorType::HTTPStatus(c) => *c,
        ErrorType::ConnectTimedout | ErrorType::ReadTimedout | ErrorType::WriteTimedout => 504,
        _ => match e.esource() {
            ErrorSource::Upstream => 502,
            ErrorSource::Downstream => {
                if *e.etype() == ErrorType::ReadError {
                    400
                } else {
                    502
                }
            }
            ErrorSource::Internal | ErrorSource::Unset => 502,
        },
    };
    if ctx.outcome == "proxied" {
        ctx.outcome = if code == 413 { "body_too_large" } else { "upstream_error" };
    }
    ctx.status_override = Some(code);

    let status = StatusCode::from_u16(code).unwrap_or(StatusCode::BAD_GATEWAY);
    let reason = status.canonical_reason().unwrap_or("Bad Gateway");
    let mut accept = HeaderMap::new();
    if let Some(val) = session.req_header().headers.get(ACCEPT) {
        accept.insert(ACCEPT, val.clone());
    }
    let mut resp = render_error(status, &accept, reason);
    if let Some(scope) = ctx.opts.as_ref().and_then(|o| o.directives.as_ref()) {
        apply_response_headers(resp.headers_mut(), scope, status);
    }
    let _ = write_proxy_response(session, resp).await;

    FailToProxy {
        error_code: code,
        can_reuse_downstream: false,
    }
}

/// Write a buffered `Response<ProxyBody>` directly to a Pingora downstream session.
pub async fn write_proxy_response(
    session: &mut Session,
    resp: Response<ProxyBody>,
) -> Result<()> {
    let (parts, body) = resp.into_parts();
    let collected = body
        .collect()
        .await
        .map_err(|_| Error::new(ErrorType::InternalError))?
        .to_bytes();

    let mut header = ResponseHeader::build(parts.status, None)?;
    for (name, val) in parts.headers.iter() {
        let _ = header.insert_header(name.clone(), val.clone());
    }
    if !header.headers.contains_key(CONTENT_TYPE) && !collected.is_empty() {
        let _ = header.insert_header(CONTENT_TYPE, "text/plain; charset=utf-8");
    }
    header.set_content_length(collected.len())?;
    session.write_response_header(Box::new(header), false).await?;
    session.write_response_body(Some(collected), true).await?;
    Ok(())
}

/// Write a branded HTML/text error response and mark the request as answered early.
pub(super) async fn respond_error(
    session: &mut Session,
    ctx: &mut ProxyCtx,
    status: StatusCode,
    accept_headers: &HeaderMap,
    detail: &str,
    outcome: &'static str,
) -> Result<bool> {
    let resp = render_error(status, accept_headers, detail);
    ctx.status_override = Some(status.as_u16());
    ctx.outcome = outcome;
    ctx.responded_early = true;
    write_proxy_response(session, resp).await?;
    Ok(true)
}

/// Write a plain-text response and mark the request as answered early.
pub(super) async fn respond_plain(
    session: &mut Session,
    ctx: &mut ProxyCtx,
    status: StatusCode,
    body: &str,
    outcome: &'static str,
) -> Result<bool> {
    let resp = crate::proxy::http_helpers::text(status, body);
    ctx.status_override = Some(status.as_u16());
    ctx.outcome = outcome;
    ctx.responded_early = true;
    write_proxy_response(session, resp).await?;
    Ok(true)
}

/// Write an HTTP redirect response and mark the request as answered early.
pub(super) async fn respond_redirect(
    session: &mut Session,
    ctx: &mut ProxyCtx,
    status: StatusCode,
    location: &str,
) -> Result<bool> {
    let mut resp = crate::proxy::http_helpers::text(status, "");
    if let Ok(val) = HeaderValue::from_str(location) {
        resp.headers_mut().insert(LOCATION, val);
    }
    ctx.status_override = Some(status.as_u16());
    ctx.outcome = "redirect";
    ctx.responded_early = true;
    write_proxy_response(session, resp).await?;
    Ok(true)
}
