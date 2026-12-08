//! Revision persistence, apply state transitions, and active pointer management.

use anyhow::{Context, Result};
use gravoxy_core::error::Error;
use gravoxy_core::ids::RevisionId;
use gravoxy_core::revision::{ApplyState, Revision, RevisionPayload};
use libsql::Connection;
use time::OffsetDateTime;

use super::audit::{insert_audit_tx, AuditEntry};
use super::{internal_error, parse_ts, ts};

/// The revision currently serving traffic, if one was activated.
pub struct ActiveRevision {
    pub id: RevisionId,
    #[allow(dead_code)]
    pub activated_at: OffsetDateTime,
}

/// Compact revision description for the Activity screen.
#[derive(Debug, Clone, serde::Serialize)]
pub struct RevisionSummary {
    pub id: String,
    pub created_at: String,
    pub host_count: usize,
    pub enabled_count: usize,
    pub state: String,
}

/// Read the active pointer.
pub async fn active_revision(conn: &Connection) -> Result<Option<ActiveRevision>> {
    let mut rows = conn
        .query("SELECT revision_id, activated_at FROM active_revision WHERE id = 1", ())
        .await
        .context("select active revision")?;
    let Some(row) = rows.next().await.context("active revision row")? else {
        return Ok(None);
    };
    let raw: String = row.get(0)?;
    let at: String = row.get(1)?;
    Ok(Some(ActiveRevision {
        id: RevisionId::new(raw).map_err(|_| anyhow::anyhow!("active revision id is malformed"))?,
        activated_at: parse_ts(&at)?,
    }))
}

/// Persist a new revision and its initial status in one transaction.
pub async fn save_revision(
    conn: &Connection,
    parent: Option<&RevisionId>,
    actor: &str,
    correlation: &str,
    payload: &RevisionPayload,
    at: OffsetDateTime,
) -> std::result::Result<Revision, Error> {
    let active = active_revision(conn)
        .await
        .map_err(internal_error)?
        .map(|a| a.id);

    gravoxy_core::revision::require_base(parent, active.as_ref())?;

    let id = RevisionId::generate();
    let payload_json =
        serde_json::to_string(payload).map_err(|_| internal_error("payload encode"))?;

    let tx = conn.transaction().await.map_err(internal_error)?;
    tx.execute(
        "INSERT INTO config_revisions (id, parent_id, actor, correlation_id, payload, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        libsql::params![
            id.to_string(),
            parent.map(ToString::to_string),
            actor,
            correlation,
            payload_json,
            ts(at).map_err(internal_error)?
        ],
    )
    .await
    .map_err(internal_error)?;

    tx.execute(
        "INSERT INTO revision_status (revision_id, state, serving_id, reason, updated_at)
         VALUES (?1, 'saved', ?2, NULL, ?3)",
        libsql::params![
            id.to_string(),
            active.map(|a| a.to_string()),
            ts(at).map_err(internal_error)?
        ],
    )
    .await
    .map_err(internal_error)?;

    insert_audit_tx(
        &tx,
        &AuditEntry {
            correlation_id: correlation,
            actor,
            action: "revision.save",
            outcome: "success",
            detail: &format!("hosts={}", payload.hosts.len()),
            at,
        },
    )
    .await
    .map_err(internal_error)?;

    tx.commit().await.map_err(internal_error)?;

    Ok(Revision {
        id,
        parent: parent.cloned(),
        actor: actor.to_string(),
        created_at: at,
        payload: payload.clone(),
    })
}

/// Load one revision with its apply status.
pub async fn load_revision(
    conn: &Connection,
    id: &RevisionId,
) -> Result<(Revision, ApplyState)> {
    let mut rows = conn
        .query(
            "SELECT parent_id, actor, payload, created_at FROM config_revisions WHERE id = ?1",
            libsql::params![id.to_string()],
        )
        .await
        .context("select revision")?;
    let Some(row) = rows.next().await.context("revision row")? else {
        anyhow::bail!("revision {} does not exist", id);
    };

    let parent_raw: Option<String> = row.get(0)?;
    let actor: String = row.get(1)?;
    let payload_raw: String = row.get(2)?;
    let created_raw: String = row.get(3)?;

    let payload: RevisionPayload =
        serde_json::from_str(&payload_raw).context("decode revision payload")?;
    let revision = Revision {
        id: id.clone(),
        parent: parent_raw
            .map(RevisionId::new)
            .transpose()
            .map_err(|_| anyhow::anyhow!("parent id is malformed"))?,
        actor,
        created_at: parse_ts(&created_raw)?,
        payload,
    };

    let status = load_apply_state(conn, id).await?;
    Ok((revision, status))
}

async fn load_apply_state(conn: &Connection, id: &RevisionId) -> Result<ApplyState> {
    let mut status_rows = conn
        .query(
            "SELECT state, serving_id, reason, updated_at FROM revision_status WHERE revision_id = ?1",
            libsql::params![id.to_string()],
        )
        .await
        .context("select revision status")?;
    let Some(row) = status_rows.next().await.context("status row")? else {
        return Ok(ApplyState::Saved);
    };
    let state: String = row.get(0)?;
    let serving_raw: Option<String> = row.get(1)?;
    let reason: Option<String> = row.get(2)?;
    let updated: String = row.get(3)?;
    let serving = serving_raw
        .map(RevisionId::new)
        .transpose()
        .map_err(|_| anyhow::anyhow!("serving id is malformed"))?;
    match state.as_str() {
        "saved" => Ok(ApplyState::Saved),
        "applying" => Ok(ApplyState::Applying { serving }),
        "active" => Ok(ApplyState::Active {
            activated_at: parse_ts(&updated)?,
        }),
        "failed" => Ok(ApplyState::Failed {
            reason: reason.unwrap_or_else(|| "activation failed".to_string()),
            serving,
        }),
        other => anyhow::bail!("unknown apply state {other}"),
    }
}

/// Mark a revision as applying, keeping the current snapshot named as serving.
pub async fn mark_applying(
    conn: &Connection,
    id: &RevisionId,
    serving: Option<&RevisionId>,
    at: OffsetDateTime,
) -> Result<()> {
    let tx = conn.transaction().await.context("begin transaction")?;
    tx.execute(
        "UPDATE revision_status SET state = 'applying', serving_id = ?1, updated_at = ?2
         WHERE revision_id = ?3",
        libsql::params![
            serving.map(ToString::to_string),
            ts(at)?,
            id.to_string()
        ],
    )
    .await
    .context("mark applying")?;
    tx.commit().await.context("commit mark applying")?;
    Ok(())
}

/// Commit an activation: update status, move the pointer, write the audit event.
pub async fn commit_activation(
    conn: &Connection,
    id: &RevisionId,
    actor: &str,
    correlation: &str,
    at: OffsetDateTime,
) -> Result<()> {
    let tx = conn.transaction().await.context("begin transaction")?;
    tx.execute(
        "UPDATE revision_status SET state = 'saved', serving_id = NULL
         WHERE state = 'active' AND revision_id <> ?1",
        libsql::params![id.to_string()],
    )
    .await
    .context("demote previous active")?;

    tx.execute(
        "UPDATE revision_status SET state = 'active', serving_id = NULL, reason = NULL, updated_at = ?1
         WHERE revision_id = ?2",
        libsql::params![ts(at)?, id.to_string()],
    )
    .await
    .context("promote revision")?;

    tx.execute(
        "INSERT INTO active_revision (id, revision_id, activated_at) VALUES (1, ?1, ?2)
         ON CONFLICT (id) DO UPDATE SET revision_id = excluded.revision_id,
                                        activated_at = excluded.activated_at",
        libsql::params![id.to_string(), ts(at)?],
    )
    .await
    .context("move active pointer")?;

    insert_audit_tx(
        &tx,
        &AuditEntry {
            correlation_id: correlation,
            actor,
            action: "revision.activate",
            outcome: "success",
            detail: &format!("revision={id}"),
            at,
        },
    )
    .await?;

    tx.commit().await.context("commit activation")?;
    Ok(())
}

/// Mark an activation as failed, naming the revision that keeps serving.
pub async fn mark_failed(
    conn: &Connection,
    id: &RevisionId,
    reason: &str,
    serving: Option<&RevisionId>,
    actor: &str,
    correlation: &str,
    at: OffsetDateTime,
) -> Result<()> {
    let tx = conn.transaction().await.context("begin transaction")?;
    tx.execute(
        "UPDATE revision_status SET state = 'failed', reason = ?1, serving_id = ?2, updated_at = ?3
         WHERE revision_id = ?4",
        libsql::params![
            reason,
            serving.map(ToString::to_string),
            ts(at)?,
            id.to_string()
        ],
    )
    .await
    .context("mark failed")?;
    insert_audit_tx(
        &tx,
        &AuditEntry {
            correlation_id: correlation,
            actor,
            action: "revision.activate",
            outcome: "failed",
            detail: &format!("revision={id}"),
            at,
        },
    )
    .await?;
    tx.commit().await.context("commit failure")?;
    Ok(())
}

/// List revisions newest first, with their status.
pub async fn list_revisions(conn: &Connection, limit: i64) -> Result<Vec<RevisionSummary>> {
    let mut rows = conn
        .query(
            "SELECT r.id, r.payload, r.created_at, s.state, s.serving_id
             FROM config_revisions r
             LEFT JOIN revision_status s ON s.revision_id = r.id
             ORDER BY r.created_at DESC LIMIT ?1",
            libsql::params![limit],
        )
        .await
        .context("select revisions")?;

    let mut out = Vec::new();
    while let Some(row) = rows.next().await.context("revision row")? {
        let id: String = row.get(0)?;
        let payload_raw: String = row.get(1)?;
        let created: String = row.get(2)?;
        let state: Option<String> = row.get(3)?;
        let payload: RevisionPayload =
            serde_json::from_str(&payload_raw).context("decode payload")?;
        out.push(RevisionSummary {
            id,
            created_at: created,
            host_count: payload.hosts.len(),
            enabled_count: payload.hosts.iter().filter(|h| h.routes()).count(),
            state: state.unwrap_or_else(|| "saved".to_string()),
        });
    }
    Ok(out)
}
