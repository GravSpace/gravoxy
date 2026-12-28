//! Background active TCP health checks for Load Balance upstream pools.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use tokio::net::TcpStream;

use crate::runtime_policy::RuntimePolicy;
use crate::snapshot_store::SnapshotStore;

use super::dns_cache::resolve_and_check;
use super::load_balancer::LbRuntime;
use super::log_sink::LogSink;

const PROBE_INTERVAL: Duration = Duration::from_secs(30);
const PROBE_TIMEOUT: Duration = Duration::from_secs(3);

/// Spawn a lightweight background TCP probe loop for every active load-balanced target.
pub fn spawn_health_checker(
    snapshots: Arc<SnapshotStore>,
    runtime_policy: Arc<RuntimePolicy>,
    lb: Arc<LbRuntime>,
    logs: LogSink,
) {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(PROBE_INTERVAL);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            probe_once(&snapshots, &runtime_policy, &lb, &logs).await;
        }
    });
}

async fn probe_once(
    snapshots: &SnapshotStore,
    runtime_policy: &RuntimePolicy,
    lb: &LbRuntime,
    logs: &LogSink,
) {
    let Some(snapshot) = snapshots.current() else {
        return;
    };
    let policy = runtime_policy.upstream_policy();
    let mut seen = HashSet::new();

    for route in snapshot.routes.values() {
        let Some(lb_cfg) = &route.load_balance else {
            continue;
        };
        for target in &lb_cfg.targets {
            let authority = target.upstream.authority();
            if !seen.insert(authority.clone()) {
                continue;
            }
            let ok = match resolve_and_check(&policy, &target.upstream.host, target.upstream.port).await {
                Ok(addrs) => match addrs.first() {
                    Some(&addr) => tokio::time::timeout(PROBE_TIMEOUT, TcpStream::connect(addr))
                        .await
                        .is_ok_and(|res| res.is_ok()),
                    None => false,
                },
                Err(_) => false,
            };
            if ok {
                lb.clear_failed(&authority);
            } else {
                lb.mark_failed(&authority, lb_cfg.fail_cooldown_secs.max(30));
                logs.record(
                    "health",
                    "warn",
                    &format!("upstream health probe failed for {authority}"),
                );
            }
        }
    }
}
