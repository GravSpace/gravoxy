//! Aggregated SQL queries for the Bento Analytics overview and Dashboard summary.

use anyhow::{Context, Result};
use libsql::{params, Connection, Value};
use time::OffsetDateTime;

pub use super::types::{
    AnalyticsOverview, DashboardTrafficSummary, KpiTotals, RankedItem, TimeBucket, WindowSpec,
};

/// Resolve window query parameter (`1h`, `24h`, `7d`, `30d`).
pub fn parse_window(raw: Option<&str>) -> WindowSpec {
    match raw.map(str::trim).unwrap_or("24h") {
        "1h" => WindowSpec {
            label: "1h",
            secs: 3600,
            bucket_secs: 60,
        },
        "7d" => WindowSpec {
            label: "7d",
            secs: 7 * 86_400,
            bucket_secs: 86_400,
        },
        "30d" => WindowSpec {
            label: "30d",
            secs: 30 * 86_400,
            bucket_secs: 86_400,
        },
        _ => WindowSpec {
            label: "24h",
            secs: 86_400,
            bucket_secs: 3600,
        },
    }
}

/// Filter parameters shared by overview, events, and export endpoints.
#[derive(Debug, Clone, Default)]
pub struct AnalyticsFilter {
    pub window: Option<String>,
    pub host: Option<String>,
    pub ip: Option<String>,
    pub actor: Option<String>,
    pub agent_kind: Option<String>,
    pub status_class: Option<String>,
    pub outcome: Option<String>,
    pub country: Option<String>,
    pub q: Option<String>,
}

/// Built SQL `WHERE` clause and positional parameter list.
pub struct WhereClause {
    pub sql: String,
    pub params: Vec<Value>,
}

impl AnalyticsFilter {
    /// Build a parameterized `WHERE` clause over `[start_ts, end_ts]`.
    pub fn build_where(&self, start_ts: i64, end_ts: Option<i64>) -> WhereClause {
        let mut conds = vec!["ts >= ?".to_string()];
        let mut values = vec![Value::Integer(start_ts)];
        if let Some(end) = end_ts {
            conds.push("ts < ?".to_string());
            values.push(Value::Integer(end));
        }
        push_eq(&mut conds, &mut values, "host", self.host.as_deref());
        push_eq(&mut conds, &mut values, "client_ip", self.ip.as_deref());
        push_eq(&mut conds, &mut values, "actor", self.actor.as_deref());
        push_eq(&mut conds, &mut values, "agent_kind", self.agent_kind.as_deref());
        push_eq(&mut conds, &mut values, "outcome", self.outcome.as_deref());
        push_eq(&mut conds, &mut values, "country", self.country.as_deref());

        if let Some(sc) = self.status_class.as_deref().map(str::trim) {
            match sc {
                "2xx" => conds.push("status >= 200 AND status < 300".to_string()),
                "3xx" => conds.push("status >= 300 AND status < 400".to_string()),
                "4xx" => conds.push("status >= 400 AND status < 500".to_string()),
                "5xx" => conds.push("status >= 500 AND status < 600".to_string()),
                _ => {}
            }
        }
        if let Some(q) = self.q.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let like = format!("%{}%", q.to_ascii_lowercase());
            conds.push(
                "(LOWER(host) LIKE ? OR LOWER(path) LIKE ? OR LOWER(client_ip) LIKE ? \
                  OR LOWER(actor) LIKE ? OR LOWER(COALESCE(user_agent, '')) LIKE ? \
                  OR LOWER(COALESCE(referer_host, '')) LIKE ?)"
                    .to_string(),
            );
            for _ in 0..6 {
                values.push(Value::Text(like.clone()));
            }
        }
        WhereClause {
            sql: conds.join(" AND "),
            params: values,
        }
    }
}

fn push_eq(conds: &mut Vec<String>, values: &mut Vec<Value>, col: &str, raw: Option<&str>) {
    if let Some(val) = raw.map(str::trim).filter(|s| !s.is_empty()) {
        conds.push(format!("{col} = ?"));
        values.push(Value::Text(val.to_string()));
    }
}

/// Compute compact 24h traffic stats for the Dashboard Bento overview.
pub async fn load_dashboard_traffic(conn: &Connection) -> Result<DashboardTrafficSummary> {
    let now = OffsetDateTime::now_utc().unix_timestamp();
    let w = AnalyticsFilter::default().build_where(now - 86_400, None);
    let sql = format!(
        "SELECT COUNT(*), COUNT(DISTINCT client_ip),
                COALESCE(SUM(CASE WHEN outcome IN ('blocked_acl','blocked_exploit','unauthorized') THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN status >= 500 THEN 1 ELSE 0 END), 0),
                COALESCE(CAST(AVG(latency_ms) AS INTEGER), 0),
                COALESCE(SUM(resp_bytes), 0)
         FROM access_events WHERE {}",
        w.sql
    );
    let mut rows = conn.query(&sql, params_from(w.params.clone())).await.context("dashboard traffic")?;
    let row = rows.next().await?;
    let (requests, unique_ips, blocked, errors, avg_latency_ms, resp_bytes) = match row {
        Some(r) => (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?),
        None => (0, 0, 0, 0, 0, 0),
    };
    let top_hosts = query_ranked(conn, &w, "host", "NULL", 5).await?;
    let top_ips = query_ranked(conn, &w, "client_ip", "ip_scope", 5).await?;
    Ok(DashboardTrafficSummary {
        requests,
        unique_ips,
        blocked,
        errors,
        avg_latency_ms,
        resp_bytes,
        top_hosts,
        top_ips,
    })
}

/// Load the complete Bento Analytics overview for the requested window and filters.
pub async fn load_overview(
    conn: &Connection,
    filter: &AnalyticsFilter,
    dropped_events: u64,
    geo_city_loaded: bool,
    geo_asn_loaded: bool,
) -> Result<AnalyticsOverview> {
    let spec = parse_window(filter.window.as_deref());
    let end_ts = OffsetDateTime::now_utc().unix_timestamp();
    let start_ts = end_ts - spec.secs;
    let cur = filter.build_where(start_ts, None);
    let prev = filter.build_where(start_ts - spec.secs, Some(start_ts));
    let totals = query_totals(conn, &cur, &prev).await?;
    let timeseries = query_timeseries(conn, &cur, spec.bucket_secs).await?;

    Ok(AnalyticsOverview {
        window: spec.label,
        bucket_secs: spec.bucket_secs,
        start_ts,
        end_ts,
        dropped_events,
        geo_city_loaded,
        geo_asn_loaded,
        totals,
        timeseries,
        status_classes: query_ranked(
            conn,
            &cur,
            "CASE WHEN status < 300 THEN '2xx' WHEN status < 400 THEN '3xx' WHEN status < 500 THEN '4xx' ELSE '5xx' END",
            "NULL",
            6,
        )
        .await?,
        outcomes: query_ranked(conn, &cur, "outcome", "NULL", 8).await?,
        top_hosts: query_ranked(conn, &cur, "host", "NULL", 10).await?,
        top_paths: query_ranked(conn, &cur, "host || path", "method", 10).await?,
        top_ips: query_ranked(conn, &cur, "client_ip", "COALESCE(country, ip_scope)", 10).await?,
        top_actors: query_ranked(conn, &cur, "actor", "NULL", 10).await?,
        top_referers: query_ranked(conn, &cur, "COALESCE(referer_host, 'Direct / None')", "NULL", 10).await?,
        top_origins: query_ranked(conn, &cur, "COALESCE(origin, 'Direct / None')", "NULL", 10).await?,
        top_countries: query_ranked(conn, &cur, "COALESCE(country, 'Unknown')", "NULL", 10).await?,
        top_cities: query_ranked(conn, &cur, "COALESCE(city, 'Unknown')", "country", 10).await?,
        top_asns: query_ranked(conn, &cur, "COALESCE(asn_org, 'Unknown ASN')", "CASE WHEN asn IS NOT NULL THEN 'AS' || asn ELSE NULL END", 10).await?,
        agent_kinds: query_ranked(conn, &cur, "agent_kind", "NULL", 6).await?,
        top_agents: query_ranked(conn, &cur, "agent_name", "agent_kind", 10).await?,
        top_os: query_ranked(conn, &cur, "os_name", "NULL", 8).await?,
        ip_scopes: query_ranked(conn, &cur, "ip_scope", "NULL", 4).await?,
    })
}

async fn query_totals(conn: &Connection, cur: &WhereClause, prev: &WhereClause) -> Result<KpiTotals> {
    let cur_sql = format!(
        "SELECT COUNT(*), COUNT(DISTINCT client_ip), COUNT(DISTINCT actor),
                COALESCE(SUM(CASE WHEN outcome IN ('blocked_acl','blocked_exploit','unauthorized') THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN status >= 400 AND status < 500 THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN status >= 500 THEN 1 ELSE 0 END), 0),
                COALESCE(CAST(AVG(latency_ms) AS INTEGER), 0),
                COALESCE(SUM(resp_bytes), 0)
         FROM access_events WHERE {}",
        cur.sql
    );
    let mut rows = conn.query(&cur_sql, params_from(cur.params.clone())).await?;
    let (requests, unique_ips, unique_actors, blocked, errors_4xx, errors_5xx, avg_latency_ms, resp_bytes) =
        match rows.next().await? {
            Some(r) => (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?),
            None => (0, 0, 0, 0, 0, 0, 0, 0),
        };
    let p95_latency_ms = query_p95(conn, cur, requests).await?;

    let prev_sql = format!(
        "SELECT COUNT(*), COUNT(DISTINCT client_ip),
                COALESCE(SUM(CASE WHEN outcome IN ('blocked_acl','blocked_exploit','unauthorized') THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN status >= 500 THEN 1 ELSE 0 END), 0)
         FROM access_events WHERE {}",
        prev.sql
    );
    let mut prows = conn.query(&prev_sql, params_from(prev.params.clone())).await?;
    let (prev_requests, prev_unique_ips, prev_blocked, prev_errors_5xx) = match prows.next().await? {
        Some(r) => (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?),
        None => (0, 0, 0, 0),
    };
    Ok(KpiTotals {
        requests,
        unique_ips,
        unique_actors,
        blocked,
        errors_4xx,
        errors_5xx,
        avg_latency_ms,
        p95_latency_ms,
        resp_bytes,
        prev_requests,
        prev_unique_ips,
        prev_blocked,
        prev_errors_5xx,
    })
}

async fn query_p95(conn: &Connection, cur: &WhereClause, total: i64) -> Result<i64> {
    if total <= 0 {
        return Ok(0);
    }
    let offset = ((total as f64) * 0.95).floor() as i64;
    let clamped = offset.clamp(0, total - 1);
    let sql = format!(
        "SELECT latency_ms FROM access_events WHERE {} ORDER BY latency_ms ASC LIMIT 1 OFFSET {clamped}",
        cur.sql
    );
    let mut rows = conn.query(&sql, params_from(cur.params.clone())).await?;
    Ok(rows.next().await?.map(|r| r.get::<i64>(0).unwrap_or(0)).unwrap_or(0))
}

async fn query_timeseries(conn: &Connection, cur: &WhereClause, bucket_secs: i64) -> Result<Vec<TimeBucket>> {
    let sql = format!(
        "SELECT (ts / {bucket_secs}) * {bucket_secs} AS b,
                COALESCE(SUM(CASE WHEN status < 400 THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN status >= 400 AND status < 500 THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN status >= 500 THEN 1 ELSE 0 END), 0)
         FROM access_events WHERE {}
         GROUP BY b ORDER BY b ASC",
        cur.sql
    );
    let mut rows = conn.query(&sql, params_from(cur.params.clone())).await?;
    let mut out = Vec::new();
    while let Some(r) = rows.next().await? {
        out.push(TimeBucket {
            bucket_ts: r.get(0)?,
            ok: r.get(1)?,
            warn: r.get(2)?,
            err: r.get(3)?,
        });
    }
    Ok(out)
}

async fn query_ranked(
    conn: &Connection,
    cur: &WhereClause,
    label_expr: &str,
    meta_expr: &str,
    limit: usize,
) -> Result<Vec<RankedItem>> {
    let sql = format!(
        "SELECT {label_expr} AS lbl, {meta_expr} AS meta, COUNT(*) AS cnt,
                COALESCE(SUM(CASE WHEN outcome IN ('blocked_acl','blocked_exploit','unauthorized') THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN status >= 500 THEN 1 ELSE 0 END), 0)
         FROM access_events WHERE {}
         GROUP BY lbl
         ORDER BY cnt DESC
         LIMIT {limit}",
        cur.sql
    );
    let mut rows = conn.query(&sql, params_from(cur.params.clone())).await?;
    let mut out = Vec::new();
    while let Some(r) = rows.next().await? {
        out.push(RankedItem {
            label: r.get::<Option<String>>(0)?.unwrap_or_else(|| "Unknown".to_string()),
            meta: r.get::<Option<String>>(1)?,
            count: r.get(2)?,
            blocked: r.get(3)?,
            errors: r.get(4)?,
        });
    }
    Ok(out)
}

pub(crate) fn params_from(values: Vec<Value>) -> libsql::params::Params {
    let _ = params!();
    libsql::params::Params::Positional(values)
}
