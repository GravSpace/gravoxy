//! Paginated raw access event queries and safe CSV/JSON export helpers.

use anyhow::{Context, Result};
use libsql::Connection;
use serde::Serialize;
use time::OffsetDateTime;

use super::privacy::csv_escape;
use super::query::{params_from, parse_window, AnalyticsFilter};

/// Single persisted access event returned to the Analytics table and exporter.
#[derive(Debug, Clone, Serialize)]
pub struct AccessEventRow {
    pub id: i64,
    pub ts: i64,
    pub created_at: String,
    pub client_ip: String,
    pub ip_scope: String,
    pub country: Option<String>,
    pub city: Option<String>,
    pub asn: Option<i64>,
    pub asn_org: Option<String>,
    pub actor: String,
    pub host: String,
    pub method: String,
    pub path: String,
    pub query_redacted: Option<String>,
    pub status: i64,
    pub outcome: String,
    pub scheme: String,
    pub upstream: Option<String>,
    pub latency_ms: i64,
    pub resp_bytes: i64,
    pub origin: Option<String>,
    pub referer_host: Option<String>,
    pub referer: Option<String>,
    pub user_agent: Option<String>,
    pub agent_kind: String,
    pub agent_name: String,
    pub os_name: String,
    pub acl_id: Option<String>,
}

/// Fetch one filtered page of access events, newest first, along with total count.
pub async fn list_events(
    conn: &Connection,
    filter: &AnalyticsFilter,
    limit: i64,
    offset: i64,
) -> Result<(Vec<AccessEventRow>, i64)> {
    let spec = parse_window(filter.window.as_deref());
    let start_ts = OffsetDateTime::now_utc().unix_timestamp() - spec.secs;
    let clause = filter.build_where(start_ts, None);

    let count_sql = format!("SELECT COUNT(*) FROM access_events WHERE {}", clause.sql);
    let mut crows = conn
        .query(&count_sql, params_from(clause.params.clone()))
        .await
        .context("count access events")?;
    let total = crows.next().await?.map(|r| r.get::<i64>(0).unwrap_or(0)).unwrap_or(0);

    let safe_limit = limit.clamp(1, 5000);
    let safe_offset = offset.max(0);
    let sql = format!(
        "SELECT id, ts, created_at, client_ip, ip_scope, country, city, asn, asn_org,
                actor, host, method, path, query_redacted, status, outcome, scheme,
                upstream, latency_ms, resp_bytes, origin, referer_host, referer,
                user_agent, agent_kind, agent_name, os_name, acl_id
         FROM access_events
         WHERE {}
         ORDER BY ts DESC, id DESC
         LIMIT {safe_limit} OFFSET {safe_offset}",
        clause.sql
    );
    let mut rows = conn
        .query(&sql, params_from(clause.params))
        .await
        .context("list access events")?;
    let mut items = Vec::new();
    while let Some(r) = rows.next().await? {
        items.push(AccessEventRow {
            id: r.get(0)?,
            ts: r.get(1)?,
            created_at: r.get(2)?,
            client_ip: r.get(3)?,
            ip_scope: r.get(4)?,
            country: r.get(5)?,
            city: r.get(6)?,
            asn: r.get(7)?,
            asn_org: r.get(8)?,
            actor: r.get(9)?,
            host: r.get(10)?,
            method: r.get(11)?,
            path: r.get(12)?,
            query_redacted: r.get(13)?,
            status: r.get(14)?,
            outcome: r.get(15)?,
            scheme: r.get(16)?,
            upstream: r.get(17)?,
            latency_ms: r.get(18)?,
            resp_bytes: r.get(19)?,
            origin: r.get(20)?,
            referer_host: r.get(21)?,
            referer: r.get(22)?,
            user_agent: r.get(23)?,
            agent_kind: r.get(24)?,
            agent_name: r.get(25)?,
            os_name: r.get(26)?,
            acl_id: r.get(27)?,
        });
    }
    Ok((items, total))
}

/// Render filtered access events as formula-safe RFC 4180 CSV.
pub fn render_csv(events: &[AccessEventRow]) -> String {
    let mut out = String::from(
        "created_at,client_ip,ip_scope,country,city,asn,asn_org,actor,host,method,path,query_redacted,status,outcome,scheme,upstream,latency_ms,resp_bytes,origin,referer_host,agent_kind,agent_name,os_name,acl_id\n",
    );
    for e in events {
        let fields = [
            e.created_at.as_str(),
            e.client_ip.as_str(),
            e.ip_scope.as_str(),
            e.country.as_deref().unwrap_or(""),
            e.city.as_deref().unwrap_or(""),
            &e.asn.map(|n| n.to_string()).unwrap_or_default(),
            e.asn_org.as_deref().unwrap_or(""),
            e.actor.as_str(),
            e.host.as_str(),
            e.method.as_str(),
            e.path.as_str(),
            e.query_redacted.as_deref().unwrap_or(""),
            &e.status.to_string(),
            e.outcome.as_str(),
            e.scheme.as_str(),
            e.upstream.as_deref().unwrap_or(""),
            &e.latency_ms.to_string(),
            &e.resp_bytes.to_string(),
            e.origin.as_deref().unwrap_or(""),
            e.referer_host.as_deref().unwrap_or(""),
            e.agent_kind.as_str(),
            e.agent_name.as_str(),
            e.os_name.as_str(),
            e.acl_id.as_deref().unwrap_or(""),
        ];
        for (idx, field) in fields.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push_str(&csv_escape(field));
        }
        out.push('\n');
    }
    out
}
