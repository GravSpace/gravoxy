//! Minimal branded HTML/text error responses (XSS-safe, static content only).

use bytes::Bytes;
use http_body_util::{combinators::BoxBody, BodyExt, Full};
use hyper::header::{HeaderValue, ACCEPT, CONTENT_TYPE};
use hyper::{HeaderMap, Response, StatusCode};

pub type ProxyBody = BoxBody<Bytes, hyper::Error>;

pub fn full_body(bytes: impl Into<Bytes>) -> ProxyBody {
    Full::new(bytes.into())
        .map_err(|never| match never {})
        .boxed()
}

pub fn plain(status: StatusCode, body: &str) -> Response<ProxyBody> {
    let mut response = Response::new(full_body(body.to_string()));
    *response.status_mut() = status;
    response.headers_mut().insert(
        CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    response
}

/// Return a compact graphite-themed HTML page for browser requests on gateway errors.
pub fn render_error(status: StatusCode, accept_headers: &HeaderMap, detail: &str) -> Response<ProxyBody> {
    let wants_html = accept_headers
        .get(ACCEPT)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.contains("text/html"));
    if !wants_html {
        return plain(status, detail);
    }
    let code = status.as_u16();
    let title = status.canonical_reason().unwrap_or("Error");
    let safe_detail = escape_html(detail);
    let html = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
<title>{code} {title} — Gravoxy</title>\
<style>body{{margin:0;min-height:100vh;display:grid;place-items:center;background:#0c0d10;color:#eef0f4;font-family:ui-sans-serif,system-ui,sans-serif}}\
main{{max-width:440px;padding:32px;border:1px solid #262930;border-radius:12px;background:#121419}}\
.code{{font-size:13px;font-family:ui-monospace,monospace;color:#2dd4bf;margin:0 0 8px}}\
h1{{margin:0 0 8px;font-size:22px;font-weight:600}}p{{margin:0;color:#9aa3b2;font-size:14px;line-height:1.5}}</style>\
</head><body><main><p class=\"code\">HTTP {code}</p><h1>{title}</h1><p>{safe_detail}</p></main></body></html>"
    );
    let mut resp = Response::new(full_body(html));
    *resp.status_mut() = status;
    resp.headers_mut().insert(
        CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    resp
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
