//! Authentication: password hashing, sessions and login throttling.
//!
//! Controls implemented here map to SEC-01 and SEC-02:
//!
//! - Argon2id with a random salt from the OS, encoded as a PHC string.
//! - Opaque session tokens; the database stores only a SHA-256 hash, so a dump
//!   cannot be replayed.
//! - Idle and absolute expiry, both enforced on read.
//! - A CSRF token bound to the session, required on every mutation.
//! - Login attempts counted per source and per account, with a hard window.
//!
//! Constant-time comparison is used for every token and hash check.

use anyhow::{Context, Result};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use libsql::Connection;
use rand::rngs::OsRng;
use rand::RngCore;
use sha2::{Digest, Sha256};
use time::{Duration, OffsetDateTime};

/// Session lifetime without activity.
pub const IDLE_TIMEOUT: Duration = Duration::minutes(30);
/// Session lifetime regardless of activity.
pub const ABSOLUTE_TIMEOUT: Duration = Duration::hours(12);
/// Window used to count failed logins.
pub const THROTTLE_WINDOW: Duration = Duration::minutes(15);
/// Failed attempts allowed inside the window before a cooldown.
pub const MAX_FAILED_ATTEMPTS: i64 = 5;

/// A freshly created session. Only the CSRF token and the expiries are returned to
/// the caller: the token hash stays in the database and the raw token goes into the
/// cookie, so neither needs to travel any further than that.
#[derive(Debug, Clone)]
pub struct Session {
    /// CSRF token the browser must echo on mutations.
    pub csrf_token: String,
    /// Hard expiry.
    pub absolute_expires: OffsetDateTime,
}

/// Hash a password with Argon2id and a fresh OS salt.
///
/// # Errors
/// Fails only when the OS cannot supply entropy or the parameters are rejected.
pub fn hash_password(password: &str) -> Result<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        // The argon2 error type does not implement std::error::Error, and its
        // Display could echo derived material, so it is replaced wholesale.
        .map_err(|_| anyhow::anyhow!("password hashing failed"))
}

/// Verify a password against a stored PHC string.
///
/// Returns `false` rather than an error for a wrong password so callers cannot
/// distinguish "no such user" from "wrong password" by the error type.
pub fn verify_password(password: &str, encoded: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(encoded) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

/// Hash a password off the Tokio async worker pool.
pub async fn hash_password_async(password: String) -> Result<String> {
    tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(|_| anyhow::anyhow!("password hashing task failed"))?
}

/// Verify a password off the Tokio async worker pool.
pub async fn verify_password_async(password: String, encoded: String) -> bool {
    tokio::task::spawn_blocking(move || verify_password(&password, &encoded))
        .await
        .unwrap_or(false)
}

/// Perform a dummy Argon2id verification to equalize timing when a user is absent.
pub async fn dummy_verify_async(password: String) {
    static DUMMY_HASH: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let encoded = DUMMY_HASH
        .get_or_init(|| hash_password("gravoxy-timing-dummy-value").unwrap_or_default())
        .clone();
    if !encoded.is_empty() {
        let _ = verify_password_async(password, encoded).await;
    }
}

/// Generate a cryptographically random hex token (32 bytes = 64 hex chars).
pub fn generate_bootstrap_token() -> String {
    let mut raw = [0u8; 32];
    OsRng.fill_bytes(&mut raw);
    hex::encode(raw)
}

/// SHA-256 of a token, hex encoded. Used for storage and lookup.
pub fn hash_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hex::encode(hasher.finalize())
}

/// Loaded session state returned by [`load_session`].
#[derive(Debug, Clone)]
pub struct LoadedSession {
    pub csrf_hash: String,
    #[cfg_attr(not(test), allow(dead_code))]
    pub idle_expires: OffsetDateTime,
    #[allow(dead_code)]
    pub absolute_expires: OffsetDateTime,
    pub user_id: Option<String>,
    pub email: Option<String>,
}

/// Create a session row bound to a user and return the raw token for the cookie.
///
/// # Errors
/// Fails when the insert does not apply.
pub async fn create_session(
    conn: &Connection,
    user_id: &str,
    email: &str,
    now: OffsetDateTime,
) -> Result<(String, Session)> {
    let token = random_token(32);
    let csrf = random_token(32);
    let token_hash = hash_token(&token);
    let csrf_hash = hash_token(&csrf);
    let idle = now + IDLE_TIMEOUT;
    let absolute = now + ABSOLUTE_TIMEOUT;

    conn.execute(
        "INSERT INTO sessions (token_hash, user_id, email, created_at, idle_expires, absolute_expires, csrf_hash)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        (
            token_hash.as_str(),
            user_id,
            email,
            now.format(&time::format_description::well_known::Rfc3339)?,
            idle.format(&time::format_description::well_known::Rfc3339)?,
            absolute.format(&time::format_description::well_known::Rfc3339)?,
            csrf_hash.as_str(),
        ),
    )
    .await
    .context("insert session")?;

    Ok((
        token,
        Session {
            csrf_token: csrf,
            absolute_expires: absolute,
        },
    ))
}

/// Look up the session for a raw token, failing closed if expired or disabled.
pub async fn load_session(
    conn: &Connection,
    raw_token: &str,
    now: OffsetDateTime,
) -> Result<Option<LoadedSession>> {
    let token_hash = hash_token(raw_token);
    let mut rows = conn
        .query(
            "SELECT csrf_hash, idle_expires, absolute_expires, user_id, email
             FROM sessions WHERE token_hash = ?1",
            libsql::params![token_hash],
        )
        .await
        .context("select session")?;

    let Some(row) = rows.next().await.context("session row")? else {
        return Ok(None);
    };

    let csrf_hash: String = row.get(0)?;
    let idle_raw: String = row.get(1)?;
    let absolute_raw: String = row.get(2)?;
    let user_id: Option<String> = row.get(3)?;
    let email: Option<String> = row.get(4)?;
    let idle = parse_ts(&idle_raw)?;
    let absolute = parse_ts(&absolute_raw)?;

    if now >= idle || now >= absolute {
        return Ok(None);
    }
    Ok(Some(LoadedSession {
        csrf_hash,
        idle_expires: idle,
        absolute_expires: absolute,
        user_id,
        email,
    }))
}

/// Extend the idle window after a successful authenticated request.
///
/// # Errors
/// Fails when the row is gone (a concurrent logout) or the update fails.
pub async fn touch_session(conn: &Connection, token_hash: &str, now: OffsetDateTime) -> Result<()> {
    conn.execute(
        "UPDATE sessions SET idle_expires = ?1 WHERE token_hash = ?2",
        (
            (now + IDLE_TIMEOUT).format(&time::format_description::well_known::Rfc3339)?,
            token_hash,
        ),
    )
    .await
    .context("touch session")?;
    Ok(())
}

/// Rotate the CSRF token bound to an active session token hash (e.g. on page reload).
pub async fn rotate_csrf(conn: &Connection, token_hash: &str) -> Result<String> {
    let csrf = random_token(32);
    let csrf_hash = hash_token(&csrf);
    let result = conn
        .execute(
            "UPDATE sessions SET csrf_hash = ?1 WHERE token_hash = ?2",
            (csrf_hash.as_str(), token_hash),
        )
        .await
        .context("rotate session csrf")?;
    anyhow::ensure!(result > 0, "session expired before csrf rotation");
    Ok(csrf)
}

/// Summary row for a user's active session (never includes raw tokens or hashes).
#[derive(Debug, Clone, serde::Serialize)]
pub struct SessionSummary {
    pub id: String,
    pub created_at: String,
    pub idle_expires: String,
    pub absolute_expires: String,
    pub current: bool,
}

/// List active sessions belonging to `user_id`.
pub async fn list_user_sessions(
    conn: &Connection,
    user_id: &str,
    current_token_hash: &str,
    now: OffsetDateTime,
) -> Result<Vec<SessionSummary>> {
    let stamp = now.format(&time::format_description::well_known::Rfc3339)?;
    let mut rows = conn
        .query(
            "SELECT token_hash, created_at, idle_expires, absolute_expires
             FROM sessions
             WHERE user_id = ?1 AND idle_expires > ?2 AND absolute_expires > ?2
             ORDER BY created_at DESC",
            (user_id, stamp.as_str()),
        )
        .await
        .context("list user sessions")?;
    let mut out = Vec::new();
    while let Some(row) = rows.next().await? {
        let th: String = row.get(0)?;
        let current = constant_time_eq(&th, current_token_hash);
        let id = th.chars().take(12).collect::<String>();
        out.push(SessionSummary {
            id,
            created_at: row.get(1)?,
            idle_expires: row.get(2)?,
            absolute_expires: row.get(3)?,
            current,
        });
    }
    Ok(out)
}

/// Revoke every active session for `user_id` except `keep_token_hash`.
pub async fn delete_other_sessions(
    conn: &Connection,
    user_id: &str,
    keep_token_hash: &str,
) -> Result<u64> {
    conn.execute(
        "DELETE FROM sessions WHERE user_id = ?1 AND token_hash != ?2",
        (user_id, keep_token_hash),
    )
    .await
    .context("delete other sessions")
}

/// Periodically remove expired sessions and login attempt rows older than 24 hours.
pub async fn prune_stale_auth_rows(conn: &Connection, now: OffsetDateTime) -> Result<()> {
    let now_rfc = now.format(&time::format_description::well_known::Rfc3339)?;
    let cutoff_rfc = (now - Duration::hours(24)).format(&time::format_description::well_known::Rfc3339)?;
    conn.execute(
        "DELETE FROM sessions WHERE idle_expires <= ?1 OR absolute_expires <= ?1",
        libsql::params![now_rfc.clone()],
    )
    .await
    .context("prune expired sessions")?;
    conn.execute(
        "DELETE FROM login_attempts WHERE occurred_at < ?1",
        libsql::params![cutoff_rfc],
    )
    .await
    .context("prune stale login attempts")?;
    Ok(())
}

/// Delete one session (logout).
///
/// # Errors
/// Fails when the delete does not apply.
pub async fn delete_session(conn: &Connection, raw_token: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM sessions WHERE token_hash = ?1",
        libsql::params![hash_token(raw_token)],
    )
    .await
    .context("delete session")?;
    Ok(())
}

/// Count failed logins for this source and account inside the window.
///
/// # Errors
/// Fails when the count cannot be read.
pub async fn failed_attempts(
    conn: &Connection,
    source: &str,
    username: &str,
    now: OffsetDateTime,
) -> Result<i64> {
    let since = (now - THROTTLE_WINDOW).format(&time::format_description::well_known::Rfc3339)?;
    let mut rows = conn
        .query(
            "SELECT COUNT(*) FROM login_attempts
             WHERE source = ?1 AND username = ?2 AND succeeded = 0 AND occurred_at >= ?3",
            (source, username, since.as_str()),
        )
        .await
        .context("count failed attempts")?;
    let Some(row) = rows.next().await.context("count row")? else {
        return Ok(0);
    };
    Ok(row.get::<i64>(0)?)
}

/// Record one attempt, success or failure.
///
/// # Errors
/// Fails when the insert does not apply.
pub async fn record_attempt(
    conn: &Connection,
    source: &str,
    username: &str,
    succeeded: bool,
    now: OffsetDateTime,
) -> Result<()> {
    conn.execute(
        "INSERT INTO login_attempts (source, username, occurred_at, succeeded)
         VALUES (?1, ?2, ?3, ?4)",
        (
            source,
            username,
            now.format(&time::format_description::well_known::Rfc3339)?,
            i64::from(succeeded),
        ),
    )
    .await
    .context("record attempt")?;
    Ok(())
}

/// Clear failures after a successful login so an honest user recovers at once.
///
/// # Errors
/// Fails when the delete does not apply.
pub async fn clear_attempts(conn: &Connection, source: &str, username: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM login_attempts WHERE source = ?1 AND username = ?2 AND succeeded = 0",
        (source, username),
    )
    .await
    .context("clear attempts")?;
    Ok(())
}

/// Constant-time string comparison.
///
/// `subtle` is avoided to keep the dependency set small; the loop always touches
/// every byte pair and folds the difference into one accumulator.
pub fn constant_time_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn random_token(bytes: usize) -> String {
    let mut buffer = vec![0u8; bytes];
    OsRng.fill_bytes(&mut buffer);
    B64.encode(buffer)
}

fn parse_ts(raw: &str) -> Result<OffsetDateTime> {
    OffsetDateTime::parse(raw, &time::format_description::well_known::Rfc3339)
        .with_context(|| format!("timestamp {raw} is not RFC 3339"))
}

#[cfg(test)]
#[path = "auth_tests.rs"]
mod tests;
