<script lang="ts">
  import { Input } from '@ui-sdk/svelte/input';
  import { t } from '../i18n/index.svelte';
  import Icons from '../ui/Icons.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';
  import { formatTimestamp } from '../ui/format';
  import { formatBytes, formatNumber, outcomeLabel, outcomeTone, statusTone } from './format';
  import type { AccessEventRow } from './types';

  interface Props {
    events: AccessEventRow[];
    total: number;
    offset: number;
    limit: number;
    search: string;
    loading: boolean;
    onSearchChange: (q: string) => void;
    onSearchSubmit: () => void;
    onPageChange: (nextOffset: number) => void;
    onSelect: (ev: AccessEventRow) => void;
  }

  let {
    events,
    total,
    offset,
    limit,
    search,
    loading,
    onSearchChange,
    onSearchSubmit,
    onPageChange,
    onSelect,
  }: Props = $props();

  const startIdx = $derived(total === 0 ? 0 : offset + 1);
  const endIdx = $derived(Math.min(total, offset + events.length));
</script>

<section class="gx-bento-tile gx-bento-tile-flush gx-bento-span-12">
  <div class="gx-bento-header border-b border-hairline px-5 py-4">
    <div class="flex items-center gap-2">
      <Icons name="terminal" size={16} class="text-accent" />
      <h2 class="text-base font-medium text-text">{t('analytics.table.title')}</h2>
      <span class="gx-chip-mono tabular-nums">{formatNumber(total)}</span>
    </div>

    <form
      onsubmit={(e) => {
        e.preventDefault();
        onSearchSubmit();
      }}
      class="flex flex-wrap items-center gap-2"
    >
      <div class="relative">
        <span class="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-text-muted">
          <Icons name="search" size={15} />
        </span>
        <Input
          type="search"
          aria-label={t('analytics.table.searchAria')}
          value={search}
          oninput={(e) => onSearchChange((e.currentTarget as HTMLInputElement).value)}
          placeholder={t('analytics.table.searchPlaceholder')}
          class="gx-input pl-9 sm:w-64"
        />
      </div>
      <button type="submit" class="gx-btn-outline">{t('analytics.table.searchBtn')}</button>
    </form>
  </div>

  {#if loading && events.length === 0}
    <p class="p-5 text-sm text-text-muted">{t('analytics.table.loading')}</p>
  {:else if events.length === 0}
    <p class="p-5 text-sm text-text-muted">{t('analytics.table.empty')}</p>
  {:else}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div role="region" aria-label={t('analytics.table.regionAria')} tabindex="0" class="gx-table-wrap">
      <table class="w-full border-collapse text-left text-sm">
        <thead>
          <tr>
            <th scope="col" class="gx-th">{t('analytics.table.colTime')}</th>
            <th scope="col" class="gx-th">{t('analytics.table.colIp')}</th>
            <th scope="col" class="gx-th">{t('analytics.table.colActor')}</th>
            <th scope="col" class="gx-th">{t('analytics.table.colRequest')}</th>
            <th scope="col" class="gx-th">{t('analytics.table.colAgent')}</th>
            <th scope="col" class="gx-th">{t('analytics.table.colStatus')}</th>
            <th scope="col" class="gx-th text-right">{t('analytics.table.colLatency')}</th>
            <th scope="col" class="gx-th text-right">{t('analytics.table.colSize')}</th>
          </tr>
        </thead>
        <tbody class="divide-y divide-hairline text-xs">
          {#each events as ev (ev.id)}
            <tr
              onclick={() => onSelect(ev)}
              class="cursor-pointer transition-colors hover:bg-surface"
            >
              <td class="gx-td font-mono tabular-nums whitespace-nowrap text-text-muted" title={ev.created_at}>
                {formatTimestamp(ev.created_at)}
              </td>
              <td class="gx-td whitespace-nowrap">
                <p class="font-mono text-text">{ev.client_ip}</p>
                <p class="mt-0.5 text-[11px] text-text-muted">
                  {ev.country ? `${ev.city ? `${ev.city}, ` : ''}${ev.country}` : ev.ip_scope}
                </p>
              </td>
              <td class="gx-td font-mono text-text-muted">{ev.actor}</td>
              <td class="gx-td max-w-xs">
                <p class="truncate font-mono text-text" title="{ev.host}{ev.path}">
                  <span class="mr-1.5 text-text-muted">{ev.method}</span>{ev.host}{ev.path}
                </p>
                {#if ev.referer_host}
                  <p class="mt-0.5 truncate font-mono text-[11px] text-text-muted">ref: {ev.referer_host}</p>
                {/if}
              </td>
              <td class="gx-td whitespace-nowrap">
                <p class="text-text">{ev.agent_name}</p>
                <p class="mt-0.5 text-[11px] text-text-muted">{ev.agent_kind} · {ev.os_name}</p>
              </td>
              <td class="gx-td whitespace-nowrap">
                <div class="flex items-center gap-1.5">
                  <StatusBadge tone={statusTone(ev.status)} label={`${ev.status}`} />
                  <StatusBadge tone={outcomeTone(ev.outcome)} label={outcomeLabel(ev.outcome)} />
                </div>
              </td>
              <td class="gx-td text-right font-mono tabular-nums text-text-muted">{ev.latency_ms} ms</td>
              <td class="gx-td text-right font-mono tabular-nums text-text-muted">{formatBytes(ev.resp_bytes)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>

    <div class="flex flex-wrap items-center justify-between gap-3 border-t border-hairline px-5 py-3 text-xs text-text-muted">
      <span class="tabular-nums">{t('analytics.table.showing', { start: startIdx, end: endIdx, total: formatNumber(total) })}</span>
      <div class="flex items-center gap-2">
        <button
          type="button"
          disabled={offset === 0}
          onclick={() => onPageChange(Math.max(0, offset - limit))}
          class="gx-btn-outline"
        >
          {t('analytics.table.prev')}
        </button>
        <button
          type="button"
          disabled={offset + limit >= total}
          onclick={() => onPageChange(offset + limit)}
          class="gx-btn-outline"
        >
          {t('analytics.table.next')}
        </button>
      </div>
    </div>
  {/if}
</section>
