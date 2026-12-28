/**
 * Single API client keeping CSRF tokens strictly in memory.
 */
import { t } from './i18n/index.svelte';
import type {
  AccessListView,
  ApiError,
  AppSettings,
  AuditEvent,
  CertificateView,
  CredentialProvider,
  CredentialView,
  DashboardSummary,
  EnvPolicySummary,
  ErrorCode,
  HostDraft,
  HostView,
  IpRule,
  RevisionDetail,
  RevisionSummary,
  NetworkPolicyInput,
  RuntimeLogEntry,
  SessionBody,
  StatusBody,
  StreamView,
  UserRole,
  UserView,
} from './types';

export class RequestError extends Error {
  readonly code: ErrorCode | 'network';
  readonly correlation: string;

  constructor(code: ErrorCode | 'network', message: string, correlation = '') {
    super(message);
    this.name = 'RequestError';
    this.code = code;
    this.correlation = correlation;
  }
}

let csrfToken: string | null = null;
let onUnauthenticated: (() => void) | null = null;

export function onSessionLost(handler: (() => void) | null): void {
  onUnauthenticated = handler;
}

async function request<T>(path: string, init: RequestInit & { method?: string } = {}): Promise<T> {
  const method = (init.method ?? 'GET').toUpperCase();
  const headers = new Headers(init.headers);
  if (init.body) {
    headers.set('content-type', 'application/json');
  }
  if (method !== 'GET' && method !== 'HEAD' && csrfToken) {
    headers.set('x-csrf-token', csrfToken);
  }

  let response: Response;
  try {
    response = await fetch(path, { ...init, method, headers, credentials: 'same-origin' });
  } catch {
    throw new RequestError('network', t('app.networkError'));
  }

  if (response.status === 204) return undefined as T;

  const raw = await response.text();
  let parsed: unknown = null;
  if (raw) {
    try {
      parsed = JSON.parse(raw);
    } catch {
      parsed = null;
    }
  }

  if (!response.ok) {
    const err = parsed as Partial<ApiError> | null;
    if (response.status === 401) {
      csrfToken = null;
      if (!(method === 'POST' && path === '/api/session')) {
        onUnauthenticated?.();
      }
    }
    throw new RequestError(
      (err?.code ?? 'internal') as ErrorCode,
      err?.message ?? t('app.requestFailed', { status: response.status }),
      err?.correlation ?? '',
    );
  }

  return parsed as T;
}

export const getStatus = () => request<StatusBody>('/api/status');
export const getDashboard = () => request<DashboardSummary>('/api/dashboard');

export function bootstrap(
  email: string,
  displayName: string,
  password: string,
  bootstrapToken?: string,
) {
  const headers: Record<string, string> = {};
  const cleanToken = bootstrapToken?.trim();
  if (cleanToken) {
    headers['x-bootstrap-token'] = cleanToken;
  }
  return request<{ email: string }>('/api/bootstrap', {
    method: 'POST',
    headers,
    body: JSON.stringify({ email, display_name: displayName, password }),
  });
}

export async function getSession(): Promise<SessionBody | null> {
  try {
    const response = await fetch('/api/session', { credentials: 'same-origin' });
    if (!response.ok) {
      csrfToken = null;
      return null;
    }
    const payload = (await response.json()) as { authenticated?: boolean } & Partial<SessionBody>;
    if (!payload.authenticated || !payload.csrf_token) {
      csrfToken = null;
      return null;
    }
    const session = payload as SessionBody;
    csrfToken = session.csrf_token;
    return session;
  } catch {
    return null;
  }
}

export async function login(email: string, password: string): Promise<SessionBody> {
  const session = await request<SessionBody>('/api/session', {
    method: 'POST',
    body: JSON.stringify({ email, password }),
  });
  csrfToken = session.csrf_token;
  return session;
}

export async function logout(): Promise<void> {
  try {
    await request('/api/session', { method: 'DELETE' });
  } finally {
    csrfToken = null;
  }
}

export const listHosts = () =>
  request<{ serving_revision: string | null; hosts: HostView[]; streams: StreamView[] }>(
    '/api/proxy-hosts',
  );

export const createRevision = (body: {
  base: string | null;
  hosts: HostDraft[];
  streams: StreamView[];
}) =>
  request<{ id: string; host_count: number; stream_count: number }>('/api/revisions', {
    method: 'POST',
    body: JSON.stringify(body),
  });

export const listRevisions = () =>
  request<{ revisions: RevisionSummary[] }>('/api/revisions');
export const getRevision = (id: string) =>
  request<RevisionDetail>(`/api/revisions/${encodeURIComponent(id)}`);
export const activateRevision = (id: string) =>
  request<{ active_revision: string }>(`/api/revisions/${encodeURIComponent(id)}/activate`, {
    method: 'POST',
  });
export const rollbackRevision = (id: string) =>
  request<{ active_revision: string }>(`/api/revisions/${encodeURIComponent(id)}/rollback`, {
    method: 'POST',
  });

export const listCertificates = () =>
  request<{ certificates: CertificateView[] }>('/api/certificates');
export const importCertificate = (body: {
  label: string;
  certificate_pem: string;
  key_pem: string;
  provider?: string;
}) => request('/api/certificates', { method: 'POST', body: JSON.stringify(body) });
export const issueLetsEncrypt = (body: {
  label: string;
  domains: string[];
  mode: 'http01' | 'dns01_cloudflare';
  credential_id?: string | null;
  auto_renew: boolean;
}) => request('/api/certificates/letsencrypt', { method: 'POST', body: JSON.stringify(body) });
export const issueCloudflareOrigin = (body: {
  label: string;
  domains: string[];
  credential_id: string;
  validity_days: number;
}) =>
  request('/api/certificates/cloudflare-origin', {
    method: 'POST',
    body: JSON.stringify(body),
  });
export const revokeCertificate = (id: string) =>
  request<void>(`/api/certificates/${encodeURIComponent(id)}/revoke`, { method: 'POST' });

export const listCredentials = () =>
  request<{ credentials: CredentialView[] }>('/api/credentials');
export const createCredential = (body: {
  provider: CredentialProvider;
  label: string;
  secret: string;
  zone_hint?: string;
}) => request<CredentialView>('/api/credentials', { method: 'POST', body: JSON.stringify(body) });
export const deleteCredential = (id: string) =>
  request<void>(`/api/credentials/${encodeURIComponent(id)}`, { method: 'DELETE' });

export const listAccessLists = () =>
  request<{ access_lists: AccessListView[] }>('/api/access-lists');
export const createAccessList = (body: {
  name: string;
  satisfy_any: boolean;
  pass_auth: boolean;
  clients: IpRule[];
  auth_users: { username: string; password?: string }[];
}) => request<AccessListView>('/api/access-lists', { method: 'POST', body: JSON.stringify(body) });
export const updateAccessList = (
  id: string,
  body: {
    name: string;
    satisfy_any: boolean;
    pass_auth: boolean;
    clients: IpRule[];
    auth_users: { username: string; password?: string }[];
  },
) =>
  request<AccessListView>(`/api/access-lists/${encodeURIComponent(id)}`, {
    method: 'PUT',
    body: JSON.stringify(body),
  });
export const deleteAccessList = (id: string) =>
  request<void>(`/api/access-lists/${encodeURIComponent(id)}`, { method: 'DELETE' });

export const listUsers = () => request<{ users: UserView[] }>('/api/users');
export const createUser = (body: {
  email: string;
  display_name: string;
  role: UserRole;
  password: string;
}) => request<UserView>('/api/users', { method: 'POST', body: JSON.stringify(body) });
export const updateUser = (
  id: string,
  body: { email?: string; display_name?: string; role?: UserRole; disabled?: boolean },
) =>
  request<void>(`/api/users/${encodeURIComponent(id)}`, {
    method: 'PATCH',
    body: JSON.stringify(body),
  });
export const resetUserPassword = (id: string, password: string) =>
  request<void>(`/api/users/${encodeURIComponent(id)}/password`, {
    method: 'POST',
    body: JSON.stringify({ password }),
  });
export const deleteUser = (id: string) =>
  request<void>(`/api/users/${encodeURIComponent(id)}`, { method: 'DELETE' });

export const listAuditEvents = (params?: {
  limit?: number;
  offset?: number;
  action?: string;
  outcome?: string;
  q?: string;
}) => {
  const sp = new URLSearchParams();
  if (params?.limit) sp.set('limit', String(params.limit));
  if (params?.offset) sp.set('offset', String(params.offset));
  if (params?.action) sp.set('action', params.action);
  if (params?.outcome) sp.set('outcome', params.outcome);
  if (params?.q) sp.set('q', params.q);
  const qs = sp.toString();
  return request<{ events: AuditEvent[] }>(`/api/audit-events${qs ? `?${qs}` : ''}`);
};

export const listRuntimeLogs = (params?: {
  stream?: string;
  level?: string;
  q?: string;
  limit?: number;
}) => {
  const sp = new URLSearchParams();
  if (params?.stream) sp.set('stream', params.stream);
  if (params?.level) sp.set('level', params.level);
  if (params?.q) sp.set('q', params.q);
  if (params?.limit) sp.set('limit', String(params.limit));
  const qs = sp.toString();
  return request<{ logs: RuntimeLogEntry[] }>(`/api/logs${qs ? `?${qs}` : ''}`);
};

export const getSettings = () =>
  request<{ settings: AppSettings; env_policy: EnvPolicySummary | null }>('/api/settings');
export const updateSettings = (settings: AppSettings) =>
  request<{ settings: AppSettings }>('/api/settings', {
    method: 'PUT',
    body: JSON.stringify(settings),
  });
export const generateBootstrapToken = () =>
  request<{ token: string }>('/api/settings/bootstrap-token', { method: 'POST' });
export const updateNetworkPolicy = (policy: NetworkPolicyInput) =>
  request<{ env_policy: EnvPolicySummary }>('/api/settings/policy', {
    method: 'PUT',
    body: JSON.stringify(policy),
  });
export const resetNetworkPolicy = () =>
  request<{ env_policy: EnvPolicySummary }>('/api/settings/policy', {
    method: 'DELETE',
  });
export const validateRevision = (body: {
  base?: string | null;
  hosts: import('./types').HostDraft[];
  streams?: import('./types').StreamView[];
}) =>
  request<{ valid: boolean; host_count: number; stream_count: number }>('/api/revisions/validate', {
    method: 'POST',
    body: JSON.stringify(body),
  });
export const changeOwnPassword = (current_password: string, new_password: string) =>
  request<{ changed: boolean; relogin_required: boolean }>('/api/session/password', {
    method: 'POST',
    body: JSON.stringify({ current_password, new_password }),
  });
export const listOwnSessions = () =>
  request<{ sessions: import('./types').SessionSummary[] }>('/api/session/sessions');
export const logoutOtherSessions = () =>
  request<{ revoked: number }>('/api/session/logout-others', { method: 'POST' });
export const exportBackup = () =>
  request<import('./types').BackupBundle>('/api/backup/export');
export const importBackup = (bundle: import('./types').BackupBundle) =>
  request<{ settings_restored: boolean; draft_revision: string | null }>('/api/backup/import', {
    method: 'POST',
    body: JSON.stringify(bundle),
  });
