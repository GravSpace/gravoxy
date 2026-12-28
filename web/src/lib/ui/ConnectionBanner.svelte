<script lang="ts">
  import { t } from '../i18n/index.svelte';

  interface Props {
    status: {
      database: { reachable: boolean };
      snapshot: { ready: boolean; serving_revision: string | null; consistent: boolean };
      bootstrap_required: boolean;
      active_revision?: string | null;
    } | null;
    loadError?: string | null;
    onRefresh?: () => void | Promise<void>;
  }

  let { status, loadError = null, onRefresh }: Props = $props();
  let refreshing = $state(false);

  async function handleRefresh() {
    if (!onRefresh || refreshing) return;
    refreshing = true;
    try {
      await onRefresh();
    } finally {
      refreshing = false;
    }
  }
</script>

{#if loadError}
  <div role="alert" class="rounded-panel border border-status-danger bg-status-danger-bg p-4 text-sm">
    <p class="font-medium text-status-danger">{t('banner.loadErrorTitle')}</p>
    <p class="mt-1 text-text-muted">
      {t('banner.loadErrorBody', { error: loadError })}
    </p>
  </div>
{:else if status}
  {#if !status.database.reachable}
    <div role="status" class="rounded-panel border border-status-warning bg-status-warning-bg p-4 text-sm">
      <p class="font-medium text-status-warning">{t('banner.dbDownTitle')}</p>
      <p class="mt-1 text-text-muted">
        {t('banner.dbDownBody')}
        {#if status.snapshot.ready}
          {t('banner.dbDownServing')}
        {:else}
          {t('banner.dbDownNoSnapshot')}
        {/if}
      </p>
    </div>
  {:else if !status.snapshot.consistent}
    <div role="alert" class="rounded-panel border border-status-warning bg-status-warning-bg p-4 text-sm">
      <div class="flex flex-wrap items-start justify-between gap-3">
        <div class="min-w-0">
          <p class="font-medium text-status-warning">{t('banner.inconsistentTitle')}</p>
          <p class="mt-1 text-text-muted">
            {t('banner.inconsistentBody')}
          </p>
        </div>
        {#if onRefresh}
          <button
            type="button"
            onclick={handleRefresh}
            disabled={refreshing}
            class="shrink-0 rounded-control border border-status-warning/40 bg-surface/60 px-3 py-1.5 text-xs font-medium text-text transition-colors hover:border-status-warning/70 hover:bg-surface disabled:opacity-50"
          >
            {refreshing ? t('common.loading') : t('common.refresh')}
          </button>
        {/if}
      </div>

      <dl class="mt-3 grid gap-2 sm:grid-cols-2">
        <div class="rounded-control border border-status-warning/25 bg-surface/60 px-3 py-2">
          <dt class="text-[11px] font-medium text-text-muted">{t('banner.dbRevisionLabel')}</dt>
          <dd class="mt-0.5 break-all font-mono text-xs tabular-nums text-text">
            {status.active_revision ?? t('banner.revisionNone')}
          </dd>
        </div>
        <div class="rounded-control border border-status-warning/25 bg-surface/60 px-3 py-2">
          <dt class="text-[11px] font-medium text-text-muted">{t('banner.servingRevisionLabel')}</dt>
          <dd class="mt-0.5 break-all font-mono text-xs tabular-nums text-text">
            {status.snapshot.serving_revision ?? t('banner.revisionNone')}
          </dd>
        </div>
      </dl>
    </div>
  {/if}
{/if}
