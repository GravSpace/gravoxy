//! Non-secret configuration backup export & import (admin-only).

use axum::extract::State;
use axum::http::{header, HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use gravoxy_core::error::{Code, Error};
use gravoxy_core::revision::RevisionPayload;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::store;
use crate::store::settings::{load_settings, save_settings, AppSettings};

use super::auth::require_session;
use super::revisions::payload::revalidate;
use super::{correlated, internal, AppState};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupBundle {
    pub version: u32,
    pub exported_at: String,
    pub settings: AppSettings,
    pub revision: Option<RevisionPayload>,
}

/// Export settings and active revision routes/streams as JSON (never includes secrets, keys, or password hashes).
pub async fn export(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let auth_ctx = match require_session(&state, &Method::GET, &headers).await {
        Ok(ctx) => ctx,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = auth_ctx.require_admin() {
        return err.into_response();
    }
    let settings = match load_settings(&state.db).await {
        Ok(s) => s,
        Err(err) => return internal(err).into_response(),
    };
    let active_payload = match store::active_revision(&state.db).await {
        Ok(Some(active)) => match store::load_revision(&state.db, &active.id).await {
            Ok((rev, _)) => {
                let mut payload = rev.payload;
                // Never export access list password hashes in plain backup JSON.
                payload.access_lists.clear();
                Some(payload)
            }
            Err(_) => None,
        },
        _ => None,
    };
    let bundle = BackupBundle {
        version: 1,
        exported_at: OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default(),
        settings,
        revision: active_payload,
    };
    let mut resp = (StatusCode::OK, Json(bundle)).into_response();
    resp.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        header::HeaderValue::from_static("attachment; filename=\"gravoxy-backup.json\""),
    );
    resp
}

/// Import settings and save an imported host/stream configuration as a new draft revision (not auto-activated).
pub async fn import(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(bundle): Json<BackupBundle>,
) -> Response {
    let auth_ctx = match require_session(&state, &Method::POST, &headers).await {
        Ok(ctx) => ctx,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = auth_ctx.require_admin() {
        return err.into_response();
    }
    if bundle.version != 1 {
        return correlated(
            Error::new(Code::InvalidInput, "unsupported backup bundle version"),
            &auth_ctx.correlation,
        )
        .into_response();
    }
    let now = OffsetDateTime::now_utc();
    if let Err(err) = save_settings(&state.db, &bundle.settings, &auth_ctx.actor, &auth_ctx.correlation, now).await {
        return correlated(err, &auth_ctx.correlation).into_response();
    }
    state.runtime_settings.apply(&bundle.settings);

    let mut created_revision: Option<String> = None;
    if let Some(payload) = bundle.revision {
        if let Err(err) = revalidate(&state, &payload, now, &auth_ctx.correlation).await {
            return err.into_response();
        }
        let base = store::active_revision(&state.db)
            .await
            .ok()
            .flatten()
            .map(|r| r.id);
        match store::save_revision(
            &state.db,
            base.as_ref(),
            &auth_ctx.actor,
            &auth_ctx.correlation,
            &payload,
            now,
        )
        .await
        {
            Ok(rev) => created_revision = Some(rev.id.to_string()),
            Err(err) => return correlated(err, &auth_ctx.correlation).into_response(),
        }
    }

    let _ = store::record_audit(
        &state.db,
        &store::AuditEntry {
            correlation_id: &auth_ctx.correlation,
            actor: &auth_ctx.actor,
            action: "backup.import",
            outcome: "success",
            detail: &format!("revision_saved={}", created_revision.as_deref().unwrap_or("none")),
            at: now,
        },
    )
    .await;

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "settings_restored": true,
            "draft_revision": created_revision,
        })),
    )
        .into_response()
}
