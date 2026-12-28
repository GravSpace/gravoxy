<script lang="ts">
  import { t } from '../i18n/index.svelte';
  import type { HostView, StreamView } from '../types';
  import StatusBadge from '../ui/StatusBadge.svelte';

  type HostTab = 'all' | 'proxy' | 'load_balance' | 'redirect' | 'not_found' | 'streams';

  interface Props {
    serving: HostView[];
    servingStreams: StreamView[];
    draftCount: number;
    streamDraftCount: number;
    dirty: boolean;
    tab: HostTab;
    onSelectTab: (next: HostTab) => void;
  }

  let { serving, servingStreams, draftCount, streamDraftCount, dirty, tab, onSelectTab }: Props =
    $props();

  const proxyCount = $derived(serving.filter((h) => h.host_type === 'proxy').length);
  const lbCount = $derived(serving.filter((h) => Boolean(h.load_balance)).length);
  const redirectGroupCount = $derived(
    serving.filter((h) => h.host_type === 'redirect' || h.host_type === 'not_found').length,
  );
  const redirectOnlyCount = $derived(serving.filter((h) => h.host_type === 'redirect').length);
  const totalRoutes = $derived(proxyCount + redirectGroupCount + servingStreams.length);

  function pct(value: number): number {
    return totalRoutes > 0 ? Math.max(4, Math.round((value / totalRoutes) * 100)) : 0;
  }
</script>

<div class="gx-bento">
  <section class="gx-bento-tile gx-bento-tile-flush gx-bento-span-8 justify-between">
    <div class="gx-bento-header px-5 py-4">
      <div>
        <h2 class="text-sm font-medium text-text">{t('hosts.summary.title')}</h2>
        <p class="mt-0.5 text-xs text-text-muted">{t('hosts.summary.subtitle')}</p>
      </div>
      <span class="font-mono text-xs tabular-nums text-text-subtle">{t('common.total', { count: totalRoutes })}</span>
    </div>

    <div class="gx-metric-strip">
      <button
        type="button"
        onclick={() => onSelectTab(tab === 'proxy' ? 'all' : 'proxy')}
        class="gx-metric-cell gx-metric-cell-btn {tab === 'proxy' || tab === 'load_balance' ? 'gx-metric-cell-active' : ''}"
      >
        <span class="text-xs text-text-muted">{t('hosts.summary.proxyLb')}</span>
        <span class="mt-2 text-2xl font-medium leading-none tabular-nums text-text">{proxyCount}</span>
        <span class="mt-1.5 text-xs tabular-nums text-text-subtle">{t('hosts.summary.lbCount', { count: lbCount })}</span>
      </button>

      <button
        type="button"
        onclick={() => onSelectTab(tab === 'redirect' ? 'all' : 'redirect')}
        class="gx-metric-cell gx-metric-cell-btn {tab === 'redirect' || tab === 'not_found' ? 'gx-metric-cell-active' : ''}"
      >
        <span class="text-xs text-text-muted">{t('hosts.summary.redirect404')}</span>
        <span class="mt-2 text-2xl font-medium leading-none tabular-nums text-text">{redirectGroupCount}</span>
        <span class="mt-1.5 text-xs tabular-nums text-text-subtle">{t('hosts.summary.redirectCount', { count: redirectOnlyCount })}</span>
      </button>

      <button
        type="button"
        onclick={() => onSelectTab(tab === 'streams' ? 'all' : 'streams')}
        class="gx-metric-cell gx-metric-cell-btn {tab === 'streams' ? 'gx-metric-cell-active' : ''}"
      >
        <span class="text-xs text-text-muted">{t('hosts.summary.streamsL4')}</span>
        <span class="mt-2 text-2xl font-medium leading-none tabular-nums text-text">{servingStreams.length}</span>
        <span class="mt-1.5 text-xs tabular-nums text-text-subtle">{t('hosts.summary.streamsDraftCount', { count: streamDraftCount })}</span>
      </button>
    </div>

    <div class="border-t border-hairline px-5 py-3">
      <div class="flex h-1.5 w-full gap-1 overflow-hidden rounded-full bg-surface-inset">
        {#if totalRoutes > 0}
          {#if proxyCount > 0}
            <div class="h-full rounded-full bg-accent" style="width: {pct(proxyCount)}%"></div>
          {/if}
          {#if redirectGroupCount > 0}
            <div class="h-full rounded-full bg-text-muted" style="width: {pct(redirectGroupCount)}%"></div>
          {/if}
          {#if servingStreams.length > 0}
            <div class="h-full rounded-full bg-status-success" style="width: {pct(servingStreams.length)}%"></div>
          {/if}
        {/if}
      </div>
    </div>
  </section>

  <section class="gx-bento-tile gx-bento-span-4 justify-between gap-4">
    <div class="flex items-center justify-between gap-2">
      <span class="text-sm font-medium text-text">{t('hosts.summary.draftStatus')}</span>
      <StatusBadge
        tone={dirty ? 'warning' : 'success'}
        label={dirty ? t('hosts.summary.dirtyBadge') : t('hosts.summary.syncedBadge')}
      />
    </div>

    <div>
      <p class="text-[1.75rem] font-medium leading-none tracking-[-0.025em] {dirty ? 'text-status-warning' : 'text-text'}">
        {dirty ? t('hosts.summary.dirtyTitle') : t('hosts.summary.syncedTitle')}
      </p>
      <p class="mt-2 text-xs leading-relaxed text-text-muted">
        {dirty ? t('hosts.summary.dirtyDesc') : t('hosts.summary.syncedDesc')}
      </p>
    </div>

    <div class="grid grid-cols-2 gap-3 border-t border-hairline pt-3 text-xs">
      <div>
        <span class="text-text-subtle">{t('hosts.summary.hostDrafts')}</span>
        <p class="mt-0.5 font-mono font-medium tabular-nums text-text">{draftCount}</p>
      </div>
      <div>
        <span class="text-text-subtle">{t('hosts.summary.streamDrafts')}</span>
        <p class="mt-0.5 font-mono font-medium tabular-nums text-text">{streamDraftCount}</p>
      </div>
    </div>
  </section>
</div>
