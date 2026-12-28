//! Certificate import, Let's Encrypt issuance, Cloudflare Origin CA, and revocation handlers.

use axum::extract::{Path, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use gravoxy_core::error::{Code, Error};
use gravoxy_core::ids::{CertificateId, CredentialId};
use serde::Deserialize;
use time::OffsetDateTime;

use crate::store::certificates::list_certificate_records;
use crate::{acme, store, tls};

use super::auth::require_session;
use super::{correlated, internal, AppState};

#[derive(Deserialize)]
pub struct ImportCertBody {
    label: String,
    certificate_pem: String,
    key_pem: String,
    #[serde(default = "manual_provider")]
    provider: String,
}

fn manual_provider() -> String {
    "manual".to_string()
}

#[derive(Deserialize)]
pub struct LetsEncryptBody {
    label: String,
    domains: Vec<String>,
    mode: String,
    credential_id: Option<String>,
    #[serde(default = "default_true")]
    auto_renew: bool,
}

#[derive(Deserialize)]
pub struct CloudflareOriginBody {
    label: String,
    domains: Vec<String>,
    credential_id: String,
    #[serde(default = "default_validity")]
    validity_days: u32,
}

const fn default_true() -> bool {
    true
}

const fn default_validity() -> u32 {
    5475
}

pub async fn import_cert(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<ImportCertBody>,
) -> Response {
    let auth = match require_session(&state, &Method::POST, &headers).await {
        Ok(auth) => auth,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = auth.require_operator() {
        return err.into_response();
    }
    let now = OffsetDateTime::now_utc();
    let parsed = match tls::parse_pem_pair(&body.certificate_pem, &body.key_pem, now) {
        Ok(parsed) => parsed,
        Err(err) => return correlated(err, &auth.correlation).into_response(),
    };

    let id = CertificateId::generate();
    let material_ref = match tls::store_material(
        &state.tls_dir,
        &id,
        &body.certificate_pem,
        &body.key_pem,
    )
    .await
    {
        Ok(path) => path,
        Err(err) => return internal(err).into_response(),
    };

    let provider = if body.provider == "cloudflare_origin" {
        "cloudflare_origin"
    } else {
        "manual"
    };
    let certificate = gravoxy_core::Certificate {
        id: id.clone(),
        label: body.label.trim().to_string(),
        dns_names: parsed.dns_names,
        not_before: parsed.not_before,
        not_after: parsed.not_after,
        revoked: false,
        fingerprint_sha256: parsed.fingerprint_sha256,
    };

    if let Err(err) = store::certificates::insert_certificate_with_meta(
        &state.db,
        &certificate,
        &material_ref,
        provider,
        false,
        None,
        &auth.actor,
        &auth.correlation,
        now,
    )
    .await
    {
        return internal(err).into_response();
    }

    (
        StatusCode::CREATED,
        Json(serde_json::json!({
            "id": certificate.id,
            "label": certificate.label,
            "dns_names": certificate.dns_names,
            "not_before": certificate.not_before,
            "not_after": certificate.not_after,
            "fingerprint_sha256": certificate.fingerprint_sha256,
            "provider": provider,
        })),
    )
        .into_response()
}

pub async fn issue_letsencrypt(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<LetsEncryptBody>,
) -> Response {
    let auth = match require_session(&state, &Method::POST, &headers).await {
        Ok(auth) => auth,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = auth.require_operator() {
        return err.into_response();
    }
    if body.domains.is_empty() {
        return correlated(
            Error::new(Code::InvalidInput, "at least one domain is required"),
            &auth.correlation,
        )
        .into_response();
    }
    let cred = match body.credential_id.as_deref() {
        Some(raw) => match CredentialId::new(raw) {
            Ok(id) => Some(id),
            Err(err) => return correlated(err, &auth.correlation).into_response(),
        },
        None => None,
    };

    match acme::issue_letsencrypt(
        &state.db,
        &state.tls_dir,
        &state.secrets_dir,
        &state.challenges,
        &body.label,
        &body.domains,
        &body.mode,
        cred.as_ref(),
        body.auto_renew,
        &auth.actor,
        &auth.correlation,
    )
    .await
    {
        Ok(cert) => (StatusCode::CREATED, Json(cert)).into_response(),
        Err(err) => {
            let msg = err.to_string();
            state.logs.record("acme", "error", &msg);
            correlated(Error::new(Code::InvalidInput, msg), &auth.correlation).into_response()
        }
    }
}

pub async fn issue_cloudflare_origin(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<CloudflareOriginBody>,
) -> Response {
    let auth = match require_session(&state, &Method::POST, &headers).await {
        Ok(auth) => auth,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = auth.require_operator() {
        return err.into_response();
    }
    let Ok(cred) = CredentialId::new(body.credential_id) else {
        return correlated(
            Error::new(Code::InvalidInput, "credential id is not valid"),
            &auth.correlation,
        )
        .into_response();
    };
    if body.domains.is_empty() {
        return correlated(
            Error::new(Code::InvalidInput, "at least one domain is required"),
            &auth.correlation,
        )
        .into_response();
    }

    match acme::issue_cloudflare_origin(
        &state.db,
        &state.tls_dir,
        &state.secrets_dir,
        &body.label,
        &body.domains,
        &cred,
        body.validity_days,
        &auth.actor,
        &auth.correlation,
    )
    .await
    {
        Ok(cert) => (StatusCode::CREATED, Json(cert)).into_response(),
        Err(err) => {
            let msg = err.to_string();
            state.logs.record("acme", "error", &msg);
            correlated(Error::new(Code::InvalidInput, msg), &auth.correlation).into_response()
        }
    }
}

pub async fn list_certs(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(err) = require_session(&state, &Method::GET, &headers).await {
        return err.into_response();
    }
    match list_certificate_records(&state.db).await {
        Ok(list) => {
            (StatusCode::OK, Json(serde_json::json!({ "certificates": list }))).into_response()
        }
        Err(err) => internal(err).into_response(),
    }
}

pub async fn revoke_cert(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let auth = match require_session(&state, &Method::POST, &headers).await {
        Ok(auth) => auth,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = auth.require_operator() {
        return err.into_response();
    }
    let Ok(id) = CertificateId::new(id) else {
        return correlated(
            Error::new(Code::InvalidInput, "certificate id is not valid"),
            &auth.correlation,
        )
        .into_response();
    };
    // S6 Option A: refuse to revoke a certificate actively serving live traffic.
    if let Some(snapshot) = state.snapshots.current() {
        let in_use: Vec<String> = snapshot
            .routes
            .values()
            .filter(|r| r.certificate.as_ref() == Some(&id))
            .map(|r| r.hostname.to_string())
            .collect();
        if !in_use.is_empty() {
            return correlated(
                Error::new(
                    Code::Conflict,
                    format!(
                        "certificate is still active on host(s): {}; detach it and activate a new revision first",
                        in_use.join(", ")
                    ),
                ),
                &auth.correlation,
            )
            .into_response();
        }
    }
    match store::revoke_certificate(
        &state.db,
        &id,
        &auth.actor,
        &auth.correlation,
        OffsetDateTime::now_utc(),
    )
    .await
    {
        Ok(()) => {
            // Tell the CA first: it needs the chain that is still on disk. Only
            // ACME-issued certificates belong to our account; imported and
            // Cloudflare Origin CA certificates have nothing to revoke there.
            let provider = crate::store::certificates::certificate_provider(&state.db, &id)
                .await
                .ok()
                .flatten();
            if matches!(
                provider.as_deref(),
                Some("letsencrypt_http" | "letsencrypt_dns_cloudflare")
            ) {
                if let Err(err) =
                    acme::revoke_at_ca(&state.db, &state.tls_dir, &state.secrets_dir, &id).await
                {
                    tracing::warn!(certificate = %id, error = %err, "ACME revocation at the CA failed");
                    state.logs.record(
                        "acme",
                        "warn",
                        &format!("CA revocation failed for {id}: {err}"),
                    );
                }
            }
            if let Err(err) = tls::remove_material(&state.tls_dir, &id).await {
                tracing::warn!(certificate = %id, error = %err, "failed to delete revoked material");
            }
            // Forget last: a handshake that lands between the delete and the
            // forget would otherwise re-cache the certificate from disk.
            state.tls_cache.forget(&id);
            StatusCode::NO_CONTENT.into_response()
        }
        Err(err) => internal(err).into_response(),
    }
}
