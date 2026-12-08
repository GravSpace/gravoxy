<script lang="ts">
  import * as api from '../api';
  import { RequestError } from '../api';
  import type { DashboardSummary, Screen, StatusBody, UserRole } from '../types';
  import Icons from '../ui/Icons.svelte';
  import PageHeader from '../ui/PageHeader.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';
  import EdgeTopologyCard from './EdgeTopologyCard.svelte';

  interface Props {
    status: StatusBody | null;
    role: UserRole;
    onNavigate: (screen: Screen) => void;
  }

  let { status, role, onNavigate }: Props = $props();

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
    subtitle="Ringkasan lalu lintas edge, status sertifikat TLS, dan kesehatan control plane."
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
    <div class="grid grid-cols-1 gap-6 xl:grid-cols-[minmax(0,1fr)_22rem]">
      <div class="flex flex-col gap-6">
        <div class="gx-card grid grid-cols-2 divide-y divide-hairline overflow-hidden sm:grid-cols-4 sm:divide-x sm:divide-y-0">
          <button
            type="button"
            onclick={() => onNavigate('hosts')}
            class="flex flex-col justify-between p-5 text-left transition-colors hover:bg-surface/60"
          >
            <span class="flex items-center gap-2 text-xs font-medium text-text-muted">
              <Icons name="hosts" size={15} />
              <span>Proxy & LB</span>
            </span>
            <span class="mt-3 text-2xl font-semibold tabular-nums text-text">
              {summary.counts.proxy + summary.counts.load_balance}
            </span>
          </button>

          <button
            type="button"
            onclick={() => onNavigate('hosts')}
            class="flex flex-col justify-between p-5 text-left transition-colors hover:bg-surface/60"
          >
            <span class="flex items-center gap-2 text-xs font-medium text-text-muted">
              <Icons name="arrow-right" size={15} />
              <span>Redirect & 404</span>
            </span>
            <span class="mt-3 text-2xl font-semibold tabular-nums text-text">
              {summary.counts.redirect + summary.counts.not_found}
            </span>
          </button>

          <button
            type="button"
            onclick={() => onNavigate('hosts')}
            class="flex flex-col justify-between p-5 text-left transition-colors hover:bg-surface/60"
          >
            <span class="flex items-center gap-2 text-xs font-medium text-text-muted">
              <Icons name="global" size={15} />
              <span>Streams TCP/UDP</span>
            </span>
            <span class="mt-3 text-2xl font-semibold tabular-nums text-text">{summary.counts.streams}</span>
          </button>

          <button
            type="button"
            onclick={() => onNavigate('certificates')}
            class="flex flex-col justify-between p-5 text-left transition-colors hover:bg-surface/60"
          >
            <span class="flex items-center gap-2 text-xs font-medium text-text-muted">
              <Icons name="shield" size={15} />
              <span>Sertifikat aktif</span>
            </span>
            <span class="mt-3 text-2xl font-semibold tabular-nums text-accent">
              {summary.counts.certificates}
            </span>
          </button>
        </div>

        <EdgeTopologyCard
          counts={summary.counts}
          servingRevision={status?.snapshot.serving_revision ?? null}
          {onNavigate}
        />

        <div class="grid grid-cols-1 gap-6 md:grid-cols-2">
          <div class="gx-card flex flex-col p-5">
            <h2 class="text-base font-semibold">Langkah & Aksi Cepat</h2>
            <p class="mt-1 text-xs text-text-muted">
              Kelola rute trafik, daftar akses, sertifikat, dan pengguna.
            </p>
            <div class="mt-4 divide-y divide-hairline">
              <button
                type="button"
                onclick={() => onNavigate('hosts')}
                class="flex min-h-11 w-full items-center justify-between gap-3 py-2.5 text-left text-sm transition-colors hover:text-accent"
              >
                <span class="inline-flex items-center gap-2.5 font-medium">
                  <Icons name="hosts" size={16} class="text-text-muted" />
                  <span>Kelola Proxy, Redirect & Streams</span>
                </span>
                <Icons name="arrow-right" size={15} class="text-text-muted" />
              </button>

              <button
                type="button"
                onclick={() => onNavigate('certificates')}
                class="flex min-h-11 w-full items-center justify-between gap-3 py-2.5 text-left text-sm transition-colors hover:text-accent"
              >
                <span class="inline-flex items-center gap-2.5 font-medium">
                  <Icons name="shield" size={16} class="text-text-muted" />
                  <span>Sertifikat TLS ({summary.counts.certificates})</span>
                </span>
                <Icons name="arrow-right" size={15} class="text-text-muted" />
              </button>

              <button
                type="button"
                onclick={() => onNavigate('access-lists')}
                class="flex min-h-11 w-full items-center justify-between gap-3 py-2.5 text-left text-sm transition-colors hover:text-accent"
              >
                <span class="inline-flex items-center gap-2.5 font-medium">
                  <Icons name="lock" size={16} class="text-text-muted" />
                  <span>Access Lists ({summary.counts.access_lists})</span>
                </span>
                <Icons name="arrow-right" size={15} class="text-text-muted" />
              </button>

              {#if role === 'admin'}
                <button
                  type="button"
                  onclick={() => onNavigate('users')}
                  class="flex min-h-11 w-full items-center justify-between gap-3 py-2.5 text-left text-sm transition-colors hover:text-accent"
                >
                  <span class="inline-flex items-center gap-2.5 font-medium">
                    <Icons name="users" size={16} class="text-text-muted" />
                    <span>Manajemen Users ({summary.counts.users})</span>
                  </span>
                  <Icons name="arrow-right" size={15} class="text-text-muted" />
                </button>
              {/if}
            </div>
          </div>

          <div class="gx-card flex flex-col p-5">
            <h2 class="text-base font-semibold">Sertifikat Mendekati Kedaluwarsa</h2>
            {#if summary.expiring_certificates.length === 0}
              <div class="mt-4 flex flex-1 flex-col items-start justify-between gap-4">
                <p class="text-sm text-text-muted">
                  Seluruh sertifikat TLS berada dalam masa berlaku aman lebih dari 30 hari.
                </p>
                <button type="button" onclick={() => onNavigate('certificates')} class="gx-btn-outline">
                  <Icons name="shield" size={16} />
                  <span>Buka Certificates</span>
                </button>
              </div>
            {:else}
              <ul class="mt-3 divide-y divide-hairline">
                {#each summary.expiring_certificates as cert (cert.id)}
                  <li class="flex items-center justify-between gap-3 py-2.5 text-sm">
                    <span class="font-medium text-text">{cert.label}</span>
                    <span class="gx-chip-mono text-status-warning">{cert.not_after.slice(0, 10)}</span>
                  </li>
                {/each}
              </ul>
            {/if}
          </div>
        </div>
      </div>

      <aside class="gx-card flex flex-col gap-3 p-5">
        <div class="flex items-center justify-between gap-2 border-b border-hairline pb-3">
          <h2 class="text-base font-semibold">Aktivitas Terbaru</h2>
          <button
            type="button"
            onclick={() => onNavigate('audit')}
            class="min-h-11 rounded-control px-2.5 text-xs font-medium text-accent hover:underline"
          >
            Lihat semua
          </button>
        </div>

        {#if summary.recent_audit.length === 0}
          <p class="py-4 text-sm text-text-muted">Belum ada catatan aktivitas terbaru.</p>
        {:else}
          <ul class="divide-y divide-hairline">
            {#each summary.recent_audit as ev (ev.id)}
              <li class="py-3 text-sm">
                <div class="flex items-center justify-between gap-2">
                  <span class="inline-flex items-center gap-2 font-mono text-xs font-medium text-text">
                    <span
                      aria-hidden="true"
                      class="size-1.5 rounded-full {ev.outcome === 'ok' || ev.outcome === 'success'
                        ? 'bg-status-success'
                        : ev.outcome === 'denied'
                          ? 'bg-status-warning'
                          : 'bg-status-danger'}"
                    ></span>
                    <span>{ev.action}</span>
                  </span>
                  <span class="font-mono text-xs text-text-muted">{ev.created_at.slice(11, 19)}</span>
                </div>
                <p class="mt-1 text-xs leading-relaxed text-text-muted break-words">
                  {ev.actor} · {ev.detail}
                </p>
              </li>
            {/each}
          </ul>
        {/if}
      </aside>
    </div>
  {/if}
</section>
