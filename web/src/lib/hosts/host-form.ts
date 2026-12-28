import { t } from '../i18n/index.svelte';
import type { EnvPolicySummary, HostDraft, HostType, LbStrategy, RedirectScheme } from '../types';
import type { SelectOption } from '../ui/SelectField.svelte';

export function getHostTypeOptions(): readonly SelectOption[] {
  return [
    { value: 'proxy', label: t('hosts.modal.typeProxy'), description: t('hosts.modal.typeProxyDesc') },
    { value: 'redirect', label: t('hosts.modal.typeRedirect'), description: t('hosts.modal.typeRedirectDesc') },
    { value: 'not_found', label: t('hosts.modal.typeNotFound'), description: t('hosts.modal.typeNotFoundDesc') },
  ];
}

export const LB_STRATEGY_OPTIONS: readonly SelectOption[] = [
  { value: 'round_robin', label: 'Round Robin' },
  { value: 'ip_hash', label: 'IP Hash' },
  { value: 'least_conn', label: 'Least Connections' },
];

export const REDIRECT_SCHEME_OPTIONS: readonly SelectOption[] = [
  { value: 'https', label: 'https://' },
  { value: 'http', label: 'http://' },
  { value: 'auto', label: 'auto' },
];

export function getRedirectCodeOptions(): readonly SelectOption[] {
  return [
    { value: '301', label: t('hosts.redirect.code301') },
    { value: '302', label: t('hosts.redirect.code302') },
    { value: '307', label: t('hosts.redirect.code307') },
    { value: '308', label: t('hosts.redirect.code308') },
  ];
}

export interface HostFormInput {
  hostname: string;
  hostType: HostType;
  useLoadBalance: boolean;
  upstream: string;
  lbStrategy: LbStrategy;
  lbTargets: { upstream: string; weight: number }[];
  redirectScheme: RedirectScheme;
  redirectDomain: string;
  redirectCode: number;
  preservePath: boolean;
  accessList: string;
  certificate: string;
  forceHttps: boolean;
  hsts: boolean;
  websockets: boolean;
  blockExploits: boolean;
  customConfig: string;
  enabled: boolean;
  existingHostnames: string[];
}

function validUpstreamUrl(raw: string): string | null {
  const val = raw.trim();
  if (!val) return t('hosts.err.upstreamReq');
  if (!/^https?:\/\//i.test(val)) return t('hosts.err.upstreamScheme');
  if (/\s/.test(val)) return t('hosts.err.upstreamSpace');
  if (val.replace(/^https?:\/\//i, '').includes('/')) {
    return t('hosts.err.upstreamPath');
  }
  return null;
}

export function normalizeHostname(raw: string): string {
  return raw.trim().toLowerCase().replace(/\.$/, '');
}

function addrPort(addr: string | undefined): number | null {
  if (!addr) return null;
  const raw = addr.split(':').pop();
  const n = raw ? Number(raw) : NaN;
  return Number.isInteger(n) && n > 0 ? n : null;
}

export function getUpstreamHint(rawUpstream: string, envPolicy: EnvPolicySummary | null): string | null {
  if (!envPolicy) return null;
  const raw = rawUpstream.trim();
  if (!/^https?:\/\//i.test(raw)) return null;
  try {
    const parsed = new URL(raw);
    const port = parsed.port ? Number(parsed.port) : parsed.protocol === 'https:' ? 443 : 80;
    const isLoopback = ['127.0.0.1', 'localhost', '::1', '[::1]'].includes(parsed.hostname.toLowerCase());
    if (isLoopback && addrPort(envPolicy.proxy_addr) === port) {
      return t('hosts.hint.proxyPort', { port, addr: envPolicy.proxy_addr });
    }
    if (isLoopback && envPolicy.proxy_tls_addr && addrPort(envPolicy.proxy_tls_addr) === port) {
      return t('hosts.hint.proxyTlsPort', { port, addr: envPolicy.proxy_tls_addr });
    }
    if (isLoopback && addrPort(envPolicy.admin_addr) === port && !envPolicy.allow_admin_self_proxy) {
      return t('hosts.hint.adminPort', { port, addr: envPolicy.admin_addr });
    }
    if (!envPolicy.upstream_ports.includes(port)) {
      return t('hosts.hint.portAllowlist', { port });
    }
  } catch {
    return null;
  }
  return null;
}

export function validateHostForm(input: HostFormInput): Record<string, string> {
  const errors: Record<string, string> = {};
  const cleanHost = normalizeHostname(input.hostname);
  if (!cleanHost || cleanHost.includes('://') || cleanHost.includes('/') || !cleanHost.includes('.')) {
    errors.hostname = t('hosts.err.hostnameInvalid');
  } else if (input.existingHostnames.includes(cleanHost)) {
    errors.hostname = t('hosts.err.hostnameDup');
  }

  if (input.hostType === 'proxy') {
    if (input.useLoadBalance) {
      const cleaned = input.lbTargets.filter((t) => t.upstream.trim().length > 0);
      if (cleaned.length < 1) {
        errors.upstream = t('hosts.err.lbMinTarget');
      } else {
        const bad = cleaned.map((t) => validUpstreamUrl(t.upstream)).find(Boolean);
        if (bad) errors.upstream = bad;
      }
    } else {
      const msg = validUpstreamUrl(input.upstream);
      if (msg) errors.upstream = msg;
    }
  } else if (input.hostType === 'redirect') {
    const dom = input.redirectDomain.trim();
    if (!dom || dom.includes('://') || /\s/.test(dom)) {
      errors.redirect = t('hosts.err.redirectDomain');
    }
  }

  if (input.forceHttps && !input.certificate) {
    errors.certificate = t('hosts.err.forceHttpsCert');
  }
  if (input.hostType === 'proxy' && input.customConfig.length > 0) {
    if (input.customConfig.includes('\0')) {
      errors.customConfig = t('hosts.err.customNull');
    } else if (new TextEncoder().encode(input.customConfig).length > 8192) {
      errors.customConfig = t('hosts.err.customSize');
    }
  }
  return errors;
}

export function buildHostDraft(input: HostFormInput): HostDraft {
  const cleanedTargets = input.lbTargets
    .filter((t) => t.upstream.trim().length > 0)
    .map((t) => ({
      upstream: t.upstream.trim(),
      weight: Math.max(1, Math.min(100, Number(t.weight) || 1)),
    }));

  return {
    hostname: normalizeHostname(input.hostname),
    host_type: input.hostType,
    upstream: input.hostType === 'proxy' && !input.useLoadBalance ? input.upstream.trim() : '',
    load_balance:
      input.hostType === 'proxy' && input.useLoadBalance
        ? { strategy: input.lbStrategy, targets: cleanedTargets, fail_cooldown_secs: 15 }
        : null,
    redirect:
      input.hostType === 'redirect'
        ? {
            forward_scheme: input.redirectScheme,
            forward_domain: input.redirectDomain.trim(),
            status_code: Number(input.redirectCode),
            preserve_path: input.preservePath,
          }
        : null,
    access_list: input.hostType === 'proxy' && input.accessList ? input.accessList : null,
    websockets: input.hostType === 'proxy' ? input.websockets : false,
    block_exploits: input.blockExploits,
    certificate: input.certificate || null,
    force_https: input.forceHttps,
    hsts: input.hostType === 'proxy' ? input.hsts : false,
    custom_config:
      input.hostType === 'proxy' && input.customConfig.trim().length > 0
        ? input.customConfig
        : null,
    enabled: input.enabled,
  };
}
