//! Dashboard summary endpoint aggregating live snapshot, certificates, users, and recent audit.

use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use gravoxy_core::routing::HostType;
use time::{Duration, OffsetDateTime};

use crate::analytics::query::load_dashboard_traffic;
use crate::store;
use crate::store::access_lists::list_access_list_views;
use crate::store::certificates::list_certificate_records;
use crate::store::users::list_users;

use super::auth::require_session;
use super::AppState;

pub async fn summary(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(err) = require_session(&state, &Method::GET, &headers).await {
        return err.into_response();
    }

    let snap = state.snapshots.current();
    let (mut proxy_count, mut lb_count, mut redirect_count, mut not_found_count, mut stream_count) =
        (0usize, 0usize, 0usize, 0usize, 0usize);
    if let Some(s) = &snap {
        for r in s.routes.values() {
            match r.host_type {
                HostType::Proxy if r.load_balance.is_some() => lb_count += 1,
                HostType::Proxy => proxy_count += 1,
                HostType::Redirect => redirect_count += 1,
                HostType::NotFound => not_found_count += 1,
            }
        }
        stream_count = s.streams.len();
    }

    let certs = list_certificate_records(&state.db).await.unwrap_or_default();
    let threshold = OffsetDateTime::now_utc() + Duration::days(30);
    let mut active_certs = 0usize;
    let mut expiring_certs = Vec::new();
    for c in &certs {
        if c.revoked {
            continue;
        }
        active_certs += 1;
        if let Ok(exp) = OffsetDateTime::parse(
            &c.not_after,
            &time::format_description::well_known::Rfc3339,
        ) {
            if exp <= threshold {
                expiring_certs.push(serde_json::json!({
                    "id": c.id,
                    "label": c.label,
                    "not_after": c.not_after,
                    "provider": c.provider,
                }));
            }
        }
    }

    let users_count = list_users(&state.db).await.map(|u| u.len()).unwrap_or(0);
    let access_lists_count = list_access_list_views(&state.db)
        .await
        .map(|a| a.len())
        .unwrap_or(0);
    let recent_audit = store::list_audit_events(&state.db, 8, 0)
        .await
        .unwrap_or_default();
    let traffic_24h = load_dashboard_traffic(&state.db).await.ok();

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "counts": {
                "proxy": proxy_count,
                "load_balance": lb_count,
                "redirect": redirect_count,
                "not_found": not_found_count,
                "streams": stream_count,
                "certificates": active_certs,
                "access_lists": access_lists_count,
                "users": users_count,
            },
            "expiring_certificates": expiring_certs,
            "recent_audit": recent_audit,
            "traffic_24h": traffic_24h,
        })),
    )
        .into_response()
}
