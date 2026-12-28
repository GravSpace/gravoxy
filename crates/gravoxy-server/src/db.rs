//! Database schema and idempotent migrations (v1 -> v4).

use anyhow::{Context, Result};
use gravoxy_core::ids::UserId;
use libsql::Connection;

const SCHEMA_VERSION: i64 = 4;

/// Create every table and index, migrating v1 tables cleanly on existing installations.
pub async fn migrate(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        r#"
        PRAGMA journal_mode = WAL;
        PRAGMA foreign_keys = ON;

        CREATE TABLE IF NOT EXISTS admins (
            id            INTEGER PRIMARY KEY CHECK (id = 1),
            username      TEXT NOT NULL,
            password_hash TEXT NOT NULL,
            created_at    TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS users (
            id            TEXT PRIMARY KEY,
            email         TEXT NOT NULL UNIQUE,
            display_name  TEXT NOT NULL,
            role          TEXT NOT NULL DEFAULT 'admin',
            password_hash TEXT NOT NULL,
            disabled      INTEGER NOT NULL DEFAULT 0,
            created_at    TEXT NOT NULL,
            updated_at    TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS login_attempts (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            source      TEXT NOT NULL,
            username    TEXT NOT NULL,
            occurred_at TEXT NOT NULL,
            succeeded   INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_login_attempts
            ON login_attempts (source, username, occurred_at);

        CREATE TABLE IF NOT EXISTS sessions (
            token_hash       TEXT PRIMARY KEY,
            user_id          TEXT,
            email            TEXT,
            created_at       TEXT NOT NULL,
            idle_expires     TEXT NOT NULL,
            absolute_expires TEXT NOT NULL,
            csrf_hash        TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS config_revisions (
            id             TEXT PRIMARY KEY,
            parent_id      TEXT REFERENCES config_revisions (id),
            actor          TEXT NOT NULL,
            correlation_id TEXT NOT NULL,
            payload        TEXT NOT NULL,
            created_at     TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS revision_status (
            revision_id   TEXT PRIMARY KEY REFERENCES config_revisions (id),
            state         TEXT NOT NULL,
            serving_id    TEXT,
            reason        TEXT,
            updated_at    TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS certificates (
            id              TEXT PRIMARY KEY,
            label           TEXT NOT NULL,
            dns_names       TEXT NOT NULL,
            not_before      TEXT NOT NULL,
            not_after       TEXT NOT NULL,
            material_ref    TEXT NOT NULL,
            fingerprint     TEXT NOT NULL,
            revoked         INTEGER NOT NULL DEFAULT 0,
            provider        TEXT NOT NULL DEFAULT 'manual',
            auto_renew      INTEGER NOT NULL DEFAULT 0,
            credential_id   TEXT,
            last_renewed_at TEXT,
            last_error      TEXT,
            renewal_failures INTEGER NOT NULL DEFAULT 0,
            next_attempt_at TEXT
        );

        CREATE TABLE IF NOT EXISTS access_lists (
            id              TEXT PRIMARY KEY,
            name            TEXT NOT NULL UNIQUE,
            satisfy_any     INTEGER NOT NULL DEFAULT 0,
            pass_auth       INTEGER NOT NULL DEFAULT 0,
            ip_rules_json   TEXT NOT NULL,
            auth_users_json TEXT NOT NULL,
            updated_at      TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS dns_credentials (
            id          TEXT PRIMARY KEY,
            provider    TEXT NOT NULL,
            label       TEXT NOT NULL,
            local_ref   TEXT NOT NULL,
            zone_hint   TEXT,
            created_at  TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS settings (
            key         TEXT PRIMARY KEY,
            value_json  TEXT NOT NULL,
            updated_at  TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS audit_events (
            id             TEXT PRIMARY KEY,
            correlation_id TEXT NOT NULL,
            actor          TEXT NOT NULL,
            action         TEXT NOT NULL,
            outcome        TEXT NOT NULL,
            detail         TEXT NOT NULL,
            created_at     TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_audit_created
            ON audit_events (created_at DESC);

        CREATE TABLE IF NOT EXISTS active_revision (
            id           INTEGER PRIMARY KEY CHECK (id = 1),
            revision_id  TEXT NOT NULL,
            activated_at TEXT NOT NULL
        );
        "#,
    )
    .await
    .context("apply schema")?;

    ensure_column(conn, "sessions", "user_id", "TEXT").await?;
    ensure_column(conn, "sessions", "email", "TEXT").await?;
    ensure_column(conn, "certificates", "provider", "TEXT NOT NULL DEFAULT 'manual'").await?;
    ensure_column(conn, "certificates", "auto_renew", "INTEGER NOT NULL DEFAULT 0").await?;
    ensure_column(conn, "certificates", "credential_id", "TEXT").await?;
    ensure_column(conn, "certificates", "last_renewed_at", "TEXT").await?;
    ensure_column(conn, "certificates", "last_error", "TEXT").await?;
    ensure_column(conn, "certificates", "renewal_failures", "INTEGER NOT NULL DEFAULT 0").await?;
    ensure_column(conn, "certificates", "next_attempt_at", "TEXT").await?;

    conn.execute_batch(crate::analytics::schema::ACCESS_EVENTS_DDL)
        .await
        .context("apply analytics schema")?;

    migrate_legacy_admin(conn).await?;

    conn.execute(&format!("PRAGMA user_version = {SCHEMA_VERSION}"), ())
        .await
        .context("stamp schema version")?;
    Ok(())
}

async fn ensure_column(conn: &Connection, table: &str, column: &str, definition: &str) -> Result<()> {
    let mut rows = conn
        .query(&format!("PRAGMA table_info({table})"), ())
        .await
        .with_context(|| format!("inspect {table} columns"))?;
    while let Some(row) = rows.next().await? {
        let existing: String = row.get(1)?;
        if existing == column {
            return Ok(());
        }
    }
    conn.execute(
        &format!("ALTER TABLE {table} ADD COLUMN {column} {definition}"),
        (),
    )
    .await
    .with_context(|| format!("add {table}.{column}"))?;
    Ok(())
}

async fn migrate_legacy_admin(conn: &Connection) -> Result<()> {
    let mut user_count = conn.query("SELECT COUNT(*) FROM users", ()).await?;
    if let Some(row) = user_count.next().await? {
        if row.get::<i64>(0)? > 0 {
            return Ok(());
        }
    }
    let mut legacy = conn
        .query(
            "SELECT username, password_hash, created_at FROM admins WHERE id = 1",
            (),
        )
        .await?;
    let Some(row) = legacy.next().await? else {
        return Ok(());
    };
    let username: String = row.get(0)?;
    let password_hash: String = row.get(1)?;
    let created_at: String = row.get(2)?;
    let email = if username.contains('@') {
        username.to_ascii_lowercase()
    } else {
        format!("{}@localhost.local", username.to_ascii_lowercase())
    };
    conn.execute(
        "INSERT OR IGNORE INTO users (id, email, display_name, role, password_hash, disabled, created_at, updated_at)
         VALUES (?1, ?2, ?3, 'admin', ?4, 0, ?5, ?5)",
        libsql::params![
            UserId::generate().to_string(),
            email,
            username,
            password_hash,
            created_at
        ],
    )
    .await
    .context("migrate legacy admin into users")?;
    Ok(())
}

/// Read the schema version, for the readiness report.
pub async fn schema_version(conn: &Connection) -> Result<i64> {
    let mut rows = conn.query("PRAGMA user_version", ()).await?;
    let row = rows.next().await?.context("user_version row")?;
    Ok(row.get::<i64>(0)?)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn migrate_should_be_idempotent_and_create_v3_tables() {
        let db = libsql::Builder::new_local(":memory:").build().await.unwrap();
        let conn = db.connect().unwrap();
        migrate(&conn).await.unwrap();
        migrate(&conn).await.unwrap();
        assert_eq!(schema_version(&conn).await.unwrap(), SCHEMA_VERSION);

        let mut rows = conn
            .query(
                "SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name",
                (),
            )
            .await
            .unwrap();
        let mut names = Vec::new();
        while let Some(row) = rows.next().await.unwrap() {
            names.push(row.get::<String>(0).unwrap());
        }
        for expected in [
            "access_events",
            "access_lists",
            "active_revision",
            "admins",
            "audit_events",
            "certificates",
            "config_revisions",
            "dns_credentials",
            "login_attempts",
            "revision_status",
            "sessions",
            "settings",
            "users",
        ] {
            assert!(names.contains(&expected.to_string()), "missing {expected}");
        }
    }

    #[tokio::test]
    async fn migrate_should_add_renewal_backoff_columns() {
        let db = libsql::Builder::new_local(":memory:").build().await.unwrap();
        let conn = db.connect().unwrap();
        migrate(&conn).await.unwrap();

        let mut rows = conn.query("PRAGMA table_info(certificates)", ()).await.unwrap();
        let mut columns = Vec::new();
        while let Some(row) = rows.next().await.unwrap() {
            columns.push(row.get::<String>(1).unwrap());
        }
        for expected in ["renewal_failures", "next_attempt_at"] {
            assert!(columns.contains(&expected.to_string()), "missing {expected}");
        }
    }
}
