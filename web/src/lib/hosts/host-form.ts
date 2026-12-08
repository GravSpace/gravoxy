import type { HostDraft, HostType, LbStrategy, RedirectScheme } from '../types';
import type { SelectOption } from '../ui/SelectField.svelte';

export const HOST_TYPE_OPTIONS: readonly SelectOption[] = [
  { value: 'proxy', label: 'Proxy Host', description: 'Teruskan trafik HTTP/HTTPS ke upstream' },
  { value: 'redirect', label: 'Redirection Host', description: 'Alihkan ke domain atau skema lain' },
  { value: 'not_found', label: '404 Host', description: 'Tolak permintaan langsung dengan 404' },
];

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

export const REDIRECT_CODE_OPTIONS: readonly SelectOption[] = [
  { value: '301', label: '301 Permanent' },
  { value: '302', label: '302 Found' },
  { value: '307', label: '307 Temporary' },
  { value: '308', label: '308 Permanent Redirect' },
];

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
  websockets: boolean;
  blockExploits: boolean;
  enabled: boolean;
  existingHostnames: string[];
}

function validUpstreamUrl(raw: string): string | null {
  const val = raw.trim();
  if (!val) return 'Upstream wajib diisi.';
  if (!/^https?:\/\//i.test(val)) return 'Upstream harus dimulai dengan http:// atau https://.';
  if (/\s/.test(val)) return 'Upstream tidak boleh berisi spasi.';
  if (val.replace(/^https?:\/\//i, '').includes('/')) {
    return 'Upstream tidak boleh berisi path; route seluruh host.';
  }
  return null;
}

export function normalizeHostname(raw: string): string {
  return raw.trim().toLowerCase().replace(/\.$/, '');
}

export function validateHostForm(input: HostFormInput): Record<string, string> {
  const errors: Record<string, string> = {};
  const cleanHost = normalizeHostname(input.hostname);
  if (!cleanHost || cleanHost.includes('://') || cleanHost.includes('/') || !cleanHost.includes('.')) {
    errors.hostname = 'Masukkan hostname valid, misalnya app.example.com.';
  } else if (input.existingHostnames.includes(cleanHost)) {
    errors.hostname = 'Hostname ini sudah ada di draf.';
  }

  if (input.hostType === 'proxy') {
    if (input.useLoadBalance) {
      const cleaned = input.lbTargets.filter((t) => t.upstream.trim().length > 0);
      if (cleaned.length < 1) {
        errors.upstream = 'Minimal 1 target upstream diperlukan untuk Load Balance.';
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
      errors.redirect = 'Masukkan domain tujuan tanpa skema http:// atau spasi.';
    }
  }

  if (input.forceHttps && !input.certificate) {
    errors.certificate = 'Redirect HTTPS memerlukan sertifikat yang dipilih.';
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
    enabled: input.enabled,
  };
}
