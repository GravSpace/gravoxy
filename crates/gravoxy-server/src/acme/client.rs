//! RFC 8555 ACMEv2 client using `reqwest` and `ring` ES256 JWS.

use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64URL;
use base64::Engine;
use reqwest::Client;
use ring::rand::SystemRandom;
use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_FIXED_SIGNING};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Directory {
    pub new_nonce: String,
    pub new_account: String,
    pub new_order: String,
    /// Advertised by Let's Encrypt and any RFC 8555-compliant server.
    pub revoke_cert: Option<String>,
}

#[derive(Deserialize, Clone)]
pub struct AcmeProblem {
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub detail: Option<String>,
}

impl AcmeProblem {
    pub fn describe(&self) -> String {
        match (self.detail.as_deref(), self.kind.as_deref()) {
            (Some(detail), Some(kind)) => format!("{detail} ({kind})"),
            (Some(detail), None) => detail.to_string(),
            (None, Some(kind)) => kind.to_string(),
            (None, None) => "unknown ACME problem".to_string(),
        }
    }
}

#[derive(Deserialize)]
pub struct OrderResponse {
    pub status: String,
    pub authorizations: Vec<String>,
    pub finalize: String,
    pub certificate: Option<String>,
    pub error: Option<AcmeProblem>,
}

#[derive(Deserialize)]
pub struct Authorization {
    #[serde(default)]
    pub status: String,
    pub identifier: Identifier,
    pub challenges: Vec<Challenge>,
}

#[derive(Deserialize)]
pub struct Identifier {
    pub value: String,
}

#[derive(Deserialize)]
pub struct Challenge {
    #[serde(rename = "type")]
    pub kind: String,
    pub url: String,
    pub token: String,
    #[serde(default)]
    pub status: String,
    pub error: Option<AcmeProblem>,
}

#[derive(Serialize)]
struct JwsBody<'a> {
    protected: &'a str,
    payload: &'a str,
    signature: &'a str,
}

pub struct AcmeClient {
    http: Client,
    key: EcdsaKeyPair,
    jwk_thumbprint: String,
    pub directory: Directory,
    pub account_url: String,
    nonce: String,
}

impl AcmeClient {
    pub async fn connect(
        http: Client,
        directory_url: &str,
        account_key_path: &Path,
        contact_email: &str,
    ) -> Result<Self> {
        let key = load_or_create_account_key(account_key_path).await?;
        let (jwk, jwk_thumbprint) = ec_jwk_and_thumbprint(key.public_key().as_ref())?;

        let directory: Directory = http
            .get(directory_url)
            .send()
            .await
            .context("fetch ACME directory")?
            .error_for_status()
            .context("ACME directory status")?
            .json()
            .await
            .context("decode ACME directory")?;

        let nonce = fetch_nonce(&http, &directory.new_nonce).await?;

        let contacts: Vec<String> = if contact_email.trim().is_empty() {
            Vec::new()
        } else {
            vec![format!("mailto:{}", contact_email.trim())]
        };
        let payload = serde_json::json!({
            "termsOfServiceAgreed": true,
            "contact": contacts,
        });

        let mut client = Self {
            http,
            key,
            jwk_thumbprint,
            directory,
            account_url: String::new(),
            nonce,
        };
        let (headers, body) = client
            .signed_post_jwk(&client.directory.new_account.clone(), Some(&payload), &jwk)
            .await?;
        client.account_url = headers
            .get("location")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
            .context("missing ACME account Location header")?;
        let _ = body;
        Ok(client)
    }

    pub fn key_authorization(&self, token: &str) -> String {
        format!("{token}.{}", self.jwk_thumbprint)
    }

    pub fn dns01_txt_value(&self, token: &str) -> String {
        let key_auth = self.key_authorization(token);
        B64URL.encode(Sha256::digest(key_auth.as_bytes()))
    }

    pub async fn new_order(&mut self, domains: &[String]) -> Result<(String, OrderResponse)> {
        let identifiers: Vec<_> = domains
            .iter()
            .map(|d| serde_json::json!({ "type": "dns", "value": d }))
            .collect();
        let payload = serde_json::json!({ "identifiers": identifiers });
        let url = self.directory.new_order.clone();
        let (headers, body) = self.signed_post_kid(&url, Some(&payload)).await?;
        let order_url = headers
            .get("location")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
            .context("missing ACME order Location")?;
        let order: OrderResponse =
            serde_json::from_slice(&body).context("decode ACME order response")?;
        Ok((order_url, order))
    }

    pub async fn fetch_authz(&mut self, authz_url: &str) -> Result<Authorization> {
        let (_, body) = self.signed_post_kid(authz_url, None).await?;
        serde_json::from_slice(&body).context("decode ACME authorization")
    }

    pub async fn trigger_challenge(&mut self, challenge_url: &str) -> Result<()> {
        let empty = serde_json::json!({});
        let _ = self.signed_post_kid(challenge_url, Some(&empty)).await?;
        Ok(())
    }

    /// Poll an order until every authorization is valid.
    ///
    /// `ready` counts as done here: the CSR has not been submitted yet, so the
    /// server cannot have issued a certificate for this order.
    pub async fn poll_order(&mut self, order_url: &str) -> Result<OrderResponse> {
        self.poll_order_until(order_url, Duration::from_secs(120), true)
            .await
    }

    /// Poll an order after finalize until the certificate is actually issued.
    ///
    /// Only `valid` counts: a `ready` order after finalize has no certificate
    /// URL yet, and returning early is what produced "missing ACME certificate
    /// URL after finalization".
    async fn poll_order_until_valid(&mut self, order_url: &str) -> Result<OrderResponse> {
        self.poll_order_until(order_url, Duration::from_secs(180), false)
            .await
    }

    async fn poll_order_until(
        &mut self,
        order_url: &str,
        timeout: Duration,
        ready_is_done: bool,
    ) -> Result<OrderResponse> {
        let deadline = Instant::now() + timeout;
        loop {
            let (headers, body) = self.signed_post_kid(order_url, None).await?;
            let order: OrderResponse =
                serde_json::from_slice(&body).context("decode polled ACME order")?;
            match poll_outcome(&order.status, ready_is_done) {
                PollOutcome::Done => return Ok(order),
                PollOutcome::Invalid => {
                    let detail = self.collect_order_failure(&order).await;
                    anyhow::bail!("{detail}");
                }
                PollOutcome::Pending => {}
            }
            if Instant::now() >= deadline {
                anyhow::bail!(
                    "ACME order polling timed out after {}s (status: {})",
                    timeout.as_secs(),
                    order.status
                );
            }
            let wait = retry_after(&headers).unwrap_or(Duration::from_secs(2));
            tokio::time::sleep(wait).await;
        }
    }

    async fn collect_order_failure(&mut self, order: &OrderResponse) -> String {
        let mut reasons = Vec::new();
        if let Some(err) = &order.error {
            reasons.push(err.describe());
        }
        for authz_url in &order.authorizations {
            if let Ok(authz) = self.fetch_authz(authz_url).await {
                if let Some(msg) = format_authz_failure(&authz) {
                    reasons.push(msg);
                }
            }
        }
        if reasons.is_empty() {
            "ACME order became invalid".to_string()
        } else {
            format!("ACME validation failed: {}", reasons.join("; "))
        }
    }

    pub async fn finalize_and_fetch_cert(
        &mut self,
        order_url: &str,
        finalize_url: &str,
        csr_der: &[u8],
    ) -> Result<String> {
        let payload = serde_json::json!({ "csr": B64URL.encode(csr_der) });
        let _ = self.signed_post_kid(finalize_url, Some(&payload)).await?;
        let valid_order = self.poll_order_until_valid(order_url).await?;
        let cert_url = valid_order
            .certificate
            .context("missing ACME certificate URL after finalization")?;
        let (_, pem_bytes) = self.signed_post_kid(&cert_url, None).await?;
        String::from_utf8(pem_bytes).context("ACME certificate chain is not UTF-8 PEM")
    }

    /// Ask the CA to revoke a certificate (RFC 8555 §7.6).
    ///
    /// `reason` follows the ACME reason codes; `None` lets the CA record the
    /// revocation without asserting a cause.
    pub async fn revoke_certificate(&mut self, cert_der: &[u8], reason: Option<u32>) -> Result<()> {
        let url = self
            .directory
            .revoke_cert
            .clone()
            .context("ACME directory does not advertise revokeCert")?;
        let mut payload = serde_json::json!({ "certificate": B64URL.encode(cert_der) });
        if let Some(reason) = reason {
            payload["reason"] = serde_json::json!(reason);
        }
        let _ = self.signed_post_kid(&url, Some(&payload)).await?;
        Ok(())
    }

    async fn signed_post_jwk(
        &mut self,
        url: &str,
        payload: Option<&serde_json::Value>,
        jwk: &serde_json::Value,
    ) -> Result<(reqwest::header::HeaderMap, Vec<u8>)> {
        let protected = serde_json::json!({
            "alg": "ES256",
            "jwk": jwk,
            "nonce": self.nonce,
            "url": url,
        });
        self.send_jws(url, &protected, payload).await
    }

    async fn signed_post_kid(
        &mut self,
        url: &str,
        payload: Option<&serde_json::Value>,
    ) -> Result<(reqwest::header::HeaderMap, Vec<u8>)> {
        let protected = serde_json::json!({
            "alg": "ES256",
            "kid": self.account_url,
            "nonce": self.nonce,
            "url": url,
        });
        self.send_jws(url, &protected, payload).await
    }

    async fn send_jws(
        &mut self,
        url: &str,
        protected: &serde_json::Value,
        payload: Option<&serde_json::Value>,
    ) -> Result<(reqwest::header::HeaderMap, Vec<u8>)> {
        let mut active_protected = protected.clone();
        for attempt in 0..2 {
            let protected_b64 = B64URL.encode(serde_json::to_vec(&active_protected)?);
            let payload_b64 = match payload {
                Some(v) => B64URL.encode(serde_json::to_vec(v)?),
                None => String::new(),
            };
            let signing_input = format!("{protected_b64}.{payload_b64}");
            let sig = self
                .key
                .sign(&SystemRandom::new(), signing_input.as_bytes())
                .map_err(|_| anyhow::anyhow!("ACME JWS signing failed"))?;
            let sig_b64 = B64URL.encode(sig.as_ref());

            let resp = self
                .http
                .post(url)
                .header("content-type", "application/jose+json")
                .json(&JwsBody {
                    protected: &protected_b64,
                    payload: &payload_b64,
                    signature: &sig_b64,
                })
                .send()
                .await
                .with_context(|| format!("ACME POST {url}"))?;

            if let Some(next_nonce) = resp
                .headers()
                .get("replay-nonce")
                .and_then(|v| v.to_str().ok())
            {
                self.nonce = next_nonce.to_string();
            }

            let status = resp.status();
            let headers = resp.headers().clone();
            let bytes = resp.bytes().await?.to_vec();
            if status.is_success() {
                return Ok((headers, bytes));
            }
            let msg = String::from_utf8_lossy(&bytes);
            if attempt == 0 && msg.contains("badNonce") {
                if let Some(obj) = active_protected.as_object_mut() {
                    obj.insert("nonce".to_string(), serde_json::json!(self.nonce));
                }
                continue;
            }
            if let Ok(problem) = serde_json::from_slice::<AcmeProblem>(&bytes) {
                anyhow::bail!("ACME error ({status}): {}", problem.describe());
            }
            anyhow::bail!("ACME error ({status}): {msg}");
        }
        anyhow::bail!("ACME request failed after nonce retry")
    }
}

async fn fetch_nonce(http: &Client, url: &str) -> Result<String> {
    let resp = http.head(url).send().await.context("fetch ACME nonce")?;
    resp.headers()
        .get("replay-nonce")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
        .context("missing replay-nonce header")
}

#[derive(Debug, PartialEq, Eq)]
enum PollOutcome {
    Done,
    Invalid,
    Pending,
}

/// Decide what a polled order status means.
///
/// `ready` is only terminal before finalize. After finalize the order must reach
/// `valid`, because a still-`ready` order carries no certificate URL.
fn poll_outcome(status: &str, ready_is_done: bool) -> PollOutcome {
    match status {
        "valid" => PollOutcome::Done,
        "ready" if ready_is_done => PollOutcome::Done,
        "invalid" => PollOutcome::Invalid,
        _ => PollOutcome::Pending,
    }
}

/// Delay the server asked for, clamped so polling stays responsive and bounded.
fn retry_after(headers: &reqwest::header::HeaderMap) -> Option<Duration> {
    let raw = headers
        .get(reqwest::header::RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim();
    let seconds: u64 = raw.parse().ok()?;
    Some(Duration::from_secs(seconds).clamp(Duration::from_secs(2), Duration::from_secs(30)))
}

async fn load_or_create_account_key(path: &Path) -> Result<EcdsaKeyPair> {
    let rng = SystemRandom::new();
    let der = if let Ok(bytes) = tokio::fs::read(path).await {
        bytes
    } else {
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let generated = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng)
            .map_err(|_| anyhow::anyhow!("generate ACME account key"))?;
        let mut opts = tokio::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        opts.mode(0o600);
        use tokio::io::AsyncWriteExt;
        let mut f = opts.open(path).await?;
        f.write_all(generated.as_ref()).await?;
        f.flush().await?;
        generated.as_ref().to_vec()
    };
    EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &der, &rng)
        .map_err(|_| anyhow::anyhow!("parse ACME account key"))
}

fn format_authz_failure(authz: &Authorization) -> Option<String> {
    let failed = authz
        .challenges
        .iter()
        .find(|ch| ch.status == "invalid" || ch.error.is_some());
    if let Some(ch) = failed {
        let detail = ch
            .error
            .as_ref()
            .map(AcmeProblem::describe)
            .unwrap_or_else(|| format!("status={}", ch.status));
        let hint = if ch.kind == "http-01"
            && (detail.contains(": 404")
                || detail.contains("https://")
                || detail.contains("unauthorized"))
        {
            " — hint: verify public port 80/443 routes to Gravoxy's proxy listener, or switch to Cloudflare DNS-01 if the domain uses Cloudflare proxy/Always Use HTTPS."
        } else {
            ""
        };
        return Some(format!(
            "[{} ({})] {detail}{hint}",
            authz.identifier.value, ch.kind
        ));
    }
    if authz.status == "invalid" {
        return Some(format!(
            "[{}] authorization invalid",
            authz.identifier.value
        ));
    }
    None
}

fn ec_jwk_and_thumbprint(uncompressed_point: &[u8]) -> Result<(serde_json::Value, String)> {
    anyhow::ensure!(
        uncompressed_point.len() == 65 && uncompressed_point[0] == 0x04,
        "expected uncompressed P-256 public point"
    );
    let x = B64URL.encode(&uncompressed_point[1..33]);
    let y = B64URL.encode(&uncompressed_point[33..65]);
    // RFC 7638 requires lexicographically sorted member names with no extra whitespace.
    let canonical = format!(r#"{{"crv":"P-256","kty":"EC","x":"{x}","y":"{y}"}}"#);
    let thumbprint = B64URL.encode(Sha256::digest(canonical.as_bytes()));
    let jwk = serde_json::json!({
        "crv": "P-256",
        "kty": "EC",
        "x": x,
        "y": y,
    });
    Ok((jwk, thumbprint))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn canonical_jwk_thumbprint_should_match_rfc7638() {
        let mut pt = [0u8; 65];
        pt[0] = 0x04;
        pt[1..33].fill(0x11);
        pt[33..65].fill(0x22);
        let (jwk, thumb) = ec_jwk_and_thumbprint(&pt).unwrap();
        assert_eq!(jwk["kty"], "EC");
        assert_eq!(thumb.len(), 43);
    }

    #[test]
    fn poll_outcome_should_only_accept_ready_before_finalize() {
        // Before finalize, `ready` means every authorization passed.
        assert_eq!(poll_outcome("ready", true), PollOutcome::Done);
        // After finalize, `ready` has no certificate URL yet; keep polling.
        assert_eq!(poll_outcome("ready", false), PollOutcome::Pending);
        assert_eq!(poll_outcome("valid", false), PollOutcome::Done);
        assert_eq!(poll_outcome("valid", true), PollOutcome::Done);
        assert_eq!(poll_outcome("processing", false), PollOutcome::Pending);
        assert_eq!(poll_outcome("invalid", true), PollOutcome::Invalid);
    }

    #[test]
    fn retry_after_should_clamp_to_the_polling_window() {
        let mut headers = reqwest::header::HeaderMap::new();
        assert!(retry_after(&headers).is_none());

        headers.insert(reqwest::header::RETRY_AFTER, "5".parse().unwrap());
        assert_eq!(retry_after(&headers), Some(Duration::from_secs(5)));

        headers.insert(reqwest::header::RETRY_AFTER, "600".parse().unwrap());
        assert_eq!(retry_after(&headers), Some(Duration::from_secs(30)));

        headers.insert(
            reqwest::header::RETRY_AFTER,
            "Wed, 21 Oct 2015 07:28:00 GMT".parse().unwrap(),
        );
        assert!(retry_after(&headers).is_none());
    }

    #[test]
    fn authz_failure_formatter_should_surface_challenge_problem_detail() {
        let authz: Authorization = serde_json::from_value(serde_json::json!({
            "status": "invalid",
            "identifier": { "value": "app.example.com" },
            "challenges": [{
                "type": "http-01",
                "url": "https://acme.test/chall/1",
                "token": "abc",
                "status": "invalid",
                "error": {
                    "type": "urn:ietf:params:acme:error:connection",
                    "detail": "1.2.3.4: Fetching http://app.example.com/.well-known/acme-challenge/abc: Connection refused"
                }
            }]
        }))
        .unwrap();
        let msg = format_authz_failure(&authz).unwrap();
        assert!(msg.contains("app.example.com (http-01)"));
        assert!(msg.contains("Connection refused"));
    }

    #[test]
    fn authz_failure_formatter_should_include_cloudflare_dns_hint_on_404() {
        let authz: Authorization = serde_json::from_value(serde_json::json!({
            "status": "invalid",
            "identifier": { "value": "traffic.digiwarung.com" },
            "challenges": [{
                "type": "http-01",
                "url": "https://acme.test/chall/2",
                "token": "abc",
                "status": "invalid",
                "error": {
                    "type": "urn:ietf:params:acme:error:unauthorized",
                    "detail": "2606:4700::1: Invalid response from https://traffic.digiwarung.com/.well-known/acme-challenge/abc: 404"
                }
            }]
        }))
        .unwrap();
        let msg = format_authz_failure(&authz).unwrap();
        assert!(msg.contains("Cloudflare DNS-01"));
    }
}
