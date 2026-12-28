//! Non-blocking proxy access analytics pipeline, GeoIP resolver, and queries.

pub mod events;
pub mod geo;
pub mod privacy;
pub mod query;
pub mod raw;
pub mod schema;
#[cfg(test)]
mod tests;
pub mod types;
pub mod ua;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use libsql::Connection;
use time::OffsetDateTime;
use tokio::sync::mpsc;

use crate::runtime_settings::RuntimeSettings;
use geo::GeoResolver;
use raw::RawAccessEvent;

const CHANNEL_CAPACITY: usize = 4096;
const BATCH_SIZE: usize = 100;
const FLUSH_INTERVAL: Duration = Duration::from_millis(500);
const PRUNE_INTERVAL: Duration = Duration::from_secs(3600);

/// One structured, already-redacted proxy access event ready for persistence.
#[derive(Debug, Clone)]
pub struct AccessEvent {
    pub ts: i64,
    pub created_at: String,
    pub client_ip: String,
    pub ip_scope: &'static str,
    pub country: Option<String>,
    pub city: Option<String>,
    pub asn: Option<u32>,
    pub asn_org: Option<String>,
    pub actor: String,
    pub host: String,
    pub method: String,
    pub path: String,
    pub query_redacted: Option<String>,
    pub status: u16,
    pub outcome: &'static str,
    pub scheme: &'static str,
    pub upstream: Option<String>,
    pub latency_ms: i64,
    pub resp_bytes: i64,
    pub origin: Option<String>,
    pub referer_host: Option<String>,
    pub referer: Option<String>,
    pub user_agent: Option<String>,
    pub agent_kind: &'static str,
    pub agent_name: &'static str,
    pub os_name: &'static str,
    pub acl_id: Option<String>,
}

/// Non-blocking sink fed by the proxy listener and drained by a batch worker.
#[derive(Clone)]
pub struct AnalyticsSink {
    tx: Option<mpsc::Sender<RawAccessEvent>>,
    dropped: Arc<AtomicU64>,
}

impl Default for AnalyticsSink {
    fn default() -> Self {
        Self {
            tx: None,
            dropped: Arc::new(AtomicU64::new(0)),
        }
    }
}

impl AnalyticsSink {
    /// Start a background batch writer and periodic retention pruner backed by libSQL.
    pub fn spawn(conn: Connection, settings: Arc<RuntimeSettings>, geo: Arc<GeoResolver>) -> Self {
        let (tx, rx) = mpsc::channel::<RawAccessEvent>(CHANNEL_CAPACITY);
        tokio::spawn(run_writer(conn, rx, settings, geo));
        Self {
            tx: Some(tx),
            dropped: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Reserve a bounded channel slot before constructing the raw event so a full
    /// channel never wastes CPU allocating and discarding telemetry records.
    pub fn record_with<F: FnOnce() -> RawAccessEvent>(&self, build: F) {
        let Some(tx) = &self.tx else { return };
        match tx.try_reserve() {
            Ok(permit) => permit.send(build()),
            Err(_) => {
                self.dropped.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    /// Count of events dropped because the bounded channel was saturated.
    pub fn dropped_count(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
}

async fn run_writer(
    conn: Connection,
    mut rx: mpsc::Receiver<RawAccessEvent>,
    settings: Arc<RuntimeSettings>,
    geo: Arc<GeoResolver>,
) {
    let mut batch: Vec<AccessEvent> = Vec::with_capacity(BATCH_SIZE);
    let mut flush_tick = tokio::time::interval(FLUSH_INTERVAL);
    let mut prune_tick = tokio::time::interval(PRUNE_INTERVAL);
    flush_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    prune_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        tokio::select! {
            maybe = rx.recv() => {
                match maybe {
                    Some(raw) => {
                        batch.push(raw.into_access_event(&geo));
                        if batch.len() >= BATCH_SIZE {
                            flush_batch(&conn, &mut batch).await;
                        }
                    }
                    None => {
                        flush_batch(&conn, &mut batch).await;
                        return;
                    }
                }
            }
            _ = flush_tick.tick() => {
                flush_batch(&conn, &mut batch).await;
            }
            _ = prune_tick.tick() => {
                let days = settings.log_retention_days();
                if let Err(err) = prune_older_than(&conn, days).await {
                    tracing::warn!(error = %err, days, "analytics retention prune failed");
                }
            }
        }
    }
}

/// Persist a batch of events inside a single SQLite transaction.
pub async fn flush_batch(conn: &Connection, batch: &mut Vec<AccessEvent>) {
    if batch.is_empty() {
        return;
    }
    let tx = match conn.transaction().await {
        Ok(tx) => tx,
        Err(err) => {
            tracing::warn!(error = %err, count = batch.len(), "analytics tx begin failed");
            batch.clear();
            return;
        }
    };

    for mut ev in batch.drain(..) {
        if ev.created_at.is_empty() {
            ev.created_at = OffsetDateTime::from_unix_timestamp(ev.ts)
                .unwrap_or(OffsetDateTime::UNIX_EPOCH)
                .format(&time::format_description::well_known::Rfc3339)
                .unwrap_or_default();
        }
        let res = tx
            .execute(
                "INSERT INTO access_events (
                    ts, created_at, client_ip, ip_scope, country, city, asn, asn_org,
                    actor, host, method, path, query_redacted, status, outcome, scheme,
                    upstream, latency_ms, resp_bytes, origin, referer_host, referer,
                    user_agent, agent_kind, agent_name, os_name, acl_id
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8,
                    ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                    ?17, ?18, ?19, ?20, ?21, ?22,
                    ?23, ?24, ?25, ?26, ?27
                 )",
                libsql::params![
                    ev.ts,
                    ev.created_at,
                    ev.client_ip,
                    ev.ip_scope,
                    ev.country,
                    ev.city,
                    ev.asn.map(i64::from),
                    ev.asn_org,
                    ev.actor,
                    ev.host,
                    ev.method,
                    ev.path,
                    ev.query_redacted,
                    i64::from(ev.status),
                    ev.outcome,
                    ev.scheme,
                    ev.upstream,
                    ev.latency_ms,
                    ev.resp_bytes,
                    ev.origin,
                    ev.referer_host,
                    ev.referer,
                    ev.user_agent,
                    ev.agent_kind,
                    ev.agent_name,
                    ev.os_name,
                    ev.acl_id
                ],
            )
            .await;
        if let Err(err) = res {
            tracing::debug!(error = %err, "analytics event insert failed");
        }
    }

    if let Err(err) = tx.commit().await {
        tracing::warn!(error = %err, "analytics batch commit failed");
    }
}

/// Delete access events older than `retention_days`.
pub async fn prune_older_than(conn: &Connection, retention_days: u16) -> anyhow::Result<u64> {
    let cutoff = OffsetDateTime::now_utc().unix_timestamp()
        - i64::from(retention_days.clamp(1, 365)) * 86_400;
    let deleted = conn
        .execute(
            "DELETE FROM access_events WHERE ts < ?1",
            libsql::params![cutoff],
        )
        .await?;
    Ok(deleted)
}
