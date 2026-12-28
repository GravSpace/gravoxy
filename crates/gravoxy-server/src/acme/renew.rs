//! Background ACME certificate renewal scheduler and expiry webhook notifications.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use gravoxy_core::ids::{CertificateId, CredentialId};
use libsql::Connection;
use time::OffsetDateTime;

use crate::store;
use crate::store::certificates::{
    list_certificate_records, record_renewal_error, update_renewed_certificate,
};
use crate::store::settings::load_settings;
use crate::tls_listener::CertificateCache;

use super::{execute_acme_flow, ChallengeRegistry};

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
    let now = OffsetDateTime::now_utc();
    let threshold = now + time::Duration::days(i64::from(settings.renew_days_before_expiry));
    let warn_threshold = now + time::Duration::days(14);

    for rec in list_certificate_records(db).await? {
        if rec.revoked {
            continue;
        }
        let Ok(expires) = OffsetDateTime::parse(
            &rec.not_after,
            &time::format_description::well_known::Rfc3339,
        ) else {
            continue;
        };

        if expires <= warn_threshold && !settings.webhook_url.trim().is_empty() {
            let days = (expires - now).whole_days().max(0);
            send_webhook(
                &settings.webhook_url,
                "certificate.expiring",
                &format!("Certificate {} ({}) expires in {} day(s)", rec.label, rec.id, days),
            )
            .await;
        }

        if !rec.auto_renew || expires > threshold {
            continue;
        }
        if let Some(raw) = rec.next_attempt_at.as_deref() {
            if let Ok(next) =
                OffsetDateTime::parse(raw, &time::format_description::well_known::Rfc3339)
            {
                if next > now {
                    continue;
                }
            }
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
                let err_msg = err.to_string();
                let _ = record_renewal_error(db, &rec.id, &err_msg, OffsetDateTime::now_utc()).await;
                if !settings.webhook_url.trim().is_empty() {
                    send_webhook(
                        &settings.webhook_url,
                        "certificate.renew_failed",
                        &format!("Renewal failed for {} ({}): {err_msg}", rec.label, rec.id),
                    )
                    .await;
                }
            }
        }
    }
    Ok(())
}

/// Best-effort HTTPS webhook notification with strict SSRF validation against public IPs.
pub(crate) async fn send_webhook(raw_url: &str, event: &str, message: &str) {
    let url = match reqwest::Url::parse(raw_url.trim()) {
        Ok(u) if u.scheme() == "https" => u,
        _ => return,
    };
    let Some(host) = url.host_str() else { return };
    let port = url.port_or_known_default().unwrap_or(443);
    // Reject loopback, private, link-local, and metadata destinations to prevent SSRF.
    let addrs = match tokio::net::lookup_host((host, port)).await {
        Ok(iter) => iter.collect::<Vec<_>>(),
        Err(_) => return,
    };
    if addrs.is_empty()
        || addrs
            .iter()
            .any(|a| crate::analytics::privacy::classify_ip_scope(a.ip()) != "public")
    {
        tracing::warn!(host, "webhook target rejected: non-public IP");
        return;
    }
    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()
    else {
        return;
    };
    let payload = serde_json::json!({
        "event": event,
        "message": message,
        "source": "gravoxy",
    });
    if let Err(err) = client.post(url).json(&payload).send().await {
        tracing::warn!(error = %err, event, "webhook delivery failed");
    }
}
