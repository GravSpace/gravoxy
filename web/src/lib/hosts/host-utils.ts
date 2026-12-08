import type { HostDraft, HostView, RevisionDiff, StreamView } from '../types';

export function toHostDraft(h: HostView): HostDraft {
  return {
    hostname: h.hostname,
    host_type: h.host_type,
    upstream: h.upstream,
    load_balance: h.load_balance
      ? {
          strategy: h.load_balance.strategy,
          fail_cooldown_secs: h.load_balance.fail_cooldown_secs,
          targets: h.load_balance.targets.map((t) => ({
            upstream:
              typeof t.upstream === 'string'
                ? t.upstream
                : `${t.upstream.scheme}://${t.upstream.host}:${t.upstream.port}`,
            weight: t.weight,
          })),
        }
      : null,
    redirect: h.redirect ? { ...h.redirect } : null,
    access_list: h.access_list,
    websockets: h.websockets,
    block_exploits: h.block_exploits,
    certificate: h.certificate,
    force_https: h.force_https,
    enabled: h.enabled,
  };
}

export function emptyHostDraft(tab: string): HostDraft {
  return {
    hostname: '',
    host_type: tab === 'redirect' ? 'redirect' : tab === 'not_found' ? 'not_found' : 'proxy',
    upstream: '',
    load_balance: null,
    redirect: null,
    access_list: null,
    websockets: false,
    block_exploits: false,
    certificate: null,
    force_https: false,
    enabled: true,
  };
}

export function emptyStreamDraft(): StreamView {
  return {
    listen_port: 3000,
    upstream_host: '',
    upstream_port: 8080,
    tcp: true,
    udp: false,
    enabled: true,
  };
}

export function formatRevisionDiff(
  diff: RevisionDiff | null,
  servingRevision: string | null,
  drafts: HostDraft[],
  streamDrafts: StreamView[],
): string[] {
  if (!diff && servingRevision === null) {
    const lines = [
      ...drafts.map((h) => `+ ${h.hostname}`),
      ...streamDrafts.map((s) => `+ stream:${s.listen_port}`),
    ];
    return lines.length > 0 ? lines : ['Draf kosong.'];
  }
  if (!diff) return ['Tidak ada perubahan.'];
  const lines = [
    ...diff.added.map((x) => `+ ${x}`),
    ...diff.changed.map((x) => `~ ${x}`),
    ...diff.removed.map((x) => `- ${x}`),
  ];
  return lines.length > 0 ? lines : ['Tidak ada perubahan.'];
}
