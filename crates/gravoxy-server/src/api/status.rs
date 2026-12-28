//! Public health, snapshot readiness, and bootstrap state handlers.

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;
use time::OffsetDateTime;

use crate::{bootstrap, store};

use super::{internal, AppState};

#[derive(Serialize)]
struct DbStatus {
    reachable: bool,
    schema_version: Option<i64>,
}

#[derive(Serialize)]
struct SnapshotStatus {
    ready: bool,
    serving_revision: Option<String>,
    consistent: bool,
}

#[derive(Serialize)]
struct StatusBody {
    service: &'static str,
    version: &'static str,
    database: DbStatus,
    snapshot: SnapshotStatus,
    bootstrap_required: bool,
    bootstrap_token_required: bool,
    active_revision: Option<String>,
    now: String,
}

/// Health and revision status. Readable without a session.
pub async fn status(State(state): State<AppState>) -> Response {
    let now = OffsetDateTime::now_utc();
    let (database, active) = match store::ping(&state.db).await {
        Ok(()) => {
            let version = store::version(&state.db).await.ok();
            let active = store::active_revision(&state.db).await.ok().flatten();
            (
                DbStatus {
                    reachable: true,
                    schema_version: version,
                },
                active,
            )
        }
        Err(_) => (
            DbStatus {
                reachable: false,
                schema_version: None,
            },
            None,
        ),
    };

    let bootstrap_required = if database.reachable {
        !bootstrap::admin_exists(&state.db).await.unwrap_or(true)
    } else {
        false
    };

    let serving = state.snapshots.current();
    let serving_id = serving.as_ref().map(|s| s.revision.to_string());
    let active_id = active.map(|a| a.id);
    let consistent = match (&active_id, &serving_id) {
        (Some(a), Some(s)) => a.as_str() == s.as_str(),
        (None, None) => true,
        _ => false,
    };

    let body = StatusBody {
        service: "gravoxy",
        version: env!("CARGO_PKG_VERSION"),
        database,
        snapshot: SnapshotStatus {
            ready: state.snapshots.is_ready(),
            serving_revision: serving_id,
            consistent,
        },
        bootstrap_required,
        bootstrap_token_required: state.bootstrap_token.is_some(),
        active_revision: active_id.map(|a| a.to_string()),
        now: now
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default(),
    };
    (StatusCode::OK, Json(body)).into_response()
}

pub async fn bootstrap_state(State(state): State<AppState>) -> Response {
    match bootstrap::admin_exists(&state.db).await {
        Ok(exists) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "required": !exists,
                "token_required": state.bootstrap_token.is_some(),
            })),
        )
            .into_response(),
        Err(err) => internal(err).into_response(),
    }
}
