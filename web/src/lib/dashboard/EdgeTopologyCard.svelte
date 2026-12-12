<script lang="ts">
  import type { DashboardSummary, Screen } from '../types';
  import Icons from '../ui/Icons.svelte';

  interface Props {
    counts: DashboardSummary['counts'];
    servingRevision: string | null;
    onNavigate: (screen: Screen) => void;
  }

  let { counts, servingRevision, onNavigate }: Props = $props();

  const totalHttp = $derived(counts.proxy + counts.load_balance + counts.redirect + counts.not_found);
  const totalRoutes = $derived(totalHttp + counts.streams);

  const segments = $derived([
    { label: 'Proxy', value: counts.proxy, color: 'bg-accent' },
    { label: 'Load Balance', value: counts.load_balance, color: 'bg-cta' },
    { label: 'Redirect', value: counts.redirect, color: 'bg-text-muted' },
    { label: '404', value: counts.not_found, color: 'bg-border' },
    { label: 'Streams L4', value: counts.streams, color: 'bg-status-success' },
  ]);

  function pct(value: number): number {
    return totalRoutes > 0 ? Math.max(4, Math.round((value / totalRoutes) * 100)) : 0;
  }
</script>

<section class="gx-card p-6">
  <div class="flex flex-wrap items-start justify-between gap-3">
    <div>
      <h2 class="text-base font-medium text-text">Aliran Paket Edge</h2>
      <p class="mt-0.5 text-xs text-text-muted">
        Pemrosesan snapshot zero-DB dari listener publik menuju gerbang TLS/ACL dan upstream.
      </p>
    </div>
    <span class="gx-chip-mono">
      {servingRevision ? `rev ${servingRevision.slice(0, 10)}` : 'Menunggu aktivasi'}
    </span>
  </div>

  <div class="mt-6 grid grid-cols-1 items-center gap-3 md:grid-cols-[minmax(0,1fr)_2rem_minmax(0,1fr)_2rem_minmax(0,1fr)]">
    <button
      type="button"
      onclick={() => onNavigate('hosts')}
      class="gx-inset flex min-h-28 cursor-pointer flex-col justify-between p-4 text-left transition-colors hover:border-border"
    >
      <div class="flex items-center justify-between gap-2 text-xs text-text-muted">
        <span class="inline-flex items-center gap-2 font-medium">
          <span class="font-mono text-accent">01</span>
          <span class="text-text">Ingress Publik</span>
        </span>
        <Icons name="global" size={15} />
      </div>
      <div class="mt-4">
        <p class="text-2xl font-medium leading-none tabular-nums text-text">
          {totalHttp}
          <span class="ml-1 text-xs font-normal text-text-muted">rute HTTP</span>
        </p>
        <p class="mt-1.5 text-xs tabular-nums text-text-muted">
          {counts.redirect} redirect · {counts.not_found} host 404
        </p>
      </div>
    </button>

    <div aria-hidden="true" class="hidden items-center justify-center md:flex">
      <svg width="32" height="16" viewBox="0 0 32 16" fill="none" class="text-border">
        <line x1="2" y1="8" x2="26" y2="8" stroke="currentColor" stroke-width="1.5" stroke-dasharray="3 3" />
        <path d="M23 4L28 8L23 12" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
      </svg>
    </div>

    <button
      type="button"
      onclick={() => onNavigate('certificates')}
      class="gx-inset flex min-h-28 cursor-pointer flex-col justify-between p-4 text-left transition-colors hover:border-border"
    >
      <div class="flex items-center justify-between gap-2 text-xs text-text-muted">
        <span class="inline-flex items-center gap-2 font-medium">
          <span class="font-mono text-accent">02</span>
          <span class="text-text">Gerbang TLS & ACL</span>
        </span>
        <Icons name="shield" size={15} />
      </div>
      <div class="mt-4">
        <p class="text-2xl font-medium leading-none tabular-nums text-text">
          {counts.certificates}
          <span class="ml-1 text-xs font-normal text-text-muted">sertifikat</span>
        </p>
        <p class="mt-1.5 text-xs tabular-nums text-text-muted">
          {counts.access_lists} daftar akses aktif
        </p>
      </div>
    </button>

    <div aria-hidden="true" class="hidden items-center justify-center md:flex">
      <svg width="32" height="16" viewBox="0 0 32 16" fill="none" class="text-border">
        <line x1="2" y1="8" x2="26" y2="8" stroke="currentColor" stroke-width="1.5" stroke-dasharray="3 3" />
        <path d="M23 4L28 8L23 12" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
      </svg>
    </div>

    <button
      type="button"
      onclick={() => onNavigate('hosts')}
      class="gx-inset flex min-h-28 cursor-pointer flex-col justify-between p-4 text-left transition-colors hover:border-border"
    >
      <div class="flex items-center justify-between gap-2 text-xs text-text-muted">
        <span class="inline-flex items-center gap-2 font-medium">
          <span class="font-mono text-accent">03</span>
          <span class="text-text">Upstream & L4</span>
        </span>
        <Icons name="layer" size={15} />
      </div>
      <div class="mt-4">
        <p class="text-2xl font-medium leading-none tabular-nums text-text">
          {counts.load_balance + counts.streams}
          <span class="ml-1 text-xs font-normal text-text-muted">pool & stream</span>
        </p>
        <p class="mt-1.5 text-xs tabular-nums text-text-muted">
          {counts.load_balance} LB pool · {counts.streams} TCP/UDP
        </p>
      </div>
    </button>
  </div>

  <div class="mt-5 border-t border-hairline pt-4">
    <div class="flex items-center justify-between gap-2 text-xs text-text-muted">
      <span>Komposisi rute terkonfigurasi</span>
      <span class="font-mono tabular-nums text-text">{totalRoutes} total</span>
    </div>

    <div class="mt-2.5 flex h-2 w-full gap-1 overflow-hidden rounded-full bg-surface-inset">
      {#if totalRoutes === 0}
        <div class="h-full w-full bg-surface-inset"></div>
      {:else}
        {#each segments as seg (seg.label)}
          {#if seg.value > 0}
            <div
              class="h-full rounded-full {seg.color}"
              style="width: {pct(seg.value)}%"
              title="{seg.label}: {seg.value}"
            ></div>
          {/if}
        {/each}
      {/if}
    </div>

    <div class="mt-3 flex flex-wrap items-center gap-x-5 gap-y-1.5 text-xs text-text-muted">
      {#each segments as seg (seg.label)}
        <span class="inline-flex items-center gap-1.5 tabular-nums">
          <span aria-hidden="true" class="size-2 rounded-full {seg.color}"></span>
          <span>{seg.label}</span>
          <span class="font-mono text-text">{seg.value}</span>
        </span>
      {/each}
    </div>
  </div>
</section>
