//! Revision creation, diff inspection, activation, and rollback handlers.

pub mod payload;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use gravoxy_core::error::{Code, Error};
use gravoxy_core::ids::RevisionId;
use gravoxy_core::revision::{diff_payloads, ProxyHost};
use gravoxy_core::snapshot::Snapshot;
use time::OffsetDateTime;

use crate::store;
use crate::store::access_lists::list_access_lists;

use super::auth::require_session;
use super::{correlated, internal, new_correlation, AppState};
#[cfg(test)]
pub(crate) use payload::{build_payload, HostInput};
use payload::{build_payload_with_streams, revalidate, CreateRevisionBody};

pub async fn create_revision(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<CreateRevisionBody>,
) -> Response {
    let auth = match require_session(&state, &Method::POST, &headers).await {
        Ok(auth) => auth,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = auth.require_operator() {
        return err.into_response();
    }
    let now = OffsetDateTime::now_utc();
    let acls = match list_access_lists(&state.db).await {
        Ok(list) => list,
        Err(err) => return internal(err).into_response(),
    };

    let built = match build_payload_with_streams(&body.hosts, &body.streams, acls) {
        Ok(p) => p,
        Err(err) => return correlated(err, &auth.correlation).into_response(),
    };
    if let Err(err) = revalidate(&state, &built, now, &auth.correlation).await {
        return err.into_response();
    }

    let base = match body.base.as_deref() {
        Some(raw) => match RevisionId::new(raw) {
            Ok(id) => Some(id),
            Err(err) => return correlated(err, &auth.correlation).into_response(),
        },
        None => None,
    };

    match store::save_revision(&state.db, base.as_ref(), &auth.actor, &auth.correlation, &built, now)
        .await
    {
        Ok(revision) => (
            StatusCode::CREATED,
            Json(serde_json::json!({
                "id": revision.id,
                "parent": revision.parent,
                "host_count": revision.payload.hosts.len(),
                "stream_count": revision.payload.streams.len(),
                "state": "saved",
            })),
        )
            .into_response(),
        Err(err) => correlated(err, &auth.correlation).into_response(),
    }
}

/// Dry-run validate a proposed host/stream revision without saving it (P0).
pub async fn validate_revision(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<CreateRevisionBody>,
) -> Response {
    let auth = match require_session(&state, &Method::POST, &headers).await {
        Ok(auth) => auth,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = auth.require_operator() {
        return err.into_response();
    }
    let now = OffsetDateTime::now_utc();
    let acls = match list_access_lists(&state.db).await {
        Ok(list) => list,
        Err(err) => return internal(err).into_response(),
    };
    let built = match build_payload_with_streams(&body.hosts, &body.streams, acls) {
        Ok(p) => p,
        Err(err) => return correlated(err, &auth.correlation).into_response(),
    };
    if let Err(err) = revalidate(&state, &built, now, &auth.correlation).await {
        return err.into_response();
    }
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "valid": true,
            "host_count": built.hosts.len(),
            "stream_count": built.streams.len(),
        })),
    )
        .into_response()
}

pub async fn show_revision(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    if let Err(err) = require_session(&state, &Method::GET, &headers).await {
        return err.into_response();
    }
    let Ok(id) = RevisionId::new(id) else {
        return correlated(
            Error::new(Code::InvalidInput, "revision id is not valid"),
            &new_correlation(),
        )
        .into_response();
    };

    let (revision, apply_state) = match store::load_revision(&state.db, &id).await {
        Ok(pair) => pair,
        Err(_) => {
            return correlated(
                Error::new(Code::NotFound, "revision does not exist"),
                &new_correlation(),
            )
            .into_response()
        }
    };

    let diff = match store::active_revision(&state.db).await {
        Ok(Some(active)) if active.id != id => store::load_revision(&state.db, &active.id)
            .await
            .ok()
            .map(|(active_revision, _)| diff_payloads(&active_revision.payload, &revision.payload)),
        _ => None,
    };

    let hosts: Vec<serde_json::Value> = revision
        .payload
        .hosts
        .iter()
        .map(host_detail_json)
        .collect();

    let body = serde_json::json!({
        "id": revision.id,
        "parent": revision.parent,
        "actor": revision.actor,
        "created_at": revision.created_at,
        "state": apply_state,
        "hosts": hosts,
        "streams": revision.payload.streams,
        "diff": diff,
    });
    (StatusCode::OK, Json(body)).into_response()
}

pub(crate) fn host_detail_json(host: &ProxyHost) -> serde_json::Value {
    let load_balance = host.load_balance.as_ref().map(|lb| {
        serde_json::json!({
            "strategy": lb.strategy,
            "fail_cooldown_secs": lb.fail_cooldown_secs,
            "targets": lb.targets.iter().map(|t| {
                serde_json::json!({
                    "upstream": t.upstream.to_string(),
                    "weight": t.weight,
                })
            }).collect::<Vec<_>>(),
        })
    });
    serde_json::json!({
        "hostname": host.hostname,
        "host_type": host.host_type,
        "upstream": host.upstream.as_ref().map(ToString::to_string).unwrap_or_default(),
        "load_balance": load_balance,
        "redirect": host.redirect,
        "access_list": host.access_list,
        "websockets": host.websockets,
        "block_exploits": host.block_exploits,
        "certificate": host.certificate,
        "force_https": host.force_https,
        "hsts": host.hsts,
        "custom_config": host.custom_config,
        "enabled": host.enabled,
    })
}

pub async fn list_revisions(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(err) = require_session(&state, &Method::GET, &headers).await {
        return err.into_response();
    }
    match store::list_revisions(&state.db, 50).await {
        Ok(list) => {
            (StatusCode::OK, Json(serde_json::json!({ "revisions": list }))).into_response()
        }
        Err(err) => internal(err).into_response(),
    }
}

pub async fn activate(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let auth = match require_session(&state, &Method::POST, &headers).await {
        Ok(auth) => auth,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = auth.require_operator() {
        return err.into_response();
    }
    let Ok(id) = RevisionId::new(id) else {
        return correlated(
            Error::new(Code::InvalidInput, "revision id is not valid"),
            &auth.correlation,
        )
        .into_response();
    };
    let now = OffsetDateTime::now_utc();
    let (revision, _) = match store::load_revision(&state.db, &id).await {
        Ok(pair) => pair,
        Err(_) => {
            return correlated(
                Error::new(Code::NotFound, "revision does not exist"),
                &auth.correlation,
            )
            .into_response()
        }
    };

    if let Err(err) = revalidate(&state, &revision.payload, now, &auth.correlation).await {
        return err.into_response();
    }
    let serving = state.snapshots.current().map(|s| s.revision.clone());
    if let Err(err) = store::mark_applying(&state.db, &id, serving.as_ref(), now).await {
        return internal(err).into_response();
    }

    let candidate = Snapshot::build(&id, &revision.payload, now);
    if state.snapshots.publish(&candidate).await.is_err() {
        let _ = store::mark_failed(
            &state.db,
            &id,
            "snapshot could not be published",
            serving.as_ref(),
            &auth.actor,
            &auth.correlation,
            OffsetDateTime::now_utc(),
        )
        .await;
        return correlated(
            Error::new(
                Code::Unavailable,
                "the snapshot could not be published; the previous revision is still serving",
            ),
            &auth.correlation,
        )
        .into_response();
    }

    state.streams.reconcile(
        candidate.streams.clone(),
        std::sync::Arc::clone(&state.runtime_policy),
        state.logs.clone(),
    );

    match store::commit_activation(&state.db, &id, &auth.actor, &auth.correlation, now).await {
        Ok(()) => (StatusCode::OK, Json(serde_json::json!({ "active_revision": id }))).into_response(),
        Err(_) => (
            StatusCode::ACCEPTED,
            Json(serde_json::json!({
                "state": "unknown",
                "detail": "the snapshot is published but the status write failed; re-read /api/status",
            })),
        )
            .into_response(),
    }
}

pub async fn rollback(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let auth = match require_session(&state, &Method::POST, &headers).await {
        Ok(auth) => auth,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = auth.require_operator() {
        return err.into_response();
    }
    let Ok(target) = RevisionId::new(id) else {
        return correlated(
            Error::new(Code::InvalidInput, "revision id is not valid"),
            &auth.correlation,
        )
        .into_response();
    };
    let now = OffsetDateTime::now_utc();
    let (source, _) = match store::load_revision(&state.db, &target).await {
        Ok(pair) => pair,
        Err(_) => {
            return correlated(
                Error::new(Code::NotFound, "revision does not exist"),
                &auth.correlation,
            )
            .into_response()
        }
    };

    if let Err(err) = revalidate(&state, &source.payload, now, &auth.correlation).await {
        return err.into_response();
    }
    let active = match store::active_revision(&state.db).await {
        Ok(active) => active,
        Err(err) => return internal(err).into_response(),
    };
    let created = match store::save_revision(
        &state.db,
        active.as_ref().map(|a| &a.id),
        &auth.actor,
        &auth.correlation,
        &source.payload,
        now,
    )
    .await
    {
        Ok(revision) => revision,
        Err(err) => return correlated(err, &auth.correlation).into_response(),
    };

    let candidate = Snapshot::build(&created.id, &created.payload, now);
    if state.snapshots.publish(&candidate).await.is_err() {
        let _ = store::mark_failed(
            &state.db,
            &created.id,
            "snapshot could not be published",
            active.as_ref().map(|a| &a.id),
            &auth.actor,
            &auth.correlation,
            OffsetDateTime::now_utc(),
        )
        .await;
        return correlated(
            Error::new(
                Code::Unavailable,
                "the rollback snapshot could not be published; the previous revision is still serving",
            ),
            &auth.correlation,
        )
        .into_response();
    }

    state.streams.reconcile(
        candidate.streams.clone(),
        std::sync::Arc::clone(&state.runtime_policy),
        state.logs.clone(),
    );

    match store::commit_activation(&state.db, &created.id, &auth.actor, &auth.correlation, now).await {
        Ok(()) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "rollback_of": target,
                "active_revision": created.id,
            })),
        )
            .into_response(),
        Err(_) => (
            StatusCode::ACCEPTED,
            Json(serde_json::json!({
                "state": "unknown",
                "detail": "the rollback snapshot is published but the status write failed; re-read /api/status",
            })),
        )
            .into_response(),
    }
}
