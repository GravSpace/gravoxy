#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use gravoxy_core::access_list::{IpAction, IpRule};
use gravoxy_core::ids::{AccessListId, CredentialId, UserId};
use libsql::Connection;
use time::OffsetDateTime;

use super::access_lists::{
    delete_access_list, list_access_list_views, upsert_access_list, AccessAuthInput,
    UpsertAccessListInput,
};
use super::secrets::{create_credential, delete_credential, list_credentials, load_secret_token, CreateCredentialInput, CredentialProvider};
use super::settings::{load_settings, save_settings, AcmeDirectory, AppSettings, ThemePreference};
use super::users::{
    create_user, delete_user, list_users, reset_password, update_user, CreateUserInput,
    UpdateUserInput, UserRole,
};

async fn conn() -> Connection {
    let db = libsql::Builder::new_local(":memory:").build().await.unwrap();
    let c = db.connect().unwrap();
    crate::db::migrate(&c).await.unwrap();
    c
}

#[tokio::test]
async fn users_crud_and_last_admin_protection_work() {
    let c = conn().await;
    let now = OffsetDateTime::now_utc();
    let admin = create_user(
        &c,
        CreateUserInput {
            email: "Admin@Example.com",
            display_name: "Admin",
            role: UserRole::Admin,
            password: "strong-password-123",
        },
        "system",
        "c1",
        now,
    )
    .await
    .unwrap();
    assert_eq!(admin.email, "admin@example.com");

    let uid = UserId::new(admin.id.clone()).unwrap();
    assert!(
        update_user(
            &c,
            &uid,
            UpdateUserInput {
                display_name: None,
                email: None,
                role: Some(UserRole::Operator),
                disabled: None,
            },
            "admin",
            "c2",
            now,
        )
        .await
        .is_err()
    );
    assert!(delete_user(&c, &uid, "admin", "c3", now).await.is_err());

    let op = create_user(
        &c,
        CreateUserInput {
            email: "op@example.com",
            display_name: "Op",
            role: UserRole::Operator,
            password: "strong-password-456",
        },
        "admin",
        "c4",
        now,
    )
    .await
    .unwrap();
    let op_id = UserId::new(op.id).unwrap();
    reset_password(&c, &op_id, "new-strong-password", "admin", "c5", now)
        .await
        .unwrap();
    assert_eq!(list_users(&c).await.unwrap().len(), 2);
    delete_user(&c, &op_id, "admin", "c6", now).await.unwrap();
    assert_eq!(list_users(&c).await.unwrap().len(), 1);
}

#[tokio::test]
async fn access_list_secrets_and_settings_round_trip() {
    let c = conn().await;
    let now = OffsetDateTime::now_utc();

    let view = upsert_access_list(
        &c,
        UpsertAccessListInput {
            existing_id: None,
            name: "internal".to_string(),
            satisfy_any: true,
            pass_auth: false,
            clients: vec![IpRule {
                action: IpAction::Allow,
                cidr: "10.0.0.0/8".to_string(),
            }],
            auth_inputs: vec![AccessAuthInput {
                username: "dev".to_string(),
                password: Some("secret-pass-123".to_string()),
            }],
        },
        "admin",
        "c1",
        now,
    )
    .await
    .unwrap();
    assert_eq!(view.auth_usernames, vec!["dev"]);
    assert_eq!(list_access_list_views(&c).await.unwrap().len(), 1);
    delete_access_list(&c, &AccessListId::new(view.id).unwrap(), "admin", "c2", now)
        .await
        .unwrap();

    let dir = tempfile::tempdir().unwrap();
    let cred = create_credential(
        &c,
        dir.path(),
        CreateCredentialInput {
            provider: CredentialProvider::CloudflareDnsToken,
            label: "cf-dns",
            secret_value: "cf-token-value-long",
            zone_hint: Some("example.com"),
        },
        "admin",
        "c3",
        now,
    )
    .await
    .unwrap();
    let cid = CredentialId::new(cred.id).unwrap();
    let (prov, tok) = load_secret_token(&c, dir.path(), &cid).await.unwrap();
    assert_eq!(prov, CredentialProvider::CloudflareDnsToken);
    assert_eq!(tok, "cf-token-value-long");
    assert_eq!(list_credentials(&c).await.unwrap().len(), 1);
    delete_credential(&c, dir.path(), &cid, "admin", "c4", now)
        .await
        .unwrap();

    let cfg = AppSettings {
        acme_directory: AcmeDirectory::Staging,
        acme_email: "ops@example.com".to_string(),
        default_theme: ThemePreference::Dark,
        ..AppSettings::default()
    };
    save_settings(&c, &cfg, "admin", "c5", now).await.unwrap();
    let loaded = load_settings(&c).await.unwrap();
    assert_eq!(loaded.acme_directory, AcmeDirectory::Staging);
    assert_eq!(loaded.default_theme, ThemePreference::Dark);
}
