//! Active host and stream listing from the serving snapshot.

use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use gravoxy_core::load_balance::LoadBalanceConfig;
use gravoxy_core::routing::{HostType, RedirectConfig};
use serde::Serialize;

use super::auth::require_session;
use super::AppState;

#[derive(Serialize)]
struct HostView {
    hostname: String,
    host_type: HostType,
    upstream: String,
    load_balance: Option<LoadBalanceConfig>,
    redirect: Option<RedirectConfig>,
    access_list: Option<String>,
    websockets: bool,
    block_exploits: bool,
    enabled: bool,
    force_https: bool,
    hsts: bool,
    certificate: Option<String>,
    custom_config: Option<String>,
    from_revision: String,
}

/// Hosts and streams currently in the routing snapshot.
pub async fn list_hosts(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(err) = require_session(&state, &Method::GET, &headers).await {
        return err.into_response();
    }

    let serving = state.snapshots.current();
    let (serving_id, hosts, streams) = match &serving {
        Some(snapshot) => (
            Some(snapshot.revision.to_string()),
            snapshot
                .routes
                .values()
                .map(|route| HostView {
                    hostname: route.hostname.to_string(),
                    host_type: route.host_type,
                    upstream: if route.upstream_host.is_empty() {
                        String::new()
                    } else {
                        route.upstream().to_string()
                    },
                    load_balance: route.load_balance.clone(),
                    redirect: route.redirect.clone(),
                    access_list: route.access_list.as_ref().map(ToString::to_string),
                    websockets: route.websockets,
                    block_exploits: route.block_exploits,
                    enabled: true,
                    force_https: route.force_https,
                    hsts: route.hsts,
                    certificate: route.certificate.as_ref().map(ToString::to_string),
                    custom_config: route.custom_config.clone(),
                    from_revision: snapshot.revision.to_string(),
                })
                .collect(),
            snapshot.streams.clone(),
        ),
        None => (None, Vec::new(), Vec::new()),
    };

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "serving_revision": serving_id,
            "hosts": hosts,
            "streams": streams,
        })),
    )
        .into_response()
}
