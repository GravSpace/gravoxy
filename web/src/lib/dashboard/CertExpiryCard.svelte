<script lang="ts">
  import { t } from '../i18n/index.svelte';
  import type { DashboardSummary, Screen } from '../types';
  import Icons from '../ui/Icons.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';

  interface Props {
    certificates: DashboardSummary['expiring_certificates'];
    onNavigate: (screen: Screen) => void;
  }

  let { certificates, onNavigate }: Props = $props();

  function daysLeft(isoDate: string): number {
    const ms = Date.parse(isoDate) - Date.now();
    return Math.max(0, Math.ceil(ms / 86_400_000));
  }
</script>

<section class="gx-bento-tile flex flex-col gap-4 p-5">
  <div class="flex flex-wrap items-center justify-between gap-3">
    <div class="flex items-center gap-2.5">
      <span class="gx-bento-icon-box gx-bento-icon-box-accent">
        <Icons name="shield" size={14} />
      </span>
      <div>
        <h2 class="text-base font-medium text-text">{t('dash.certs.title')}</h2>
        <p class="mt-0.5 text-xs text-text-muted">
          {t('dash.certs.subtitle')}
        </p>
      </div>
    </div>
    <button type="button" onclick={() => onNavigate('certificates')} class="gx-btn-outline">
      <Icons name="shield" size={15} />
      <span>{t('dash.certs.manage')}</span>
    </button>
  </div>

  {#if certificates.length === 0}
    <div class="gx-inset flex flex-wrap items-center justify-between gap-3 px-4 py-3 text-sm">
      <div class="flex items-center gap-2.5 text-text">
        <span aria-hidden="true" class="size-2 shrink-0 rounded-full bg-status-success"></span>
        <span>{t('dash.certs.allSafe')}</span>
      </div>
      <StatusBadge tone="success" label={t('dash.certs.safeBadge')} />
    </div>
  {:else}
    <div class="grid grid-cols-1 gap-3 border-t border-hairline pt-4 md:grid-cols-2 xl:grid-cols-3">
      {#each certificates as cert (cert.id)}
        <div class="gx-inset flex items-center justify-between gap-3 p-3.5 text-sm">
          <div class="min-w-0">
            <p class="truncate font-medium text-text">{cert.label}</p>
            <p class="mt-0.5 font-mono text-xs text-text-muted">{cert.not_after.slice(0, 10)}</p>
          </div>
          <StatusBadge tone="warning" label={t('common.days', { count: daysLeft(cert.not_after) })} />
        </div>
      {/each}
    </div>
  {/if}
</section>
