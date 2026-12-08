<script lang="ts">
  import type { DashboardSummary, Screen } from '../types';
  import Icons from '../ui/Icons.svelte';

  interface Props {
    counts: DashboardSummary['counts'];
    servingRevision: string | null;
    onNavigate: (screen: Screen) => void;
  }

  let { counts, servingRevision, onNavigate }: Props = $props();
</script>

<div class="gx-card p-5">
  <div class="flex flex-wrap items-center justify-between gap-2">
    <div>
      <h2 class="text-base font-semibold text-text">Arsitektur Aliran Edge</h2>
      <p class="mt-0.5 text-xs text-text-muted">
        Pemrosesan snapshot zero-DB dari listener publik menuju upstream dan stream.
      </p>
    </div>
    <span class="gx-chip-mono">
      {servingRevision ? `Snapshot ${servingRevision.slice(0, 10)}` : 'Menunggu aktivasi'}
    </span>
  </div>

  <div class="mt-5 grid grid-cols-1 items-center gap-3 md:grid-cols-[minmax(0,1fr)_2rem_minmax(0,1fr)_2rem_minmax(0,1fr)]">
    <button
      type="button"
      onclick={() => onNavigate('hosts')}
      class="gx-inset flex min-h-24 flex-col justify-between p-4 text-left transition-colors hover:border-border"
    >
      <div class="flex items-center justify-between gap-2 text-text-muted">
        <span class="text-xs font-medium">1. Ingress & Hosts</span>
        <Icons name="global" size={16} />
      </div>
      <div class="mt-3">
        <p class="text-xl font-semibold tabular-nums text-text">
          {counts.proxy + counts.load_balance + counts.redirect + counts.not_found}
          <span class="text-xs font-normal text-text-muted">rute HTTP</span>
        </p>
        <p class="mt-0.5 text-xs text-text-muted">
          {counts.redirect} redirect · {counts.not_found} host 404
        </p>
      </div>
    </button>

    <div aria-hidden="true" class="hidden items-center justify-center md:flex">
      <div class="w-full border-t-2 border-dashed border-hairline"></div>
    </div>

    <button
      type="button"
      onclick={() => onNavigate('certificates')}
      class="gx-inset flex min-h-24 flex-col justify-between p-4 text-left transition-colors hover:border-border"
    >
      <div class="flex items-center justify-between gap-2 text-text-muted">
        <span class="text-xs font-medium">2. Kebijakan & TLS</span>
        <Icons name="shield" size={16} />
      </div>
      <div class="mt-3">
        <p class="text-xl font-semibold tabular-nums text-text">
          {counts.certificates}
          <span class="text-xs font-normal text-text-muted">sertifikat</span>
        </p>
        <p class="mt-0.5 text-xs text-text-muted">
          {counts.access_lists} Access List aktif
        </p>
      </div>
    </button>

    <div aria-hidden="true" class="hidden items-center justify-center md:flex">
      <div class="w-full border-t-2 border-dashed border-hairline"></div>
    </div>

    <button
      type="button"
      onclick={() => onNavigate('hosts')}
      class="gx-inset flex min-h-24 flex-col justify-between p-4 text-left transition-colors hover:border-border"
    >
      <div class="flex items-center justify-between gap-2 text-text-muted">
        <span class="text-xs font-medium">3. Pool & Streams</span>
        <Icons name="layer" size={16} />
      </div>
      <div class="mt-3">
        <p class="text-xl font-semibold tabular-nums text-text">
          {counts.load_balance + counts.streams}
          <span class="text-xs font-normal text-text-muted">pool & L4</span>
        </p>
        <p class="mt-0.5 text-xs text-text-muted">
          {counts.load_balance} LB pool · {counts.streams} TCP/UDP stream
        </p>
      </div>
    </button>
  </div>
</div>
