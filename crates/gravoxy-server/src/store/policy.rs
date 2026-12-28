//! Persistence for dashboard-managed network policy overrides in the `settings` table.

use anyhow::{Context, Result};
use gravoxy_core::error::{Code, Error};
use libsql::Connection;
use time::OffsetDateTime;

use crate::runtime_policy::PolicyOverride;

use super::audit::{insert_audit_tx, AuditEntry};
use super::ts;

const POLICY_KEY: &str = "network_policy";

/// Load the stored network policy override if one was saved from the dashboard.
pub async fn load_policy_override(conn: &Connection) -> Result<Option<PolicyOverride>> {
    let mut rows = conn
        .query(
            "SELECT value_json FROM settings WHERE key = ?1",
            libsql::params![POLICY_KEY],
        )
        .await
        .context("select network policy override")?;
    let Some(row) = rows.next().await? else {
        return Ok(None);
    };
    let raw: String = row.get(0)?;
    let parsed: PolicyOverride =
        serde_json::from_str(&raw).context("decode network policy override")?;
    Ok(Some(parsed))
}

/// Persist a validated network policy override together with its audit trail entry.
pub async fn save_policy_override(
    conn: &Connection,
    policy: &PolicyOverride,
    actor: &str,
    correlation: &str,
    at: OffsetDateTime,
) -> std::result::Result<(), Error> {
    let encoded = serde_json::to_string(policy)
        .map_err(|err| Error::new(Code::Internal, err.to_string()))?;
    let stamp = ts(at).map_err(|_| Error::new(Code::Internal, "timestamp format failed"))?;

    let tx = conn
        .transaction()
        .await
        .map_err(|_| Error::new(Code::Internal, "cannot begin policy transaction"))?;
    tx.execute(
        "INSERT INTO settings (key, value_json, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT (key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
        libsql::params![POLICY_KEY, encoded, stamp],
    )
    .await
    .map_err(|_| Error::new(Code::Internal, "cannot save network policy"))?;

    insert_audit_tx(
        &tx,
        &AuditEntry {
            correlation_id: correlation,
            actor,
            action: "policy.update",
            outcome: "success",
            detail: &format!(
                "trusted={} networks={} ports={} streams={} origins={} self_proxy={}",
                policy.trusted_proxies.len(),
                policy.upstream_networks.len(),
                policy.upstream_ports.len(),
                policy.stream_ports.len(),
                policy.allowed_origins.len(),
                policy.allow_admin_self_proxy
            ),
            at,
        },
    )
    .await
    .map_err(|_| Error::new(Code::Internal, "cannot audit network policy"))?;
    tx.commit()
        .await
        .map_err(|_| Error::new(Code::Internal, "cannot commit network policy"))?;
    Ok(())
}

/// Remove the dashboard override so environment defaults apply again.
pub async fn delete_policy_override(
    conn: &Connection,
    actor: &str,
    correlation: &str,
    at: OffsetDateTime,
) -> std::result::Result<(), Error> {
    let tx = conn
        .transaction()
        .await
        .map_err(|_| Error::new(Code::Internal, "cannot begin policy reset transaction"))?;
    tx.execute(
        "DELETE FROM settings WHERE key = ?1",
        libsql::params![POLICY_KEY],
    )
    .await
    .map_err(|_| Error::new(Code::Internal, "cannot reset network policy"))?;

    insert_audit_tx(
        &tx,
        &AuditEntry {
            correlation_id: correlation,
            actor,
            action: "policy.reset",
            outcome: "success",
            detail: "restored environment defaults",
            at,
        },
    )
    .await
    .map_err(|_| Error::new(Code::Internal, "cannot audit policy reset"))?;
    tx.commit()
        .await
        .map_err(|_| Error::new(Code::Internal, "cannot commit policy reset"))?;
    Ok(())
}
