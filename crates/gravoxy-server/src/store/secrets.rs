//! Local secret storage for DNS provider & Cloudflare Origin CA tokens (SEC-05).
//!
//! Raw API tokens are written only to `secrets_dir` with `0600` permissions and
//! never returned in API responses or written into audit/log records.

use std::path::Path;

use anyhow::{Context, Result};
use gravoxy_core::error::{invalid, Code, Error};
use gravoxy_core::ids::CredentialId;
use libsql::Connection;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use super::audit::{insert_audit_tx, AuditEntry};
use super::ts;

/// Supported external certificate/DNS credential types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CredentialProvider {
    /// Cloudflare scoped API Token (`Zone:DNS:Edit`, `Zone:Zone:Read`).
    CloudflareDnsToken,
    /// Cloudflare Origin CA Service Key (`X-Auth-User-Service-Key`) or Origin CA token.
    CloudflareOriginKey,
}

impl CredentialProvider {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CloudflareDnsToken => "cloudflare_dns_token",
            Self::CloudflareOriginKey => "cloudflare_origin_key",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, Error> {
        match raw.trim() {
            "cloudflare_dns_token" => Ok(Self::CloudflareDnsToken),
            "cloudflare_origin_key" => Ok(Self::CloudflareOriginKey),
            _ => Err(invalid(
                "provider must be cloudflare_dns_token or cloudflare_origin_key",
            )),
        }
    }
}

/// Public credential metadata returned to the admin UI.
#[derive(Debug, Clone, Serialize)]
pub struct CredentialView {
    pub id: String,
    pub provider: CredentialProvider,
    pub label: String,
    pub zone_hint: Option<String>,
    pub created_at: String,
}

pub async fn list_credentials(conn: &Connection) -> Result<Vec<CredentialView>> {
    let mut rows = conn
        .query(
            "SELECT id, provider, label, zone_hint, created_at FROM dns_credentials ORDER BY created_at DESC",
            (),
        )
        .await
        .context("select credentials")?;
    let mut out = Vec::new();
    while let Some(row) = rows.next().await? {
        let provider_raw: String = row.get(1)?;
        let provider = CredentialProvider::parse(&provider_raw)
            .unwrap_or(CredentialProvider::CloudflareDnsToken);
        out.push(CredentialView {
            id: row.get(0)?,
            provider,
            label: row.get(2)?,
            zone_hint: row.get(3)?,
            created_at: row.get(4)?,
        });
    }
    Ok(out)
}

pub struct CreateCredentialInput<'a> {
    pub provider: CredentialProvider,
    pub label: &'a str,
    pub secret_value: &'a str,
    pub zone_hint: Option<&'a str>,
}

pub async fn create_credential(
    conn: &Connection,
    secrets_dir: &Path,
    input: CreateCredentialInput<'_>,
    actor: &str,
    correlation: &str,
    at: OffsetDateTime,
) -> std::result::Result<CredentialView, Error> {
    let clean_label = input.label.trim();
    if clean_label.is_empty() || clean_label.len() > 80 {
        return Err(invalid("credential label must be 1 to 80 characters"));
    }
    let secret = input.secret_value.trim();
    if secret.len() < 10 {
        return Err(invalid("credential token/key is too short"));
    }

    let id = CredentialId::generate();
    tokio::fs::create_dir_all(secrets_dir)
        .await
        .map_err(|_| Error::new(Code::Internal, "cannot create secrets directory"))?;
    let path = secrets_dir.join(format!("{id}.secret"));
    write_secret_file(&path, secret.as_bytes())
        .await
        .map_err(|_| Error::new(Code::Internal, "cannot store credential secret"))?;

    let local_ref = format!("secrets/{id}.secret");
    let stamp = ts(at).map_err(|_| Error::new(Code::Internal, "timestamp failed"))?;
    let hint = input
        .zone_hint
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let tx = conn
        .transaction()
        .await
        .map_err(|_| Error::new(Code::Internal, "cannot begin transaction"))?;
    tx.execute(
        "INSERT INTO dns_credentials (id, provider, label, local_ref, zone_hint, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        libsql::params![
            id.to_string(),
            input.provider.as_str(),
            clean_label.to_string(),
            local_ref,
            hint.clone(),
            stamp.clone()
        ],
    )
    .await
    .map_err(|_| Error::new(Code::Internal, "cannot save credential"))?;

    insert_audit_tx(
        &tx,
        &AuditEntry {
            correlation_id: correlation,
            actor,
            action: "credential.create",
            outcome: "success",
            detail: &format!("credential={} provider={}", id, input.provider.as_str()),
            at,
        },
    )
    .await
    .map_err(|_| Error::new(Code::Internal, "cannot audit credential"))?;
    tx.commit()
        .await
        .map_err(|_| Error::new(Code::Internal, "cannot commit credential"))?;

    Ok(CredentialView {
        id: id.to_string(),
        provider: input.provider,
        label: clean_label.to_string(),
        zone_hint: hint,
        created_at: stamp,
    })
}

pub async fn load_secret_token(
    conn: &Connection,
    secrets_dir: &Path,
    id: &CredentialId,
) -> Result<(CredentialProvider, String)> {
    let mut rows = conn
        .query(
            "SELECT provider FROM dns_credentials WHERE id = ?1",
            libsql::params![id.to_string()],
        )
        .await
        .context("select credential")?;
    let Some(row) = rows.next().await? else {
        anyhow::bail!("credential {id} does not exist");
    };
    let provider_raw: String = row.get(0)?;
    let provider = CredentialProvider::parse(&provider_raw)
        .map_err(|e| anyhow::anyhow!(e.message))?;
    let path = secrets_dir.join(format!("{id}.secret"));
    let raw = tokio::fs::read_to_string(&path)
        .await
        .with_context(|| format!("read secret for {id}"))?;
    Ok((provider, raw.trim().to_string()))
}

pub async fn delete_credential(
    conn: &Connection,
    secrets_dir: &Path,
    id: &CredentialId,
    actor: &str,
    correlation: &str,
    at: OffsetDateTime,
) -> std::result::Result<(), Error> {
    let tx = conn
        .transaction()
        .await
        .map_err(|_| Error::new(Code::Internal, "cannot begin transaction"))?;
    let changed = tx
        .execute(
            "DELETE FROM dns_credentials WHERE id = ?1",
            libsql::params![id.to_string()],
        )
        .await
        .map_err(|_| Error::new(Code::Internal, "cannot delete credential"))?;
    if changed == 0 {
        return Err(Error::new(Code::NotFound, "credential does not exist"));
    }
    insert_audit_tx(
        &tx,
        &AuditEntry {
            correlation_id: correlation,
            actor,
            action: "credential.delete",
            outcome: "success",
            detail: &format!("credential={id}"),
            at,
        },
    )
    .await
    .map_err(|_| Error::new(Code::Internal, "cannot audit credential delete"))?;
    tx.commit()
        .await
        .map_err(|_| Error::new(Code::Internal, "cannot commit credential delete"))?;

    let path = secrets_dir.join(format!("{id}.secret"));
    let _ = tokio::fs::remove_file(path).await;
    Ok(())
}

async fn write_secret_file(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut opts = tokio::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    opts.mode(0o600);
    use tokio::io::AsyncWriteExt;
    let mut f = opts.open(path).await?;
    f.write_all(bytes).await?;
    f.flush().await?;
    Ok(())
}
