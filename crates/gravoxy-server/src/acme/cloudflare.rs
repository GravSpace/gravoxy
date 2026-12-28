//! Cloudflare API v4 client for DNS-01 ACME challenges and Origin CA certificates.

use anyhow::{Context, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};

const CF_API: &str = "https://api.cloudflare.com/client/v4";

/// Handle to a temporary `_acme-challenge` TXT record so it can be deleted afterward.
pub struct DnsRecordHandle {
    pub zone_id: String,
    pub record_id: String,
    pub fqdn: String,
    pub content: String,
}

#[derive(Deserialize)]
struct CfEnvelope<T> {
    success: bool,
    result: Option<T>,
    errors: Option<Vec<CfError>>,
}

#[derive(Deserialize)]
struct CfError {
    message: String,
}

#[derive(Deserialize)]
struct CfZone {
    id: String,
}

#[derive(Deserialize)]
struct CfRecord {
    id: String,
}

#[derive(Deserialize)]
struct CfOriginCert {
    certificate: String,
}

#[derive(Serialize)]
struct CreateTxtBody<'a> {
    #[serde(rename = "type")]
    record_type: &'static str,
    name: &'a str,
    content: &'a str,
    ttl: u32,
}

#[derive(Serialize)]
struct OriginCaBody<'a> {
    csr: &'a str,
    hostnames: &'a [String],
    request_type: &'static str,
    requested_validity: u32,
}

fn cf_err(errors: Option<Vec<CfError>>, fallback: &str) -> anyhow::Error {
    let msg = errors
        .and_then(|list| list.into_iter().next())
        .map(|e| e.message)
        .unwrap_or_else(|| fallback.to_string());
    anyhow::anyhow!("Cloudflare API error: {msg}")
}

#[derive(Deserialize)]
struct DohResponse {
    #[serde(rename = "Answer")]
    answer: Option<Vec<DohAnswer>>,
}

#[derive(Deserialize)]
struct DohAnswer {
    data: String,
}

/// Resolve the Cloudflare Zone ID matching `domain` by walking parent labels.
pub async fn find_zone_id(client: &Client, api_token: &str, domain: &str) -> Result<String> {
    let clean = domain.trim().trim_start_matches("*.").trim_end_matches('.');
    let labels: Vec<&str> = clean.split('.').collect();
    let mut last_err: Option<anyhow::Error> = None;
    for start in 0..labels.len().saturating_sub(1) {
        let candidate = labels[start..].join(".");
        let url = format!("{CF_API}/zones?name={candidate}&status=active");
        let resp: CfEnvelope<Vec<CfZone>> = client
            .get(&url)
            .bearer_auth(api_token)
            .send()
            .await
            .context("query Cloudflare zones")?
            .json()
            .await
            .context("decode Cloudflare zones")?;
        if resp.success {
            if let Some(zones) = resp.result {
                if let Some(zone) = zones.into_iter().next() {
                    return Ok(zone.id);
                }
            }
        } else {
            last_err = Some(cf_err(resp.errors, "Cloudflare zone lookup failed"));
        }
    }
    if let Some(err) = last_err {
        return Err(err);
    }
    anyhow::bail!("no active Cloudflare zone found for {domain}")
}

/// Create `_acme-challenge.<domain>` TXT record for DNS-01 validation.
pub async fn create_acme_txt(
    client: &Client,
    api_token: &str,
    domain: &str,
    digest_value: &str,
) -> Result<DnsRecordHandle> {
    let zone_id = find_zone_id(client, api_token, domain).await?;
    let base = domain.trim().trim_start_matches("*.").trim_end_matches('.');
    let record_name = format!("_acme-challenge.{base}");

    let resp: CfEnvelope<CfRecord> = client
        .post(format!("{CF_API}/zones/{zone_id}/dns_records"))
        .bearer_auth(api_token)
        .json(&CreateTxtBody {
            record_type: "TXT",
            name: &record_name,
            content: digest_value,
            ttl: 60,
        })
        .send()
        .await
        .context("create Cloudflare TXT record")?
        .json()
        .await
        .context("decode Cloudflare TXT response")?;

    if !resp.success {
        return Err(cf_err(resp.errors, "failed to create DNS-01 TXT record"));
    }
    let rec = resp.result.context("missing Cloudflare record result")?;
    Ok(DnsRecordHandle {
        zone_id,
        record_id: rec.id,
        fqdn: record_name,
        content: digest_value.to_string(),
    })
}

/// Wait until `_acme-challenge` TXT is observable via public DNS-over-HTTPS (up to 45s).
pub async fn wait_for_txt_propagation(client: &Client, fqdn: &str, expected: &str) {
    tokio::time::sleep(std::time::Duration::from_secs(8)).await;
    let endpoints = [
        format!("https://cloudflare-dns.com/dns-query?name={fqdn}&type=TXT"),
        format!("https://dns.google/resolve?name={fqdn}&type=TXT"),
    ];
    for _ in 0..12 {
        for url in &endpoints {
            if let Ok(resp) = client
                .get(url)
                .header("accept", "application/dns-json")
                .send()
                .await
            {
                if let Ok(doh) = resp.json::<DohResponse>().await {
                    let found = doh.answer.unwrap_or_default().into_iter().any(|ans| {
                        ans.data.trim().trim_matches('"') == expected
                    });
                    if found {
                        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                        return;
                    }
                }
            }
        }
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    }
}

/// Remove the temporary DNS-01 TXT record after ACME challenge completion.
pub async fn delete_acme_txt(
    client: &Client,
    api_token: &str,
    handle: &DnsRecordHandle,
) -> Result<()> {
    let url = format!(
        "{CF_API}/zones/{}/dns_records/{}",
        handle.zone_id, handle.record_id
    );
    match client.delete(url).bearer_auth(api_token).send().await {
        Ok(resp) if !resp.status().is_success() => {
            tracing::warn!(status = %resp.status(), record_id = %handle.record_id, "failed to delete Cloudflare ACME TXT record");
        }
        Err(err) => {
            tracing::warn!(error = %err, record_id = %handle.record_id, "error deleting Cloudflare ACME TXT record");
        }
        Ok(_) => {}
    }
    Ok(())
}

/// Request a Cloudflare Origin CA certificate from a locally generated CSR.
pub async fn request_origin_ca(
    client: &Client,
    origin_ca_key: &str,
    csr_pem: &str,
    hostnames: &[String],
    validity_days: u32,
) -> Result<String> {
    let resp: CfEnvelope<CfOriginCert> = client
        .post(format!("{CF_API}/certificates"))
        .header("X-Auth-User-Service-Key", origin_ca_key.trim())
        .json(&OriginCaBody {
            csr: csr_pem,
            hostnames,
            request_type: "origin-ecc",
            requested_validity: validity_days,
        })
        .send()
        .await
        .context("request Cloudflare Origin CA certificate")?
        .json()
        .await
        .context("decode Cloudflare Origin CA response")?;

    if !resp.success {
        return Err(cf_err(
            resp.errors,
            "failed to obtain Cloudflare Origin CA certificate",
        ));
    }
    let cert = resp
        .result
        .context("missing certificate in Cloudflare Origin CA response")?;
    Ok(cert.certificate)
}
