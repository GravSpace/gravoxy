//! Serializable response types for analytics overview and dashboard traffic summaries.

use serde::Serialize;

/// Supported time windows for analytics queries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowSpec {
    pub label: &'static str,
    pub secs: i64,
    pub bucket_secs: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct KpiTotals {
    pub requests: i64,
    pub unique_ips: i64,
    pub unique_actors: i64,
    pub blocked: i64,
    pub errors_4xx: i64,
    pub errors_5xx: i64,
    pub avg_latency_ms: i64,
    pub p95_latency_ms: i64,
    pub resp_bytes: i64,
    pub prev_requests: i64,
    pub prev_unique_ips: i64,
    pub prev_blocked: i64,
    pub prev_errors_5xx: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TimeBucket {
    pub bucket_ts: i64,
    pub ok: i64,
    pub warn: i64,
    pub err: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RankedItem {
    pub label: String,
    pub meta: Option<String>,
    pub count: i64,
    pub blocked: i64,
    pub errors: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AnalyticsOverview {
    pub window: &'static str,
    pub bucket_secs: i64,
    pub start_ts: i64,
    pub end_ts: i64,
    pub dropped_events: u64,
    pub geo_city_loaded: bool,
    pub geo_asn_loaded: bool,
    pub totals: KpiTotals,
    pub timeseries: Vec<TimeBucket>,
    pub status_classes: Vec<RankedItem>,
    pub outcomes: Vec<RankedItem>,
    pub top_hosts: Vec<RankedItem>,
    pub top_paths: Vec<RankedItem>,
    pub top_ips: Vec<RankedItem>,
    pub top_actors: Vec<RankedItem>,
    pub top_referers: Vec<RankedItem>,
    pub top_origins: Vec<RankedItem>,
    pub top_countries: Vec<RankedItem>,
    pub top_cities: Vec<RankedItem>,
    pub top_asns: Vec<RankedItem>,
    pub agent_kinds: Vec<RankedItem>,
    pub top_agents: Vec<RankedItem>,
    pub top_os: Vec<RankedItem>,
    pub ip_scopes: Vec<RankedItem>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DashboardTrafficSummary {
    pub requests: i64,
    pub unique_ips: i64,
    pub blocked: i64,
    pub errors: i64,
    pub avg_latency_ms: i64,
    pub resp_bytes: i64,
    pub top_hosts: Vec<RankedItem>,
    pub top_ips: Vec<RankedItem>,
}
