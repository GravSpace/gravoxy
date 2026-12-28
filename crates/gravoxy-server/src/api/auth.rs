//! Status, bootstrap, login/logout, and session/RBAC guards.

use std::net::SocketAddr;

use axum::extract::{ConnectInfo, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use gravoxy_core::error::{Code, Error};
use gravoxy_core::ids::UserId;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::store::users::{find_by_email, find_by_id, UserRole};
use crate::{auth, bootstrap, store};

use super::origin::{
    check_origin, has_forwarding_headers, is_trusted_proxy, should_set_secure_cookie,
};
pub(crate) use super::session_guard::{
    cookie_value, csrf_cookie_header, named_cookie_value, require_session, resolve_session_user,
    verify_mutation_csrf, CSRF_COOKIE,
};
use super::{correlated, internal, new_correlation, AppState, COOKIE};

pub const BOOTSTRAP_TOKEN_HEADER: &str = "x-bootstrap-token";
const BOOTSTRAP_THROTTLE_KEY: &str = "__bootstrap__";

#[derive(Deserialize)]
pub struct BootstrapBody {
    email: String,
    #[serde(default)]
    display_name: String,
    password: String,
}

pub async fn bootstrap(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<BootstrapBody>,
) -> Response {
    let correlation = new_correlation();
    let trust_forwarded = is_trusted_proxy(peer.ip(), &state.runtime_policy.trusted_proxies());
    let (allowed_origins, explicit_origins) = state.runtime_policy.origin_policy();
    if !check_origin(&headers, &allowed_origins, explicit_origins, trust_forwarded) {
        return correlated(
            Error::new(Code::Forbidden, "request origin is not allowed"),
            &correlation,
        )
        .into_response();
    }
    if let Some(expected) = &state.bootstrap_token {
        let now = OffsetDateTime::now_utc();
        let source = crate::analytics::privacy::resolve_client_ip(
            peer.ip(),
            &headers,
            &state.runtime_policy.trusted_proxies(),
        )
        .to_string();
        if matches!(
            auth::failed_attempts(&state.db, &source, BOOTSTRAP_THROTTLE_KEY, now).await,
            Ok(count) if count >= auth::MAX_FAILED_ATTEMPTS
        ) {
            return correlated(
                Error::new(
                    Code::Forbidden,
                    "too many failed bootstrap attempts; wait a few minutes and try again",
                ),
                &correlation,
            )
            .into_response();
        }
        let supplied = headers
            .get(BOOTSTRAP_TOKEN_HEADER)
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .unwrap_or("");
        if supplied.is_empty() || !auth::constant_time_eq(supplied, expected) {
            let _ = auth::record_attempt(&state.db, &source, BOOTSTRAP_THROTTLE_KEY, false, now).await;
            return correlated(
                Error::new(Code::Forbidden, "valid bootstrap token is required"),
                &correlation,
            )
            .into_response();
        }
        let _ = auth::clear_attempts(&state.db, &source, BOOTSTRAP_THROTTLE_KEY).await;
    } else if !crate::config::is_loopback(peer.ip()) || has_forwarding_headers(&headers) {
        return correlated(
            Error::new(
                Code::Forbidden,
                "bootstrap is only allowed directly from the machine running Gravoxy or with GRAVOXY_BOOTSTRAP_TOKEN",
            ),
            &correlation,
        )
        .into_response();
    }

    let created = match bootstrap::create_admin(
        &state.db,
        &body.email,
        &body.display_name,
        &body.password,
    )
    .await
    {
        Ok(created) => created,
        Err(err) => {
            let message = err.to_string();
            if message.contains("password")
                || message.contains("email")
                || message.contains("display name")
            {
                return correlated(Error::new(Code::InvalidInput, message), &correlation)
                    .into_response();
            }
            return internal(err).into_response();
        }
    };
    if !created {
        return correlated(
            Error::new(Code::Conflict, "an administrator already exists"),
            &correlation,
        )
        .into_response();
    }

    let actor = body.email.trim().to_ascii_lowercase();
    if let Err(err) = store::record_audit(
        &state.db,
        &store::AuditEntry {
            correlation_id: &correlation,
            actor: &actor,
            action: "admin.bootstrap",
            outcome: "success",
            detail: "first administrator created",
            at: OffsetDateTime::now_utc(),
        },
    )
    .await
    {
        tracing::warn!(error = %err, "audit write failed after bootstrap");
    }

    (
        StatusCode::CREATED,
        Json(serde_json::json!({ "email": actor })),
    )
        .into_response()
}

#[derive(Deserialize)]
pub struct LoginBody {
    email: String,
    password: String,
}

#[derive(Serialize)]
struct SessionBody {
    user_id: String,
    email: String,
    display_name: String,
    role: UserRole,
    csrf_token: String,
    expires_at: String,
}

pub async fn login(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<LoginBody>,
) -> Response {
    let correlation = new_correlation();
    let trust_forwarded = is_trusted_proxy(peer.ip(), &state.runtime_policy.trusted_proxies());
    let (allowed_origins, explicit_origins) = state.runtime_policy.origin_policy();
    if !check_origin(&headers, &allowed_origins, explicit_origins, trust_forwarded) {
        return correlated(
            Error::new(Code::Forbidden, "request origin is not allowed"),
            &correlation,
        )
        .into_response();
    }

    let now = OffsetDateTime::now_utc();
    let source = crate::analytics::privacy::resolve_client_ip(
        peer.ip(),
        &headers,
        &state.runtime_policy.trusted_proxies(),
    )
    .to_string();
    let email_key = body.email.trim().to_ascii_lowercase();

    match auth::failed_attempts(&state.db, &source, &email_key, now).await {
        Ok(count) if count >= auth::MAX_FAILED_ATTEMPTS => {
            return correlated(
                Error::new(
                    Code::Forbidden,
                    "too many failed attempts; wait a few minutes and try again",
                ),
                &correlation,
            )
            .into_response();
        }
        Ok(_) => {}
        Err(err) => return internal(err).into_response(),
    }

    let user = match find_by_email(&state.db, &email_key).await {
        Ok(Some(user)) => user,
        Ok(None) => {
            auth::dummy_verify_async(body.password.clone()).await;
            let _ = auth::record_attempt(&state.db, &source, &email_key, false, now).await;
            return correlated(
                Error::new(Code::Unauthenticated, "email or password is incorrect"),
                &correlation,
            )
            .into_response();
        }
        Err(err) => return internal(err).into_response(),
    };

    let pw_ok = auth::verify_password_async(body.password.clone(), user.password_hash.clone()).await;
    let valid = !user.disabled && auth::constant_time_eq(&user.email, &email_key) && pw_ok;
    if !valid {
        let _ = auth::record_attempt(&state.db, &source, &email_key, false, now).await;
        return correlated(
            Error::new(Code::Unauthenticated, "email or password is incorrect"),
            &correlation,
        )
        .into_response();
    }

    let _ = auth::clear_attempts(&state.db, &source, &email_key).await;
    let _ = auth::record_attempt(&state.db, &source, &email_key, true, now).await;

    let (token, session) =
        match auth::create_session(&state.db, user.id.as_str(), &user.email, now).await {
            Ok(pair) => pair,
            Err(err) => return internal(err).into_response(),
        };

    let expires = session
        .absolute_expires
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default();
    let secure_cookie = should_set_secure_cookie(
        state.cookie_secure,
        state.admin_is_loopback,
        peer.ip(),
        &headers,
        &state.runtime_policy.trusted_proxies(),
    );
    let cookie = format!(
        "{COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}{}",
        auth::ABSOLUTE_TIMEOUT.whole_seconds(),
        if secure_cookie { "; Secure" } else { "" }
    );

    let csrf_for_cookie = session.csrf_token.clone();
    let mut response = (
        StatusCode::OK,
        Json(SessionBody {
            user_id: user.id.to_string(),
            email: user.email,
            display_name: user.display_name,
            role: user.role,
            csrf_token: session.csrf_token,
            expires_at: expires,
        }),
    )
        .into_response();
    if let Ok(value) = header::HeaderValue::from_str(&cookie) {
        response.headers_mut().append(header::SET_COOKIE, value);
    }
    let csrf_cookie = csrf_cookie_header(
        &csrf_for_cookie,
        auth::ABSOLUTE_TIMEOUT.whole_seconds(),
        secure_cookie,
    );
    if let Ok(value) = header::HeaderValue::from_str(&csrf_cookie) {
        response.headers_mut().append(header::SET_COOKIE, value);
    }
    response
}

#[derive(Serialize)]
struct AuthSessionCheck {
    authenticated: bool,
    #[serde(flatten)]
    session: Option<SessionBody>,
}

pub async fn current_session(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let correlation = new_correlation();
    let unauthenticated = || {
        (
            StatusCode::OK,
            Json(AuthSessionCheck {
                authenticated: false,
                session: None,
            }),
        )
            .into_response()
    };
    let Some(raw) = cookie_value(&headers) else {
        return unauthenticated();
    };
    let now = OffsetDateTime::now_utc();
    let Ok(Some(session)) = auth::load_session(&state.db, &raw, now).await else {
        return unauthenticated();
    };
    let Ok((_, email, role)) = resolve_session_user(&state, &session, &correlation).await else {
        return unauthenticated();
    };
    let (user_id_str, display_name) = if let Some(uid_raw) = &session.user_id {
        let fetched = match UserId::new(uid_raw.clone()) {
            Ok(uid) => find_by_id(&state.db, &uid).await.ok().flatten().map(|u| u.display_name),
            Err(_) => None,
        };
        (uid_raw.clone(), fetched.unwrap_or_else(|| email.clone()))
    } else {
        ("legacy_admin".to_string(), "Administrator".to_string())
    };
    let token_hash = auth::hash_token(&raw);
    // S7: reuse the existing `gravoxy_csrf` cookie when it matches the session hash
    // so opening a second browser tab does not invalidate CSRF tokens in the first tab.
    let existing_csrf = named_cookie_value(&headers, CSRF_COOKIE).filter(|tok| {
        auth::constant_time_eq(&auth::hash_token(tok), &session.csrf_hash)
    });
    let (csrf_token, rotated) = match existing_csrf {
        Some(tok) => (tok, false),
        None => match auth::rotate_csrf(&state.db, &token_hash).await {
            Ok(tok) => (tok, true),
            Err(_) => return unauthenticated(),
        },
    };
    let _ = auth::touch_session(&state.db, &token_hash, now).await;
    let expires_at = session
        .absolute_expires
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default();
    let mut response = (
        StatusCode::OK,
        Json(AuthSessionCheck {
            authenticated: true,
            session: Some(SessionBody {
                user_id: user_id_str,
                email,
                display_name,
                role,
                csrf_token: csrf_token.clone(),
                expires_at,
            }),
        }),
    )
        .into_response();
    if rotated {
        let csrf_cookie = csrf_cookie_header(
            &csrf_token,
            auth::ABSOLUTE_TIMEOUT.whole_seconds(),
            !state.admin_is_loopback,
        );
        if let Ok(value) = header::HeaderValue::from_str(&csrf_cookie) {
            response.headers_mut().append(header::SET_COOKIE, value);
        }
    }
    response
}

pub async fn logout(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let correlation = new_correlation();
    let trust_forwarded = is_trusted_proxy(peer.ip(), &state.runtime_policy.trusted_proxies());
    let (allowed_origins, explicit_origins) = state.runtime_policy.origin_policy();
    if !check_origin(&headers, &allowed_origins, explicit_origins, trust_forwarded) {
        return correlated(
            Error::new(Code::Forbidden, "request origin is not allowed"),
            &correlation,
        )
        .into_response();
    }
    if let Some(raw) = cookie_value(&headers) {
        let now = OffsetDateTime::now_utc();
        if let Ok(Some(session)) = auth::load_session(&state.db, &raw, now).await {
            if let Err(err) =
                verify_mutation_csrf(&state, &headers, &session.csrf_hash, &correlation, trust_forwarded)
            {
                return err.into_response();
            }
        }
        if let Err(err) = auth::delete_session(&state.db, &raw).await {
            tracing::warn!(error = %err, "session delete failed during logout");
        }
    }
    let secure_cookie = should_set_secure_cookie(
        state.cookie_secure,
        state.admin_is_loopback,
        peer.ip(),
        &headers,
        &state.runtime_policy.trusted_proxies(),
    );
    let mut response = StatusCode::NO_CONTENT.into_response();
    let cleared = format!(
        "{COOKIE}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0{}",
        if secure_cookie { "; Secure" } else { "" }
    );
    if let Ok(value) = header::HeaderValue::from_str(&cleared) {
        response.headers_mut().append(header::SET_COOKIE, value);
    }
    let cleared_csrf = csrf_cookie_header("", 0, secure_cookie);
    if let Ok(value) = header::HeaderValue::from_str(&cleared_csrf) {
        response.headers_mut().append(header::SET_COOKIE, value);
    }
    response
}
