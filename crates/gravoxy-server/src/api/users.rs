//! User management API endpoints (admin-only).

use axum::extract::{Path, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use gravoxy_core::error::{Code, Error};
use gravoxy_core::ids::UserId;
use serde::Deserialize;
use time::OffsetDateTime;

use crate::store::users::{
    create_user, delete_user, list_users, reset_password, update_user, CreateUserInput,
    UpdateUserInput, UserRole,
};

use super::auth::require_session;
use super::{correlated, internal, AppState};

#[derive(Deserialize)]
pub struct CreateUserBody {
    email: String,
    display_name: String,
    #[serde(default = "default_role")]
    role: UserRole,
    password: String,
}

const fn default_role() -> UserRole {
    UserRole::Operator
}

#[derive(Deserialize)]
pub struct UpdateUserBody {
    email: Option<String>,
    display_name: Option<String>,
    role: Option<UserRole>,
    disabled: Option<bool>,
}

#[derive(Deserialize)]
pub struct ResetPasswordBody {
    password: String,
}

pub async fn list(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let auth = match require_session(&state, &Method::GET, &headers).await {
        Ok(auth) => auth,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = auth.require_admin() {
        return err.into_response();
    }
    match list_users(&state.db).await {
        Ok(users) => (StatusCode::OK, Json(serde_json::json!({ "users": users }))).into_response(),
        Err(err) => internal(err).into_response(),
    }
}

pub async fn create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<CreateUserBody>,
) -> Response {
    let auth = match require_session(&state, &Method::POST, &headers).await {
        Ok(auth) => auth,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = auth.require_admin() {
        return err.into_response();
    }

    match create_user(
        &state.db,
        CreateUserInput {
            email: &body.email,
            display_name: &body.display_name,
            role: body.role,
            password: &body.password,
        },
        &auth.actor,
        &auth.correlation,
        OffsetDateTime::now_utc(),
    )
    .await
    {
        Ok(user) => (StatusCode::CREATED, Json(user)).into_response(),
        Err(err) => correlated(err, &auth.correlation).into_response(),
    }
}

pub async fn update(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<UpdateUserBody>,
) -> Response {
    let auth = match require_session(&state, &Method::PATCH, &headers).await {
        Ok(auth) => auth,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = auth.require_admin() {
        return err.into_response();
    }
    let Ok(uid) = UserId::new(id) else {
        return correlated(Error::new(Code::InvalidInput, "user id is not valid"), &auth.correlation)
            .into_response();
    };
    if auth.user_id.as_ref() == Some(&uid) && body.disabled == Some(true) {
        return correlated(
            Error::new(Code::Conflict, "you cannot disable your own active account"),
            &auth.correlation,
        )
        .into_response();
    }

    match update_user(
        &state.db,
        &uid,
        UpdateUserInput {
            display_name: body.display_name.as_deref(),
            email: body.email.as_deref(),
            role: body.role,
            disabled: body.disabled,
        },
        &auth.actor,
        &auth.correlation,
        OffsetDateTime::now_utc(),
    )
    .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => correlated(err, &auth.correlation).into_response(),
    }
}

pub async fn set_password(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<ResetPasswordBody>,
) -> Response {
    let auth = match require_session(&state, &Method::POST, &headers).await {
        Ok(auth) => auth,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = auth.require_admin() {
        return err.into_response();
    }
    let Ok(uid) = UserId::new(id) else {
        return correlated(Error::new(Code::InvalidInput, "user id is not valid"), &auth.correlation)
            .into_response();
    };

    match reset_password(
        &state.db,
        &uid,
        &body.password,
        &auth.actor,
        &auth.correlation,
        OffsetDateTime::now_utc(),
    )
    .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => correlated(err, &auth.correlation).into_response(),
    }
}

pub async fn remove(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let auth = match require_session(&state, &Method::DELETE, &headers).await {
        Ok(auth) => auth,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = auth.require_admin() {
        return err.into_response();
    }
    let Ok(uid) = UserId::new(id) else {
        return correlated(Error::new(Code::InvalidInput, "user id is not valid"), &auth.correlation)
            .into_response();
    };
    if auth.user_id.as_ref() == Some(&uid) {
        return correlated(
            Error::new(Code::Conflict, "you cannot delete your own active account"),
            &auth.correlation,
        )
        .into_response();
    }

    match delete_user(
        &state.db,
        &uid,
        &auth.actor,
        &auth.correlation,
        OffsetDateTime::now_utc(),
    )
    .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => correlated(err, &auth.correlation).into_response(),
    }
}
