//! Global settings & read-only operator environment policy handlers.

use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;
use time::OffsetDateTime;

use crate::runtime_policy::PolicyOverride;
use crate::store::policy::{delete_policy_override, save_policy_override};
use crate::store::settings::{load_settings, save_settings, AppSettings};

use super::auth::require_session;
use super::{correlated, internal, AppState};

#[derive(Serialize)]
struct EnvPolicySummary {
    upstream_networks: Vec<String>,
    upstream_ports: Vec<u16>,
    stream_ports: Vec<String>,
    trusted_proxies: Vec<String>,
    allowed_origins: Vec<String>,
    explicit_allowed_origins: bool,
    allow_admin_self_proxy: bool,
    policy_overridden: bool,
    policy_env_defaults: PolicyOverride,
    geo_city_loaded: bool,
    geo_asn_loaded: bool,
    admin_addr: String,
    proxy_addr: String,
    proxy_tls_addr: Option<String>,
    bootstrap_token_configured: bool,
}

fn build_env_policy(state: &AppState) -> EnvPolicySummary {
    let summary = state.runtime_policy.summary();
    EnvPolicySummary {
        upstream_networks: summary.upstream_networks,
        upstream_ports: summary.upstream_ports,
        stream_ports: summary.stream_ports,
        trusted_proxies: summary.trusted_proxies,
        allowed_origins: summary.allowed_origins,
        explicit_allowed_origins: summary.explicit_allowed_origins,
        allow_admin_self_proxy: summary.allow_admin_self_proxy,
        policy_overridden: summary.policy_overridden,
        policy_env_defaults: summary.policy_env_defaults,
        geo_city_loaded: state.geo.has_city(),
        geo_asn_loaded: state.geo.has_asn(),
        admin_addr: state.admin_addr.clone(),
        proxy_addr: state.proxy_addr.clone(),
        proxy_tls_addr: state.proxy_tls_addr.clone(),
        bootstrap_token_configured: state.bootstrap_token.is_some(),
    }
}

pub async fn get(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let auth = match require_session(&state, &Method::GET, &headers).await {
        Ok(auth) => auth,
        Err(err) => return err.into_response(),
    };
    let settings = match load_settings(&state.db).await {
        Ok(s) => s,
        Err(err) => return internal(err).into_response(),
    };
    // Restrict internal network topology summary from read-only viewer role (S3).
    let env_policy = if auth.require_operator().is_ok() {
        serde_json::to_value(build_env_policy(&state)).unwrap_or(serde_json::Value::Null)
    } else {
        serde_json::Value::Null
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

/// Generate a fresh 256-bit hex bootstrap token for `GRAVOXY_BOOTSTRAP_TOKEN` (admin-only).
pub async fn generate_bootstrap_token(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let auth = match require_session(&state, &Method::POST, &headers).await {
        Ok(auth) => auth,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = auth.require_admin() {
        return err.into_response();
    }
    let token = crate::auth::generate_bootstrap_token();
    (StatusCode::OK, Json(serde_json::json!({ "token": token }))).into_response()
}

/// Validate, persist, and hot-reload network policy overrides (admin-only).
pub async fn update_policy(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<PolicyOverride>,
) -> Response {
    let auth = match require_session(&state, &Method::PUT, &headers).await {
        Ok(auth) => auth,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = auth.require_admin() {
        return err.into_response();
    }
    let normalized = match state.runtime_policy.validate(&body) {
        Ok(policy) => policy,
        Err(err) => return correlated(err, &auth.correlation).into_response(),
    };
    if let Err(err) = save_policy_override(
        &state.db,
        &normalized,
        &auth.actor,
        &auth.correlation,
        OffsetDateTime::now_utc(),
    )
    .await
    {
        return correlated(err, &auth.correlation).into_response();
    }
    if let Err(err) = state.runtime_policy.apply(&normalized) {
        return correlated(err, &auth.correlation).into_response();
    }
    let env_policy = build_env_policy(&state);
    (
        StatusCode::OK,
        Json(serde_json::json!({ "env_policy": env_policy })),
    )
        .into_response()
}

/// Delete the DB override and hot-reload the startup environment defaults (admin-only).
pub async fn reset_policy(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let auth = match require_session(&state, &Method::DELETE, &headers).await {
        Ok(auth) => auth,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = auth.require_admin() {
        return err.into_response();
    }
    if let Err(err) = delete_policy_override(
        &state.db,
        &auth.actor,
        &auth.correlation,
        OffsetDateTime::now_utc(),
    )
    .await
    {
        return correlated(err, &auth.correlation).into_response();
    }
    state.runtime_policy.reset_to_env();
    let env_policy = build_env_policy(&state);
    (
        StatusCode::OK,
        Json(serde_json::json!({ "env_policy": env_policy })),
    )
        .into_response()
}
