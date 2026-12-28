<script lang="ts">
  import type { DashboardTrafficSummary } from '../analytics/types';
  import { formatBytes, formatNumber } from '../analytics/format';
  import { t } from '../i18n/index.svelte';
  import type { Screen } from '../types';
  import Icons from '../ui/Icons.svelte';

  interface Props {
    traffic: DashboardTrafficSummary | null | undefined;
    onNavigate: (screen: Screen) => void;
  }

  let { traffic, onNavigate }: Props = $props();
</script>

<section class="gx-bento-tile gx-bento-span-7 justify-between gap-4">
  <div class="gx-bento-header border-b border-hairline pb-3">
    <div class="flex items-center gap-2.5">
      <span class="gx-bento-icon-box gx-bento-icon-box-accent">
        <Icons name="activity" size={14} />
      </span>
      <div>
        <h2 class="text-base font-medium text-text">{t('dash.traffic.title')}</h2>
        <p class="mt-0.5 text-xs text-text-muted">{t('dash.traffic.subtitle')}</p>
      </div>
    </div>
    <button
      type="button"
      onclick={() => onNavigate('analytics')}
      class="inline-flex min-h-9 cursor-pointer items-center gap-1 rounded-control px-2.5 text-xs font-medium text-accent transition-colors hover:bg-surface-inset"
    >
      <span>{t('dash.traffic.openAnalytics')}</span>
      <Icons name="arrow-right" size={13} />
    </button>
  </div>

  {#if !traffic || traffic.requests === 0}
    <div class="gx-inset flex flex-1 items-center justify-center px-4 py-6 text-center text-sm text-text-muted">
      {t('dash.traffic.empty')}
    </div>
  {:else}
    <div class="grid grid-cols-2 gap-3 sm:grid-cols-4">
      <div class="gx-inset p-3">
        <p class="text-[11px] text-text-muted">{t('dash.traffic.requests')}</p>
        <p class="mt-1 text-lg font-medium tabular-nums text-accent">{formatNumber(traffic.requests)}</p>
      </div>
      <div class="gx-inset p-3">
        <p class="text-[11px] text-text-muted">{t('dash.traffic.uniqueIps')}</p>
        <p class="mt-1 text-lg font-medium tabular-nums text-text">{formatNumber(traffic.unique_ips)}</p>
      </div>
      <div class="gx-inset p-3">
        <p class="text-[11px] text-text-muted">{t('dash.traffic.blocked')}</p>
        <p class="mt-1 text-lg font-medium tabular-nums {traffic.blocked > 0 ? 'text-status-warning' : 'text-text'}">
          {formatNumber(traffic.blocked)}
        </p>
      </div>
      <div class="gx-inset p-3">
        <p class="text-[11px] text-text-muted">{t('dash.traffic.avgData')}</p>
        <p class="mt-1 text-sm font-medium tabular-nums text-text">
          {traffic.avg_latency_ms} ms
        </p>
        <p class="text-[11px] tabular-nums text-text-muted">{formatBytes(traffic.resp_bytes)}</p>
      </div>
    </div>

    <div class="grid grid-cols-1 gap-4 border-t border-hairline pt-3 sm:grid-cols-2">
      <div>
        <p class="text-xs font-medium text-text-muted">{t('dash.traffic.topDomains')}</p>
        <ul class="mt-2 space-y-1.5 text-xs">
          {#each traffic.top_hosts.slice(0, 4) as h (h.label)}
            <li class="flex items-center justify-between gap-2">
              <span class="truncate font-mono text-text">{h.label}</span>
              <span class="shrink-0 font-mono tabular-nums text-text-muted">{formatNumber(h.count)}</span>
            </li>
          {/each}
        </ul>
      </div>
      <div>
        <p class="text-xs font-medium text-text-muted">{t('dash.traffic.topIps')}</p>
        <ul class="mt-2 space-y-1.5 text-xs">
          {#each traffic.top_ips.slice(0, 4) as ip (ip.label)}
            <li class="flex items-center justify-between gap-2">
              <span class="truncate font-mono text-text">{ip.label}</span>
              <span class="shrink-0 font-mono tabular-nums text-text-muted">{formatNumber(ip.count)}</span>
            </li>
          {/each}
        </ul>
      </div>
    </div>
  {/if}
</section>
