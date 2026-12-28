<script lang="ts">
  import * as api from '../api';
  import { RequestError } from '../api';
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
          : 'Ringkasan dashboard tidak dapat dimuat.';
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
    title="Dashboard"
    subtitle="Ringkasan lalu lintas edge, status sertifikat TLS, dan kesehatan snapshot."
  >
    {#snippet actions()}
      <button type="button" onclick={() => onNavigate('analytics')} class="gx-btn-outline">
        <Icons name="activity" size={15} />
        <span>Lihat Analytics</span>
      </button>
      {#if status?.snapshot.serving_revision}
        <StatusBadge tone="success" label="Melayani" detail={status.snapshot.serving_revision} />
      {:else}
        <StatusBadge tone="warning" label="Belum ada snapshot aktif" />
      {/if}
    {/snippet}
  </PageHeader>

  {#if loadError}
    <div role="alert" class="gx-bento-tile border-status-danger text-sm">
      <p class="font-medium text-status-danger">{loadError}</p>
      <button type="button" onclick={load} class="gx-btn-outline mt-3 self-start">
        <Icons name="refresh" size={16} />
        <span>Coba lagi</span>
      </button>
    </div>
  {:else if loading && !summary}
    <p class="text-sm text-text-muted" role="status">Memuat ringkasan kontrol…</p>
  {:else if summary}
    <div class="gx-bento">
      <BentoStatTile
        label="Proxy & LB"
        value={summary.counts.proxy + summary.counts.load_balance}
        meta="{summary.counts.proxy} proxy · {summary.counts.load_balance} LB"
        icon="hosts"
        onclick={() => onNavigate('hosts')}
      />
      <BentoStatTile
        label="Redirect & 404"
        value={summary.counts.redirect + summary.counts.not_found}
        meta="{summary.counts.redirect} redirect · {summary.counts.not_found} 404"
        icon="arrow-right"
        onclick={() => onNavigate('hosts')}
      />
      <BentoStatTile
        label="Streams & ACL"
        value={summary.counts.streams}
        meta="{summary.counts.access_lists} daftar akses aktif"
        icon="global"
        onclick={() => onNavigate('access-lists')}
      />
      <BentoStatTile
        label="Sertifikat TLS"
        value={summary.counts.certificates}
        meta="{summary.expiring_certificates.length} mendekati kedaluwarsa"
        icon="shield"
        tone="accent"
        onclick={() => onNavigate('certificates')}
      />

      <div class="gx-bento-span-8 flex flex-col">
        <EdgeTopologyCard
          counts={summary.counts}
          servingRevision={status?.snapshot.serving_revision ?? null}
          {onNavigate}
        />
      </div>

      <div class="gx-bento-span-4 flex flex-col">
        <RecentAuditCard events={summary.recent_audit} {onNavigate} />
      </div>

      <DashboardTrafficCard traffic={summary.traffic_24h} {onNavigate} />

      <div class="gx-bento-span-6 flex flex-col">
        <CertExpiryCard certificates={summary.expiring_certificates} {onNavigate} />
      </div>
    </div>
  {/if}
</section>
