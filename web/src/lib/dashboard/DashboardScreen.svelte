<script lang="ts">
  import * as api from '../api';
  import { RequestError } from '../api';
  import type { DashboardSummary, Screen, StatusBody } from '../types';
  import Icons from '../ui/Icons.svelte';
  import PageHeader from '../ui/PageHeader.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';
  import CertExpiryCard from './CertExpiryCard.svelte';
  import EdgeTopologyCard from './EdgeTopologyCard.svelte';
  import MetricStrip from './MetricStrip.svelte';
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

<section class="gx-enter space-y-6">
  <PageHeader
    title="Dashboard"
    subtitle="Ringkasan lalu lintas edge, status sertifikat TLS, dan kesehatan snapshot."
  >
    {#snippet actions()}
      {#if status?.snapshot.serving_revision}
        <StatusBadge tone="success" label="Melayani" detail={status.snapshot.serving_revision} />
      {:else}
        <StatusBadge tone="warning" label="Belum ada snapshot aktif" />
      {/if}
    {/snippet}
  </PageHeader>

  {#if loadError}
    <div role="alert" class="gx-card border-status-danger p-5 text-sm">
      <p class="font-medium text-status-danger">{loadError}</p>
      <button type="button" onclick={load} class="gx-btn-outline mt-3">
        <Icons name="refresh" size={16} />
        <span>Coba lagi</span>
      </button>
    </div>
  {:else if loading && !summary}
    <p class="text-sm text-text-muted" role="status">Memuat ringkasan kontrol…</p>
  {:else if summary}
    <MetricStrip counts={summary.counts} {onNavigate} />

    <div class="grid grid-cols-1 gap-6 xl:grid-cols-[minmax(0,1fr)_22rem]">
      <div class="flex flex-col gap-6">
        <EdgeTopologyCard
          counts={summary.counts}
          servingRevision={status?.snapshot.serving_revision ?? null}
          {onNavigate}
        />
        <CertExpiryCard certificates={summary.expiring_certificates} {onNavigate} />
      </div>

      <RecentAuditCard events={summary.recent_audit} {onNavigate} />
    </div>
  {/if}
</section>
