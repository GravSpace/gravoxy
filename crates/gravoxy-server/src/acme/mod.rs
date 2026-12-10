//! Certificate automation: Let's Encrypt HTTP-01 / DNS-01 (Cloudflare),
//! Cloudflare Origin CA, and background renewal scheduler.

pub mod client;
pub mod cloudflare;
pub mod csr;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use anyhow::{Context, Result};
use gravoxy_core::ids::{CertificateId, CredentialId};
use gravoxy_core::Certificate;
use libsql::Connection;
use reqwest::Client;
use time::OffsetDateTime;

use crate::store;
use crate::store::certificates::{
    insert_certificate_with_meta, list_certificate_records, record_renewal_error,
    update_renewed_certificate,
};
use crate::store::secrets::{load_secret_token, CredentialProvider};
use crate::store::settings::{load_settings, AcmeDirectory};
use crate::tls::{leaf_der_from_chain, parse_pem_pair, store_material};
use crate::tls_listener::CertificateCache;

use client::AcmeClient;
use cloudflare::{
    create_acme_txt, delete_acme_txt, request_origin_ca, wait_for_txt_propagation, DnsRecordHandle,
};
use csr::generate_p256_csr;

/// In-memory HTTP-01 challenge map served by the public proxy on `/.well-known/acme-challenge/{token}`.
#[derive(Clone, Default)]
pub struct ChallengeRegistry {
    tokens: Arc<RwLock<HashMap<String, String>>>,
}

impl ChallengeRegistry {
    pub fn insert(&self, token: String, key_auth: String) {
        if let Ok(mut guard) = self.tokens.write() {
            guard.insert(token, key_auth);
        }
    }

    pub fn remove(&self, token: &str) {
        if let Ok(mut guard) = self.tokens.write() {
            guard.remove(token);
        }
    }

    pub fn get(&self, token: &str) -> Option<String> {
        self.tokens
            .read()
            .ok()
            .and_then(|guard| guard.get(token).cloned())
    }
}

/// Issue a new Let's Encrypt certificate via HTTP-01 or Cloudflare DNS-01.
#[allow(clippy::too_many_arguments)]
pub async fn issue_letsencrypt(
    db: &Connection,
    tls_dir: &Path,
    secrets_dir: &Path,
    challenges: &ChallengeRegistry,
    label: &str,
    domains: &[String],
    mode: &str,
    credential_id: Option<&CredentialId>,
    auto_renew: bool,
    actor: &str,
    correlation: &str,
) -> Result<Certificate> {
    let id = CertificateId::generate();
    let cert = execute_acme_flow(
        db,
        tls_dir,
        secrets_dir,
        challenges,
        &id,
        label,
        domains,
        mode,
        credential_id,
    )
    .await?;

    let provider_name = if mode == "http01" {
        "letsencrypt_http"
    } else {
        "letsencrypt_dns_cloudflare"
    };
    insert_certificate_with_meta(
        db,
        &cert,
        &format!("tls/{id}.key.pem"),
        provider_name,
        auto_renew,
        credential_id.map(CredentialId::as_str),
        actor,
        correlation,
        OffsetDateTime::now_utc(),
    )
    .await?;
    Ok(cert)
}

#[allow(clippy::too_many_arguments)]
async fn execute_acme_flow(
    db: &Connection,
    tls_dir: &Path,
    secrets_dir: &Path,
    challenges: &ChallengeRegistry,
    cert_id: &CertificateId,
    label: &str,
    domains: &[String],
    mode: &str,
    credential_id: Option<&CredentialId>,
) -> Result<Certificate> {
    // A wildcard only validates over DNS-01; failing before the order is created
    // keeps the ACME account clear of a guaranteed failure.
    if mode == "http01" && domains.iter().any(|d| d.trim().starts_with("*.")) {
        anyhow::bail!(
            "wildcard domains require the dns01_cloudflare mode; http-01 cannot validate a '*.' identifier"
        );
    }
    let settings = load_settings(db).await?;
    let http = Client::builder().timeout(Duration::from_secs(30)).build()?;
    let suffix = match settings.acme_directory {
        AcmeDirectory::Production => "prod",
        AcmeDirectory::Staging => "staging",
    };
    let account_path = secrets_dir.join(format!("acme_account_{suffix}.pkcs8"));

    let mut acme = AcmeClient::connect(
        http.clone(),
        settings.acme_directory.directory_url(),
        &account_path,
        &settings.acme_email,
    )
    .await?;

    let (order_url, order) = acme.new_order(domains).await?;
    let mut created_http: Vec<String> = Vec::new();
    let mut created_txt: Vec<(String, DnsRecordHandle)> = Vec::new();

    // Cleanup runs after this block on every path, so an authorization that
    // fails halfway cannot leak an in-memory token or a Cloudflare TXT record.
    let validation: Result<client::OrderResponse> = async {
        let mut pending = Vec::new();
        for authz_url in &order.authorizations {
            let authz = acme.fetch_authz(authz_url).await?;
            if authz.status == "valid" {
                continue;
            }
            match mode {
                "http01" => {
                    let ch = authz
                        .challenges
                        .into_iter()
                        .find(|c| c.kind == "http-01")
                        .context("ACME server offered no http-01 challenge")?;
                    challenges.insert(ch.token.clone(), acme.key_authorization(&ch.token));
                    created_http.push(ch.token);
                    if ch.status != "valid" {
                        pending.push(ch.url);
                    }
                }
                "dns01_cloudflare" => {
                    let cred_id = credential_id
                        .context("Cloudflare DNS credential is required for dns01_cloudflare")?;
                    let (provider, token) = load_secret_token(db, secrets_dir, cred_id).await?;
                    anyhow::ensure!(
                        provider == CredentialProvider::CloudflareDnsToken,
                        "selected credential is not a Cloudflare DNS token"
                    );
                    let ch = authz
                        .challenges
                        .into_iter()
                        .find(|c| c.kind == "dns-01")
                        .context("ACME server offered no dns-01 challenge")?;
                    let txt = acme.dns01_txt_value(&ch.token);
                    let handle =
                        create_acme_txt(&http, &token, &authz.identifier.value, &txt).await?;
                    created_txt.push((token, handle));
                    if ch.status != "valid" {
                        pending.push(ch.url);
                    }
                }
                other => anyhow::bail!("unsupported Let's Encrypt mode '{other}'"),
            }
        }

        for (_, handle) in &created_txt {
            wait_for_txt_propagation(&http, &handle.fqdn, &handle.content).await;
        }
        for url in &pending {
            acme.trigger_challenge(url).await?;
        }

        acme.poll_order(&order_url).await
    }
    .await;

    for tok in &created_http {
        challenges.remove(tok);
    }
    for (token, handle) in &created_txt {
        if let Err(err) = delete_acme_txt(&http, token, handle).await {
            tracing::warn!(error = %err, "failed to delete ACME DNS-01 TXT record");
        }
    }

    let ready_order = validation?;

    let csr = generate_p256_csr(domains)?;
    let chain_pem = acme
        .finalize_and_fetch_cert(&order_url, &ready_order.finalize, &csr.csr_der)
        .await?;
    let now = OffsetDateTime::now_utc();
    let parsed =
        parse_pem_pair(&chain_pem, &csr.key_pem, now).map_err(|e| anyhow::anyhow!(e.message))?;
    let _ = store_material(tls_dir, cert_id, &chain_pem, &csr.key_pem).await?;

    Ok(Certificate {
        id: cert_id.clone(),
        label: label.trim().to_string(),
        dns_names: parsed.dns_names,
        not_before: parsed.not_before,
        not_after: parsed.not_after,
        revoked: false,
        fingerprint_sha256: parsed.fingerprint_sha256,
    })
}

/// Request and store a Cloudflare Origin CA certificate using an Origin CA key.
#[allow(clippy::too_many_arguments)]
pub async fn issue_cloudflare_origin(
    db: &Connection,
    tls_dir: &Path,
    secrets_dir: &Path,
    label: &str,
    domains: &[String],
    credential_id: &CredentialId,
    validity_days: u32,
    actor: &str,
    correlation: &str,
) -> Result<Certificate> {
    let (provider, key) = load_secret_token(db, secrets_dir, credential_id).await?;
    anyhow::ensure!(
        provider == CredentialProvider::CloudflareOriginKey,
        "selected credential is not a Cloudflare Origin CA key"
    );
    let csr = generate_p256_csr(domains)?;
    let http = Client::builder().timeout(Duration::from_secs(30)).build()?;
    let cert_pem = request_origin_ca(&http, &key, &csr.csr_pem, domains, validity_days).await?;

    let now = OffsetDateTime::now_utc();
    let parsed =
        parse_pem_pair(&cert_pem, &csr.key_pem, now).map_err(|e| anyhow::anyhow!(e.message))?;
    let id = CertificateId::generate();
    let material_ref = store_material(tls_dir, &id, &cert_pem, &csr.key_pem).await?;

    let cert = Certificate {
        id,
        label: label.trim().to_string(),
        dns_names: parsed.dns_names,
        not_before: parsed.not_before,
        not_after: parsed.not_after,
        revoked: false,
        fingerprint_sha256: parsed.fingerprint_sha256,
    };
    insert_certificate_with_meta(
        db,
        &cert,
        &material_ref,
        "cloudflare_origin",
        false,
        Some(credential_id.as_str()),
        actor,
        correlation,
        now,
    )
    .await?;
    Ok(cert)
}

/// Spawn background renewal loop checking certificates every 6 hours.
pub fn spawn_renewal_scheduler(
    db: Connection,
    tls_dir: std::path::PathBuf,
    secrets_dir: std::path::PathBuf,
    challenges: ChallengeRegistry,
    tls_cache: Arc<CertificateCache>,
) {
    tokio::spawn(async move {
        loop {
            if let Err(err) =
                run_renewal_pass(&db, &tls_dir, &secrets_dir, &challenges, &tls_cache).await
            {
                tracing::warn!(error = %err, "certificate renewal pass failed");
            }
            tokio::time::sleep(renewal_interval()).await;
        }
    });
}

/// Six hours plus up to ten minutes of jitter, so instances restarted together
/// do not all renew at the same instant.
fn renewal_interval() -> Duration {
    Duration::from_secs(6 * 3600 + jitter_secs(600))
}

fn jitter_secs(max: u64) -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| u64::from(elapsed.subsec_nanos()) % max.max(1))
        .unwrap_or(0)
}

async fn run_renewal_pass(
    db: &Connection,
    tls_dir: &Path,
    secrets_dir: &Path,
    challenges: &ChallengeRegistry,
    tls_cache: &CertificateCache,
) -> Result<()> {
    let settings = load_settings(db).await?;
    if !settings.auto_renew_enabled {
        return Ok(());
    }
    let threshold =
        OffsetDateTime::now_utc() + time::Duration::days(i64::from(settings.renew_days_before_expiry));
    for rec in list_certificate_records(db).await? {
        if rec.revoked || !rec.auto_renew {
            continue;
        }
        if let Some(raw) = rec.next_attempt_at.as_deref() {
            if let Ok(next) =
                OffsetDateTime::parse(raw, &time::format_description::well_known::Rfc3339)
            {
                if next > OffsetDateTime::now_utc() {
                    continue;
                }
            }
        }
        let Ok(expires) = OffsetDateTime::parse(
            &rec.not_after,
            &time::format_description::well_known::Rfc3339,
        ) else {
            continue;
        };
        if expires > threshold {
            continue;
        }
        let mode = match rec.provider.as_str() {
            "letsencrypt_http" => "http01",
            "letsencrypt_dns_cloudflare" => "dns01_cloudflare",
            _ => continue,
        };
        let cred = rec.credential_id.as_deref().and_then(|s| CredentialId::new(s).ok());
        let Ok(cert_id) = CertificateId::new(rec.id.clone()) else { continue };

        match execute_acme_flow(
            db,
            tls_dir,
            secrets_dir,
            challenges,
            &cert_id,
            &rec.label,
            &rec.dns_names,
            mode,
            cred.as_ref(),
        )
        .await
        {
            Ok(updated) => {
                tls_cache.forget(&cert_id);
                let _ = update_renewed_certificate(db, &updated, OffsetDateTime::now_utc()).await;
                let _ = store::record_audit(
                    db,
                    &store::AuditEntry {
                        correlation_id: "acme-renew",
                        actor: "system",
                        action: "certificate.renew",
                        outcome: "success",
                        detail: &format!("certificate={cert_id}"),
                        at: OffsetDateTime::now_utc(),
                    },
                )
                .await;
            }
            Err(err) => {
                let _ = record_renewal_error(
                    db,
                    &rec.id,
                    &err.to_string(),
                    OffsetDateTime::now_utc(),
                )
                .await;
            }
        }
    }
    Ok(())
}

/// Delete stored material for certificates already marked revoked.
///
/// Covers a crash between committing the revocation and removing the files: a
/// revoked id must never be servable after a restart. Runs before the listeners
/// start, so no handshake can observe the leftover material.
pub async fn purge_revoked_material(db: &Connection, tls_dir: &Path) -> Result<()> {
    for rec in list_certificate_records(db).await? {
        if !rec.revoked {
            continue;
        }
        let Ok(id) = CertificateId::new(rec.id.as_str()) else {
            continue;
        };
        if let Err(err) = crate::tls::remove_material(tls_dir, &id).await {
            tracing::warn!(certificate = %id, error = %err, "failed to purge revoked material");
        }
    }
    Ok(())
}

/// Ask the CA that issued a certificate to revoke it (best effort).
///
/// Local revocation — the metadata flag plus deleted material — is what stops
/// Gravoxy from serving the certificate. This call tells the CA too, so a copy
/// already in the wild stops validating. A missing chain file means the caller
/// already removed the material, which is not an error.
pub async fn revoke_at_ca(
    db: &Connection,
    tls_dir: &Path,
    secrets_dir: &Path,
    cert_id: &CertificateId,
) -> Result<()> {
    let chain_path = tls_dir.join(format!("{cert_id}.chain.pem"));
    let chain_pem = match tokio::fs::read_to_string(&chain_path).await {
        Ok(pem) => pem,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => {
            return Err(err).with_context(|| format!("read {}", chain_path.display()));
        }
    };
    let leaf_der = leaf_der_from_chain(&chain_pem)?;

    let settings = load_settings(db).await?;
    let suffix = match settings.acme_directory {
        AcmeDirectory::Production => "prod",
        AcmeDirectory::Staging => "staging",
    };
    let account_path = secrets_dir.join(format!("acme_account_{suffix}.pkcs8"));
    let has_account = tokio::fs::try_exists(&account_path)
        .await
        .context("check ACME account key")?;
    anyhow::ensure!(
        has_account,
        "ACME account key for the {suffix} directory is missing; cannot revoke at the CA"
    );

    let http = Client::builder().timeout(Duration::from_secs(30)).build()?;
    let mut acme = AcmeClient::connect(
        http,
        settings.acme_directory.directory_url(),
        &account_path,
        &settings.acme_email,
    )
    .await?;
    acme.revoke_certificate(&leaf_der, None).await
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::store::certificates::insert_certificate_with_meta;
    use crate::tls::store_material;

    const CHAIN: &str = include_str!("../../tests/fixtures/valid.chain.pem");
    const KEY: &str = include_str!("../../tests/fixtures/valid.key.pem");

    fn certificate(id: &str, at: OffsetDateTime) -> Certificate {
        Certificate {
            id: CertificateId::new(id).unwrap(),
            label: id.to_string(),
            dns_names: vec!["app.example.com".to_string()],
            not_before: at,
            not_after: at + time::Duration::days(90),
            revoked: false,
            fingerprint_sha256: "00".to_string(),
        }
    }

    #[tokio::test]
    async fn purge_should_remove_material_only_for_revoked_certificates() {
        let dir = tempfile::tempdir().unwrap();
        let db = libsql::Builder::new_local(":memory:")
            .build()
            .await
            .unwrap();
        let conn = db.connect().unwrap();
        crate::db::migrate(&conn).await.unwrap();

        let now = OffsetDateTime::now_utc();
        for id in ["cert_aaaa", "cert_bbbb"] {
            let cert = certificate(id, now);
            store_material(dir.path(), &cert.id, CHAIN, KEY)
                .await
                .unwrap();
            insert_certificate_with_meta(
                &conn,
                &cert,
                &format!("tls/{id}.key.pem"),
                "manual",
                false,
                None,
                "test",
                "corr",
                now,
            )
            .await
            .unwrap();
        }

        let dead = CertificateId::new("cert_bbbb").unwrap();
        store::revoke_certificate(&conn, &dead, "test", "corr", now)
            .await
            .unwrap();

        purge_revoked_material(&conn, dir.path()).await.unwrap();

        assert!(dir.path().join("cert_aaaa.chain.pem").exists());
        assert!(dir.path().join("cert_aaaa.key.pem").exists());
        assert!(!dir.path().join("cert_bbbb.chain.pem").exists());
        assert!(!dir.path().join("cert_bbbb.key.pem").exists());
    }
}
