export type AnalyticsWindow = '1h' | '24h' | '7d' | '30d';

export interface AnalyticsFilterState {
  window: AnalyticsWindow;
  host?: string;
  ip?: string;
  actor?: string;
  agent_kind?: string;
  status_class?: string;
  outcome?: string;
  country?: string;
  q?: string;
}

export interface AnalyticsKpis {
  requests: number;
  unique_ips: number;
  unique_actors: number;
  blocked: number;
  errors_4xx: number;
  errors_5xx: number;
  avg_latency_ms: number;
  p95_latency_ms: number;
  resp_bytes: number;
  prev_requests: number;
  prev_unique_ips: number;
  prev_blocked: number;
  prev_errors_5xx: number;
}

export interface TrafficBucket {
  bucket_ts: number;
  ok: number;
  warn: number;
  err: number;
}

export interface RankedItem {
  label: string;
  meta: string | null;
  count: number;
  blocked: number;
  errors: number;
}

export interface AnalyticsOverview {
  window: AnalyticsWindow;
  bucket_secs: number;
  start_ts: number;
  end_ts: number;
  dropped_events: number;
  geo_city_loaded: boolean;
  geo_asn_loaded: boolean;
  totals: AnalyticsKpis;
  timeseries: TrafficBucket[];
  status_classes: RankedItem[];
  outcomes: RankedItem[];
  top_hosts: RankedItem[];
  top_paths: RankedItem[];
  top_ips: RankedItem[];
  top_actors: RankedItem[];
  top_referers: RankedItem[];
  top_origins: RankedItem[];
  top_countries: RankedItem[];
  top_cities: RankedItem[];
  top_asns: RankedItem[];
  agent_kinds: RankedItem[];
  top_agents: RankedItem[];
  top_os: RankedItem[];
  ip_scopes: RankedItem[];
}

export interface AccessEventRow {
  id: number;
  ts: number;
  created_at: string;
  client_ip: string;
  ip_scope: string;
  country: string | null;
  city: string | null;
  asn: number | null;
  asn_org: string | null;
  actor: string;
  host: string;
  method: string;
  path: string;
  query_redacted: string | null;
  status: number;
  outcome: string;
  scheme: string;
  upstream: string | null;
  latency_ms: number;
  resp_bytes: number;
  origin: string | null;
  referer_host: string | null;
  referer: string | null;
  user_agent: string | null;
  agent_kind: string;
  agent_name: string;
  os_name: string;
  acl_id: string | null;
}

export interface AccessEventsPage {
  events: AccessEventRow[];
  total: number;
  limit: number;
  offset: number;
}

export interface DashboardTrafficSummary {
  requests: number;
  unique_ips: number;
  blocked: number;
  errors: number;
  avg_latency_ms: number;
  resp_bytes: number;
  top_hosts: RankedItem[];
  top_ips: RankedItem[];
}
