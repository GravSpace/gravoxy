//! Runtime proxy & ACME log viewer endpoint.

use axum::extract::{Query, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;

use super::auth::require_session;
use super::AppState;

#[derive(Deserialize)]
pub struct LogQuery {
    stream: Option<String>,
    level: Option<String>,
    q: Option<String>,
    limit: Option<usize>,
}

pub async fn list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<LogQuery>,
) -> Response {
    if let Err(err) = require_session(&state, &Method::GET, &headers).await {
        return err.into_response();
    }
    let limit = query.limit.unwrap_or(100).clamp(1, 500);
    let entries = state.logs.query(
        query.stream.as_deref(),
        query.level.as_deref(),
        query.q.as_deref(),
        limit,
    );
    (StatusCode::OK, Json(serde_json::json!({ "logs": entries }))).into_response()
}
