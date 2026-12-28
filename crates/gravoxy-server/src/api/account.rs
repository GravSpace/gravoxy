//! Self-service account security endpoints: change password & active session management.

use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use gravoxy_core::error::{Code, Error};
use serde::Deserialize;
use time::OffsetDateTime;

use crate::store::users::{find_by_id, reset_password};
use crate::{auth, store};

use super::auth::require_session;
use super::{correlated, internal, AppState};

#[derive(Deserialize)]
pub struct ChangePasswordBody {
    current_password: String,
    new_password: String,
}

/// Change the signed-in user's password after verifying their current password.
pub async fn change_password(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<ChangePasswordBody>,
) -> Response {
    let auth_ctx = match require_session(&state, &Method::POST, &headers).await {
        Ok(ctx) => ctx,
        Err(err) => return err.into_response(),
    };
    let Some(uid) = auth_ctx.user_id else {
        return correlated(
            Error::new(Code::Conflict, "legacy admin account cannot change password here"),
            &auth_ctx.correlation,
        )
        .into_response();
    };
    let user = match find_by_id(&state.db, &uid).await {
        Ok(Some(u)) => u,
        Ok(None) => {
            return correlated(Error::new(Code::NotFound, "account not found"), &auth_ctx.correlation)
                .into_response();
        }
        Err(err) => return internal(err).into_response(),
    };
    let ok = auth::verify_password_async(body.current_password.clone(), user.password_hash).await;
    if !ok {
        return correlated(
            Error::new(Code::Unauthenticated, "current password is incorrect"),
            &auth_ctx.correlation,
        )
        .into_response();
    }
    if let Err(err) = reset_password(
        &state.db,
        &uid,
        &body.new_password,
        &auth_ctx.actor,
        &auth_ctx.correlation,
        OffsetDateTime::now_utc(),
    )
    .await
    {
        return correlated(err, &auth_ctx.correlation).into_response();
    }
    (StatusCode::OK, Json(serde_json::json!({ "changed": true, "relogin_required": true }))).into_response()
}

/// List active sessions for the signed-in user (never exposes raw tokens or hashes).
pub async fn list_sessions(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let auth_ctx = match require_session(&state, &Method::GET, &headers).await {
        Ok(ctx) => ctx,
        Err(err) => return err.into_response(),
    };
    let Some(uid) = auth_ctx.user_id else {
        return (StatusCode::OK, Json(serde_json::json!({ "sessions": [] }))).into_response();
    };
    match auth::list_user_sessions(
        &state.db,
        uid.as_str(),
        &auth_ctx.token_hash,
        OffsetDateTime::now_utc(),
    )
    .await
    {
        Ok(sessions) => (StatusCode::OK, Json(serde_json::json!({ "sessions": sessions }))).into_response(),
        Err(err) => internal(err).into_response(),
    }
}

/// Revoke all other active sessions belonging to the signed-in user.
pub async fn logout_others(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let auth_ctx = match require_session(&state, &Method::POST, &headers).await {
        Ok(ctx) => ctx,
        Err(err) => return err.into_response(),
    };
    let Some(uid) = auth_ctx.user_id else {
        return (StatusCode::OK, Json(serde_json::json!({ "revoked": 0 }))).into_response();
    };
    let revoked = match auth::delete_other_sessions(&state.db, uid.as_str(), &auth_ctx.token_hash).await {
        Ok(n) => n,
        Err(err) => return internal(err).into_response(),
    };
    let _ = store::record_audit(
        &state.db,
        &store::AuditEntry {
            correlation_id: &auth_ctx.correlation,
            actor: &auth_ctx.actor,
            action: "session.logout_others",
            outcome: "success",
            detail: &format!("revoked={revoked}"),
            at: OffsetDateTime::now_utc(),
        },
    )
    .await;
    (StatusCode::OK, Json(serde_json::json!({ "revoked": revoked }))).into_response()
}
