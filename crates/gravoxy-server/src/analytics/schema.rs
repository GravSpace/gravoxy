//! SQL DDL for the `access_events` analytics table (schema v4).

/// Idempotent schema block executed during `db::migrate`.
pub const ACCESS_EVENTS_DDL: &str = r#"
CREATE TABLE IF NOT EXISTS access_events (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    ts             INTEGER NOT NULL,
    created_at     TEXT NOT NULL,
    client_ip      TEXT NOT NULL,
    ip_scope       TEXT NOT NULL,
    country        TEXT,
    city           TEXT,
    asn            INTEGER,
    asn_org        TEXT,
    actor          TEXT NOT NULL,
    host           TEXT NOT NULL,
    method         TEXT NOT NULL,
    path           TEXT NOT NULL,
    query_redacted TEXT,
    status         INTEGER NOT NULL,
    outcome        TEXT NOT NULL,
    scheme         TEXT NOT NULL,
    upstream       TEXT,
    latency_ms     INTEGER NOT NULL,
    resp_bytes     INTEGER NOT NULL,
    origin         TEXT,
    referer_host   TEXT,
    referer        TEXT,
    user_agent     TEXT,
    agent_kind     TEXT NOT NULL,
    agent_name     TEXT NOT NULL,
    os_name        TEXT NOT NULL,
    acl_id         TEXT
);
CREATE INDEX IF NOT EXISTS idx_access_ts ON access_events (ts DESC);
CREATE INDEX IF NOT EXISTS idx_access_host_ts ON access_events (host, ts DESC);
CREATE INDEX IF NOT EXISTS idx_access_ip_ts ON access_events (client_ip, ts DESC);
CREATE INDEX IF NOT EXISTS idx_access_status_ts ON access_events (status, ts DESC);
CREATE INDEX IF NOT EXISTS idx_access_agent_ts ON access_events (agent_kind, ts DESC);
"#;
