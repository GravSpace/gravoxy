//! Access list persistence (CIDR IP rules and Argon2id Basic Auth hashes).

use anyhow::{Context, Result};
use gravoxy_core::access_list::{AccessAuthUser, AccessList, IpRule};
use gravoxy_core::error::{invalid, Code, Error};
use gravoxy_core::ids::AccessListId;
use libsql::Connection;
use serde::Serialize;
use time::OffsetDateTime;

use crate::auth;
use super::audit::{insert_audit_tx, AuditEntry};
use super::ts;

/// Public API view of an access list (never exposes password hashes).
#[derive(Debug, Clone, Serialize)]
pub struct AccessListView {
    pub id: String,
    pub name: String,
    pub satisfy_any: bool,
    pub pass_auth: bool,
    pub clients: Vec<IpRule>,
    pub auth_usernames: Vec<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone)]
pub struct AccessAuthInput {
    pub username: String,
    pub password: Option<String>,
}

pub async fn list_access_lists(conn: &Connection) -> Result<Vec<AccessList>> {
    let mut rows = conn
        .query(
            "SELECT id, name, satisfy_any, pass_auth, ip_rules_json, auth_users_json
             FROM access_lists ORDER BY name ASC",
            (),
        )
        .await
        .context("select access lists")?;

    let mut out = Vec::new();
    while let Some(row) = rows.next().await? {
        let id: String = row.get(0)?;
        let name: String = row.get(1)?;
        let satisfy_any: i64 = row.get(2)?;
        let pass_auth: i64 = row.get(3)?;
        let ip_raw: String = row.get(4)?;
        let auth_raw: String = row.get(5)?;
        out.push(AccessList {
            id: AccessListId::new(id).map_err(|e| anyhow::anyhow!(e.message))?,
            name,
            satisfy_any: satisfy_any != 0,
            pass_auth: pass_auth != 0,
            clients: serde_json::from_str(&ip_raw).context("decode ip rules")?,
            auth_users: serde_json::from_str(&auth_raw).context("decode auth users")?,
        });
    }
    Ok(out)
}

pub async fn list_access_list_views(conn: &Connection) -> Result<Vec<AccessListView>> {
    let mut rows = conn
        .query(
            "SELECT id, name, satisfy_any, pass_auth, ip_rules_json, auth_users_json, updated_at
             FROM access_lists ORDER BY name ASC",
            (),
        )
        .await
        .context("select access list views")?;

    let mut out = Vec::new();
    while let Some(row) = rows.next().await? {
        let ip_raw: String = row.get(4)?;
        let auth_raw: String = row.get(5)?;
        let auth_users: Vec<AccessAuthUser> = serde_json::from_str(&auth_raw)?;
        out.push(AccessListView {
            id: row.get(0)?,
            name: row.get(1)?,
            satisfy_any: row.get::<i64>(2)? != 0,
            pass_auth: row.get::<i64>(3)? != 0,
            clients: serde_json::from_str(&ip_raw)?,
            auth_usernames: auth_users.into_iter().map(|u| u.username).collect(),
            updated_at: row.get(6)?,
        });
    }
    Ok(out)
}

pub struct UpsertAccessListInput {
    pub existing_id: Option<AccessListId>,
    pub name: String,
    pub satisfy_any: bool,
    pub pass_auth: bool,
    pub clients: Vec<IpRule>,
    pub auth_inputs: Vec<AccessAuthInput>,
}

pub async fn upsert_access_list(
    conn: &Connection,
    input: UpsertAccessListInput,
    actor: &str,
    correlation: &str,
    at: OffsetDateTime,
) -> std::result::Result<AccessListView, Error> {
    let existing_list = if let Some(id) = &input.existing_id {
        list_access_lists(conn)
            .await
            .map_err(internal_err)?
            .into_iter()
            .find(|a| &a.id == id)
            .ok_or_else(|| Error::new(Code::NotFound, "access list does not exist"))?
            .auth_users
    } else {
        Vec::new()
    };

    let mut auth_users = Vec::with_capacity(input.auth_inputs.len());
    for entry in input.auth_inputs {
        let username = entry.username.trim().to_string();
        let password_hash = match entry.password.as_deref().map(str::trim) {
            Some(pw) if !pw.is_empty() => auth::hash_password_async(pw.to_string()).await.map_err(internal_err)?,
            _ => existing_list
                .iter()
                .find(|u| u.username == username)
                .map(|u| u.password_hash.clone())
                .ok_or_else(|| invalid(format!("password is required for basic auth user '{username}'")))?,
        };
        auth_users.push(AccessAuthUser {
            username,
            password_hash,
        });
    }

    let id = input.existing_id.clone().unwrap_or_else(AccessListId::generate);
    let acl = AccessList {
        id: id.clone(),
        name: input.name.trim().to_string(),
        satisfy_any: input.satisfy_any,
        pass_auth: input.pass_auth,
        clients: input.clients,
        auth_users,
    };
    acl.validate()?;

    let stamp = ts(at).map_err(internal_err)?;
    let ip_json = serde_json::to_string(&acl.clients).map_err(internal_err)?;
    let auth_json = serde_json::to_string(&acl.auth_users).map_err(internal_err)?;

    let tx = conn.transaction().await.map_err(internal_err)?;
    if input.existing_id.is_some() {
        tx.execute(
            "UPDATE access_lists
             SET name = ?1, satisfy_any = ?2, pass_auth = ?3, ip_rules_json = ?4, auth_users_json = ?5, updated_at = ?6
             WHERE id = ?7",
            libsql::params![
                acl.name.clone(),
                i64::from(acl.satisfy_any),
                i64::from(acl.pass_auth),
                ip_json,
                auth_json,
                stamp.clone(),
                id.to_string()
            ],
        )
        .await
        .map_err(map_unique_err)?;
    } else {
        tx.execute(
            "INSERT INTO access_lists (id, name, satisfy_any, pass_auth, ip_rules_json, auth_users_json, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            libsql::params![
                id.to_string(),
                acl.name.clone(),
                i64::from(acl.satisfy_any),
                i64::from(acl.pass_auth),
                ip_json,
                auth_json,
                stamp.clone()
            ],
        )
        .await
        .map_err(map_unique_err)?;
    }

    insert_audit_tx(
        &tx,
        &AuditEntry {
            correlation_id: correlation,
            actor,
            action: if input.existing_id.is_some() {
                "access_list.update"
            } else {
                "access_list.create"
            },
            outcome: "success",
            detail: &format!(
                "acl={} rules={} users={}",
                id,
                acl.clients.len(),
                acl.auth_users.len()
            ),
            at,
        },
    )
    .await
    .map_err(internal_err)?;
    tx.commit().await.map_err(internal_err)?;

    Ok(AccessListView {
        id: id.to_string(),
        name: acl.name,
        satisfy_any: acl.satisfy_any,
        pass_auth: acl.pass_auth,
        clients: acl.clients,
        auth_usernames: acl.auth_users.into_iter().map(|u| u.username).collect(),
        updated_at: stamp,
    })
}

pub async fn delete_access_list(
    conn: &Connection,
    id: &AccessListId,
    actor: &str,
    correlation: &str,
    at: OffsetDateTime,
) -> std::result::Result<(), Error> {
    let tx = conn.transaction().await.map_err(internal_err)?;
    let changed = tx
        .execute(
            "DELETE FROM access_lists WHERE id = ?1",
            libsql::params![id.to_string()],
        )
        .await
        .map_err(internal_err)?;
    if changed == 0 {
        return Err(Error::new(Code::NotFound, "access list does not exist"));
    }
    insert_audit_tx(
        &tx,
        &AuditEntry {
            correlation_id: correlation,
            actor,
            action: "access_list.delete",
            outcome: "success",
            detail: &format!("acl={id}"),
            at,
        },
    )
    .await
    .map_err(internal_err)?;
    tx.commit().await.map_err(internal_err)?;
    Ok(())
}

fn map_unique_err(err: libsql::Error) -> Error {
    let msg = err.to_string();
    if msg.contains("UNIQUE") {
        return Error::new(Code::Conflict, "an access list with that name already exists");
    }
    internal_err(msg)
}

fn internal_err(err: impl std::fmt::Display) -> Error {
    tracing::error!(error = %err, "access list store failed");
    Error::new(Code::Internal, "the request could not be completed")
}
