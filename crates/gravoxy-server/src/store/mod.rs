//! Persistence for revisions, certificates, audit events and the active pointer.
//!
//! Every mutating operation writes the configuration change and its audit event
//! inside the same transaction so the audit trail cannot develop holes.

pub mod access_lists;
pub mod audit;
pub mod certificates;
pub mod policy;
pub mod revisions;
pub mod secrets;
pub mod settings;
#[cfg(test)]
mod extra_tests;
#[cfg(test)]
mod tests;
pub mod users;

use anyhow::{Context, Result};
use gravoxy_core::error::{Code, Error};
use libsql::Connection;
use time::OffsetDateTime;

use crate::db;

pub use audit::{list_audit_events, record_audit, AuditEntry};
pub use certificates::{list_certificates, revoke_certificate};
pub use revisions::{
    active_revision, commit_activation, list_revisions, load_revision, mark_applying, mark_failed,
    save_revision,
};

pub(crate) fn ts(at: OffsetDateTime) -> Result<String> {
    Ok(at.format(&time::format_description::well_known::Rfc3339)?)
}

pub(crate) fn parse_ts(raw: &str) -> Result<OffsetDateTime> {
    Ok(OffsetDateTime::parse(
        raw,
        &time::format_description::well_known::Rfc3339,
    )?)
}

pub(crate) fn internal_error(err: impl std::fmt::Display) -> Error {
    tracing::error!(error = %err, "store operation failed");
    Error::new(Code::Internal, "the request could not be completed")
}

/// Readiness of the database, for the status endpoint.
///
/// # Errors
/// Fails when the database cannot answer a trivial query.
pub async fn ping(conn: &Connection) -> Result<()> {
    conn.query("SELECT 1", ()).await.context("ping database")?;
    Ok(())
}

/// Schema version, surfaced in the status payload.
///
/// # Errors
/// Fails when the pragma cannot be read.
pub async fn version(conn: &Connection) -> Result<i64> {
    db::schema_version(conn).await
}
