//! Cloudflare DNS/Origin CA credential metadata handlers (secrets never returned).

use axum::extract::{Path, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use gravoxy_core::error::{Code, Error};
use gravoxy_core::ids::CredentialId;
use serde::Deserialize;
use time::OffsetDateTime;

use crate::store::secrets::{
    create_credential, delete_credential, list_credentials, CreateCredentialInput,
    CredentialProvider,
};

use super::auth::require_session;
use super::{correlated, internal, AppState};

#[derive(Deserialize)]
pub struct CreateCredentialBody {
    provider: CredentialProvider,
    label: String,
    secret: String,
    zone_hint: Option<String>,
}

pub async fn list(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(err) = require_session(&state, &Method::GET, &headers).await {
        return err.into_response();
    }
    match list_credentials(&state.db).await {
        Ok(credentials) => {
            (StatusCode::OK, Json(serde_json::json!({ "credentials": credentials })))
                .into_response()
        }
        Err(err) => internal(err).into_response(),
    }
}

pub async fn create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<CreateCredentialBody>,
) -> Response {
    let auth = match require_session(&state, &Method::POST, &headers).await {
        Ok(auth) => auth,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = auth.require_operator() {
        return err.into_response();
    }
    match create_credential(
        &state.db,
        &state.secrets_dir,
        CreateCredentialInput {
            provider: body.provider,
            label: &body.label,
            secret_value: &body.secret,
            zone_hint: body.zone_hint.as_deref(),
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
    let Ok(cred_id) = CredentialId::new(id) else {
        return correlated(
            Error::new(Code::InvalidInput, "credential id is not valid"),
            &auth.correlation,
        )
        .into_response();
    };
    match delete_credential(
        &state.db,
        &state.secrets_dir,
        &cred_id,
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
