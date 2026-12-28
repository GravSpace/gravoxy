<script lang="ts">
  import { t } from '../i18n/index.svelte';
  import type { HostDraft, RevisionDetail, StreamView, UpstreamTarget } from '../types';
  import ModalShell from '../ui/ModalShell.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';
  import { formatTimestamp } from '../ui/format';

  interface Props {
    detailRev: RevisionDetail | null;
    onClose: () => void;
  }

  let { detailRev, onClose }: Props = $props();

  function formatUpstream(value: UpstreamTarget['upstream'] | null | undefined): string {
    if (!value) return '';
    if (typeof value === 'string') return value;
    return `${value.scheme}://${value.host}:${value.port}`;
  }

  function hostTypeLabel(host: HostDraft): string {
    if (host.host_type === 'redirect') return t('rev.typeRedirect');
    if (host.host_type === 'not_found') return t('rev.typeNotFound');
    if (host.load_balance && host.load_balance.targets.length > 0) return t('rev.typeLoadBalance');
    return t('rev.typeProxy');
  }

  function hostTargetText(host: HostDraft): string {
    if (host.host_type === 'not_found') return '404 Not Found';
    if (host.host_type === 'redirect' && host.redirect) {
      const scheme = host.redirect.forward_scheme === 'auto' ? 'http(s)' : host.redirect.forward_scheme;
      return `${host.redirect.status_code} → ${scheme}://${host.redirect.forward_domain}`;
    }
    const direct = formatUpstream(host.upstream as UpstreamTarget['upstream']);
    if (direct) return direct;
    if (host.load_balance && host.load_balance.targets.length > 0) {
      return `${host.load_balance.targets.length} targets`;
    }
    return t('rev.noUpstream');
  }

  function streamProto(stream: StreamView): string {
    if (stream.tcp && stream.udp) return 'TCP/UDP';
    return stream.udp ? 'UDP' : 'TCP';
  }

  function configBytes(text: string): number {
    return new TextEncoder().encode(text).length;
  }

  const diffLines = $derived.by(() => {
    const diff = detailRev?.diff;
    if (!diff) return [] as { cls: string; text: string }[];
    return [
      ...diff.added.map((item) => ({ cls: 'gx-diff-added', text: `+ ${item}` })),
      ...diff.changed.map((item) => ({ cls: 'gx-diff-changed', text: `~ ${item}` })),
      ...diff.removed.map((item) => ({ cls: 'gx-diff-removed', text: `- ${item}` })),
    ];
  });

  const stateBadge = $derived.by(() => {
    const st = detailRev?.state;
    if (!st) return { tone: 'neutral' as const, label: '-' };
    if (st.state === 'active') return { tone: 'success' as const, label: t('rev.stateActive') };
    if (st.state === 'applying') return { tone: 'warning' as const, label: t('rev.stateApplying') };
    if (st.state === 'failed') return { tone: 'danger' as const, label: t('rev.stateFailed') };
    return { tone: 'neutral' as const, label: t('rev.stateSaved') };
  });
</script>

<ModalShell
  open={detailRev !== null}
  icon="layer"
  title={detailRev ? t('rev.detailTitle', { id: detailRev.id }) : t('rev.detailTitleFallback')}
  onOpenChange={(next) => {
    if (!next) onClose();
  }}
>
  {#if detailRev}
    <div class="space-y-4 text-sm">
      <div class="gx-inset grid grid-cols-1 gap-3 p-3.5 text-xs sm:grid-cols-2">
        <div class="min-w-0">
          <p class="text-text-muted">{t('rev.actor')}</p>
          <p class="mt-0.5 truncate font-medium text-text" title={detailRev.actor}>{detailRev.actor}</p>
        </div>
        <div class="min-w-0">
          <p class="text-text-muted">{t('rev.created')}</p>
          <p class="mt-0.5 font-mono tabular-nums text-text" title={detailRev.created_at}>
            {formatTimestamp(detailRev.created_at)}
          </p>
        </div>
        <div class="min-w-0">
          <p class="text-text-muted">{t('rev.state')}</p>
          <div class="mt-1 flex flex-wrap items-center gap-2">
            <StatusBadge tone={stateBadge.tone} label={stateBadge.label} />
            {#if detailRev.state.state === 'active'}
              <span class="font-mono text-[11px] tabular-nums text-text-muted" title={detailRev.state.activated_at}>
                {t('rev.activatedAt', { time: formatTimestamp(detailRev.state.activated_at) })}
              </span>
            {:else if detailRev.state.state === 'failed'}
              <span class="text-[11px] text-status-danger">{detailRev.state.reason}</span>
            {/if}
          </div>
        </div>
        <div class="min-w-0">
          <p class="text-text-muted">{t('rev.parent')}</p>
          <p class="mt-0.5 truncate font-mono text-text" title={detailRev.parent ?? ''}>
            {detailRev.parent ?? t('rev.initialRevision')}
          </p>
        </div>
      </div>

      {#if diffLines.length > 0}
        <div class="space-y-1.5">
          <p class="text-xs font-medium text-text-muted">{t('rev.diffHeading')}</p>
          <ul class="space-y-1 font-mono text-xs">
            {#each diffLines as line, idx (`${idx}-${line.text}`)}
              <li class="rounded-[7px] px-3 py-1.5 break-all {line.cls}">{line.text}</li>
            {/each}
          </ul>
        </div>
      {/if}

      <div class="space-y-2">
        <div class="flex items-center justify-between gap-2">
          <p class="text-xs font-medium text-text-muted">
            {t('rev.hostsHeading', { count: detailRev.hosts.length })}
          </p>
          <span class="text-xs tabular-nums text-text-subtle">
            {t('rev.hostStreamCount', { hosts: detailRev.hosts.length, streams: detailRev.streams.length })}
          </span>
        </div>

        {#if detailRev.hosts.length === 0}
          <p class="gx-inset p-3.5 text-xs text-text-muted">{t('rev.hostsEmpty')}</p>
        {:else}
          <ul class="gx-inset max-h-72 divide-y divide-hairline overflow-y-auto">
            {#each detailRev.hosts as h (h.hostname)}
              <li class="space-y-1.5 p-3.5 text-xs">
                <div class="flex flex-wrap items-center justify-between gap-2">
                  <span class="font-mono text-[13px] font-medium text-text break-all">{h.hostname}</span>
                  <div class="flex flex-wrap items-center gap-1.5">
                    <span class="rounded-[5px] border border-hairline bg-surface px-1.5 py-0.5 font-mono text-[11px] text-text-muted">
                      {hostTypeLabel(h)}
                    </span>
                    {#if !h.enabled}
                      <StatusBadge tone="warning" label={t('rev.disabled')} />
                    {/if}
                  </div>
                </div>

                {#if h.host_type === 'proxy' && h.load_balance && h.load_balance.targets.length > 0}
                  <div class="space-y-1">
                    <p class="text-[11px] text-text-muted">
                      {t('rev.lbStrategy', {
                        strategy: h.load_balance.strategy,
                        secs: h.load_balance.fail_cooldown_secs,
                      })}
                    </p>
                    <ul class="space-y-0.5 font-mono text-xs text-text">
                      {#each h.load_balance.targets as target, ti (`${ti}-${formatUpstream(target.upstream)}`)}
                        <li class="break-all">
                          → {formatUpstream(target.upstream)}
                          <span class="text-text-subtle">(w:{target.weight})</span>
                        </li>
                      {/each}
                    </ul>
                  </div>
                {:else}
                  <p class="font-mono text-xs text-text-muted break-all">
                    → <span class="text-text">{hostTargetText(h)}</span>
                    {#if h.host_type === 'redirect' && h.redirect?.preserve_path}
                      <span class="ml-1.5 font-sans text-[11px] text-text-subtle">· {t('rev.redirectPreserve')}</span>
                    {/if}
                  </p>
                {/if}

                {#if h.certificate || h.force_https || h.hsts || h.websockets || h.block_exploits || h.access_list}
                  <div class="flex flex-wrap gap-1.5 pt-0.5">
                    {#if h.certificate}
                      <span class="rounded-[5px] border border-hairline bg-surface px-1.5 py-0.5 text-[11px] text-text-muted" title={h.certificate}>
                        {t('rev.flagTls')}: <span class="font-mono text-text">{h.certificate.slice(0, 12)}</span>
                      </span>
                    {/if}
                    {#if h.force_https}
                      <span class="rounded-[5px] border border-hairline bg-surface px-1.5 py-0.5 text-[11px] text-text-muted">{t('rev.flagForceHttps')}</span>
                    {/if}
                    {#if h.hsts}
                      <span class="rounded-[5px] border border-hairline bg-surface px-1.5 py-0.5 text-[11px] text-text-muted">{t('rev.flagHsts')}</span>
                    {/if}
                    {#if h.websockets}
                      <span class="rounded-[5px] border border-hairline bg-surface px-1.5 py-0.5 text-[11px] text-text-muted">{t('rev.flagWs')}</span>
                    {/if}
                    {#if h.block_exploits}
                      <span class="rounded-[5px] border border-hairline bg-surface px-1.5 py-0.5 text-[11px] text-text-muted">{t('rev.flagExploits')}</span>
                    {/if}
                    {#if h.access_list}
                      <span class="rounded-[5px] border border-hairline bg-surface px-1.5 py-0.5 text-[11px] text-text-muted" title={h.access_list}>
                        {t('rev.flagAcl')}: <span class="font-mono text-text">{h.access_list.slice(0, 12)}</span>
                      </span>
                    {/if}
                  </div>
                {/if}

                {#if h.custom_config && h.custom_config.trim().length > 0}
                  <details class="pt-1">
                    <summary class="cursor-pointer select-none text-[11px] text-text-muted hover:text-text">
                      {t('rev.customConfig', { bytes: configBytes(h.custom_config) })}
                    </summary>
                    <pre class="mt-1.5 overflow-x-auto rounded-[6px] border border-hairline bg-surface p-2.5 font-mono text-[11px] leading-relaxed text-text">{h.custom_config}</pre>
                  </details>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      </div>

      {#if detailRev.streams.length > 0}
        <div class="space-y-2">
          <p class="text-xs font-medium text-text-muted">
            {t('rev.streamsHeading', { count: detailRev.streams.length })}
          </p>
          <ul class="gx-inset max-h-40 divide-y divide-hairline overflow-y-auto font-mono text-xs">
            {#each detailRev.streams as s (`${s.listen_port}-${s.upstream_host}-${s.upstream_port}`)}
              <li class="flex flex-wrap items-center justify-between gap-2 px-3.5 py-2.5">
                <span class="text-text break-all">:{s.listen_port} → {s.upstream_host}:{s.upstream_port}</span>
                <div class="flex items-center gap-1.5">
                  <span class="rounded-[5px] border border-hairline bg-surface px-1.5 py-0.5 text-[11px] text-text-muted">
                    {streamProto(s)}
                  </span>
                  {#if !s.enabled}
                    <StatusBadge tone="warning" label={t('rev.disabled')} />
                  {/if}
                </div>
              </li>
            {/each}
          </ul>
        </div>
      {/if}

      <div class="gx-dialog-footer">
        <button type="button" onclick={onClose} class="gx-btn-outline">{t('common.close')}</button>
      </div>
    </div>
  {/if}
</ModalShell>
