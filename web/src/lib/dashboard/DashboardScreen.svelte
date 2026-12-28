<script lang="ts">
  import * as api from '../api';
  import { RequestError } from '../api';
  import { t } from '../i18n/index.svelte';
  import type { DashboardSummary, Screen, StatusBody } from '../types';
  import BentoStatTile from '../ui/BentoStatTile.svelte';
  import Icons from '../ui/Icons.svelte';
  import PageHeader from '../ui/PageHeader.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';
  import CertExpiryCard from './CertExpiryCard.svelte';
  import DashboardTrafficCard from './DashboardTrafficCard.svelte';
  import EdgeTopologyCard from './EdgeTopologyCard.svelte';
  import RecentAuditCard from './RecentAuditCard.svelte';

  interface Props {
    status: StatusBody | null;
    onNavigate: (screen: Screen) => void;
  }

  let { status, onNavigate }: Props = $props();

  let summary = $state<DashboardSummary | null>(null);
  let loading = $state(true);
  let loadError = $state<string | null>(null);

  async function load() {
    loading = true;
    loadError = null;
    try {
      summary = await api.getDashboard();
    } catch (error) {
      loadError =
        error instanceof RequestError
          ? error.message
          : t('dash.loadError');
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void load();
  });
</script>

<section class="gx-enter space-y-5">
  <PageHeader
    title={t('dash.title')}
    subtitle={t('dash.subtitle')}
  >
    {#snippet actions()}
      <button type="button" onclick={() => onNavigate('analytics')} class="gx-btn-outline">
        <Icons name="activity" size={15} />
        <span>{t('dash.viewAnalytics')}</span>
      </button>
      {#if status?.snapshot.serving_revision}
        <StatusBadge tone="success" label={t('dash.serving')} detail={status.snapshot.serving_revision} />
      {:else}
        <StatusBadge tone="warning" label={t('dash.noActiveSnapshot')} />
      {/if}
    {/snippet}
  </PageHeader>

  {#if loadError}
    <div role="alert" class="gx-bento-tile border-status-danger text-sm">
      <p class="font-medium text-status-danger">{loadError}</p>
      <button type="button" onclick={load} class="gx-btn-outline mt-3 self-start">
        <Icons name="refresh" size={16} />
        <span>{t('common.retry')}</span>
      </button>
    </div>
  {:else if loading && !summary}
    <p class="text-sm text-text-muted" role="status">{t('dash.loading')}</p>
  {:else if summary}
    <div class="gx-bento">
      <div class="gx-bento-span-8 flex flex-col">
        <EdgeTopologyCard
          counts={summary.counts}
          servingRevision={status?.snapshot.serving_revision ?? null}
          {onNavigate}
        />
      </div>

      <div class="gx-bento-span-4 grid grid-cols-2 gap-4">
        <BentoStatTile
          label={t('dash.tile.proxyLb')}
          value={summary.counts.proxy + summary.counts.load_balance}
          meta={t('dash.tile.proxyLbMeta', { proxy: summary.counts.proxy, lb: summary.counts.load_balance })}
          icon="hosts"
          span="auto"
          onclick={() => onNavigate('hosts')}
        />
        <BentoStatTile
          label={t('dash.tile.redirect404')}
          value={summary.counts.redirect + summary.counts.not_found}
          meta={t('dash.tile.redirect404Meta', { redirect: summary.counts.redirect, notFound: summary.counts.not_found })}
          icon="arrow-right"
          span="auto"
          onclick={() => onNavigate('hosts')}
        />
        <BentoStatTile
          label={t('dash.tile.streamsAcl')}
          value={summary.counts.streams}
          meta={t('dash.tile.streamsAclMeta', { count: summary.counts.access_lists })}
          icon="global"
          span="auto"
          onclick={() => onNavigate('access-lists')}
        />
        <BentoStatTile
          label={t('dash.tile.certs')}
          value={summary.counts.certificates}
          meta={t('dash.tile.certsExpiringMeta', { count: summary.expiring_certificates.length })}
          icon="shield"
          tone="accent"
          featured
          span="auto"
          onclick={() => onNavigate('certificates')}
        />
      </div>

      <DashboardTrafficCard traffic={summary.traffic_24h} {onNavigate} />

      <div class="gx-bento-span-5 flex flex-col">
        <RecentAuditCard events={summary.recent_audit} {onNavigate} />
      </div>

      <div class="gx-bento-span-12">
        <CertExpiryCard certificates={summary.expiring_certificates} {onNavigate} />
      </div>
    </div>
  {/if}
</section>
