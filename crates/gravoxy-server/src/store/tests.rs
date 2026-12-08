#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use super::certificates::insert_certificate;
use super::*;
use gravoxy_core::cert::Certificate;
use gravoxy_core::error::Code;
use gravoxy_core::ids::{CertificateId, RevisionId};
use gravoxy_core::revision::{ApplyState, ProxyHost, RevisionPayload};
use gravoxy_core::{Hostname, Upstream};
use libsql::Connection;
use time::OffsetDateTime;

async fn conn() -> Connection {
    let db = libsql::Builder::new_local(":memory:").build().await.unwrap();
    let c = db.connect().unwrap();
    db::migrate(&c).await.unwrap();
    c
}

fn payload(name: &str) -> RevisionPayload {
    RevisionPayload::new(vec![ProxyHost::proxy(
        Hostname::parse(name).unwrap(),
        Upstream::parse("http://203.0.113.10:8080").unwrap(),
    )])
}

fn cert() -> Certificate {
    Certificate {
        id: CertificateId::new("cert_abcd").unwrap(),
        label: "test".to_string(),
        dns_names: vec!["app.example.com".to_string()],
        not_before: OffsetDateTime::UNIX_EPOCH,
        not_after: OffsetDateTime::UNIX_EPOCH + time::Duration::days(90),
        fingerprint_sha256: "aa".to_string(),
        revoked: false,
    }
}

#[tokio::test]
async fn save_should_create_saved_revision_and_reject_stale_base() {
    let c = conn().await;
    let now = OffsetDateTime::now_utc();
    let rev = save_revision(&c, None, "admin", "corr-1", &payload("app.example.com"), now)
        .await
        .unwrap();
    let (_, state) = load_revision(&c, &rev.id).await.unwrap();
    assert_eq!(state, ApplyState::Saved);

    let base = RevisionId::generate();
    let err = save_revision(&c, Some(&base), "admin", "c", &payload("a.example.com"), now)
        .await
        .unwrap_err();
    assert_eq!(err.code, Code::Conflict);
}

#[tokio::test]
async fn activation_should_move_pointer_demote_previous_and_audit() {
    let c = conn().await;
    let now = OffsetDateTime::now_utc();
    let first = save_revision(&c, None, "admin", "c1", &payload("a.example.com"), now)
        .await
        .unwrap();
    commit_activation(&c, &first.id, "admin", "corr-x", now).await.unwrap();

    assert_eq!(active_revision(&c).await.unwrap().unwrap().id, first.id);
    let second = save_revision(&c, Some(&first.id), "admin", "c3", &payload("b.example.com"), now)
        .await
        .unwrap();
    assert_eq!(second.parent.as_ref(), Some(&first.id));
    commit_activation(&c, &second.id, "admin", "c4", now).await.unwrap();

    let (_, first_state) = load_revision(&c, &first.id).await.unwrap();
    assert!(!first_state.is_active());
    assert_eq!(active_revision(&c).await.unwrap().unwrap().id, second.id);

    let events = list_audit_events(&c, 10, 0).await.unwrap();
    assert!(events.iter().any(|e| e.action == "revision.activate"));
    assert!(events.iter().any(|e| e.correlation_id == "corr-x"));
}

#[tokio::test]
async fn failed_activation_should_record_serving_and_audit_stays_redacted() {
    let c = conn().await;
    let now = OffsetDateTime::now_utc();
    let good = save_revision(&c, None, "admin", "c1", &payload("secret.example.com"), now)
        .await
        .unwrap();
    commit_activation(&c, &good.id, "admin", "c2", now).await.unwrap();

    let candidate = save_revision(&c, Some(&good.id), "admin", "c3", &payload("b.example.com"), now)
        .await
        .unwrap();
    mark_failed(
        &c,
        &candidate.id,
        "snapshot preparation failed",
        Some(&good.id),
        "admin",
        "c4",
        now,
    )
    .await
    .unwrap();

    let (_, state) = load_revision(&c, &candidate.id).await.unwrap();
    assert!(matches!(state, ApplyState::Failed { .. }));
    assert_eq!(state.serving(), Some(&good.id));
    assert_eq!(active_revision(&c).await.unwrap().unwrap().id, good.id);

    for event in list_audit_events(&c, 50, 0).await.unwrap() {
        assert!(!event.detail.contains("203.0.113.10"));
        assert!(!event.detail.contains("secret"));
    }
}

#[tokio::test]
async fn certificate_import_and_revoke_should_work() {
    let c = conn().await;
    let now = OffsetDateTime::now_utc();
    let certificate = cert();
    let id = certificate.id.clone();
    insert_certificate(&c, &certificate, "tls/cert_abcd.pem", "admin", "c1", now)
        .await
        .unwrap();
    let list = list_certificates(&c).await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].dns_names, vec!["app.example.com"]);

    revoke_certificate(&c, &id, "admin", "c2", now).await.unwrap();
    assert!(list_certificates(&c).await.unwrap()[0].revoked);

    let missing = CertificateId::new("cert_9999").unwrap();
    assert!(revoke_certificate(&c, &missing, "admin", "c", now).await.is_err());
}

#[tokio::test]
async fn list_and_ping_should_succeed() {
    let c = conn().await;
    let t0 = OffsetDateTime::now_utc();
    let first = save_revision(&c, None, "admin", "c1", &payload("a.example.com"), t0)
        .await
        .unwrap();
    commit_activation(&c, &first.id, "admin", "c2", t0).await.unwrap();
    let _second = save_revision(
        &c,
        Some(&first.id),
        "admin",
        "c3",
        &payload("b.example.com"),
        t0 + time::Duration::seconds(1),
    )
    .await
    .unwrap();

    let list = list_revisions(&c, 10).await.unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].host_count, 1);
    ping(&c).await.unwrap();
}
