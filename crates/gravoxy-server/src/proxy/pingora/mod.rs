//! Pingora HTTP/HTTPS reverse proxy adapter implementing [`ProxyHttp`].

pub mod logging;
pub mod request;
pub mod response;
pub mod server;
pub mod upstream;
#[cfg(test)]
mod tests;

use std::net::SocketAddr;
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use gravoxy_core::Upstream;
use http::header::HeaderValue;
use pingora::http::{RequestHeader, ResponseHeader};
use pingora::prelude::*;
use pingora::proxy::{FailToProxy, ProxyHttp, Session};

use crate::proxy::custom_apply::ForwardOptions;
use crate::proxy::load_balancer::ActiveGuard;
use crate::proxy::telemetry::RequestMeta;
use crate::proxy::ProxyState;

pub use server::run;

/// Per-request state carried across Pingora `ProxyHttp` lifecycle hooks.
pub struct ProxyCtx {
    pub peer: SocketAddr,
    pub is_tls: bool,
    pub meta: Option<RequestMeta>,
    pub opts: Option<ForwardOptions>,
    pub host: Option<Arc<str>>,
    pub actor: Option<String>,
    pub acl_id: Option<String>,
    pub outcome: &'static str,
    pub upstream_authority: Option<Arc<str>>,
    pub upstream_host_header: Option<HeaderValue>,
    pub forwarded_host_header: Option<HeaderValue>,
    pub upstream_sni: Option<Arc<str>>,
    pub single_authority: Option<Arc<str>>,
    pub single_target: Option<Arc<Upstream>>,
    pub is_lb: bool,
    pub lb_targets: Vec<Upstream>,
    pub lb_idx: usize,
    pub lb_max_tries: usize,
    pub lb_cooldown_secs: u64,
    pub lb_guard: Option<ActiveGuard>,
    pub can_retry_connect: bool,
    pub is_ws: bool,
    pub req_body_bytes: usize,
    pub resp_bytes: usize,
    pub responded_early: bool,
    pub status_override: Option<u16>,
}

impl Default for ProxyCtx {
    fn default() -> Self {
        Self {
            peer: ([127, 0, 0, 1], 0).into(),
            is_tls: false,
            meta: None,
            opts: None,
            host: None,
            actor: None,
            acl_id: None,
            outcome: "proxied",
            upstream_authority: None,
            upstream_host_header: None,
            forwarded_host_header: None,
            upstream_sni: None,
            single_authority: None,
            single_target: None,
            is_lb: false,
            lb_targets: Vec::new(),
            lb_idx: 0,
            lb_max_tries: 1,
            lb_cooldown_secs: 0,
            lb_guard: None,
            can_retry_connect: false,
            is_ws: false,
            req_body_bytes: 0,
            resp_bytes: 0,
            responded_early: false,
            status_override: None,
        }
    }
}

/// Shared Pingora proxy handler reading routes from Gravoxy's immutable `SnapshotStore`.
pub struct GravoxyProxy {
    pub state: ProxyState,
}

#[async_trait]
impl ProxyHttp for GravoxyProxy {
    type CTX = ProxyCtx;

    fn new_ctx(&self) -> Self::CTX {
        ProxyCtx::default()
    }

    async fn request_filter(&self, session: &mut Session, ctx: &mut Self::CTX) -> Result<bool> {
        request::handle_request_filter(&self.state, session, ctx).await
    }

    async fn request_body_filter(
        &self,
        _session: &mut Session,
        body: &mut Option<Bytes>,
        _end_of_stream: bool,
        ctx: &mut Self::CTX,
    ) -> Result<()> {
        request::handle_request_body_filter(body, ctx)
    }

    async fn upstream_peer(
        &self,
        _session: &mut Session,
        ctx: &mut Self::CTX,
    ) -> Result<Box<HttpPeer>> {
        upstream::select_upstream_peer(&self.state, ctx).await
    }

    async fn upstream_request_filter(
        &self,
        _session: &mut Session,
        upstream_request: &mut RequestHeader,
        ctx: &mut Self::CTX,
    ) -> Result<()> {
        upstream::filter_upstream_request(upstream_request, ctx);
        Ok(())
    }

    fn fail_to_connect(
        &self,
        _session: &mut Session,
        _peer: &HttpPeer,
        ctx: &mut Self::CTX,
        e: Box<Error>,
    ) -> Box<Error> {
        upstream::handle_fail_to_connect(&self.state, ctx, e)
    }

    async fn response_filter(
        &self,
        _session: &mut Session,
        upstream_response: &mut ResponseHeader,
        ctx: &mut Self::CTX,
    ) -> Result<()> {
        response::filter_response(upstream_response, ctx);
        Ok(())
    }

    fn response_body_filter(
        &self,
        _session: &mut Session,
        body: &mut Option<Bytes>,
        _end_of_stream: bool,
        ctx: &mut Self::CTX,
    ) -> Result<Option<std::time::Duration>> {
        response::filter_response_body(body, ctx)?;
        Ok(None)
    }

    async fn fail_to_proxy(
        &self,
        session: &mut Session,
        e: &Error,
        ctx: &mut Self::CTX,
    ) -> FailToProxy {
        response::handle_fail_to_proxy(session, e, ctx).await
    }

    async fn logging(&self, session: &mut Session, e: Option<&Error>, ctx: &mut Self::CTX) {
        logging::record_access(&self.state, session, e, ctx);
    }
}

impl ProxyCtx {
    pub(super) fn host_str(&self) -> &str {
        self.host.as_deref().unwrap_or("")
    }
}

pub(super) fn http_status_error(code: u16, msg: &'static str) -> Box<Error> {
    Error::explain(ErrorType::HTTPStatus(code), msg)
}
