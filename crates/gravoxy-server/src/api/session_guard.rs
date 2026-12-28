//! Session, RBAC, and CSRF guards shared across admin API handlers.

use axum::http::{header, HeaderMap, Method};
use gravoxy_core::error::{Code, Error};
use gravoxy_core::ids::UserId;
use time::OffsetDateTime;

use crate::store::users::{find_by_id, UserRole};
use crate::auth;

use super::origin::check_origin;
use super::{correlated, internal, new_correlation, ApiError, AppState, COOKIE, CSRF_HEADER};

pub const CSRF_COOKIE: &str = "gravoxy_csrf";

pub(crate) struct Authed {
    pub correlation: String,
    pub user_id: Option<UserId>,
    pub actor: String,
    pub role: UserRole,
    pub token_hash: String,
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
        // Origin check with trusted-proxy support runs in `origin_guard` middleware (S1);
        // keep CSRF token verification mandatory here for every state-changing call.
        verify_csrf_token(headers, &session.csrf_hash, &correlation)?;
    }

    let (user_id, actor, role) = resolve_session_user(state, &session, &correlation).await?;
    let token_hash = auth::hash_token(&raw);
    let _ = auth::touch_session(&state.db, &token_hash, now).await;

    Ok(Authed {
        correlation,
        user_id,
        actor,
        role,
        token_hash,
    })
}

pub(crate) fn verify_mutation_csrf(
    state: &AppState,
    headers: &HeaderMap,
    csrf_hash: &str,
    correlation: &str,
    trust_forwarded: bool,
) -> Result<(), ApiError> {
    let (allowed_origins, explicit_origins) = state.runtime_policy.origin_policy();
    if !check_origin(headers, &allowed_origins, explicit_origins, trust_forwarded) {
        return Err(correlated(
            Error::new(Code::Forbidden, "request origin is not allowed"),
            correlation,
        ));
    }
    verify_csrf_token(headers, csrf_hash, correlation)
}

fn verify_csrf_token(
    headers: &HeaderMap,
    csrf_hash: &str,
    correlation: &str,
) -> Result<(), ApiError> {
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

pub(crate) async fn resolve_session_user(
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
    named_cookie_value(headers, COOKIE)
}

pub(crate) fn named_cookie_value(headers: &HeaderMap, target: &str) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    raw.split(';')
        .filter_map(|part| part.trim().split_once('='))
        .find(|(name, _)| *name == target)
        .map(|(_, value)| value.to_string())
        .filter(|value| !value.is_empty())
}

pub(crate) fn csrf_cookie_header(token: &str, max_age: i64, secure: bool) -> String {
    format!(
        "{CSRF_COOKIE}={token}; Path=/; SameSite=Strict; Max-Age={max_age}{}",
        if secure { "; Secure" } else { "" }
    )
}
