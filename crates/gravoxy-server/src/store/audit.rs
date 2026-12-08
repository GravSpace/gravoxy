//! Redacted audit trail persistence and filtered queries.

use anyhow::{Context, Result};
use gravoxy_core::ids::AuditId;
use libsql::{Connection, Transaction};
use time::OffsetDateTime;

use super::ts;

/// An audit event ready to insert. `detail` is redacted by construction.
pub struct AuditEntry<'a> {
    pub correlation_id: &'a str,
    pub actor: &'a str,
    pub action: &'a str,
    pub outcome: &'a str,
    pub detail: &'a str,
    pub at: OffsetDateTime,
}

/// A row from the audit table, already redacted by construction.
#[derive(Debug, Clone, serde::Serialize)]
pub struct AuditRow {
    pub id: String,
    pub correlation_id: String,
    pub actor: String,
    pub action: String,
    pub outcome: String,
    pub detail: String,
    pub created_at: String,
}

/// Insert an audit event inside a transaction.
pub async fn insert_audit_tx(tx: &Transaction, entry: &AuditEntry<'_>) -> Result<()> {
    tx.execute(
        "INSERT INTO audit_events (id, correlation_id, actor, action, outcome, detail, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        libsql::params![
            AuditId::generate().to_string(),
            entry.correlation_id,
            entry.actor,
            entry.action,
            entry.outcome,
            entry.detail,
            ts(entry.at)?
        ],
    )
    .await
    .context("insert audit event")?;
    Ok(())
}

/// Insert an audit event on its own.
pub async fn record_audit(conn: &Connection, entry: &AuditEntry<'_>) -> Result<()> {
    conn.execute(
        "INSERT INTO audit_events (id, correlation_id, actor, action, outcome, detail, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        libsql::params![
            AuditId::generate().to_string(),
            entry.correlation_id,
            entry.actor,
            entry.action,
            entry.outcome,
            entry.detail,
            ts(entry.at)?
        ],
    )
    .await
    .context("insert audit event")?;
    Ok(())
}

/// One page of audit events without filters (used by internal tests/callers).
pub async fn list_audit_events(
    conn: &Connection,
    limit: i64,
    offset: i64,
) -> Result<Vec<AuditRow>> {
    list_audit_events_filtered(conn, limit, offset, None, None, None).await
}

/// Filtered audit events query.
pub async fn list_audit_events_filtered(
    conn: &Connection,
    limit: i64,
    offset: i64,
    action: Option<&str>,
    outcome: Option<&str>,
    query: Option<&str>,
) -> Result<Vec<AuditRow>> {
    let action_pat = action
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));
    let outcome_eq = outcome
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let q_pat = query
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));

    let mut rows = conn
        .query(
            "SELECT id, correlation_id, actor, action, outcome, detail, created_at
             FROM audit_events
             WHERE (?1 IS NULL OR action LIKE ?1)
               AND (?2 IS NULL OR outcome = ?2)
               AND (?3 IS NULL OR actor LIKE ?3 OR correlation_id LIKE ?3 OR detail LIKE ?3 OR action LIKE ?3)
             ORDER BY created_at DESC, id DESC LIMIT ?4 OFFSET ?5",
            libsql::params![action_pat, outcome_eq, q_pat, limit, offset],
        )
        .await
        .context("select audit events")?;

    let mut out = Vec::new();
    while let Some(row) = rows.next().await.context("audit row")? {
        out.push(AuditRow {
            id: row.get(0)?,
            correlation_id: row.get(1)?,
            actor: row.get(2)?,
            action: row.get(3)?,
            outcome: row.get(4)?,
            detail: row.get(5)?,
            created_at: row.get(6)?,
        });
    }
    Ok(out)
}
