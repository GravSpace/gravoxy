//! Authenticated proxy access analytics API endpoints and CSV/JSON export.

use axum::extract::{Query, State};
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;

use crate::analytics::events::{list_events, render_csv};
use crate::analytics::query::{load_overview, AnalyticsFilter};

use super::auth::require_session;
use super::{internal, AppState};

#[derive(Deserialize)]
pub struct AnalyticsQuery {
    window: Option<String>,
    host: Option<String>,
    ip: Option<String>,
    actor: Option<String>,
    agent_kind: Option<String>,
    status_class: Option<String>,
    outcome: Option<String>,
    country: Option<String>,
    q: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
    format: Option<String>,
}

impl AnalyticsQuery {
    fn to_filter(&self) -> AnalyticsFilter {
        AnalyticsFilter {
            window: self.window.clone(),
            host: self.host.clone(),
            ip: self.ip.clone(),
            actor: self.actor.clone(),
            agent_kind: self.agent_kind.clone(),
            status_class: self.status_class.clone(),
            outcome: self.outcome.clone(),
            country: self.country.clone(),
            q: self.q.clone(),
        }
    }
}

/// Aggregated KPIs, timeseries buckets, and top breakdowns for Bento Analytics.
pub async fn overview(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<AnalyticsQuery>,
) -> Response {
    if let Err(err) = require_session(&state, &Method::GET, &headers).await {
        return err.into_response();
    }
    let filter = query.to_filter();
    match load_overview(
        &state.db,
        &filter,
        state.analytics.dropped_count(),
        state.geo.has_city(),
        state.geo.has_asn(),
    )
    .await
    {
        Ok(body) => (StatusCode::OK, Json(body)).into_response(),
        Err(err) => internal(err).into_response(),
    }
}

/// Paginated list of individual redacted access events.
pub async fn events(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<AnalyticsQuery>,
) -> Response {
    if let Err(err) = require_session(&state, &Method::GET, &headers).await {
        return err.into_response();
    }
    let filter = query.to_filter();
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let offset = query.offset.unwrap_or(0).max(0);
    match list_events(&state.db, &filter, limit, offset).await {
        Ok((items, total)) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "events": items,
                "total": total,
                "limit": limit,
                "offset": offset,
            })),
        )
            .into_response(),
        Err(err) => internal(err).into_response(),
    }
}

/// Download filtered access events as formula-safe CSV or JSON (capped at 5000 rows).
pub async fn export(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<AnalyticsQuery>,
) -> Response {
    if let Err(err) = require_session(&state, &Method::GET, &headers).await {
        return err.into_response();
    }
    let filter = query.to_filter();
    let limit = query.limit.unwrap_or(2000).clamp(1, 5000);
    let window_label = query.window.as_deref().unwrap_or("24h");
    let safe_window = match window_label {
        "1h" | "24h" | "7d" | "30d" => window_label,
        _ => "24h",
    };

    let (items, _) = match list_events(&state.db, &filter, limit, 0).await {
        Ok(res) => res,
        Err(err) => return internal(err).into_response(),
    };

    let fmt = query.format.as_deref().unwrap_or("csv").to_ascii_lowercase();
    if fmt == "json" {
        let body = match serde_json::to_vec_pretty(&items) {
            Ok(b) => b,
            Err(err) => return internal(err.into()).into_response(),
        };
        return download_response(
            body,
            "application/json; charset=utf-8",
            &format!("gravoxy-analytics-{safe_window}.json"),
        );
    }

    let csv = render_csv(&items);
    download_response(
        csv.into_bytes(),
        "text/csv; charset=utf-8",
        &format!("gravoxy-analytics-{safe_window}.csv"),
    )
}

fn download_response(body: Vec<u8>, content_type: &'static str, filename: &str) -> Response {
    let mut resp = (StatusCode::OK, body).into_response();
    resp.headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static(content_type));
    if let Ok(val) = HeaderValue::from_str(&format!("attachment; filename=\"{filename}\"")) {
        resp.headers_mut().insert(CONTENT_DISPOSITION, val);
    }
    resp.headers_mut().insert(
        axum::http::header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    resp
}
