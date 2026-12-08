#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use super::*;

async fn conn() -> Connection {
    let db = libsql::Builder::new_local(":memory:").build().await.unwrap();
    let conn = db.connect().unwrap();
    crate::db::migrate(&conn).await.unwrap();
    conn
}

#[test]
fn password_round_trip_should_verify() {
    let hash = hash_password("correct horse battery staple").unwrap();
    assert!(hash.starts_with("$argon2id$"));
    assert!(verify_password("correct horse battery staple", &hash));
}

#[test]
fn wrong_password_should_not_verify() {
    let hash = hash_password("secret-one").unwrap();
    assert!(!verify_password("secret-two", &hash));
}

#[test]
fn hash_should_be_salted_per_call() {
    let a = hash_password("same").unwrap();
    let b = hash_password("same").unwrap();
    assert_ne!(a, b, "two hashes of the same password must differ");
}

#[test]
fn malformed_hash_should_not_verify() {
    assert!(!verify_password("x", "not-a-phc-string"));
}

#[test]
fn constant_time_eq_should_compare_correctly() {
    assert!(constant_time_eq("abc", "abc"));
    assert!(!constant_time_eq("abc", "abd"));
    assert!(!constant_time_eq("abc", "ab"));
    assert!(constant_time_eq("", ""));
}

#[tokio::test]
async fn session_should_round_trip() {
    let c = conn().await;
    let now = OffsetDateTime::now_utc();
    let (token, session) = create_session(&c, "usr_1", "op@example.com", now)
        .await
        .unwrap();

    let loaded = load_session(&c, &token, now).await.unwrap().unwrap();
    assert!(constant_time_eq(
        &loaded.csrf_hash,
        &hash_token(&session.csrf_token)
    ));
    assert!(loaded.idle_expires > now);
    assert_eq!(loaded.email.as_deref(), Some("op@example.com"));
}

#[tokio::test]
async fn unknown_token_should_not_load() {
    let c = conn().await;
    assert!(load_session(&c, "nope", OffsetDateTime::now_utc())
        .await
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn idle_expiry_should_reject_session() {
    let c = conn().await;
    let now = OffsetDateTime::now_utc();
    let (token, _) = create_session(&c, "usr_1", "op@example.com", now)
        .await
        .unwrap();
    let later = now + IDLE_TIMEOUT + Duration::seconds(1);
    assert!(load_session(&c, &token, later).await.unwrap().is_none());
}

#[tokio::test]
async fn absolute_expiry_should_reject_even_with_activity() {
    let c = conn().await;
    let now = OffsetDateTime::now_utc();
    let (token, _) = create_session(&c, "usr_1", "op@example.com", now)
        .await
        .unwrap();
    let beyond = now + ABSOLUTE_TIMEOUT + Duration::seconds(1);
    assert!(load_session(&c, &token, beyond).await.unwrap().is_none());
}

#[tokio::test]
async fn touch_should_extend_idle_window() {
    let c = conn().await;
    let now = OffsetDateTime::now_utc();
    let (token, _) = create_session(&c, "usr_1", "op@example.com", now)
        .await
        .unwrap();
    let later = now + Duration::minutes(20);
    assert!(load_session(&c, &token, later).await.unwrap().is_some());
    let hash = hash_token(&token);
    touch_session(&c, &hash, later).await.unwrap();
    let much_later = later + Duration::minutes(20);
    assert!(load_session(&c, &token, much_later).await.unwrap().is_some());
}

#[tokio::test]
async fn logout_should_invalidate_session() {
    let c = conn().await;
    let now = OffsetDateTime::now_utc();
    let (token, _) = create_session(&c, "usr_1", "op@example.com", now)
        .await
        .unwrap();
    delete_session(&c, &token).await.unwrap();
    assert!(load_session(&c, &token, now).await.unwrap().is_none());
}

#[tokio::test]
async fn throttle_should_count_only_failures_inside_window() {
    let c = conn().await;
    let now = OffsetDateTime::now_utc();
    record_attempt(&c, "10.0.0.1", "admin", false, now).await.unwrap();
    record_attempt(&c, "10.0.0.1", "admin", false, now).await.unwrap();
    record_attempt(&c, "10.0.0.1", "admin", true, now).await.unwrap();
    let old = now - THROTTLE_WINDOW - Duration::minutes(1);
    record_attempt(&c, "10.0.0.1", "admin", false, old).await.unwrap();

    assert_eq!(failed_attempts(&c, "10.0.0.1", "admin", now).await.unwrap(), 2);
    assert_eq!(failed_attempts(&c, "10.0.0.2", "admin", now).await.unwrap(), 0);
}

#[tokio::test]
async fn success_should_clear_failures() {
    let c = conn().await;
    let now = OffsetDateTime::now_utc();
    record_attempt(&c, "10.0.0.1", "admin", false, now).await.unwrap();
    clear_attempts(&c, "10.0.0.1", "admin").await.unwrap();
    assert_eq!(failed_attempts(&c, "10.0.0.1", "admin", now).await.unwrap(), 0);
}

#[test]
fn tokens_should_be_unique_and_long() {
    let a = random_token(32);
    let b = random_token(32);
    assert_ne!(a, b);
    assert!(a.len() >= 42);
}

#[tokio::test]
async fn rotate_csrf_should_replace_session_csrf_hash() {
    let c = conn().await;
    let now = OffsetDateTime::now_utc();
    let (tok, sess) = create_session(&c, "usr_1", "a@b.c", now).await.unwrap();
    let th = hash_token(&tok);
    let next = rotate_csrf(&c, &th).await.unwrap();
    assert_ne!(next, sess.csrf_token);
    let loaded = load_session(&c, &tok, now).await.unwrap().unwrap();
    assert_eq!(loaded.csrf_hash, hash_token(&next));
}
