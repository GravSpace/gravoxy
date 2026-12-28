//! Multi-user persistence and RBAC role management.

use anyhow::{Context, Result};
use gravoxy_core::error::{invalid, Code, Error};
use gravoxy_core::ids::UserId;
use libsql::Connection;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::auth;
use super::audit::{insert_audit_tx, AuditEntry};
use super::ts;

/// Access role for panel users.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UserRole {
    Admin,
    Operator,
    Viewer,
}

impl UserRole {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::Operator => "operator",
            Self::Viewer => "viewer",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, Error> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "admin" => Ok(Self::Admin),
            "operator" => Ok(Self::Operator),
            "viewer" => Ok(Self::Viewer),
            _ => Err(invalid("role must be admin, operator, or viewer")),
        }
    }
}

/// Public user metadata returned by the API (never includes `password_hash`).
#[derive(Debug, Clone, Serialize)]
pub struct UserView {
    pub id: String,
    pub email: String,
    pub display_name: String,
    pub role: UserRole,
    pub disabled: bool,
    pub created_at: String,
    pub updated_at: String,
}

/// Full stored user row for authentication checks.
#[derive(Debug, Clone)]
pub struct UserRecord {
    pub id: UserId,
    pub email: String,
    pub display_name: String,
    pub role: UserRole,
    pub password_hash: String,
    pub disabled: bool,
}

pub fn normalize_email(raw: &str) -> Result<String, Error> {
    let email = raw.trim().to_ascii_lowercase();
    let Some((local, domain)) = email.split_once('@') else {
        return Err(invalid("valid email address is required"));
    };
    if local.is_empty()
        || domain.is_empty()
        || !domain.contains('.')
        || email.len() > 160
        || email.chars().any(char::is_whitespace)
    {
        return Err(invalid("valid email address is required"));
    }
    Ok(email)
}

pub fn validate_password(password: &str) -> Result<(), Error> {
    if password.chars().count() < 12 {
        return Err(invalid("password must be at least 12 characters"));
    }
    if password.len() > 1024 {
        return Err(invalid("password must not exceed 1024 bytes"));
    }
    Ok(())
}

pub async fn user_exists(conn: &Connection) -> Result<bool> {
    let mut rows = conn.query("SELECT COUNT(*) FROM users", ()).await?;
    let Some(row) = rows.next().await? else {
        return Ok(false);
    };
    Ok(row.get::<i64>(0)? > 0)
}

pub async fn find_by_email(conn: &Connection, email: &str) -> Result<Option<UserRecord>> {
    let normalized = email.trim().to_ascii_lowercase();
    let mut rows = conn
        .query(
            "SELECT id, email, display_name, role, password_hash, disabled
             FROM users WHERE email = ?1",
            libsql::params![normalized],
        )
        .await
        .context("select user by email")?;
    let Some(row) = rows.next().await? else {
        return Ok(None);
    };
    row_to_record(row).map(Some)
}

pub async fn find_by_id(conn: &Connection, id: &UserId) -> Result<Option<UserRecord>> {
    let mut rows = conn
        .query(
            "SELECT id, email, display_name, role, password_hash, disabled
             FROM users WHERE id = ?1",
            libsql::params![id.to_string()],
        )
        .await
        .context("select user by id")?;
    let Some(row) = rows.next().await? else {
        return Ok(None);
    };
    row_to_record(row).map(Some)
}

fn row_to_record(row: libsql::Row) -> Result<UserRecord> {
    let id_raw: String = row.get(0)?;
    let email: String = row.get(1)?;
    let display_name: String = row.get(2)?;
    let role_raw: String = row.get(3)?;
    let password_hash: String = row.get(4)?;
    let disabled: i64 = row.get(5)?;
    let role = UserRole::parse(&role_raw).map_err(|e| anyhow::anyhow!(e.message))?;
    Ok(UserRecord {
        id: UserId::new(id_raw).map_err(|e| anyhow::anyhow!(e.message))?,
        email,
        display_name,
        role,
        password_hash,
        disabled: disabled != 0,
    })
}

pub async fn list_users(conn: &Connection) -> Result<Vec<UserView>> {
    let mut rows = conn
        .query(
            "SELECT id, email, display_name, role, disabled, created_at, updated_at
             FROM users ORDER BY created_at ASC",
            (),
        )
        .await
        .context("list users")?;
    let mut out = Vec::new();
    while let Some(row) = rows.next().await? {
        let role_raw: String = row.get(3)?;
        let disabled: i64 = row.get(4)?;
        out.push(UserView {
            id: row.get(0)?,
            email: row.get(1)?,
            display_name: row.get(2)?,
            role: UserRole::parse(&role_raw).unwrap_or(UserRole::Viewer),
            disabled: disabled != 0,
            created_at: row.get(5)?,
            updated_at: row.get(6)?,
        });
    }
    Ok(out)
}

pub async fn count_active_admins(conn: &Connection) -> Result<i64> {
    let mut rows = conn
        .query(
            "SELECT COUNT(*) FROM users WHERE role = 'admin' AND disabled = 0",
            (),
        )
        .await?;
    let Some(row) = rows.next().await? else {
        return Ok(0);
    };
    Ok(row.get(0)?)
}

/// Input for creating a user.
pub struct CreateUserInput<'a> {
    pub email: &'a str,
    pub display_name: &'a str,
    pub role: UserRole,
    pub password: &'a str,
}

/// Input for updating a user.
pub struct UpdateUserInput<'a> {
    pub display_name: Option<&'a str>,
    pub email: Option<&'a str>,
    pub role: Option<UserRole>,
    pub disabled: Option<bool>,
}

pub async fn create_user(
    conn: &Connection,
    input: CreateUserInput<'_>,
    actor: &str,
    correlation: &str,
    at: OffsetDateTime,
) -> std::result::Result<UserView, Error> {
    let email = normalize_email(input.email)?;
    let name = input.display_name.trim();
    if name.is_empty() || name.len() > 80 {
        return Err(invalid("display name must be 1 to 80 characters"));
    }
    validate_password(input.password)?;

    if find_by_email(conn, &email).await.map_err(internal_err)?.is_some() {
        return Err(Error::new(Code::Conflict, "a user with this email already exists"));
    }

    let hash = auth::hash_password_async(input.password.to_string()).await.map_err(internal_err)?;
    let id = UserId::generate();
    let stamp = ts(at).map_err(internal_err)?;

    let tx = conn.transaction().await.map_err(internal_err)?;
    tx.execute(
        "INSERT INTO users (id, email, display_name, role, password_hash, disabled, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?6)",
        libsql::params![id.to_string(), email.clone(), name.to_string(), input.role.as_str(), hash, stamp.clone()],
    )
    .await
    .map_err(internal_err)?;

    insert_audit_tx(
        &tx,
        &AuditEntry {
            correlation_id: correlation,
            actor,
            action: "user.create",
            outcome: "success",
            detail: &format!("user={} role={}", id, input.role.as_str()),
            at,
        },
    )
    .await
    .map_err(internal_err)?;
    tx.commit().await.map_err(internal_err)?;

    Ok(UserView {
        id: id.to_string(),
        email,
        display_name: name.to_string(),
        role: input.role,
        disabled: false,
        created_at: stamp.clone(),
        updated_at: stamp,
    })
}

pub async fn update_user(
    conn: &Connection,
    id: &UserId,
    input: UpdateUserInput<'_>,
    actor: &str,
    correlation: &str,
    at: OffsetDateTime,
) -> std::result::Result<(), Error> {
    let current = find_by_id(conn, id)
        .await
        .map_err(internal_err)?
        .ok_or_else(|| Error::new(Code::NotFound, "user does not exist"))?;

    let next_email = match input.email {
        Some(raw) => normalize_email(raw)?,
        None => current.email.clone(),
    };
    let next_name = match input.display_name {
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.len() > 80 {
                return Err(invalid("display name must be 1 to 80 characters"));
            }
            trimmed.to_string()
        }
        None => current.display_name.clone(),
    };
    let next_role = input.role.unwrap_or(current.role);
    let next_disabled = input.disabled.unwrap_or(current.disabled);

    if current.role == UserRole::Admin
        && !current.disabled
        && (next_role != UserRole::Admin || next_disabled)
        && count_active_admins(conn).await.map_err(internal_err)? <= 1
    {
        return Err(Error::new(
            Code::Conflict,
            "cannot disable or demote the last active administrator",
        ));
    }

    if next_email != current.email
        && find_by_email(conn, &next_email)
            .await
            .map_err(internal_err)?
            .is_some()
    {
        return Err(Error::new(Code::Conflict, "a user with this email already exists"));
    }

    let stamp = ts(at).map_err(internal_err)?;
    let tx = conn.transaction().await.map_err(internal_err)?;
    tx.execute(
        "UPDATE users SET email = ?1, display_name = ?2, role = ?3, disabled = ?4, updated_at = ?5
         WHERE id = ?6",
        libsql::params![
            next_email,
            next_name,
            next_role.as_str(),
            i64::from(next_disabled),
            stamp,
            id.to_string()
        ],
    )
    .await
    .map_err(internal_err)?;

    if next_disabled {
        tx.execute(
            "DELETE FROM sessions WHERE user_id = ?1",
            libsql::params![id.to_string()],
        )
        .await
        .map_err(internal_err)?;
    }

    insert_audit_tx(
        &tx,
        &AuditEntry {
            correlation_id: correlation,
            actor,
            action: "user.update",
            outcome: "success",
            detail: &format!("user={} role={} disabled={}", id, next_role.as_str(), next_disabled),
            at,
        },
    )
    .await
    .map_err(internal_err)?;
    tx.commit().await.map_err(internal_err)?;
    Ok(())
}

pub async fn reset_password(
    conn: &Connection,
    id: &UserId,
    new_password: &str,
    actor: &str,
    correlation: &str,
    at: OffsetDateTime,
) -> std::result::Result<(), Error> {
    if find_by_id(conn, id).await.map_err(internal_err)?.is_none() {
        return Err(Error::new(Code::NotFound, "user does not exist"));
    }
    validate_password(new_password)?;
    let hash = auth::hash_password_async(new_password.to_string()).await.map_err(internal_err)?;
    let stamp = ts(at).map_err(internal_err)?;

    let tx = conn.transaction().await.map_err(internal_err)?;
    tx.execute(
        "UPDATE users SET password_hash = ?1, updated_at = ?2 WHERE id = ?3",
        libsql::params![hash, stamp, id.to_string()],
    )
    .await
    .map_err(internal_err)?;
    tx.execute(
        "DELETE FROM sessions WHERE user_id = ?1",
        libsql::params![id.to_string()],
    )
    .await
    .map_err(internal_err)?;
    insert_audit_tx(
        &tx,
        &AuditEntry {
            correlation_id: correlation,
            actor,
            action: "user.password_reset",
            outcome: "success",
            detail: &format!("user={id}"),
            at,
        },
    )
    .await
    .map_err(internal_err)?;
    tx.commit().await.map_err(internal_err)?;
    Ok(())
}

pub async fn delete_user(
    conn: &Connection,
    id: &UserId,
    actor: &str,
    correlation: &str,
    at: OffsetDateTime,
) -> std::result::Result<(), Error> {
    let current = find_by_id(conn, id)
        .await
        .map_err(internal_err)?
        .ok_or_else(|| Error::new(Code::NotFound, "user does not exist"))?;
    if current.role == UserRole::Admin
        && !current.disabled
        && count_active_admins(conn).await.map_err(internal_err)? <= 1
    {
        return Err(Error::new(
            Code::Conflict,
            "cannot delete the last active administrator",
        ));
    }

    let tx = conn.transaction().await.map_err(internal_err)?;
    tx.execute(
        "DELETE FROM sessions WHERE user_id = ?1",
        libsql::params![id.to_string()],
    )
    .await
    .map_err(internal_err)?;
    tx.execute(
        "DELETE FROM users WHERE id = ?1",
        libsql::params![id.to_string()],
    )
    .await
    .map_err(internal_err)?;
    insert_audit_tx(
        &tx,
        &AuditEntry {
            correlation_id: correlation,
            actor,
            action: "user.delete",
            outcome: "success",
            detail: &format!("user={id}"),
            at,
        },
    )
    .await
    .map_err(internal_err)?;
    tx.commit().await.map_err(internal_err)?;
    Ok(())
}

fn internal_err(err: impl std::fmt::Display) -> Error {
    tracing::error!(error = %err, "user store failed");
    Error::new(Code::Internal, "the request could not be completed")
}
