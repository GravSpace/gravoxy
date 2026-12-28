//! Admin API: router, session middleware, and handlers.

pub mod account;
pub mod access_lists;
pub mod analytics;
pub mod audit;
pub mod auth;
pub mod backup;
pub mod certificates;
pub mod credentials;
pub mod dashboard;
pub mod hosts;
pub mod logs;
pub mod origin;
pub mod revisions;
mod session_guard;
pub mod settings;
pub mod status;
#[cfg(test)]
mod tests;
pub mod users;

use std::path::PathBuf;
use std::sync::Arc;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post, put};
use axum::{Json, Router};
use gravoxy_core::error::{Code, Error};
use libsql::Connection;

use crate::acme::ChallengeRegistry;
use crate::analytics::geo::GeoResolver;
use crate::analytics::AnalyticsSink;
use crate::config::Config;
use crate::proxy::log_sink::LogSink;
use crate::proxy::stream::StreamSupervisor;
use crate::runtime_policy::RuntimePolicy;
use crate::runtime_settings::RuntimeSettings;
use crate::snapshot_store::SnapshotStore;

pub const COOKIE: &str = "gravoxy_session";
pub const CSRF_HEADER: &str = "x-csrf-token";
const BODY_LIMIT: usize = 256 * 1024;

pub type Resolver = Arc<dyn Fn(&str) -> Vec<std::net::IpAddr> + Send + Sync>;

/// Shared handler state.
#[derive(Clone)]
pub struct AppState {
    pub db: Connection,
    pub snapshots: Arc<SnapshotStore>,
    pub runtime_policy: Arc<RuntimePolicy>,
    pub tls_dir: PathBuf,
    pub secrets_dir: PathBuf,
    pub resolver: Resolver,
    pub cookie_secure: crate::config::CookieSecureMode,
    pub admin_is_loopback: bool,
    pub bootstrap_token: Option<Arc<String>>,
    pub tls_cache: Arc<crate::tls_listener::CertificateCache>,
    pub challenges: ChallengeRegistry,
    pub logs: LogSink,
    pub analytics: AnalyticsSink,
    pub runtime_settings: Arc<RuntimeSettings>,
    pub geo: Arc<GeoResolver>,
    pub streams: Arc<StreamSupervisor>,
    pub admin_addr: String,
    pub proxy_addr: String,
    pub proxy_tls_addr: Option<String>,
}

impl AppState {
    /// Assemble state from configuration.
    #[allow(clippy::too_many_arguments)]
    pub fn from_config(
        config: &Config,
        db: Connection,
        snapshots: Arc<SnapshotStore>,
        tls_cache: Arc<crate::tls_listener::CertificateCache>,
        challenges: ChallengeRegistry,
        logs: LogSink,
        analytics: AnalyticsSink,
        runtime_settings: Arc<RuntimeSettings>,
        runtime_policy: Arc<RuntimePolicy>,
        geo: Arc<GeoResolver>,
        streams: Arc<StreamSupervisor>,
    ) -> Self {
        Self {
            db,
            snapshots,
            runtime_policy,
            tls_dir: config.tls_dir(),
            secrets_dir: config.secrets_dir(),
            resolver: Arc::new(|host: &str| {
                use std::net::ToSocketAddrs;
                (host, 0u16)
                    .to_socket_addrs()
                    .map(|iter| iter.map(|addr| addr.ip()).collect())
                    .unwrap_or_default()
            }),
            cookie_secure: config.cookie_secure,
            admin_is_loopback: config.admin_addr.ip().is_loopback(),
            bootstrap_token: config.bootstrap_token.clone().map(Arc::new),
            tls_cache,
            challenges,
            logs,
            analytics,
            runtime_settings,
            geo,
            streams,
            admin_addr: config.admin_addr.to_string(),
            proxy_addr: config.proxy_addr.to_string(),
            proxy_tls_addr: config.proxy_tls_addr.map(|addr| addr.to_string()),
        }
    }
}

/// Build the admin router.
pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/api/status", get(status::status))
        .route("/api/bootstrap", get(status::bootstrap_state).post(auth::bootstrap))
        .route("/api/session", get(auth::current_session).post(auth::login).delete(auth::logout))
        .route("/api/session/password", post(account::change_password))
        .route("/api/session/sessions", get(account::list_sessions))
        .route("/api/session/logout-others", post(account::logout_others))
        .route("/api/backup/export", get(backup::export))
        .route("/api/backup/import", post(backup::import))
        .route("/api/dashboard", get(dashboard::summary))
        .route("/api/analytics/overview", get(analytics::overview))
        .route("/api/analytics/events", get(analytics::events))
        .route("/api/analytics/export", get(analytics::export))
        .route("/api/proxy-hosts", get(hosts::list_hosts))
        .route("/api/access-lists", get(access_lists::list).post(access_lists::create))
        .route(
            "/api/access-lists/{id}",
            put(access_lists::update).delete(access_lists::remove),
        )
        .route(
            "/api/certificates",
            get(certificates::list_certs).post(certificates::import_cert),
        )
        .route(
            "/api/certificates/letsencrypt",
            post(certificates::issue_letsencrypt),
        )
        .route(
            "/api/certificates/cloudflare-origin",
            post(certificates::issue_cloudflare_origin),
        )
        .route("/api/certificates/{id}/revoke", post(certificates::revoke_cert))
        .route(
            "/api/credentials",
            get(credentials::list).post(credentials::create),
        )
        .route("/api/credentials/{id}", axum::routing::delete(credentials::remove))
        .route(
            "/api/users",
            get(users::list).post(users::create),
        )
        .route(
            "/api/users/{id}",
            patch(users::update).delete(users::remove),
        )
        .route("/api/users/{id}/password", post(users::set_password))
        .route(
            "/api/revisions",
            get(revisions::list_revisions).post(revisions::create_revision),
        )
        .route("/api/revisions/validate", post(revisions::validate_revision))
        .route("/api/revisions/{id}", get(revisions::show_revision))
        .route("/api/revisions/{id}/activate", post(revisions::activate))
        .route("/api/revisions/{id}/rollback", post(revisions::rollback))
        .route("/api/audit-events", get(audit::list_audit))
        .route("/api/logs", get(logs::list))
        .route("/api/settings", get(settings::get).put(settings::update))
        .route(
            "/api/settings/policy",
            put(settings::update_policy).delete(settings::reset_policy),
        )
        .route("/api/settings/bootstrap-token", post(settings::generate_bootstrap_token))
        .layer(axum::middleware::from_fn_with_state(state.clone(), origin::origin_guard))
        .layer(axum::extract::DefaultBodyLimit::max(BODY_LIMIT))
        .layer(axum::middleware::from_fn(origin::security_headers))
        .with_state(state)
}

/// HTTP rendering of a domain rejection.
pub struct ApiError(pub Error);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status =
            StatusCode::from_u16(self.0.code.status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        (status, Json(&self.0)).into_response()
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(err: anyhow::Error) -> Self {
        tracing::error!(error = %err, "unhandled API error");
        Self(Error::new(
            Code::Internal,
            "the request could not be completed",
        ))
    }
}

impl From<Error> for ApiError {
    fn from(err: Error) -> Self {
        Self(err)
    }
}

pub(crate) fn internal(err: anyhow::Error) -> ApiError {
    tracing::error!(error = %err, "store operation failed");
    ApiError(Error::new(
        Code::Internal,
        "the request could not be completed",
    ))
}

pub(crate) fn new_correlation() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 8];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    hex::encode(bytes)
}

pub(crate) fn correlated(mut err: Error, correlation: &str) -> ApiError {
    if err.correlation.is_empty() {
        err = err.with_correlation(correlation);
    }
    ApiError(err)
}
