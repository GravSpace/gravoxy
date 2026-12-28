//! Opt-in, idempotent demo seed data for local UI preview.
//!
//! Activated explicitly via `--seed-demo` or `GRAVOXY_SEED_DEMO=1`.
//! Never creates admin users, passwords, private keys, or active snapshots (SEC-01).

mod fixtures;

use std::net::IpAddr;

use anyhow::{Context, Result};
use gravoxy_core::access_list::{AccessList, IpAction, IpRule};
use gravoxy_core::ids::AccessListId;
use libsql::Connection;
use time::{Duration, OffsetDateTime};

use crate::analytics::geo::GeoResolver;
use crate::analytics::privacy::{classify_ip_scope, extract_referer_host};
use crate::analytics::ua::parse_user_agent;
use crate::analytics::{flush_batch, AccessEvent};
use crate::proxy::log_sink::LogSink;
use crate::store::ts;

use fixtures::{
    AUDIT_FIXTURES, DEMO_ACL_OFFICE, DEMO_ACL_STAGING, HOSTS, IPS, NORMAL_PATHS, PROBE_PATHS,
    REFERERS, RUNTIME_LOG_FIXTURES, USER_AGENTS,
};

/// Summary counts written by [`seed_demo`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SeedReport {
    pub access_events: usize,
    pub audit_events: usize,
    pub access_lists: usize,
    pub logs: usize,
}

struct RollOutcome<'a> {
    method: &'static str,
    path: &'static str,
    query_redacted: Option<&'static str>,
    status: u16,
    outcome: &'static str,
    scheme: &'static str,
    actor: &'static str,
    upstream: Option<&'a str>,
    acl_id: Option<&'static str>,
    latency_ms: i64,
    resp_bytes: i64,
}

/// Seed idempotent demo rows into `conn` (and optional in-memory runtime `logs`).
pub async fn seed_demo(
    conn: &Connection,
    geo: &GeoResolver,
    logs: Option<&LogSink>,
) -> Result<SeedReport> {
    let _ = conn.execute("PRAGMA busy_timeout = 5000", ()).await;
    let now = OffsetDateTime::now_utc();
    Ok(SeedReport {
        access_events: seed_access_events(conn, geo, now).await?,
        audit_events: seed_audit_events(conn, now).await?,
        access_lists: seed_access_lists(conn, now).await?,
        logs: logs.map(seed_runtime_logs).unwrap_or(0),
    })
}

async fn seed_access_events(
    conn: &Connection,
    geo: &GeoResolver,
    now: OffsetDateTime,
) -> Result<usize> {
    let mut rows = conn
        .query("SELECT COUNT(*) FROM access_events", ())
        .await
        .context("count access_events")?;
    let existing: i64 = match rows.next().await? {
        Some(row) => row.get(0)?,
        None => 0,
    };
    if existing > 0 {
        return Ok(0);
    }

    let mut events = build_demo_events(geo, now);
    let total = events.len();
    for chunk in events.chunks_mut(100) {
        let mut batch = chunk.to_vec();
        flush_batch(conn, &mut batch).await;
    }
    Ok(total)
}

fn build_demo_events(geo: &GeoResolver, now: OffsetDateTime) -> Vec<AccessEvent> {
    // Spread across 4 windows so 1h, 24h, 7d, and 30d views all show dense bars & deltas.
    let windows: &[(usize, i64, i64)] = &[
        (48, 60, 58 * 60),
        (120, 60 * 60, 23 * 3600 + 50 * 60),
        (96, 86_400, 6 * 86_400 + 23 * 3600),
        (66, 7 * 86_400, 27 * 86_400),
    ];
    let mut rng = 0x5EED_6A70_CAFE_1234_u64;
    let mut out = Vec::with_capacity(330);

    for &(count, min_ago, max_ago) in windows {
        let span = (max_ago - min_ago).max(1) as u64;
        for _ in 0..count {
            let offset_secs = min_ago + (next_u64(&mut rng) % span) as i64;
            let at = now - Duration::seconds(offset_secs);
            out.push(make_event(geo, at, &mut rng));
        }
    }
    out
}

fn make_event(geo: &GeoResolver, at: OffsetDateTime, rng: &mut u64) -> AccessEvent {
    let ip_str = IPS[(next_u64(rng) as usize) % IPS.len()];
    let parsed_ip: Option<IpAddr> = ip_str.parse().ok();
    let ip_scope = parsed_ip.map(classify_ip_scope).unwrap_or("public");
    let geo_info = parsed_ip.map(|ip| geo.lookup(ip)).unwrap_or_default();

    let (host, upstream_base) = HOSTS[(next_u64(rng) as usize) % HOSTS.len()];
    let ua_opt = USER_AGENTS[(next_u64(rng) as usize) % USER_AGENTS.len()];
    let agent = parse_user_agent(ua_opt);
    let referer = REFERERS[(next_u64(rng) as usize) % REFERERS.len()];
    let referer_host = referer.and_then(extract_referer_host);
    let origin = referer_host.as_ref().map(|h| format!("https://{h}"));
    let out = classify_roll(next_u64(rng) % 100, host, upstream_base, rng);

    AccessEvent {
        ts: at.unix_timestamp(),
        created_at: ts(at).unwrap_or_default(),
        client_ip: ip_str.to_string(),
        ip_scope,
        country: geo_info.country,
        city: geo_info.city,
        asn: geo_info.asn,
        asn_org: geo_info.asn_org,
        actor: out.actor.to_string(),
        host: host.to_string(),
        method: out.method.to_string(),
        path: out.path.to_string(),
        query_redacted: out.query_redacted.map(str::to_string),
        status: out.status,
        outcome: out.outcome,
        scheme: out.scheme,
        upstream: out.upstream.map(str::to_string),
        latency_ms: out.latency_ms,
        resp_bytes: out.resp_bytes,
        origin,
        referer_host,
        referer: referer.map(str::to_string),
        user_agent: ua_opt.map(str::to_string),
        agent_kind: agent.kind,
        agent_name: agent.name,
        os_name: agent.os,
        acl_id: out.acl_id.map(str::to_string),
    }
}

fn classify_roll<'a>(roll: u64, host: &str, upstream_base: &'a str, rng: &mut u64) -> RollOutcome<'a> {
    let actors = ["anonymous", "alice", "bob", "ops-bot", "ci-runner"];
    let actor = actors[(next_u64(rng) as usize) % actors.len()];
    if roll < 62 {
        let (method, path, query_redacted) = NORMAL_PATHS[(next_u64(rng) as usize) % NORMAL_PATHS.len()];
        let status = match (method, next_u64(rng) % 10) {
            ("POST", 0..=6) => 201,
            ("GET", 9) => 304,
            _ => 200,
        };
        RollOutcome {
            method, path, query_redacted, status, outcome: "proxied", scheme: "https",
            actor, upstream: Some(upstream_base), acl_id: None,
            latency_ms: 6 + (next_u64(rng) % 180) as i64,
            resp_bytes: 420 + (next_u64(rng) % 48_000) as i64,
        }
    } else if roll < 72 {
        let path = if host == "legacy.example.net" { "/docs/getting-started" } else { "/" };
        let status = if roll < 67 { 301 } else { 308 };
        RollOutcome {
            method: "GET", path, query_redacted: None, status, outcome: "redirect",
            scheme: "http", actor: "anonymous", upstream: None, acl_id: None,
            latency_ms: 2 + (next_u64(rng) % 8) as i64, resp_bytes: 0,
        }
    } else if roll < 80 {
        let path = PROBE_PATHS[(next_u64(rng) as usize) % PROBE_PATHS.len()];
        RollOutcome {
            method: "GET", path, query_redacted: None, status: 403, outcome: "blocked_exploit",
            scheme: "https", actor: "denied", upstream: None, acl_id: None,
            latency_ms: 1 + (next_u64(rng) % 5) as i64, resp_bytes: 0,
        }
    } else if roll < 86 {
        let acl = if roll % 2 == 0 { DEMO_ACL_OFFICE } else { DEMO_ACL_STAGING };
        RollOutcome {
            method: "GET", path: "/dashboard", query_redacted: None, status: 403,
            outcome: "blocked_acl", scheme: "https", actor: "denied", upstream: None,
            acl_id: Some(acl), latency_ms: 2 + (next_u64(rng) % 6) as i64, resp_bytes: 128,
        }
    } else if roll < 91 {
        RollOutcome {
            method: "GET", path: "/api/v1/profile", query_redacted: None, status: 401,
            outcome: "unauthorized", scheme: "https", actor: "unauthorized", upstream: None,
            acl_id: Some(DEMO_ACL_STAGING), latency_ms: 3 + (next_u64(rng) % 12) as i64, resp_bytes: 96,
        }
    } else if roll < 96 {
        let path = PROBE_PATHS[(next_u64(rng) as usize) % PROBE_PATHS.len()];
        RollOutcome {
            method: "GET", path, query_redacted: None, status: 404, outcome: "not_found",
            scheme: "https", actor: "anonymous", upstream: None, acl_id: None,
            latency_ms: 1 + (next_u64(rng) % 4) as i64, resp_bytes: 64,
        }
    } else {
        let status = if roll % 2 == 0 { 502 } else { 504 };
        RollOutcome {
            method: "GET", path: "/api/v1/orders", query_redacted: None, status,
            outcome: "upstream_error", scheme: "https", actor, upstream: Some(upstream_base),
            acl_id: None, latency_ms: 450 + (next_u64(rng) % 950) as i64, resp_bytes: 256,
        }
    }
}

async fn seed_audit_events(conn: &Connection, now: OffsetDateTime) -> Result<usize> {
    let mut inserted = 0usize;
    for &(id, actor, action, outcome, detail, mins_ago) in AUDIT_FIXTURES {
        let stamp = ts(now - Duration::minutes(mins_ago))?;
        let corr = format!("corr-{id}");
        let affected = conn
            .execute(
                "INSERT OR IGNORE INTO audit_events (id, correlation_id, actor, action, outcome, detail, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                libsql::params![id, corr, actor, action, outcome, detail, stamp],
            )
            .await
            .context("insert demo audit event")?;
        if affected > 0 {
            inserted += 1;
        }
    }
    Ok(inserted)
}

async fn seed_access_lists(conn: &Connection, now: OffsetDateTime) -> Result<usize> {
    let lists = [
        (
            DEMO_ACL_OFFICE,
            "Office & VPN Allowlist",
            false,
            vec![
                IpRule { action: IpAction::Allow, cidr: "10.0.0.0/8".to_string() },
                IpRule { action: IpAction::Allow, cidr: "192.168.1.0/24".to_string() },
                IpRule { action: IpAction::Deny, cidr: "0.0.0.0/0".to_string() },
            ],
        ),
        (
            DEMO_ACL_STAGING,
            "Staging Internal",
            true,
            vec![
                IpRule { action: IpAction::Allow, cidr: "172.16.0.0/12".to_string() },
                IpRule { action: IpAction::Allow, cidr: "127.0.0.1/32".to_string() },
            ],
        ),
    ];
    let stamp = ts(now)?;
    let mut inserted = 0usize;
    for (id_raw, name, satisfy_any, clients) in lists {
        let acl = AccessList {
            id: AccessListId::new(id_raw)?,
            name: name.to_string(),
            satisfy_any,
            pass_auth: false,
            clients,
            auth_users: Vec::new(),
        };
        acl.validate()?;
        let ip_json = serde_json::to_string(&acl.clients)?;
        let affected = conn
            .execute(
                "INSERT OR IGNORE INTO access_lists (id, name, satisfy_any, pass_auth, ip_rules_json, auth_users_json, updated_at)
                 VALUES (?1, ?2, ?3, 0, ?4, '[]', ?5)",
                libsql::params![id_raw, name, i64::from(satisfy_any), ip_json, stamp.clone()],
            )
            .await
            .context("insert demo access list")?;
        if affected > 0 {
            inserted += 1;
        }
    }
    Ok(inserted)
}

fn seed_runtime_logs(logs: &LogSink) -> usize {
    for &(stream, level, message) in RUNTIME_LOG_FIXTURES {
        logs.record(stream, level, message);
    }
    RUNTIME_LOG_FIXTURES.len()
}

fn next_u64(state: &mut u64) -> u64 {
    *state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
    *state >> 16
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::analytics::query::{load_overview, AnalyticsFilter};
    use crate::db;

    #[tokio::test]
    async fn seed_demo_should_populate_windows_and_be_idempotent() {
        let database = libsql::Builder::new_local(":memory:").build().await.unwrap();
        let conn = database.connect().unwrap();
        db::migrate(&conn).await.unwrap();
        let geo = GeoResolver::default();
        let logs = LogSink::default();

        let first = seed_demo(&conn, &geo, Some(&logs)).await.unwrap();
        assert_eq!(first.access_events, 330);
        assert_eq!(first.audit_events, 12);
        assert_eq!(first.access_lists, 2);
        assert!(first.logs > 0);

        for window in ["1h", "24h", "7d", "30d"] {
            let filter = AnalyticsFilter {
                window: Some(window.to_string()),
                ..Default::default()
            };
            let ov = load_overview(&conn, &filter, 0, false, false).await.unwrap();
            assert!(ov.totals.requests > 0, "expected requests in window {window}");
        }

        let second = seed_demo(&conn, &geo, None).await.unwrap();
        assert_eq!(second.access_events, 0);
        assert_eq!(second.audit_events, 0);
        assert_eq!(second.access_lists, 0);
        assert_eq!(second.logs, 0);

        let mut rows = conn.query("SELECT COUNT(*) FROM admins", ()).await.unwrap();
        let admin_count: i64 = rows.next().await.unwrap().unwrap().get(0).unwrap();
        assert_eq!(admin_count, 0, "seed_demo must never create admin accounts");
    }
}
