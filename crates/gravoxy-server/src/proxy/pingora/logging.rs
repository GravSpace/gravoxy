//! Non-blocking Pingora `logging` hook feeding Gravoxy's `AnalyticsSink` and `LogSink`.

use std::sync::Arc;

use pingora::prelude::Error;
use pingora::proxy::Session;

use crate::proxy::telemetry::{self, EmitOutcome};
use crate::proxy::ProxyState;

use super::ProxyCtx;

/// Emit request telemetry and release any active load-balancer connection counter.
pub fn record_access(
    state: &ProxyState,
    session: &mut Session,
    _e: Option<&Error>,
    ctx: &mut ProxyCtx,
) {
    ctx.lb_guard = None;

    let Some(meta) = ctx.meta.as_ref() else {
        return;
    };
    let status = ctx
        .status_override
        .or_else(|| session.response_written().map(|r| r.status.as_u16()))
        .unwrap_or(502);

    if !ctx.responded_early && status >= 400 {
        if let Some(authority) = &ctx.upstream_authority {
            let level = if status >= 502 { "warn" } else { "info" };
            state
                .logs
                .record("proxy", level, &format!("{} -> {authority} {status}", ctx.host_str()));
        }
    }

    telemetry::emit(
        state,
        meta,
        EmitOutcome {
            status,
            outcome: ctx.outcome,
            actor: ctx.actor.as_deref().unwrap_or("anonymous"),
            upstream: ctx.upstream_authority.as_ref().map(Arc::clone),
            resp_bytes: ctx.resp_bytes,
            acl_id: ctx.acl_id.clone(),
        },
    );
}
