use std::path::Path;
use std::time::Duration;

use anyhow::Result;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64URL;
use base64::Engine;
use reqwest::Client;
use ring::rand::SystemRandom;
use ring::signature::{EcdsaKeyPair, ECDSA_P256_SHA256_FIXED_SIGNING};
use sha2::{Digest, Sha256};

use super::{AcmeProblem, Authorization};

pub(super) async fn fetch_nonce(http: &Client, url: &str) -> Result<String> {
    use anyhow::Context;
    let resp = http.head(url).send().await.context("fetch ACME nonce")?;
    resp.headers()
        .get("replay-nonce")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
        .context("missing replay-nonce header")
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum PollOutcome {
    Done,
    Invalid,
    Pending,
}

/// Decide what a polled order status means.
///
/// `ready` is only terminal before finalize. After finalize the order must reach
/// `valid`, because a still-`ready` order carries no certificate URL.
pub(super) fn poll_outcome(status: &str, ready_is_done: bool) -> PollOutcome {
    match status {
        "valid" => PollOutcome::Done,
        "ready" if ready_is_done => PollOutcome::Done,
        "invalid" => PollOutcome::Invalid,
        _ => PollOutcome::Pending,
    }
}

/// Delay the server asked for, clamped so polling stays responsive and bounded.
pub(super) fn retry_after(headers: &reqwest::header::HeaderMap) -> Option<Duration> {
    let raw = headers
        .get(reqwest::header::RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim();
    let seconds: u64 = raw.parse().ok()?;
    Some(Duration::from_secs(seconds).clamp(Duration::from_secs(2), Duration::from_secs(30)))
}

pub(super) async fn load_or_create_account_key(path: &Path) -> Result<EcdsaKeyPair> {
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

pub(super) fn format_authz_failure(authz: &Authorization) -> Option<String> {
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

pub(super) fn ec_jwk_and_thumbprint(uncompressed_point: &[u8]) -> Result<(serde_json::Value, String)> {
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
