//! Access list management API handlers.

use axum::extract::{Path, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use gravoxy_core::access_list::IpRule;
use gravoxy_core::error::{Code, Error};
use gravoxy_core::ids::AccessListId;
use serde::Deserialize;
use time::OffsetDateTime;

use crate::store::access_lists::{
    delete_access_list, list_access_list_views, upsert_access_list, AccessAuthInput,
    UpsertAccessListInput,
};

use super::auth::require_session;
use super::{correlated, internal, AppState};

#[derive(Deserialize)]
pub struct AuthUserBody {
    username: String,
    password: Option<String>,
}

#[derive(Deserialize)]
pub struct UpsertAccessListBody {
    name: String,
    #[serde(default)]
    satisfy_any: bool,
    #[serde(default)]
    pass_auth: bool,
    #[serde(default)]
    clients: Vec<IpRule>,
    #[serde(default)]
    auth_users: Vec<AuthUserBody>,
}

pub async fn list(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(err) = require_session(&state, &Method::GET, &headers).await {
        return err.into_response();
    }
    match list_access_list_views(&state.db).await {
        Ok(access_lists) => {
            (StatusCode::OK, Json(serde_json::json!({ "access_lists": access_lists })))
                .into_response()
        }
        Err(err) => internal(err).into_response(),
    }
}

pub async fn create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<UpsertAccessListBody>,
) -> Response {
    let auth = match require_session(&state, &Method::POST, &headers).await {
        Ok(auth) => auth,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = auth.require_operator() {
        return err.into_response();
    }
    let users = body
        .auth_users
        .into_iter()
        .map(|u| AccessAuthInput {
            username: u.username,
            password: u.password,
        })
        .collect();

    match upsert_access_list(
        &state.db,
        UpsertAccessListInput {
            existing_id: None,
            name: body.name,
            satisfy_any: body.satisfy_any,
            pass_auth: body.pass_auth,
            clients: body.clients,
            auth_inputs: users,
        },
        &auth.actor,
        &auth.correlation,
        OffsetDateTime::now_utc(),
    )
    .await
    {
        Ok(view) => (StatusCode::CREATED, Json(view)).into_response(),
        Err(err) => correlated(err, &auth.correlation).into_response(),
    }
}

pub async fn update(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(body): Json<UpsertAccessListBody>,
) -> Response {
    let auth = match require_session(&state, &Method::PUT, &headers).await {
        Ok(auth) => auth,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = auth.require_operator() {
        return err.into_response();
    }
    let Ok(acl_id) = AccessListId::new(id) else {
        return correlated(
            Error::new(Code::InvalidInput, "access list id is not valid"),
            &auth.correlation,
        )
        .into_response();
    };
    let users = body
        .auth_users
        .into_iter()
        .map(|u| AccessAuthInput {
            username: u.username,
            password: u.password,
        })
        .collect();

    match upsert_access_list(
        &state.db,
        UpsertAccessListInput {
            existing_id: Some(acl_id),
            name: body.name,
            satisfy_any: body.satisfy_any,
            pass_auth: body.pass_auth,
            clients: body.clients,
            auth_inputs: users,
        },
        &auth.actor,
        &auth.correlation,
        OffsetDateTime::now_utc(),
    )
    .await
    {
        Ok(view) => (StatusCode::OK, Json(view)).into_response(),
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
    if let Err(err) = auth.require_operator() {
        return err.into_response();
    }
    let Ok(acl_id) = AccessListId::new(id) else {
        return correlated(
            Error::new(Code::InvalidInput, "access list id is not valid"),
            &auth.correlation,
        )
        .into_response();
    };

    match delete_access_list(
        &state.db,
        &acl_id,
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
