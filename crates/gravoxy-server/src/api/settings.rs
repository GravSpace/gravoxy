//! Global settings & read-only operator environment policy handlers.

use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;
use time::OffsetDateTime;

use crate::store::settings::{load_settings, save_settings, AppSettings};

use super::auth::require_session;
use super::{correlated, internal, AppState};

#[derive(Serialize)]
struct EnvPolicySummary {
    upstream_networks: Vec<String>,
    upstream_ports: Vec<u16>,
    stream_ports: Vec<String>,
    trusted_proxies: Vec<String>,
    geo_city_loaded: bool,
    geo_asn_loaded: bool,
    admin_addr: String,
    proxy_addr: String,
}

pub async fn get(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(err) = require_session(&state, &Method::GET, &headers).await {
        return err.into_response();
    }
    let settings = match load_settings(&state.db).await {
        Ok(s) => s,
        Err(err) => return internal(err).into_response(),
    };
    let env_policy = EnvPolicySummary {
        upstream_networks: state.policy.allowed_networks(),
        upstream_ports: state.policy.allowed_ports().to_vec(),
        stream_ports: state.stream_ports.allowed_ranges(),
        trusted_proxies: state.trusted_proxies.iter().map(|n| n.as_cidr()).collect(),
        geo_city_loaded: state.geo.has_city(),
        geo_asn_loaded: state.geo.has_asn(),
        admin_addr: state.admin_addr.clone(),
        proxy_addr: state.proxy_addr.clone(),
    };
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "settings": settings,
            "env_policy": env_policy,
        })),
    )
        .into_response()
}

pub async fn update(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<AppSettings>,
) -> Response {
    let auth = match require_session(&state, &Method::PUT, &headers).await {
        Ok(auth) => auth,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = auth.require_admin() {
        return err.into_response();
    }
    match save_settings(
        &state.db,
        &body,
        &auth.actor,
        &auth.correlation,
        OffsetDateTime::now_utc(),
    )
    .await
    {
        Ok(()) => {
            state.runtime_settings.apply(&body);
            (StatusCode::OK, Json(serde_json::json!({ "settings": body }))).into_response()
        }
        Err(err) => correlated(err, &auth.correlation).into_response(),
    }
}
