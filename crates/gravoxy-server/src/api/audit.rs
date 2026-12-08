//! Audit event listing handler with filtering.

use axum::extract::{Query, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;

use crate::store::audit::list_audit_events_filtered;

use super::auth::require_session;
use super::{internal, AppState};

#[derive(Deserialize)]
pub struct AuditQuery {
    limit: Option<i64>,
    offset: Option<i64>,
    action: Option<String>,
    outcome: Option<String>,
    q: Option<String>,
}

pub async fn list_audit(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<AuditQuery>,
) -> Response {
    if let Err(err) = require_session(&state, &Method::GET, &headers).await {
        return err.into_response();
    }
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let offset = query.offset.unwrap_or(0).max(0);
    match list_audit_events_filtered(
        &state.db,
        limit,
        offset,
        query.action.as_deref(),
        query.outcome.as_deref(),
        query.q.as_deref(),
    )
    .await
    {
        Ok(events) => {
            (StatusCode::OK, Json(serde_json::json!({ "events": events }))).into_response()
        }
        Err(err) => internal(err).into_response(),
    }
}
