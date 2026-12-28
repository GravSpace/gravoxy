//! Gravoxy server.
//!
//! Two listeners, two trust levels:
//! - Admin on loopback: SPA and `/api/*`.
//! - Proxy on the public address: routing from the last committed snapshot.

use std::sync::Arc;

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
mod runtime_settings;
mod seed;
mod snapshot_store;
mod store;
mod tls;
mod tls_listener;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let config = config::Config::from_env().context("read configuration")?;
    tracing::info!(
        admin = %config.admin_addr,
        proxy = %config.proxy_addr,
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
    let seed_cli = std::env::args().any(|arg| arg == "--seed-demo");
    if seed_cli {
        let report = seed::seed_demo(&conn, &geo, None).await?;
        tracing::info!(
            access_events = report.access_events,
            audit_events = report.audit_events,
            access_lists = report.access_lists,
            "demo seed completed"
        );
        return Ok(());
    }
    let logs = proxy::log_sink::LogSink::with_dir(config.logs_dir());
    let initial_settings = store::settings::load_settings(&conn).await.unwrap_or_default();
    let runtime_settings = Arc::new(runtime_settings::RuntimeSettings::from_settings(&initial_settings));
    let trusted_proxies = Arc::new(config.trusted_proxies.clone());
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
    let analytics = analytics::AnalyticsSink::spawn(conn.clone(), Arc::clone(&runtime_settings));
    let streams = Arc::new(proxy::stream::StreamSupervisor::default());
    let lb = Arc::new(proxy::load_balancer::LbRuntime::default());

    if let Some(active_snap) = snapshots.current() {
        streams.reconcile(
            active_snap.streams.clone(),
            Arc::new(config.upstream_policy.clone()),
            logs.clone(),
        );
    }

    acme::spawn_renewal_scheduler(
        conn.clone(),
        config.tls_dir(),
        config.secrets_dir(),
        challenges.clone(),
        Arc::clone(&tls_cache),
    );

    let state = api::AppState::from_config(
        &config,
        conn,
        Arc::clone(&snapshots),
        Arc::clone(&tls_cache),
        challenges.clone(),
        logs.clone(),
        analytics.clone(),
        Arc::clone(&runtime_settings),
        Arc::clone(&trusted_proxies),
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

    let app = app.into_make_service_with_connect_info::<std::net::SocketAddr>();
    let listener = tokio::net::TcpListener::bind(config.admin_addr)
        .await
        .with_context(|| format!("bind admin listener {}", config.admin_addr))?;
    tracing::info!(addr = %config.admin_addr, "admin listener ready");

    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let sni = Arc::new(tls_listener::SniResolver::new(
        Arc::clone(&snapshots),
        config.tls_dir(),
        Arc::clone(&tls_cache),
    ));
    let proxy_state = proxy::ProxyState {
        snapshots: Arc::clone(&snapshots),
        policy: Arc::new(config.upstream_policy.clone()),
        tls: Some(sni),
        challenges,
        lb,
        logs,
        analytics,
        runtime_settings,
        trusted_proxies,
        geo,
    };
    let proxy_handle = tokio::spawn(proxy::serve(config.proxy_addr, proxy_state, shutdown_rx));

    let admin_result = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .context("admin listener");

    let _ = shutdown_tx.send(true);
    streams.shutdown();
    if let Ok(Err(err)) = proxy_handle.await {
        tracing::error!(error = %err, "proxy listener failed");
    }

    admin_result
}

async fn shutdown_signal() {
    let ctrl_c = async {
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut stream) => {
                stream.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    tracing::info!("shutdown signal received; finishing in-flight requests");
}
