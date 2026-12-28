/**
 * API types, mirroring the Rust handlers in `crates/gravoxy-server/src/api`.
 */

export type ErrorCode =
  | 'unauthenticated'
  | 'forbidden'
  | 'not_found'
  | 'conflict'
  | 'invalid_input'
  | 'unavailable'
  | 'internal';

export type Screen =
  | 'dashboard'
  | 'analytics'
  | 'hosts'
  | 'access-lists'
  | 'certificates'
  | 'users'
  | 'audit'
  | 'logs'
  | 'settings';

export type UserRole = 'admin' | 'operator' | 'viewer';
export type ThemePreference = 'system' | 'light' | 'dark';
export type HostType = 'proxy' | 'redirect' | 'not_found';
export type LbStrategy = 'round_robin' | 'ip_hash' | 'least_conn';
export type RedirectScheme = 'auto' | 'http' | 'https';

export interface ApiError {
  code: ErrorCode;
  message: string;
  correlation: string;
}

export type ApplyState =
  | { state: 'saved' }
  | { state: 'applying'; serving: string | null }
  | { state: 'active'; activated_at: string }
  | { state: 'failed'; reason: string; serving: string | null };

export interface StatusBody {
  service: string;
  version: string;
  database: { reachable: boolean; schema_version: number | null };
  snapshot: { ready: boolean; serving_revision: string | null; consistent: boolean };
  bootstrap_required: boolean;
  bootstrap_token_required: boolean;
  active_revision: string | null;
  now: string;
}

export interface SessionBody {
  user_id: string;
  email: string;
  display_name: string;
  role: UserRole;
  csrf_token: string;
  expires_at: string;
}

export interface UpstreamTarget {
  upstream: string | { scheme: 'http' | 'https'; host: string; port: number };
  weight: number;
}

export interface LoadBalanceConfig {
  strategy: LbStrategy;
  targets: { upstream: string; weight: number }[];
  fail_cooldown_secs: number;
}

export interface RedirectConfig {
  forward_scheme: RedirectScheme;
  forward_domain: string;
  status_code: number;
  preserve_path: boolean;
}

export interface HostView {
  hostname: string;
  host_type: HostType;
  upstream: string;
  load_balance: {
    strategy: LbStrategy;
    targets: UpstreamTarget[];
    fail_cooldown_secs: number;
  } | null;
  redirect: RedirectConfig | null;
  access_list: string | null;
  websockets: boolean;
  block_exploits: boolean;
  enabled: boolean;
  force_https: boolean;
  hsts?: boolean;
  certificate: string | null;
  custom_config?: string | null;
  from_revision: string;
}

export interface StreamView {
  id?: string;
  listen_port: number;
  upstream_host: string;
  upstream_port: number;
  tcp: boolean;
  udp: boolean;
  enabled: boolean;
}

export interface HostDraft {
  hostname: string;
  host_type: HostType;
  upstream: string;
  load_balance: LoadBalanceConfig | null;
  redirect: RedirectConfig | null;
  access_list: string | null;
  websockets: boolean;
  block_exploits: boolean;
  certificate: string | null;
  force_https: boolean;
  hsts?: boolean;
  custom_config?: string | null;
  enabled: boolean;
}

export interface CertificateView {
  id: string;
  label: string;
  dns_names: string[];
  not_before: string;
  not_after: string;
  fingerprint_sha256: string;
  revoked: boolean;
  provider: string;
  auto_renew: boolean;
  credential_id: string | null;
  last_renewed_at: string | null;
  last_error: string | null;
}

export type CredentialProvider = 'cloudflare_dns_token' | 'cloudflare_origin_key';

export interface CredentialView {
  id: string;
  provider: CredentialProvider;
  label: string;
  zone_hint: string | null;
  created_at: string;
}

export interface IpRule {
  action: 'allow' | 'deny';
  cidr: string;
}

export interface AccessListView {
  id: string;
  name: string;
  satisfy_any: boolean;
  pass_auth: boolean;
  clients: IpRule[];
  auth_usernames: string[];
  updated_at: string;
}

export interface UserView {
  id: string;
  email: string;
  display_name: string;
  role: UserRole;
  disabled: boolean;
  created_at: string;
  updated_at: string;
}

export interface RevisionSummary {
  id: string;
  created_at: string;
  host_count: number;
  enabled_count: number;
  state: string;
}

export interface RevisionDiff {
  added: string[];
  removed: string[];
  changed: string[];
}

export interface RevisionDetail {
  id: string;
  parent: string | null;
  actor: string;
  created_at: string;
  state: ApplyState;
  hosts: HostDraft[];
  streams: StreamView[];
  diff: RevisionDiff | null;
}

export interface AuditEvent {
  id: string;
  correlation_id: string;
  actor: string;
  action: string;
  outcome: string;
  detail: string;
  created_at: string;
}

export interface RuntimeLogEntry {
  timestamp: string;
  stream: string;
  level: string;
  message: string;
}

export interface DashboardSummary {
  counts: {
    proxy: number;
    load_balance: number;
    redirect: number;
    not_found: number;
    streams: number;
    certificates: number;
    access_lists: number;
    users: number;
  };
  expiring_certificates: { id: string; label: string; not_after: string; provider: string }[];
  recent_audit: AuditEvent[];
  traffic_24h?: import('./analytics/types').DashboardTrafficSummary | null;
}

export interface AppSettings {
  acme_directory: 'production' | 'staging';
  acme_email: string;
  auto_renew_enabled: boolean;
  renew_days_before_expiry: number;
  default_unknown_host: 'not_found' | 'unavailable' | 'redirect';
  default_redirect_url: string;
  access_log_enabled: boolean;
  anonymize_ip: boolean;
  log_retention_days: number;
  default_theme: ThemePreference;
  webhook_url: string;
}

export interface SessionSummary {
  id: string;
  created_at: string;
  idle_expires: string;
  absolute_expires: string;
  current: boolean;
}

export interface BackupBundle {
  version: number;
  exported_at: string;
  settings: AppSettings;
  revision: { hosts: HostDraft[]; streams: StreamView[]; access_lists: unknown[] } | null;
}

export interface NetworkPolicyInput {
  trusted_proxies: string[];
  upstream_networks: string[];
  upstream_ports: number[];
  stream_ports: string[];
  allowed_origins: string[];
  allow_admin_self_proxy: boolean;
}

export interface EnvPolicySummary {
  upstream_networks: string[];
  upstream_ports: number[];
  stream_ports: string[];
  trusted_proxies: string[];
  allowed_origins: string[];
  explicit_allowed_origins: boolean;
  allow_admin_self_proxy: boolean;
  policy_overridden: boolean;
  policy_env_defaults: NetworkPolicyInput;
  geo_city_loaded: boolean;
  geo_asn_loaded: boolean;
  admin_addr: string;
  proxy_addr: string;
  proxy_tls_addr: string | null;
  bootstrap_token_configured: boolean;
}
