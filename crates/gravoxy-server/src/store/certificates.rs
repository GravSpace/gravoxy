//! Certificate metadata persistence. Key material stays in the TLS directory.

use anyhow::{Context, Result};
use gravoxy_core::cert::Certificate;
use gravoxy_core::ids::CertificateId;
use libsql::Connection;
use serde::Serialize;
use time::OffsetDateTime;

use super::audit::{insert_audit_tx, AuditEntry};
use super::{parse_ts, ts};

/// Extended certificate metadata surfaced to the admin UI and renewal scheduler.
#[derive(Debug, Clone, Serialize)]
pub struct CertificateRecord {
    pub id: String,
    pub label: String,
    pub dns_names: Vec<String>,
    pub not_before: String,
    pub not_after: String,
    pub fingerprint_sha256: String,
    pub revoked: bool,
    pub provider: String,
    pub auto_renew: bool,
    pub credential_id: Option<String>,
    pub last_renewed_at: Option<String>,
    pub last_error: Option<String>,
    pub renewal_failures: i64,
    /// Earliest instant the scheduler may try this certificate again.
    pub next_attempt_at: Option<String>,
}

/// Insert certificate metadata. The key itself was written by the caller.
#[cfg(test)]
pub async fn insert_certificate(
    conn: &Connection,
    cert: &Certificate,
    material_ref: &str,
    actor: &str,
    correlation: &str,
    at: OffsetDateTime,
) -> Result<()> {
    insert_certificate_with_meta(
        conn,
        cert,
        material_ref,
        "manual",
        false,
        None,
        actor,
        correlation,
        at,
    )
    .await
}

/// Insert certificate metadata with ACME/Cloudflare automation attributes.
#[allow(clippy::too_many_arguments)]
pub async fn insert_certificate_with_meta(
    conn: &Connection,
    cert: &Certificate,
    material_ref: &str,
    provider: &str,
    auto_renew: bool,
    credential_id: Option<&str>,
    actor: &str,
    correlation: &str,
    at: OffsetDateTime,
) -> Result<()> {
    let tx = conn.transaction().await.context("begin transaction")?;
    tx.execute(
        "INSERT INTO certificates (
            id, label, dns_names, not_before, not_after, material_ref, fingerprint,
            revoked, provider, auto_renew, credential_id, last_renewed_at, last_error
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8, ?9, ?10, ?11, NULL)",
        libsql::params![
            cert.id.to_string(),
            cert.label.clone(),
            serde_json::to_string(&cert.dns_names).context("encode dns names")?,
            ts(cert.not_before)?,
            ts(cert.not_after)?,
            material_ref.to_string(),
            cert.fingerprint_sha256.clone(),
            provider.to_string(),
            i64::from(auto_renew),
            credential_id.map(str::to_string),
            if provider == "manual" { None } else { Some(ts(at)?) }
        ],
    )
    .await
    .context("insert certificate")?;

    insert_audit_tx(
        &tx,
        &AuditEntry {
            correlation_id: correlation,
            actor,
            action: "certificate.import",
            outcome: "success",
            detail: &format!(
                "certificate={} provider={} names={}",
                cert.id,
                provider,
                cert.dns_names.len()
            ),
            at,
        },
    )
    .await?;
    tx.commit().await.context("commit certificate")?;
    Ok(())
}

/// Update certificate metadata after an automated renewal.
pub async fn update_renewed_certificate(
    conn: &Connection,
    cert: &Certificate,
    at: OffsetDateTime,
) -> Result<()> {
    let stamp = ts(at)?;
    conn.execute(
        "UPDATE certificates
         SET dns_names = ?1, not_before = ?2, not_after = ?3, fingerprint = ?4,
             last_renewed_at = ?5, last_error = NULL, renewal_failures = 0,
             next_attempt_at = NULL
         WHERE id = ?6",
        libsql::params![
            serde_json::to_string(&cert.dns_names).context("encode dns names")?,
            ts(cert.not_before)?,
            ts(cert.not_after)?,
            cert.fingerprint_sha256.clone(),
            stamp,
            cert.id.to_string()
        ],
    )
    .await
    .context("update renewed certificate")?;
    Ok(())
}

/// Record a non-secret renewal failure message and back off the next attempt.
///
/// Backoff starts at 6 hours and doubles per consecutive failure, capped at 24
/// hours, so a permanent failure (revoked token, wrong DNS) stops hammering the
/// ACME server on every pass.
pub async fn record_renewal_error(
    conn: &Connection,
    id: &str,
    message: &str,
    at: OffsetDateTime,
) -> Result<OffsetDateTime> {
    let safe = message.chars().take(180).collect::<String>();
    let mut rows = conn
        .query(
            "SELECT renewal_failures FROM certificates WHERE id = ?1",
            libsql::params![id.to_string()],
        )
        .await
        .context("read renewal failures")?;
    let previous = match rows.next().await? {
        Some(row) => row.get::<i64>(0)?,
        None => 0,
    };
    let failures = previous.saturating_add(1);
    let next_attempt = at + renewal_backoff(failures);
    conn.execute(
        "UPDATE certificates
         SET last_error = ?1, renewal_failures = ?2, next_attempt_at = ?3
         WHERE id = ?4",
        libsql::params![safe, failures, ts(next_attempt)?, id.to_string()],
    )
    .await
    .context("record renewal error")?;
    Ok(next_attempt)
}

/// Delay before retrying a certificate that has failed `failures` times in a row.
fn renewal_backoff(failures: i64) -> time::Duration {
    let doublings = failures.saturating_sub(1).clamp(0, 4) as u32;
    let hours = 6i64.saturating_mul(1i64 << doublings).min(24);
    time::Duration::hours(hours)
}

/// List core certificate structs for revision validation.
pub async fn list_certificates(conn: &Connection) -> Result<Vec<Certificate>> {
    let mut rows = conn
        .query(
            "SELECT id, label, dns_names, not_before, not_after, fingerprint, revoked
             FROM certificates ORDER BY not_after ASC",
            (),
        )
        .await
        .context("select certificates")?;

    let mut out = Vec::new();
    while let Some(row) = rows.next().await.context("certificate row")? {
        let id: String = row.get(0)?;
        let label: String = row.get(1)?;
        let names_raw: String = row.get(2)?;
        let not_before: String = row.get(3)?;
        let not_after: String = row.get(4)?;
        let fingerprint: String = row.get(5)?;
        let revoked: i64 = row.get(6)?;
        out.push(Certificate {
            id: CertificateId::new(id).map_err(|_| anyhow::anyhow!("malformed certificate id"))?,
            label,
            dns_names: serde_json::from_str(&names_raw).context("decode dns names")?,
            not_before: parse_ts(&not_before)?,
            not_after: parse_ts(&not_after)?,
            fingerprint_sha256: fingerprint,
            revoked: revoked != 0,
        });
    }
    Ok(out)
}

/// List extended certificate records (metadata + automation status, never private keys).
pub async fn list_certificate_records(conn: &Connection) -> Result<Vec<CertificateRecord>> {
    let mut rows = conn
        .query(
            "SELECT id, label, dns_names, not_before, not_after, fingerprint, revoked,
                    provider, auto_renew, credential_id, last_renewed_at, last_error,
                    renewal_failures, next_attempt_at
             FROM certificates ORDER BY not_after ASC",
            (),
        )
        .await
        .context("select certificate records")?;

    let mut out = Vec::new();
    while let Some(row) = rows.next().await? {
        let names_raw: String = row.get(2)?;
        out.push(CertificateRecord {
            id: row.get(0)?,
            label: row.get(1)?,
            dns_names: serde_json::from_str(&names_raw).context("decode dns names")?,
            not_before: row.get(3)?,
            not_after: row.get(4)?,
            fingerprint_sha256: row.get(5)?,
            revoked: row.get::<i64>(6)? != 0,
            provider: row.get(7)?,
            auto_renew: row.get::<i64>(8)? != 0,
            credential_id: row.get(9)?,
            last_renewed_at: row.get(10)?,
            last_error: row.get(11)?,
            renewal_failures: row.get(12)?,
            next_attempt_at: row.get(13)?,
        });
    }
    Ok(out)
}

/// Provider of a certificate, or `None` when the record does not exist.
pub async fn certificate_provider(conn: &Connection, id: &CertificateId) -> Result<Option<String>> {
    let mut rows = conn
        .query(
            "SELECT provider FROM certificates WHERE id = ?1",
            libsql::params![id.to_string()],
        )
        .await
        .context("read certificate provider")?;
    match rows.next().await? {
        Some(row) => Ok(Some(row.get(0)?)),
        None => Ok(None),
    }
}

/// Mark a certificate revoked. Kept outside revisions so rollback cannot un-revoke it.
pub async fn revoke_certificate(
    conn: &Connection,
    id: &CertificateId,
    actor: &str,
    correlation: &str,
    at: OffsetDateTime,
) -> Result<()> {
    let tx = conn.transaction().await.context("begin transaction")?;
    let changed = tx
        .execute(
            "UPDATE certificates SET revoked = 1, auto_renew = 0 WHERE id = ?1",
            libsql::params![id.to_string()],
        )
        .await
        .context("revoke certificate")?;
    if changed == 0 {
        anyhow::bail!("certificate {} does not exist", id);
    }
    insert_audit_tx(
        &tx,
        &AuditEntry {
            correlation_id: correlation,
            actor,
            action: "certificate.revoke",
            outcome: "success",
            detail: &format!("certificate={id}"),
            at,
        },
    )
    .await?;
    tx.commit().await.context("commit revocation")?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn renewal_backoff_should_start_at_six_hours_and_cap_at_one_day() {
        assert_eq!(renewal_backoff(1), time::Duration::hours(6));
        assert_eq!(renewal_backoff(2), time::Duration::hours(12));
        assert_eq!(renewal_backoff(3), time::Duration::hours(24));
        assert_eq!(renewal_backoff(4), time::Duration::hours(24));
        assert_eq!(renewal_backoff(99), time::Duration::hours(24));
    }
}
