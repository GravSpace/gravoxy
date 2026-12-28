<script lang="ts">
  import { t } from '../i18n/index.svelte';
  import type { RankedItem } from './types';
  import { formatNumber, outcomeLabel } from './format';

  interface Props {
    statusClasses: RankedItem[];
    outcomes: RankedItem[];
    onSelectStatus: (cls: string) => void;
    onSelectOutcome: (outcome: string) => void;
  }

  let { statusClasses, outcomes, onSelectStatus, onSelectOutcome }: Props = $props();

  const totalStatus = $derived(
    Math.max(1, statusClasses.reduce((sum, item) => sum + item.count, 0)),
  );
  const totalOutcome = $derived(
    Math.max(1, outcomes.reduce((sum, item) => sum + item.count, 0)),
  );

  function statusColor(label: string): string {
    if (label === '2xx') return 'bg-accent';
    if (label === '3xx') return 'bg-text-muted';
    if (label === '4xx') return 'bg-status-warning';
    return 'bg-status-danger';
  }
</script>

<section class="gx-bento-tile gx-bento-span-4 justify-between gap-5">
  <div>
    <h2 class="text-base font-medium text-text">{t('analytics.outcome.title')}</h2>
    <p class="mt-0.5 text-xs text-text-muted">{t('analytics.outcome.subtitle')}</p>
  </div>

  <div>
    <p class="text-xs font-medium text-text-muted">{t('analytics.outcome.httpClass')}</p>
    {#if statusClasses.length === 0}
      <p class="mt-2 text-xs text-text-muted">{t('analytics.outcome.noStatus')}</p>
    {:else}
      <div class="mt-2 flex h-2.5 w-full gap-1 overflow-hidden rounded-full bg-surface-inset">
        {#each statusClasses as s (s.label)}
          <div
            class="h-full rounded-full {statusColor(s.label)}"
            style="width: {Math.max(4, Math.round((s.count / totalStatus) * 100))}%"
            title="{s.label}: {s.count}"
          ></div>
        {/each}
      </div>

      <div class="mt-3 grid grid-cols-2 gap-2">
        {#each statusClasses as s (s.label)}
          <button
            type="button"
            onclick={() => onSelectStatus(s.label)}
            class="gx-inset flex min-h-11 cursor-pointer items-center justify-between gap-2 px-3 py-2 text-xs transition-colors hover:border-border"
          >
            <span class="inline-flex items-center gap-1.5 font-mono text-text">
              <span aria-hidden="true" class="size-2 rounded-full {statusColor(s.label)}"></span>
              <span>{s.label}</span>
            </span>
            <span class="font-mono tabular-nums text-text-muted">{formatNumber(s.count)}</span>
          </button>
        {/each}
      </div>
    {/if}
  </div>

  <div class="border-t border-hairline pt-4">
    <p class="text-xs font-medium text-text-muted">{t('analytics.outcome.processingResult')}</p>
    {#if outcomes.length === 0}
      <p class="mt-2 text-xs text-text-muted">{t('analytics.outcome.noOutcome')}</p>
    {:else}
      <ul class="mt-2.5 space-y-2">
        {#each outcomes.slice(0, 6) as item (item.label)}
          {@const pct = Math.max(2, Math.round((item.count / totalOutcome) * 100))}
          <li>
            <button
              type="button"
              onclick={() => onSelectOutcome(item.label)}
              class="w-full cursor-pointer rounded-control px-1.5 py-1 text-left transition-colors hover:bg-surface-inset"
            >
              <span class="flex items-center justify-between gap-2 text-xs">
                <span class="truncate text-text">{outcomeLabel(item.label)}</span>
                <span class="shrink-0 font-mono tabular-nums text-text-muted">{formatNumber(item.count)}</span>
              </span>
              <span class="gx-bento-bar-track mt-1 block">
                <span
                  class="gx-bento-bar-fill block {item.label === 'proxied' ? 'bg-accent' : item.label === 'blocked_exploit' || item.label === 'upstream_error' ? 'bg-status-danger' : item.label === 'blocked_acl' || item.label === 'unauthorized' ? 'bg-status-warning' : 'bg-text-muted'}"
                  style="width: {pct}%"
                ></span>
              </span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</section>
