<script lang="ts">
  import { t } from '../i18n/index.svelte';
  import type { DashboardSummary, Screen } from '../types';
  import Icons from '../ui/Icons.svelte';

  interface Props {
    events: DashboardSummary['recent_audit'];
    onNavigate: (screen: Screen) => void;
  }

  let { events, onNavigate }: Props = $props();

  function dotColor(outcome: string): string {
    if (outcome === 'ok' || outcome === 'success') return 'bg-status-success';
    if (outcome === 'denied') return 'bg-status-warning';
    return 'bg-status-danger';
  }
</script>

<aside class="gx-bento-tile flex h-full flex-col p-5">
  <div class="flex items-center justify-between gap-2 border-b border-hairline pb-3">
    <div class="flex items-center gap-2.5">
      <span class="gx-bento-icon-box">
        <Icons name="audit" size={14} />
      </span>
      <h2 class="text-base font-medium text-text">{t('dash.audit.title')}</h2>
    </div>
    <button
      type="button"
      onclick={() => onNavigate('audit')}
      class="inline-flex min-h-11 cursor-pointer items-center rounded-control px-2.5 text-xs font-medium text-accent transition-colors hover:bg-surface-inset"
    >
      {t('dash.audit.viewAll')}
    </button>
  </div>

  {#if events.length === 0}
    <p class="py-6 text-sm text-text-muted">{t('dash.audit.empty')}</p>
  {:else}
    <ul class="divide-y divide-hairline">
      {#each events.slice(0, 6) as ev (ev.id)}
        <li class="py-3.5 text-sm">
          <div class="flex items-center justify-between gap-2">
            <span class="inline-flex min-w-0 items-center gap-2 font-mono text-xs font-medium text-text">
              <span aria-hidden="true" class="size-1.5 shrink-0 rounded-full {dotColor(ev.outcome)}"></span>
              <span class="truncate">{ev.action}</span>
            </span>
            <span class="shrink-0 font-mono text-xs tabular-nums text-text-muted">
              {ev.created_at.slice(11, 19)}
            </span>
          </div>
          <p class="mt-1 text-xs leading-relaxed text-text-muted break-words">
            {ev.actor} · {ev.detail}
          </p>
        </li>
      {/each}
    </ul>
  {/if}
</aside>
