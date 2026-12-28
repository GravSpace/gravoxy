//! Gravoxy server.
//!
//! Two listeners, two trust levels:
//! - Admin on loopback (axum inside Pingora background service): SPA and `/api/*`.
//! - Proxy on the public address (Pingora HTTP/TLS data plane): routing from the
//!   last committed snapshot with upstream keep-alive pooling and DNS caching.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use tracing_subscriber::EnvFilter;

mod acme;
mod analytics;
mod api;
mod auth;
mod bootstrap;
mod config;
mod db;
mod proxy;
mod runtime_policy;
mod runtime_settings;
mod seed;
mod snapshot_store;
mod store;
mod tls;
mod tls_listener;

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    if std::env::args().any(|arg| arg == "--generate-bootstrap-token") {
        println!("{}", auth::generate_bootstrap_token());
        return Ok(());
    }

    let init_rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("build startup tokio runtime")?;
    let (config, proxy_state, sni, control_plane) = init_rt.block_on(bootstrap_app())?;
    drop(init_rt);

    if let Some((cp, config)) = control_plane.zip(Some(config)) {
        proxy::pingora::run(&config, proxy_state, sni, cp)?;
    }
    Ok(())
}

type BootstrapBundle = (
    config::Config,
    proxy::ProxyState,
    Arc<tls_listener::SniResolver>,
    Option<proxy::pingora::server::ControlPlaneHandles>,
);

async fn bootstrap_app() -> Result<BootstrapBundle> {
    let mut config = config::Config::from_env().context("read configuration")?;
    tracing::info!(
        admin = %config.admin_addr,
        proxy = %config.proxy_addr,
        proxy_tls = ?config.proxy_tls_addr,
        data = %config.data_dir.display(),
        "gravoxy starting"
    );

    tokio::fs::create_dir_all(&config.data_dir)
        .await
        .with_context(|| format!("create data directory {}", config.data_dir.display()))?;

    let database = libsql::Builder::new_local(config.database_path())
        .build()
        .await
        .context("open libSQL database")?;
    let conn = database.connect().context("connect to database")?;
    db::migrate(&conn).await?;
    if let Err(err) = acme::purge_revoked_material(&conn, &config.tls_dir()).await {
        tracing::warn!(error = %err, "failed to purge revoked certificate material");
    }

    if config.bootstrap_token.is_none()
        && config.bootstrap_auto_token
        && !bootstrap::admin_exists(&conn).await.unwrap_or(true)
    {
        let token = auth::generate_bootstrap_token();
        tracing::warn!(bootstrap_token = %token, "generated one-time bootstrap token (set X-Bootstrap-Token to complete initial setup)");
        config.bootstrap_token = Some(token);
    }

    let (snapshots, warning) = snapshot_store::SnapshotStore::open(&config.snapshot_dir())?;
    if let Some(reason) = warning {
        tracing::error!(%reason, "snapshot rejected; proxy readiness is false");
    }
    let snapshots = Arc::new(snapshots);
    tracing::info!(ready = snapshots.is_ready(), "snapshot state loaded");

    let tls_cache = Arc::new(tls_listener::CertificateCache::default());
    let challenges = acme::ChallengeRegistry::default();
    let geo = Arc::new(analytics::geo::GeoResolver::open(
        config.geoip_city_path.as_deref(),
        config.geoip_asn_path.as_deref(),
    ));
    let sni = Arc::new(tls_listener::SniResolver::new(
        Arc::clone(&snapshots),
        config.tls_dir(),
        Arc::clone(&tls_cache),
    ));

    if std::env::args().any(|arg| arg == "--seed-demo") {
        let report = seed::seed_demo(&conn, &geo, None).await?;
        tracing::info!(
            access_events = report.access_events,
            audit_events = report.audit_events,
            access_lists = report.access_lists,
            "demo seed completed"
        );
        let dummy = make_dummy_state(snapshots, challenges, geo, &config, conn).await?;
        return Ok((config, dummy, sni, None));
    }

    let logs = proxy::log_sink::LogSink::with_dir(config.logs_dir());
    let initial_settings = store::settings::load_settings(&conn).await.unwrap_or_default();
    let runtime_settings = Arc::new(runtime_settings::RuntimeSettings::from_settings(&initial_settings));
    let saved_policy = store::policy::load_policy_override(&conn)
        .await
        .unwrap_or_else(|err| {
            tracing::warn!(error = %err, "failed to load stored network policy override; using env defaults");
            None
        });
    let runtime_policy = Arc::new(runtime_policy::RuntimePolicy::new(&config, saved_policy));
    if std::env::var("GRAVOXY_SEED_DEMO").as_deref() == Ok("1") {
        let report = seed::seed_demo(&conn, &geo, Some(&logs)).await?;
        tracing::info!(
            access_events = report.access_events,
            audit_events = report.audit_events,
            access_lists = report.access_lists,
            logs = report.logs,
            "demo seed applied on startup"
        );
    }

    let analytics = analytics::AnalyticsSink::spawn(
        conn.clone(),
        Arc::clone(&runtime_settings),
        Arc::clone(&geo),
    );
    let streams = Arc::new(proxy::stream::StreamSupervisor::default());
    let lb = Arc::new(proxy::load_balancer::LbRuntime::default());
    let dns_cache = Arc::new(proxy::dns_cache::DnsCache::new(Duration::from_secs(
        config.dns_cache_ttl_secs,
    )));
    let rate_limiter = Arc::new(proxy::rate_limit::RateLimiter::default());

    let state = api::AppState::from_config(
        &config,
        conn.clone(),
        Arc::clone(&snapshots),
        Arc::clone(&tls_cache),
        challenges.clone(),
        logs.clone(),
        analytics.clone(),
        Arc::clone(&runtime_settings),
        Arc::clone(&runtime_policy),
        Arc::clone(&geo),
        Arc::clone(&streams),
    );
    let admin = api::router(state);
    let static_dir = config::static_dir(&config.data_dir);
    let app = if static_dir.exists() {
        tracing::info!(dir = %static_dir.display(), "serving SPA");
        admin.fallback_service(tower_http::services::ServeDir::new(&static_dir))
    } else {
        tracing::warn!(
            dir = %static_dir.display(),
            "SPA build not found; API only. Run `npm run build` in web/ or set GRAVOXY_STATIC_DIR"
        );
        admin
    };
    let app = app
        .layer(axum::middleware::from_fn(api::origin::security_headers))
        .into_make_service_with_connect_info::<std::net::SocketAddr>();

    let proxy_state = proxy::ProxyState {
        snapshots: Arc::clone(&snapshots),
        challenges: challenges.clone(),
        lb: Arc::clone(&lb),
        dns_cache: Arc::clone(&dns_cache),
        rate_limiter: Arc::clone(&rate_limiter),
        logs: logs.clone(),
        analytics,
        runtime_settings,
        runtime_policy: Arc::clone(&runtime_policy),
    };

    let control_plane = proxy::pingora::server::ControlPlaneHandles {
        admin_addr: config.admin_addr,
        app,
        db: conn,
        config: config.clone(),
        snapshots,
        tls_cache,
        challenges,
        lb,
        rate_limiter,
        dns_cache,
        runtime_policy,
        logs,
        streams,
    };
    Ok((config, proxy_state, sni, Some(control_plane)))
}

async fn make_dummy_state(
    snapshots: Arc<snapshot_store::SnapshotStore>,
    challenges: acme::ChallengeRegistry,
    geo: Arc<analytics::geo::GeoResolver>,
    config: &config::Config,
    conn: libsql::Connection,
) -> Result<proxy::ProxyState> {
    let runtime_settings = Arc::new(runtime_settings::RuntimeSettings::default());
    let runtime_policy = Arc::new(runtime_policy::RuntimePolicy::new(config, None));
    Ok(proxy::ProxyState {
        snapshots,
        challenges,
        lb: Arc::new(proxy::load_balancer::LbRuntime::default()),
        dns_cache: Arc::new(proxy::dns_cache::DnsCache::default()),
        rate_limiter: Arc::new(proxy::rate_limit::RateLimiter::default()),
        logs: proxy::log_sink::LogSink::default(),
        analytics: analytics::AnalyticsSink::spawn(
            conn,
            Arc::clone(&runtime_settings),
            Arc::clone(&geo),
        ),
        runtime_settings,
        runtime_policy,
    })
}
