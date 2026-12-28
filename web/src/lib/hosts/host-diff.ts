import { t } from '../i18n/index.svelte';
import type { HostDraft, HostView, StreamView } from '../types';
import { toHostDraft } from './host-utils';

export type WorkflowState = 'synced' | 'draft_dirty' | 'candidate_ready' | 'candidate_stale';
export type RowChangeKind = 'added' | 'changed' | 'unchanged';

export interface DiffItem {
  kind: 'added' | 'changed' | 'removed';
  isStream: boolean;
  key: string;
  summary: string;
  details: string[];
}

export function hostModeLabel(
  h: Pick<HostDraft | HostView, 'host_type' | 'load_balance' | 'redirect'>,
): string {
  if (h.host_type === 'redirect') return String(h.redirect?.status_code ?? 301);
  if (h.host_type === 'not_found') return '404';
  if (h.load_balance && h.load_balance.targets.length > 0) return 'LB';
  return 'Proxy';
}

export function describeTarget(
  h: Pick<HostDraft | HostView, 'host_type' | 'upstream' | 'load_balance' | 'redirect'>,
): string {
  if (h.host_type === 'redirect' && h.redirect) {
    return `${h.redirect.forward_scheme}://${h.redirect.forward_domain}`;
  }
  if (h.host_type === 'not_found') return '404 Not Found';
  if (h.load_balance && h.load_balance.targets.length > 0) {
    return t('hosts.servingSection.lbTargetCount', {
      strategy: h.load_balance.strategy,
      count: h.load_balance.targets.length,
    });
  }
  return h.upstream || '—';
}

function normalizeHost(h: HostDraft): string {
  const custom = h.custom_config?.trim() || null;
  return JSON.stringify({
    hostname: h.hostname.trim().toLowerCase(),
    host_type: h.host_type,
    upstream: h.upstream.trim().replace(/\/+$/, ''),
    load_balance: h.load_balance
      ? {
          strategy: h.load_balance.strategy,
          fail_cooldown_secs: h.load_balance.fail_cooldown_secs,
          targets: h.load_balance.targets.map((x) => ({
            upstream: x.upstream.trim().replace(/\/+$/, ''),
            weight: x.weight,
          })),
        }
      : null,
    redirect: h.redirect
      ? {
          forward_scheme: h.redirect.forward_scheme,
          forward_domain: h.redirect.forward_domain.trim().toLowerCase(),
          status_code: h.redirect.status_code,
          preserve_path: h.redirect.preserve_path,
        }
      : null,
    access_list: h.access_list ?? null,
    websockets: Boolean(h.websockets),
    block_exploits: Boolean(h.block_exploits),
    certificate: h.certificate ?? null,
    force_https: Boolean(h.force_https),
    hsts: Boolean(h.hsts),
    custom_config: custom,
    enabled: Boolean(h.enabled),
  });
}

function normalizeStream(s: StreamView): string {
  return JSON.stringify({
    listen_port: s.listen_port,
    upstream_host: s.upstream_host,
    upstream_port: s.upstream_port,
    tcp: Boolean(s.tcp),
    udp: Boolean(s.udp),
    enabled: Boolean(s.enabled),
  });
}

export function sameDraftState(
  aHosts: HostDraft[],
  aStreams: StreamView[],
  bHosts: HostDraft[],
  bStreams: StreamView[],
): boolean {
  const ah = [...aHosts].sort((x, y) => x.hostname.localeCompare(y.hostname)).map(normalizeHost);
  const bh = [...bHosts].sort((x, y) => x.hostname.localeCompare(y.hostname)).map(normalizeHost);
  if (ah.length !== bh.length || ah.some((v, i) => v !== bh[i])) return false;
  const as = [...aStreams].sort((x, y) => x.listen_port - y.listen_port).map(normalizeStream);
  const bs = [...bStreams].sort((x, y) => x.listen_port - y.listen_port).map(normalizeStream);
  return as.length === bs.length && as.every((v, i) => v === bs[i]);
}

export function computeHostChanges(
  serving: HostView[],
  drafts: HostDraft[],
): { statusByHost: Map<string, RowChangeKind>; removedHosts: HostView[] } {
  const servingMap = new Map(serving.map((h) => [h.hostname, h]));
  const statusByHost = new Map<string, RowChangeKind>();
  const draftNames = new Set(drafts.map((d) => d.hostname));

  for (const d of drafts) {
    const prev = servingMap.get(d.hostname);
    if (!prev) {
      statusByHost.set(d.hostname, 'added');
    } else if (normalizeHost(toHostDraft(prev)) !== normalizeHost(d)) {
      statusByHost.set(d.hostname, 'changed');
    } else {
      statusByHost.set(d.hostname, 'unchanged');
    }
  }

  const removedHosts = serving.filter((h) => !draftNames.has(h.hostname));
  return { statusByHost, removedHosts };
}

export function computeStreamChanges(
  servingStreams: StreamView[],
  streamDrafts: StreamView[],
): { statusByPort: Map<number, RowChangeKind>; removedStreams: StreamView[] } {
  const servingMap = new Map(servingStreams.map((s) => [s.listen_port, s]));
  const statusByPort = new Map<number, RowChangeKind>();
  const draftPorts = new Set(streamDrafts.map((s) => s.listen_port));

  for (const s of streamDrafts) {
    const prev = servingMap.get(s.listen_port);
    if (!prev) {
      statusByPort.set(s.listen_port, 'added');
    } else if (normalizeStream(prev) !== normalizeStream(s)) {
      statusByPort.set(s.listen_port, 'changed');
    } else {
      statusByPort.set(s.listen_port, 'unchanged');
    }
  }

  const removedStreams = servingStreams.filter((s) => !draftPorts.has(s.listen_port));
  return { statusByPort, removedStreams };
}

function hostFieldChanges(prev: HostDraft, next: HostDraft): string[] {
  const out: string[] = [];
  const on = t('hosts.diff.on');
  const off = t('hosts.diff.off');
  if (hostModeLabel(prev) !== hostModeLabel(next)) {
    out.push(`${t('hosts.diff.fieldMode')}: ${hostModeLabel(prev)} → ${hostModeLabel(next)}`);
  }
  const prevTarget = describeTarget(prev);
  const nextTarget = describeTarget(next);
  if (prevTarget !== nextTarget) {
    out.push(`${t('hosts.diff.fieldTarget')}: ${prevTarget} → ${nextTarget}`);
  }
  if (Boolean(prev.certificate) !== Boolean(next.certificate)) {
    out.push(`${t('hosts.diff.fieldTls')}: ${prev.certificate ? on : off} → ${next.certificate ? on : off}`);
  }
  if (prev.force_https !== next.force_https) {
    out.push(`${t('hosts.diff.fieldForceHttps')}: ${prev.force_https ? on : off} → ${next.force_https ? on : off}`);
  }
  if (Boolean(prev.hsts) !== Boolean(next.hsts)) {
    out.push(`${t('hosts.diff.fieldHsts')}: ${prev.hsts ? on : off} → ${next.hsts ? on : off}`);
  }
  if ((prev.access_list ?? null) !== (next.access_list ?? null)) {
    out.push(`${t('hosts.diff.fieldAcl')}: ${prev.access_list ? on : off} → ${next.access_list ? on : off}`);
  }
  if (prev.websockets !== next.websockets) {
    out.push(`${t('hosts.diff.fieldWs')}: ${prev.websockets ? on : off} → ${next.websockets ? on : off}`);
  }
  if (prev.block_exploits !== next.block_exploits) {
    out.push(`${t('hosts.diff.fieldExploits')}: ${prev.block_exploits ? on : off} → ${next.block_exploits ? on : off}`);
  }
  if ((prev.custom_config ?? null) !== (next.custom_config ?? null)) {
    out.push(`${t('hosts.diff.fieldCustomConfig')}: ${t('hosts.diff.modified')}`);
  }
  if (prev.enabled !== next.enabled) {
    out.push(`${t('hosts.diff.fieldStatus')}: ${prev.enabled ? t('common.active') : t('common.inactive')} → ${next.enabled ? t('common.active') : t('common.inactive')}`);
  }
  return out;
}

function streamProto(s: StreamView): string {
  return [s.tcp ? 'TCP' : null, s.udp ? 'UDP' : null].filter(Boolean).join(' + ') || '—';
}

export function buildStructuredDiff(
  fromHosts: HostDraft[],
  fromStreams: StreamView[],
  toHosts: HostDraft[],
  toStreams: StreamView[],
): DiffItem[] {
  const items: DiffItem[] = [];
  const fromHostMap = new Map(fromHosts.map((h) => [h.hostname, h]));
  const toHostMap = new Map(toHosts.map((h) => [h.hostname, h]));

  for (const h of toHosts) {
    const prev = fromHostMap.get(h.hostname);
    if (!prev) {
      items.push({
        kind: 'added',
        isStream: false,
        key: h.hostname,
        summary: `${hostModeLabel(h)} · ${describeTarget(h)}`,
        details: [
          h.certificate ? (h.force_https ? t('hosts.servingSection.forceHttpsBadge') : 'TLS') : 'HTTP',
          ...(h.access_list ? ['ACL'] : []),
          ...(h.websockets ? ['WS'] : []),
          ...(h.hsts ? ['HSTS'] : []),
          ...(h.enabled ? [] : [t('common.inactive')]),
        ],
      });
    } else if (normalizeHost(prev) !== normalizeHost(h)) {
      items.push({
        kind: 'changed',
        isStream: false,
        key: h.hostname,
        summary: `${hostModeLabel(h)} · ${describeTarget(h)}`,
        details: hostFieldChanges(prev, h),
      });
    }
  }

  for (const h of fromHosts) {
    if (!toHostMap.has(h.hostname)) {
      items.push({
        kind: 'removed',
        isStream: false,
        key: h.hostname,
        summary: `${hostModeLabel(h)} · ${describeTarget(h)}`,
        details: [],
      });
    }
  }

  const fromStreamMap = new Map(fromStreams.map((s) => [s.listen_port, s]));
  const toStreamMap = new Map(toStreams.map((s) => [s.listen_port, s]));

  for (const s of toStreams) {
    const prev = fromStreamMap.get(s.listen_port);
    const key = `:${s.listen_port}`;
    const target = `${s.upstream_host}:${s.upstream_port}`;
    if (!prev) {
      items.push({ kind: 'added', isStream: true, key, summary: `${streamProto(s)} · ${target}`, details: [] });
    } else if (normalizeStream(prev) !== normalizeStream(s)) {
      const details: string[] = [];
      const prevTarget = `${prev.upstream_host}:${prev.upstream_port}`;
      if (prevTarget !== target) details.push(`${t('hosts.diff.fieldTarget')}: ${prevTarget} → ${target}`);
      if (streamProto(prev) !== streamProto(s)) details.push(`${t('hosts.diff.fieldProtocol')}: ${streamProto(prev)} → ${streamProto(s)}`);
      if (prev.enabled !== s.enabled) {
        details.push(`${t('hosts.diff.fieldStatus')}: ${prev.enabled ? t('common.active') : t('common.inactive')} → ${s.enabled ? t('common.active') : t('common.inactive')}`);
      }
      items.push({ kind: 'changed', isStream: true, key, summary: `${streamProto(s)} · ${target}`, details });
    }
  }

  for (const s of fromStreams) {
    if (!toStreamMap.has(s.listen_port)) {
      items.push({ kind: 'removed', isStream: true, key: `:${s.listen_port}`, summary: `${streamProto(s)} · ${s.upstream_host}:${s.upstream_port}`, details: [] });
    }
  }

  const order = { added: 0, changed: 1, removed: 2 };
  return items.sort((a, b) => order[a.kind] - order[b.kind] || a.key.localeCompare(b.key));
}
