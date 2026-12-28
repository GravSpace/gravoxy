//! Pingora `Server` bootstrap, cgroup-aware worker sizing, and Axum control-plane service.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use async_trait::async_trait;
use pingora::listeners::tls::TlsSettings;
use pingora::listeners::TcpSocketOptions;
use pingora::proxy::http_proxy_service;
use pingora::server::configuration::{Opt, ServerConf};
use pingora::server::{Server, ShutdownWatch};
use pingora::services::background::{background_service, BackgroundService};
use pingora::tls::ssl::SslSessionCacheMode;

use crate::acme;
use crate::auth;
use crate::config::Config;
use crate::proxy::health_check;
use crate::proxy::log_sink::LogSink;
use crate::proxy::stream::StreamSupervisor;
use crate::proxy::ProxyState;
use crate::tls_listener::SniResolver;

use super::GravoxyProxy;

/// Background tasks hosted on a dedicated Tokio runtime coordinated with Pingora shutdown.
pub struct ControlPlaneHandles {
    pub admin_addr: SocketAddr,
    pub app: axum::extract::connect_info::IntoMakeServiceWithConnectInfo<axum::Router, SocketAddr>,
    pub db: libsql::Connection,
    pub config: Config,
    pub snapshots: Arc<crate::snapshot_store::SnapshotStore>,
    pub tls_cache: Arc<crate::tls_listener::CertificateCache>,
    pub challenges: acme::ChallengeRegistry,
    pub lb: Arc<crate::proxy::load_balancer::LbRuntime>,
    pub rate_limiter: Arc<crate::proxy::rate_limit::RateLimiter>,
    pub dns_cache: Arc<crate::proxy::dns_cache::DnsCache>,
    pub runtime_policy: Arc<crate::runtime_policy::RuntimePolicy>,
    pub logs: LogSink,
    pub streams: Arc<StreamSupervisor>,
}

struct ControlPlaneService {
    handles: std::sync::Mutex<Option<ControlPlaneHandles>>,
}

#[async_trait]
impl BackgroundService for ControlPlaneService {
    async fn start(&self, mut shutdown: ShutdownWatch) {
        let Some(h) = self.handles.lock().ok().and_then(|mut g| g.take()) else {
            return;
        };

        if let Some(active_snap) = h.snapshots.current() {
            h.streams.reconcile(
                active_snap.streams.clone(),
                Arc::clone(&h.runtime_policy),
                h.logs.clone(),
            );
        }

        acme::spawn_renewal_scheduler(
            h.db.clone(),
            h.config.tls_dir(),
            h.config.secrets_dir(),
            h.challenges,
            h.tls_cache,
        );
        health_check::spawn_health_checker(
            Arc::clone(&h.snapshots),
            Arc::clone(&h.runtime_policy),
            Arc::clone(&h.lb),
            h.logs,
        );
        spawn_housekeeping(h.db, h.rate_limiter, h.dns_cache, h.runtime_policy);

        let listener = match tokio::net::TcpListener::bind(h.admin_addr).await {
            Ok(l) => l,
            Err(err) => {
                tracing::error!(error = %err, addr = %h.admin_addr, "admin listener bind failed");
                return;
            }
        };
        tracing::info!(addr = %h.admin_addr, "admin listener ready");

        let mut shutdown_rx = shutdown.clone();
        let serve = axum::serve(listener, h.app).with_graceful_shutdown(async move {
            let _ = shutdown_rx.changed().await;
            tracing::info!("admin listener shutting down");
        });

        tokio::select! {
            res = serve => {
                if let Err(err) = res {
                    tracing::error!(error = %err, "admin listener exited with error");
                }
            }
            _ = shutdown.changed() => {}
        }
        h.streams.shutdown();
    }
}

fn spawn_housekeeping(
    db: libsql::Connection,
    rate_limiter: Arc<crate::proxy::rate_limit::RateLimiter>,
    dns_cache: Arc<crate::proxy::dns_cache::DnsCache>,
    runtime_policy: Arc<crate::runtime_policy::RuntimePolicy>,
) {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(3600));
        loop {
            ticker.tick().await;
            let now = time::OffsetDateTime::now_utc();
            let _ = auth::prune_stale_auth_rows(&db, now).await;
            rate_limiter.prune();
            dns_cache.prune(runtime_policy.generation());
        }
    });
}

/// Detect worker thread count honoring `GRAVOXY_WORKERS`, Linux cgroup v2 quota, and host CPUs.
pub fn resolve_worker_count(configured: Option<usize>) -> usize {
    if let Some(n) = configured.filter(|&n| n > 0) {
        return n;
    }
    let host_cpus = std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(2);
    cgroup_cpu_limit()
        .map(|limit| limit.min(host_cpus))
        .unwrap_or(host_cpus)
        .max(1)
}

fn cgroup_cpu_limit() -> Option<usize> {
    let raw = std::fs::read_to_string("/sys/fs/cgroup/cpu.max").ok()?;
    let mut parts = raw.split_whitespace();
    let quota: f64 = parts.next()?.parse().ok()?;
    let period: f64 = parts.next()?.parse().ok()?;
    if quota <= 0.0 || period <= 0.0 {
        return None;
    }
    let cpus = (quota / period).ceil() as usize;
    (cpus >= 1).then_some(cpus)
}

/// Build and run the Pingora server forever (handles SIGTERM/SIGINT gracefully).
pub fn run(
    config: &Config,
    proxy_state: ProxyState,
    sni: Arc<SniResolver>,
    control_plane: ControlPlaneHandles,
) -> Result<()> {
    let workers = resolve_worker_count(config.workers);
    let conf = ServerConf {
        threads: workers,
        listener_tasks_per_fd: workers,
        work_stealing: config.work_stealing,
        upstream_keepalive_pool_size: config.upstream_pool_size,
        grace_period_seconds: Some(15),
        graceful_shutdown_timeout_seconds: Some(10),
        max_retries: 4,
        ..ServerConf::default()
    };
    tracing::info!(
        workers,
        listener_tasks_per_fd = workers,
        work_stealing = config.work_stealing,
        pool_size = config.upstream_pool_size,
        dns_ttl_secs = config.dns_cache_ttl_secs,
        proxy_http = %config.proxy_addr,
        proxy_tls = ?config.proxy_tls_addr,
        "starting pingora data plane"
    );

    let mut server = Server::new_with_opt_and_conf(Opt::default(), conf);
    server.bootstrap();

    let mut proxy_svc = http_proxy_service(&server.configuration, GravoxyProxy { state: proxy_state });
    let mut tcp_opts = TcpSocketOptions::default();
    #[cfg(unix)]
    {
        tcp_opts.so_reuseport = Some(true);
    }
    proxy_svc.add_tcp_with_settings(&config.proxy_addr.to_string(), tcp_opts.clone());

    if let Some(tls_addr) = config.proxy_tls_addr {
        let mut tls_settings = TlsSettings::with_callbacks(Box::new((*sni).clone()))
            .context("configure Pingora OpenSSL dynamic SNI listener")?;
        tls_settings.set_session_cache_mode(SslSessionCacheMode::SERVER);
        tls_settings.set_session_cache_size(16_384);
        tls_settings
            .set_session_id_context(b"gravoxy-tls")
            .context("set OpenSSL session id context")?;
        tls_settings.enable_h2();
        proxy_svc.add_tls_with_settings(&tls_addr.to_string(), Some(tcp_opts), tls_settings);
    }

    let bg = background_service(
        "control-plane",
        ControlPlaneService {
            handles: std::sync::Mutex::new(Some(control_plane)),
        },
    );

    server.add_service(proxy_svc);
    server.add_service(bg);
    server.run_forever();
}
