//! One-time administrator bootstrap (FR-01, SEC-01).

use anyhow::{Context, Result};
use gravoxy_core::ids::UserId;
use libsql::Connection;
use time::OffsetDateTime;

use crate::auth;
use crate::store::users::{normalize_email, user_exists, validate_password};

/// Whether at least one user exists (legacy `admins` or v2 `users`).
pub async fn admin_exists(conn: &Connection) -> Result<bool> {
    if user_exists(conn).await? {
        return Ok(true);
    }
    let mut rows = conn
        .query("SELECT COUNT(*) FROM admins", ())
        .await
        .context("count admins")?;
    let Some(row) = rows.next().await.context("count row")? else {
        return Ok(false);
    };
    Ok(row.get::<i64>(0)? > 0)
}

/// Create the first administrator using email, display name, and password.
///
/// Returns `Ok(false)` when any user/admin already exists (409 Conflict).
pub async fn create_admin(
    conn: &Connection,
    email: &str,
    display_name: &str,
    password: &str,
) -> Result<bool> {
    let email = normalize_email(email).map_err(|e| anyhow::anyhow!(e.message))?;
    let name = if display_name.trim().is_empty() {
        email.split('@').next().unwrap_or("admin").to_string()
    } else {
        let trimmed = display_name.trim();
        if trimmed.len() > 80 {
            anyhow::bail!("display name must be 1 to 80 characters");
        }
        trimmed.to_string()
    };
    validate_password(password).map_err(|e| anyhow::anyhow!(e.message))?;

    if admin_exists(conn).await? {
        return Ok(false);
    }

    let hash = auth::hash_password_async(password.to_string()).await?;
    let now = OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)?
        .to_string();
    let user_id = UserId::generate().to_string();

    let tx = conn.transaction().await.context("begin bootstrap tx")?;
    // Pin legacy id = 1 alongside v2 `users` so concurrent bootstrap races still fail closed.
    match tx
        .execute(
            "INSERT INTO admins (id, username, password_hash, created_at) VALUES (1, ?1, ?2, ?3)",
            libsql::params![email.clone(), hash.clone(), now.clone()],
        )
        .await
    {
        Ok(_) => {}
        Err(err) => {
            if admin_exists(conn).await.unwrap_or(false) {
                return Ok(false);
            }
            return Err(err).context("insert admin");
        }
    }

    tx.execute(
        "INSERT INTO users (id, email, display_name, role, password_hash, disabled, created_at, updated_at)
         VALUES (?1, ?2, ?3, 'admin', ?4, 0, ?5, ?5)",
        libsql::params![user_id, email, name, hash, now],
    )
    .await
    .context("insert initial admin user")?;

    tx.commit().await.context("commit bootstrap")?;
    Ok(true)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::store::users::find_by_email;

    async fn conn() -> Connection {
        let db = libsql::Builder::new_local(":memory:").build().await.unwrap();
        let c = db.connect().unwrap();
        crate::db::migrate(&c).await.unwrap();
        c
    }

    #[tokio::test]
    async fn bootstrap_should_create_first_admin_and_reject_second() {
        let c = conn().await;
        assert!(!admin_exists(&c).await.unwrap());
        assert!(
            create_admin(&c, "Admin@Example.com", "Operator", "a-long-enough-pass")
                .await
                .unwrap()
        );
        assert!(admin_exists(&c).await.unwrap());
        assert!(
            !create_admin(&c, "attacker@example.com", "Evil", "another-long-pass")
                .await
                .unwrap()
        );

        let user = find_by_email(&c, "admin@example.com").await.unwrap().unwrap();
        assert!(auth::verify_password("a-long-enough-pass", &user.password_hash));
        assert!(!auth::verify_password("wrong", &user.password_hash));
    }

    #[tokio::test]
    async fn bootstrap_should_reject_bad_email_or_short_password() {
        let c = conn().await;
        assert!(create_admin(&c, "not-an-email", "Op", "a-long-enough-pass").await.is_err());
        assert!(create_admin(&c, "op@example.com", "Op", "short").await.is_err());
        assert!(!admin_exists(&c).await.unwrap());
    }
}
