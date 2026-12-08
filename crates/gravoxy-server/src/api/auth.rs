//! Status, bootstrap, login/logout, and session/RBAC guards.

use std::net::SocketAddr;

use axum::extract::{ConnectInfo, State};
use axum::http::{header, HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use gravoxy_core::error::{Code, Error};
use gravoxy_core::ids::UserId;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::store::users::{find_by_email, find_by_id, UserRole};
use crate::{auth, bootstrap, store};

use super::origin::check_origin;
use super::{correlated, internal, new_correlation, ApiError, AppState, COOKIE, CSRF_HEADER};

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
    if !check_origin(
        &headers,
        &state.allowed_origins,
        state.explicit_allowed_origins,
    ) {
        return correlated(
            Error::new(Code::Forbidden, "request origin is not allowed"),
            &correlation,
        )
        .into_response();
    }
    if !crate::config::is_loopback(peer.ip()) {
        return correlated(
            Error::new(
                Code::Forbidden,
                "bootstrap is only allowed from the machine running Gravoxy",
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
    if !check_origin(
        &headers,
        &state.allowed_origins,
        state.explicit_allowed_origins,
    ) {
        return correlated(
            Error::new(Code::Forbidden, "request origin is not allowed"),
            &correlation,
        )
        .into_response();
    }

    let now = OffsetDateTime::now_utc();
    let source = peer.ip().to_string();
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
            let _ = auth::record_attempt(&state.db, &source, &email_key, false, now).await;
            return correlated(
                Error::new(Code::Unauthenticated, "email or password is incorrect"),
                &correlation,
            )
            .into_response();
        }
        Err(err) => return internal(err).into_response(),
    };

    let valid = !user.disabled
        && auth::constant_time_eq(&user.email, &email_key)
        && auth::verify_password(&body.password, &user.password_hash);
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
    let cookie = format!(
        "{COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}{}",
        auth::ABSOLUTE_TIMEOUT.whole_seconds(),
        if state.secure_cookie { "; Secure" } else { "" }
    );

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
        response.headers_mut().insert(header::SET_COOKIE, value);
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
    let Ok(csrf_token) = auth::rotate_csrf(&state.db, &token_hash).await else {
        return unauthenticated();
    };
    let _ = auth::touch_session(&state.db, &token_hash, now).await;
    let expires_at = session
        .absolute_expires
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default();
    (
        StatusCode::OK,
        Json(AuthSessionCheck {
            authenticated: true,
            session: Some(SessionBody {
                user_id: user_id_str,
                email,
                display_name,
                role,
                csrf_token,
                expires_at,
            }),
        }),
    )
        .into_response()
}

pub async fn logout(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(raw) = cookie_value(&headers) {
        if let Err(err) = auth::delete_session(&state.db, &raw).await {
            tracing::warn!(error = %err, "session delete failed during logout");
        }
    }
    let mut response = StatusCode::NO_CONTENT.into_response();
    let cleared = format!("{COOKIE}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0");
    if let Ok(value) = header::HeaderValue::from_str(&cleared) {
        response.headers_mut().insert(header::SET_COOKIE, value);
    }
    response
}

pub(crate) struct Authed {
    pub correlation: String,
    pub user_id: Option<UserId>,
    pub actor: String,
    pub role: UserRole,
}

impl Authed {
    pub fn require_operator(&self) -> Result<(), ApiError> {
        if matches!(self.role, UserRole::Admin | UserRole::Operator) {
            return Ok(());
        }
        Err(correlated(
            Error::new(Code::Forbidden, "operator or administrator role is required"),
            &self.correlation,
        ))
    }

    pub fn require_admin(&self) -> Result<(), ApiError> {
        if self.role == UserRole::Admin {
            return Ok(());
        }
        Err(correlated(
            Error::new(Code::Forbidden, "administrator role is required"),
            &self.correlation,
        ))
    }
}

pub(crate) async fn require_session(
    state: &AppState,
    method: &Method,
    headers: &HeaderMap,
) -> Result<Authed, ApiError> {
    let correlation = new_correlation();
    let Some(raw) = cookie_value(headers) else {
        return Err(correlated(
            Error::new(Code::Unauthenticated, "sign in to continue"),
            &correlation,
        ));
    };

    let now = OffsetDateTime::now_utc();
    let session = match auth::load_session(&state.db, &raw, now).await {
        Ok(Some(session)) => session,
        Ok(None) => {
            return Err(correlated(
                Error::new(Code::Unauthenticated, "your session has expired; sign in again"),
                &correlation,
            ));
        }
        Err(err) => {
            tracing::error!(error = %err, "session lookup failed");
            return Err(ApiError(
                Error::new(Code::Unavailable, "cannot verify your session right now")
                    .with_correlation(correlation),
            ));
        }
    };

    if method != Method::GET && method != Method::HEAD {
        verify_mutation_csrf(state, headers, &session.csrf_hash, &correlation)?;
    }

    let (user_id, actor, role) = resolve_session_user(state, &session, &correlation).await?;
    let token_hash = auth::hash_token(&raw);
    let _ = auth::touch_session(&state.db, &token_hash, now).await;

    Ok(Authed {
        correlation,
        user_id,
        actor,
        role,
    })
}

fn verify_mutation_csrf(
    state: &AppState,
    headers: &HeaderMap,
    csrf_hash: &str,
    correlation: &str,
) -> Result<(), ApiError> {
    if !check_origin(
        headers,
        &state.allowed_origins,
        state.explicit_allowed_origins,
    ) {
        return Err(correlated(
            Error::new(Code::Forbidden, "request origin is not allowed"),
            correlation,
        ));
    }
    let Some(csrf) = headers.get(CSRF_HEADER).and_then(|v| v.to_str().ok()) else {
        return Err(correlated(
            Error::new(Code::Forbidden, "missing CSRF token"),
            correlation,
        ));
    };
    if !auth::constant_time_eq(&auth::hash_token(csrf), csrf_hash) {
        return Err(correlated(
            Error::new(Code::Forbidden, "CSRF token is not valid for this session"),
            correlation,
        ));
    }
    Ok(())
}

async fn resolve_session_user(
    state: &AppState,
    session: &auth::LoadedSession,
    correlation: &str,
) -> Result<(Option<UserId>, String, UserRole), ApiError> {
    let Some(raw_id) = &session.user_id else {
        return Ok((
            None,
            session.email.clone().unwrap_or_else(|| "admin".to_string()),
            UserRole::Admin,
        ));
    };
    let uid = UserId::new(raw_id.clone()).map_err(|err| correlated(err, correlation))?;
    match find_by_id(&state.db, &uid).await {
        Ok(Some(user)) if !user.disabled => Ok((Some(user.id), user.email, user.role)),
        Ok(_) => Err(correlated(
            Error::new(Code::Unauthenticated, "your account is disabled or no longer exists"),
            correlation,
        )),
        Err(err) => Err(internal(err)),
    }
}

pub(crate) fn cookie_value(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    raw.split(';')
        .filter_map(|part| part.trim().split_once('='))
        .find(|(name, _)| *name == COOKIE)
        .map(|(_, value)| value.to_string())
        .filter(|value| !value.is_empty())
}
